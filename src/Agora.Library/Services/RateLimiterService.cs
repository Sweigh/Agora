using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Models.Enums;

namespace Agora.Library.Services;

/// <summary>Service to manage API rate limiting with proactive request throttling.</summary>
public sealed class RateLimiterService
{
    private static IServiceProvider _serviceProvider;
    
    private readonly ConcurrentDictionary<string, SlidingWindow> _windows = new();
    private readonly ConcurrentDictionary<string, RequestQueue> _queues = new();
    private readonly SemaphoreSlim _semaphore = new(1, 1);
    private readonly SemaphoreSlim _requestQueueSemaphore = new(1, 1); // Serialize all requests
    private CancellationTokenSource _globalCancellationSource = new();
    
    private const int DEFAULT_MAX_REQUESTS = 10; // Default until we get actual limits from API
    private const int DEFAULT_WINDOW_SIZE = 10000; // 10 seconds default
    private const int DEFAULT_MAX_REQUESTS_POE2 = 10; // Same default for PoE2 until API responds
    private const int DEFAULT_WINDOW_SIZE_POE2 = 10000; // 10 seconds for PoE2
    private const int DEFAULT_RETRY_DELAY = 1000; // 1 second
    private const double DEFAULT_BACKOFF_MULTIPLIER = 2.0;
    private const int DEFAULT_MAX_RETRIES = 3;
    private const int BURST_PROTECTION_DELAY_MS = 100; // Reduced from 300ms - rate limiter tracks actual API limits
    private const double SAFETY_THRESHOLD = 0.5; // Stop at 50% usage for safety
    private const double WARNING_THRESHOLD = 0.7; // Warn at 70% usage
    
    private int MaxRequestsPerWindow { get; set; } = DEFAULT_MAX_REQUESTS;
    private int WindowSizeMs { get; set; } = DEFAULT_WINDOW_SIZE;
    private int RetryDelayMs { get; set; } = DEFAULT_RETRY_DELAY;
    private double BackoffMultiplier { get; set; } = DEFAULT_BACKOFF_MULTIPLIER;
    private int MaxRetries { get; set; } = DEFAULT_MAX_RETRIES;
    private bool IsEnabled { get; set; } = true;
    private bool DiagnosticsEnabled { get; set; } = false;
    private bool EmergencyStop { get; set; } = false;
    private DateTimeOffset EmergencyStopUntil { get; set; } = DateTimeOffset.MinValue;
    
    // Circuit breaker state
    private int ConsecutiveFailures { get; set; } = 0;
    private DateTimeOffset CircuitOpenedAt { get; set; } = DateTimeOffset.MinValue;
    private TimeSpan CircuitBreakerTimeout { get; set; } = TimeSpan.FromSeconds(30);
    private const int CIRCUIT_BREAKER_THRESHOLD = 3; // Open circuit after 3 consecutive failures
    
    public RateLimiterService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        InitializeEndpoints();
        LoadConfiguration();
    }
    
    private void InitializeEndpoints()
    {
        // Check if we're using PoE2
        var dm = _serviceProvider?.GetService<DataManagerService>();
        bool isPoe2 = dm?.Config?.Options?.GameVersion == 1;
        
        // Use more conservative limits for PoE2
        int maxRequests = isPoe2 ? DEFAULT_MAX_REQUESTS_POE2 : DEFAULT_MAX_REQUESTS;
        int windowSize = isPoe2 ? DEFAULT_WINDOW_SIZE_POE2 : DEFAULT_WINDOW_SIZE;
        
        // Initialize sliding windows for different endpoint types
        _windows["trade_search"] = new SlidingWindow(maxRequests, windowSize);
        _windows["trade_fetch"] = new SlidingWindow(maxRequests, windowSize);
        _windows["trade_exchange"] = new SlidingWindow(maxRequests, windowSize);
        _windows["data_update"] = new SlidingWindow(20, 10000); // More lenient for data updates
        _windows["merchant_history"] = new SlidingWindow(5, 60000); // 5 requests per 60 seconds (conservative for history API)

        // Initialize request queues
        _queues["trade_search"] = new RequestQueue(RequestPriority.High);
        _queues["trade_fetch"] = new RequestQueue(RequestPriority.Medium);
        _queues["trade_exchange"] = new RequestQueue(RequestPriority.High);
        _queues["data_update"] = new RequestQueue(RequestPriority.Low);
        _queues["merchant_history"] = new RequestQueue(RequestPriority.Low); // Low priority for background sync
    }
    
    private void LoadConfiguration()
    {
        var dm = _serviceProvider?.GetService<DataManagerService>();
        if (dm?.Config?.Options != null)
        {
            var options = dm.Config.Options;
            bool isPoe2 = options.GameVersion == 1;
            
            IsEnabled = options.RateLimitEnabled;
            
            // Use PoE2-specific defaults if no custom config is set
            int defaultMaxRequests = isPoe2 ? DEFAULT_MAX_REQUESTS_POE2 : DEFAULT_MAX_REQUESTS;
            int defaultWindowSize = isPoe2 ? DEFAULT_WINDOW_SIZE_POE2 : DEFAULT_WINDOW_SIZE;
            
            MaxRequestsPerWindow = options.RateLimitMaxRequests > 0 ? options.RateLimitMaxRequests : defaultMaxRequests;
            WindowSizeMs = options.RateLimitWindowSeconds > 0 ? options.RateLimitWindowSeconds * 1000 : defaultWindowSize;
            RetryDelayMs = options.RateLimitRetryDelayMs > 0 ? options.RateLimitRetryDelayMs : DEFAULT_RETRY_DELAY;
            MaxRetries = options.RateLimitMaxRetries > 0 ? options.RateLimitMaxRetries : DEFAULT_MAX_RETRIES;
            BackoffMultiplier = options.RateLimitBackoffMultiplier > 0 ? options.RateLimitBackoffMultiplier : DEFAULT_BACKOFF_MULTIPLIER;
            
            // Update all windows with configured limits
            foreach (var window in _windows.Values)
            {
                window.UpdateLimits(MaxRequestsPerWindow, WindowSizeMs);
            }
            
            DiagnosticsEnabled = options.DevMode; // Enable diagnostics in dev mode
            
            Debug.WriteLine($"Rate Limiter configured for {(isPoe2 ? "PoE2" : "PoE1")}: Enabled={IsEnabled}, MaxRequests={MaxRequestsPerWindow}, WindowSize={WindowSizeMs}ms");
        }
    }
    
    /// <summary>Check if a request can be sent immediately without violating rate limits.</summary>
    public async Task<bool> CanSendRequestAsync(string endpointType)
    {
        if (!IsEnabled) return true;
        
        await _semaphore.WaitAsync();
        try
        {
            if (_windows.TryGetValue(endpointType, out var window))
            {
                return window.CanAddRequest();
            }
            return true;
        }
        finally
        {
            _semaphore.Release();
        }
    }
    
    /// <summary>Reserve a slot for a request, waiting if necessary. Call ConfirmRequest after success or RollbackRequest on failure.</summary>
    public async Task<(TimeSpan waitTime, Guid reservationId)> ReserveRequestSlotAsync(string endpointType, CancellationToken cancellationToken = default)
    {
        if (!IsEnabled) return (TimeSpan.Zero, Guid.Empty);

        // Early cancellation check - fail fast before acquiring semaphore
        cancellationToken.ThrowIfCancellationRequested();

        // Serialize requests to prevent race conditions
        await _requestQueueSemaphore.WaitAsync(cancellationToken);
        try
        {
            // Use linked token source to allow global cancellation
            using var linkedCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken, _globalCancellationSource.Token);
            var linkedToken = linkedCts.Token;
            
            // Check for emergency stop
            if (EmergencyStop && DateTimeOffset.UtcNow < EmergencyStopUntil)
            {
                var remainingStop = EmergencyStopUntil - DateTimeOffset.UtcNow;
                Debug.WriteLine($"[RateLimit] EMERGENCY STOP active for {remainingStop.TotalSeconds:F0} more seconds");
                
                try
                {
                    await Task.Delay(remainingStop, linkedToken);
                    EmergencyStop = false; // Clear after waiting
                }
                catch (TaskCanceledException)
                {
                    Debug.WriteLine("[RateLimit] Emergency stop wait cancelled");
                    throw;
                }
            }
            
            await _semaphore.WaitAsync(linkedToken);
            try
            {
            if (_windows.TryGetValue(endpointType, out var window))
            {
                // Check circuit breaker state first
                if (ConsecutiveFailures >= CIRCUIT_BREAKER_THRESHOLD)
                {
                    var timeSinceOpened = DateTimeOffset.UtcNow - CircuitOpenedAt;
                    if (timeSinceOpened < CircuitBreakerTimeout)
                    {
                        var remainingTime = CircuitBreakerTimeout - timeSinceOpened;
                        Debug.WriteLine($"[RateLimit] CIRCUIT BREAKER OPEN: Waiting {remainingTime.TotalSeconds:F0}s before retry");
                        
                        try
                        {
                            await Task.Delay(remainingTime, linkedToken);
                            ConsecutiveFailures = 0; // Reset after waiting
                        }
                        catch (TaskCanceledException)
                        {
                            Debug.WriteLine("[RateLimit] Circuit breaker wait cancelled");
                            throw;
                        }
                    }
                }
                
                var usage = window.GetUsagePercentage();
                
                // Only stop if we're actually at the limit (95% or more)
                if (usage >= 95)
                {
                    var forceWaitTime = window.GetTimeUntilWindowReset();
                    if (DiagnosticsEnabled)
                    {
                        Debug.WriteLine($"[RateLimit] AT LIMIT: {endpointType} at {usage:F1}% - waiting {forceWaitTime.TotalMilliseconds}ms for window reset");
                    }
                    
                    try
                    {
                        await Task.Delay(forceWaitTime, linkedToken);
                        // After waiting, recalculate
                        usage = window.GetUsagePercentage();
                    }
                    catch (TaskCanceledException)
                    {
                        Debug.WriteLine("[RateLimit] Rate limit wait cancelled");
                        throw;
                    }
                }
                
                var waitTime = window.GetWaitTime();
                
                if (DiagnosticsEnabled)
                {
                    Debug.WriteLine($"[RateLimit] {endpointType}: Usage={usage:F1}%, WaitTime={waitTime.TotalMilliseconds}ms");
                }
                
                if (waitTime > TimeSpan.Zero)
                {
                    if (DiagnosticsEnabled)
                    {
                        Debug.WriteLine($"[RateLimit] Delaying {waitTime.TotalMilliseconds}ms for {endpointType}");
                    }
                    
                    try
                    {
                        await Task.Delay(waitTime, linkedToken);
                    }
                    catch (TaskCanceledException)
                    {
                        Debug.WriteLine("[RateLimit] Delay cancelled");
                        throw;
                    }
                }
                
                // Reserve the slot but don't permanently record it yet
                var reservationId = window.ReserveSlot();
                
                if (DiagnosticsEnabled && usage > WARNING_THRESHOLD * 100)
                {
                    Debug.WriteLine($"[RateLimit] WARNING: {endpointType} usage at {usage:F1}% - approaching limit!");
                }
                
                // Only add small delay if approaching limit
                if (usage > 80)
                {
                    var additionalDelay = (int)(100 * ((usage - 80) / 20.0)); // 0-100ms from 80-100% usage
                    if (additionalDelay > 0)
                    {
                        try
                        {
                            await Task.Delay(additionalDelay, linkedToken);
                        }
                        catch (TaskCanceledException)
                        {
                            // Rollback the reservation if cancelled
                            window.RollbackReservation(reservationId);
                            Debug.WriteLine("[RateLimit] Additional delay cancelled");
                            throw;
                        }
                    }
                }
                
                return (waitTime, reservationId);
            }
            return (TimeSpan.Zero, Guid.Empty);
            }
            finally
            {
                _semaphore.Release();
            }
        }
        finally
        {
            _requestQueueSemaphore.Release();
        }
    }
    
    /// <summary>Confirm a reserved request slot after successful API call.</summary>
    public void ConfirmRequest(string endpointType, Guid reservationId)
    {
        if (!IsEnabled || reservationId == Guid.Empty) return;
        
        if (_windows.TryGetValue(endpointType, out var window))
        {
            window.ConfirmReservation(reservationId);
            if (DiagnosticsEnabled)
            {
                Debug.WriteLine($"[RateLimit] Confirmed request for {endpointType}");
            }
        }
    }
    
    /// <summary>Rollback a reserved request slot if the API call failed.</summary>
    public void RollbackRequest(string endpointType, Guid reservationId)
    {
        if (!IsEnabled || reservationId == Guid.Empty) return;
        
        if (_windows.TryGetValue(endpointType, out var window))
        {
            window.RollbackReservation(reservationId);
            if (DiagnosticsEnabled)
            {
                Debug.WriteLine($"[RateLimit] Rolled back request for {endpointType}");
            }
        }
    }
    
    /// <summary>DEPRECATED: Use ReserveRequestSlotAsync instead.</summary>
    [Obsolete("Use ReserveRequestSlotAsync for two-phase tracking")]
    public async Task<TimeSpan> WaitForRateLimitAsync(string endpointType)
    {
        var (waitTime, reservationId) = await ReserveRequestSlotAsync(endpointType);
        if (reservationId != Guid.Empty)
        {
            ConfirmRequest(endpointType, reservationId);
        }
        return waitTime;
    }
    
    /// <summary>Record a successful request for rate limit tracking.</summary>
    public void RecordRequest(string endpointType)
    {
        if (!IsEnabled) return;
        
        if (_windows.TryGetValue(endpointType, out var window))
        {
            window.RecordRequest();
        }
    }
    
    /// <summary>Get current usage percentage for an endpoint.</summary>
    public double GetUsagePercentage(string endpointType)
    {
        if (_windows.TryGetValue(endpointType, out var window))
        {
            return window.GetUsagePercentage();
        }
        return 0;
    }
    
    /// <summary>Queue a request for delayed execution.</summary>
    public Task<T> QueueRequestAsync<T>(string endpointType, Func<Task<T>> requestFunc, CancellationToken cancellationToken = default)
    {
        if (!IsEnabled) return requestFunc();
        
        if (_queues.TryGetValue(endpointType, out var queue))
        {
            return queue.EnqueueAsync(requestFunc, cancellationToken);
        }
        return requestFunc();
    }
    
    /// <summary>Apply exponential backoff for retries.</summary>
    public TimeSpan GetRetryDelay(int attemptNumber)
    {
        if (attemptNumber <= 0) return TimeSpan.Zero;
        
        var delayMs = RetryDelayMs * Math.Pow(BackoffMultiplier, attemptNumber - 1);
        return TimeSpan.FromMilliseconds(Math.Min(delayMs, 60000)); // Cap at 60 seconds
    }
    
    /// <summary>Update rate limits based on response headers.</summary>
    public void UpdateFromHeaders(string endpointType, int maxHits, int windowSeconds, int currentUsage, int penaltyTime)
    {
        if (_windows.TryGetValue(endpointType, out var slidingWindow))
        {
            // Use 95% of actual limit as a small safety buffer
            int safeLimit = Math.Max(1, (int)(maxHits * 0.95));
            
            // Update the window with actual API limits
            slidingWindow.UpdateLimits(safeLimit, windowSeconds * 1000); // Convert to milliseconds
            slidingWindow.SetCurrentUsage(currentUsage, maxHits);
            
            // If there's an active penalty, trigger emergency stop
            if (penaltyTime > 0)
            {
                TriggerEmergencyStop(penaltyTime);
            }
            
            if (DiagnosticsEnabled)
            {
                int remaining = Math.Max(0, maxHits - currentUsage);
                double usagePercent = (currentUsage / (double)maxHits) * 100;
                Debug.WriteLine($"[RateLimit] Updated {endpointType}: limit={maxHits}/{windowSeconds}s (using {safeLimit}), current={currentUsage}, remaining={remaining}, usage={usagePercent:F1}%");
            }
            
            // Reset consecutive failures on successful update
            ConsecutiveFailures = 0;
        }
    }
    
    /// <summary>Reset rate limit tracking for an endpoint.</summary>
    public void ResetEndpoint(string endpointType)
    {
        if (_windows.TryGetValue(endpointType, out var window))
        {
            window.Reset();
        }
    }
    
    /// <summary>Enable or disable rate limiting.</summary>
    public void SetEnabled(bool enabled)
    {
        IsEnabled = enabled;
    }
    
    /// <summary>Trigger emergency stop for specified seconds (called when hitting 429).</summary>
    public void TriggerEmergencyStop(int seconds)
    {
        EmergencyStop = true;
        EmergencyStopUntil = DateTimeOffset.UtcNow.AddSeconds(seconds);
        
        // Cancel all pending requests
        var oldCts = _globalCancellationSource;
        _globalCancellationSource = new CancellationTokenSource();
        oldCts.Cancel();
        oldCts.Dispose();
        
        // Update circuit breaker state
        ConsecutiveFailures++;
        if (ConsecutiveFailures >= CIRCUIT_BREAKER_THRESHOLD)
        {
            CircuitOpenedAt = DateTimeOffset.UtcNow;
            CircuitBreakerTimeout = TimeSpan.FromSeconds(seconds * 2); // Double the timeout for circuit breaker
        }
        
        // Reset all windows
        foreach (var window in _windows.Values)
        {
            window.Reset();
        }
        
        Debug.WriteLine($"[RateLimit] EMERGENCY STOP triggered for {seconds} seconds! (Failures: {ConsecutiveFailures})");
        Debug.WriteLine("[RateLimit] All pending requests have been cancelled");
        
        // Notify UI if possible
        var dm = _serviceProvider?.GetService<DataManagerService>();
        if (dm != null)
        {
            // This would need UI notification mechanism
            Debug.WriteLine($"[RateLimit] API locked for {seconds} seconds due to rate limit exceeded");
        }
    }
    
    /// <summary>Clear emergency stop (for manual override).</summary>
    public void ClearEmergencyStop()
    {
        EmergencyStop = false;
        EmergencyStopUntil = DateTimeOffset.MinValue;
        Debug.WriteLine("[RateLimit] Emergency stop cleared");
    }
    
    /// <summary>Check if emergency stop is active.</summary>
    public bool IsEmergencyStopActive()
    {
        return EmergencyStop && DateTimeOffset.UtcNow < EmergencyStopUntil;
    }
    
    /// <summary>Get remaining emergency stop time.</summary>
    public TimeSpan GetEmergencyStopRemaining()
    {
        if (!IsEmergencyStopActive()) return TimeSpan.Zero;
        return EmergencyStopUntil - DateTimeOffset.UtcNow;
    }
    
    /// <summary>Get endpoint type from URL.</summary>
    public static string GetEndpointType(string url)
    {
        if (url.Contains("/trade/search/") || url.Contains("/trade2/search/"))
            return "trade_search";
        if (url.Contains("/trade/fetch/") || url.Contains("/trade2/fetch/"))
            return "trade_fetch";
        if (url.Contains("/trade/exchange/") || url.Contains("/trade2/exchange/"))
            return "trade_exchange";
        if (url.Contains("/trade/data/") || url.Contains("/trade2/data/"))
            return "data_update";
        if (url.Contains("/api/trade/") && url.Contains("/history") ||
            url.Contains("/api/trade2/") && url.Contains("/history"))
            return "merchant_history";

        return "default";
    }
    
    private class SlidingWindow
    {
        private readonly Queue<DateTimeOffset> _requests = new();
        private readonly Dictionary<Guid, DateTimeOffset> _reservations = new();
        private readonly object _lock = new();
        private int _maxRequests;
        private int _windowSizeMs;
        private DateTimeOffset _lastRequestTime = DateTimeOffset.MinValue;
        private int _currentUsageFromApi = 0; // Track actual usage from API headers
        private int _maxHitsFromApi = 0; // Track actual limit from API headers
        private DateTimeOffset _windowStartTime = DateTimeOffset.UtcNow;
        
        public SlidingWindow(int maxRequests, int windowSizeMs)
        {
            _maxRequests = maxRequests;
            _windowSizeMs = windowSizeMs;
        }
        
        public bool CanAddRequest()
        {
            lock (_lock)
            {
                CleanOldRequests();
                CleanOldReservations();
                return (_requests.Count + _reservations.Count) < _maxRequests;
            }
        }
        
        public void RecordRequest()
        {
            lock (_lock)
            {
                CleanOldRequests();
                var now = DateTimeOffset.UtcNow;
                _requests.Enqueue(now);
                _lastRequestTime = now;
            }
        }
        
        public TimeSpan GetWaitTime()
        {
            lock (_lock)
            {
                CleanOldRequests();
                CleanOldReservations();
                
                var now = DateTimeOffset.UtcNow;
                var burstProtectionDelay = TimeSpan.Zero;
                
                // Check for burst protection (minimum time between requests)
                if (_lastRequestTime != DateTimeOffset.MinValue)
                {
                    var timeSinceLastRequest = now - _lastRequestTime;
                    if (timeSinceLastRequest.TotalMilliseconds < BURST_PROTECTION_DELAY_MS)
                    {
                        burstProtectionDelay = TimeSpan.FromMilliseconds(BURST_PROTECTION_DELAY_MS) - timeSinceLastRequest;
                    }
                }
                
                // Check if we're at the request limit (including reservations)
                if ((_requests.Count + _reservations.Count) >= _maxRequests)
                {
                    // Calculate how long until the oldest request expires
                    var oldestRequest = _requests.Peek();
                    var timeUntilExpiry = oldestRequest.AddMilliseconds(_windowSizeMs) - now;
                    
                    // Add a small buffer to ensure we're fully outside the window
                    timeUntilExpiry = timeUntilExpiry.Add(TimeSpan.FromMilliseconds(100));
                    
                    // Return the longer of burst protection or rate limit wait time
                    return timeUntilExpiry > burstProtectionDelay ? timeUntilExpiry : burstProtectionDelay;
                }
                
                return burstProtectionDelay;
            }
        }
        
        public double GetUsagePercentage()
        {
            lock (_lock)
            {
                // If we have API data, use that for accurate display
                if (_maxHitsFromApi > 0)
                {
                    return (_currentUsageFromApi / (double)_maxHitsFromApi) * 100;
                }
                
                // Otherwise fall back to local tracking
                CleanOldRequests();
                CleanOldReservations();
                return ((_requests.Count + _reservations.Count) / (double)_maxRequests) * 100;
            }
        }
        
        public void SetCurrentUsage(int currentUsage, int maxHits)
        {
            lock (_lock)
            {
                _currentUsageFromApi = currentUsage;
                _maxHitsFromApi = maxHits;
                
                // Clear local tracking if API says we have fewer requests than we think
                if (currentUsage < _requests.Count)
                {
                    _requests.Clear();
                    _reservations.Clear();
                    
                    // Add the correct number of "requests" to match API state
                    var now = DateTimeOffset.UtcNow;
                    for (int i = 0; i < currentUsage; i++)
                    {
                        _requests.Enqueue(now.AddMilliseconds(-i * 100)); // Spread them out slightly
                    }
                }
            }
        }
        
        public void UpdateLimits(int maxRequests, int windowSizeMs)
        {
            lock (_lock)
            {
                _maxRequests = maxRequests;
                _windowSizeMs = windowSizeMs;
                
                // Reset window start time when limits change
                _windowStartTime = DateTimeOffset.UtcNow;
            }
        }
        
        public void Reset()
        {
            lock (_lock)
            {
                _requests.Clear();
                _reservations.Clear();
                _lastRequestTime = DateTimeOffset.MinValue;
                _currentUsageFromApi = 0;
                _maxHitsFromApi = 0;
                _windowStartTime = DateTimeOffset.UtcNow;
            }
        }
        
        public Guid ReserveSlot()
        {
            lock (_lock)
            {
                var reservationId = Guid.NewGuid();
                _reservations[reservationId] = DateTimeOffset.UtcNow;
                return reservationId;
            }
        }
        
        public void ConfirmReservation(Guid reservationId)
        {
            lock (_lock)
            {
                if (_reservations.TryGetValue(reservationId, out var timestamp))
                {
                    _requests.Enqueue(timestamp);
                    _lastRequestTime = timestamp;
                    _reservations.Remove(reservationId);
                }
            }
        }
        
        public void RollbackReservation(Guid reservationId)
        {
            lock (_lock)
            {
                _reservations.Remove(reservationId);
            }
        }
        
        public TimeSpan GetTimeUntilWindowReset()
        {
            lock (_lock)
            {
                CleanOldRequests();
                CleanOldReservations();
                
                if (_requests.Count == 0 && _reservations.Count == 0)
                    return TimeSpan.Zero;
                
                // Find the oldest timestamp (either request or reservation)
                DateTimeOffset oldest = DateTimeOffset.UtcNow;
                
                if (_requests.Count > 0)
                    oldest = _requests.Peek();
                
                foreach (var reservation in _reservations.Values)
                {
                    if (reservation < oldest)
                        oldest = reservation;
                }
                
                var resetTime = oldest.AddMilliseconds(_windowSizeMs);
                var timeUntilReset = resetTime - DateTimeOffset.UtcNow;
                
                return timeUntilReset > TimeSpan.Zero ? timeUntilReset : TimeSpan.Zero;
            }
        }
        
        private void CleanOldRequests()
        {
            var cutoff = DateTimeOffset.UtcNow.AddMilliseconds(-_windowSizeMs);
            while (_requests.Count > 0 && _requests.Peek() < cutoff)
            {
                _requests.Dequeue();
            }
        }
        
        private void CleanOldReservations()
        {
            var cutoff = DateTimeOffset.UtcNow.AddMilliseconds(-_windowSizeMs);
            var oldReservations = _reservations.Where(r => r.Value < cutoff).Select(r => r.Key).ToList();
            foreach (var id in oldReservations)
            {
                _reservations.Remove(id);
            }
        }
    }
    
    private class RequestQueue
    {
        private readonly PriorityQueue<QueuedRequest, int> _queue = new();
        private readonly RequestPriority _defaultPriority;
        private int _sequenceNumber = 0;
        
        public RequestQueue(RequestPriority defaultPriority)
        {
            _defaultPriority = defaultPriority;
        }
        
        public async Task<T> EnqueueAsync<T>(Func<Task<T>> requestFunc, CancellationToken cancellationToken)
        {
            var tcs = new TaskCompletionSource<T>();
            var priority = GetPriorityValue(_defaultPriority);
            var sequence = Interlocked.Increment(ref _sequenceNumber);
            
            var queuedRequest = new QueuedRequest
            {
                ExecuteAction = async () =>
                {
                    try
                    {
                        var result = await requestFunc();
                        tcs.SetResult(result);
                    }
                    catch (Exception ex)
                    {
                        tcs.SetException(ex);
                    }
                },
                CancellationToken = cancellationToken
            };
            
            _queue.Enqueue(queuedRequest, priority * 1000 + sequence);
            
            // Process queue in background
            _ = Task.Run(async () => await ProcessQueueAsync(), CancellationToken.None);
            
            return await tcs.Task;
        }
        
        private async Task ProcessQueueAsync()
        {
            while (_queue.Count > 0)
            {
                if (_queue.TryDequeue(out var request, out _))
                {
                    if (!request.CancellationToken.IsCancellationRequested)
                    {
                        await request.ExecuteAction();
                    }
                }
                await Task.Delay(100); // Small delay between queue processing
            }
        }
        
        private int GetPriorityValue(RequestPriority priority)
        {
            return priority switch
            {
                RequestPriority.High => 1,
                RequestPriority.Medium => 2,
                RequestPriority.Low => 3,
                _ => 2
            };
        }
        
        private class QueuedRequest
        {
            public Func<Task> ExecuteAction { get; set; }
            public CancellationToken CancellationToken { get; set; }
        }
    }
    
    private enum RequestPriority
    {
        Low,
        Medium,
        High
    }
}