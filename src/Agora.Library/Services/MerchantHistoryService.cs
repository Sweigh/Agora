using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Models.MerchantHistory;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service for fetching and managing merchant/trade history from GGG's API.
/// Uses session cookie authentication (POESESSID) rather than OAuth.
/// </summary>
public sealed class MerchantHistoryService : IDisposable
{
    private readonly IServiceProvider _serviceProvider;
    private readonly DataManagerService _dataManager;
    private readonly PoeSessionService _sessionService;
    private readonly MerchantHistoryRepository _repository;
    private readonly RateLimiterService _rateLimiter;

    // API endpoints (from XileHUD analysis)
    private const string Poe1HistoryEndpoint = "https://www.pathofexile.com/api/trade/history/{0}";
    private const string Poe2HistoryEndpoint = "https://www.pathofexile.com/api/trade2/history/{0}";

    // Background sync
    private Timer _syncTimer;
    private readonly object _syncLock = new object();
    private bool _isSyncing;
    private CancellationTokenSource _syncCts;

    // Events for UI updates
    public event EventHandler<SyncStatusEventArgs> SyncStatusChanged;
    public event EventHandler<SyncCompletedEventArgs> SyncCompleted;

    public MerchantHistoryService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
        _sessionService = serviceProvider.GetRequiredService<PoeSessionService>();
        _repository = serviceProvider.GetRequiredService<MerchantHistoryRepository>();
        _rateLimiter = serviceProvider.GetService<RateLimiterService>();
    }

    /// <summary>
    /// Gets whether a sync is currently in progress
    /// </summary>
    public bool IsSyncing
    {
        get
        {
            lock (_syncLock)
            {
                return _isSyncing;
            }
        }
    }

    /// <summary>
    /// Gets the last sync timestamp
    /// </summary>
    public DateTime LastSyncTime => _dataManager?.Config?.Options?.MerchantHistoryLastSync ?? DateTime.MinValue;

    /// <summary>
    /// Gets whether the rate limiter has an active emergency stop
    /// </summary>
    public bool IsRateLimited => _rateLimiter?.IsEmergencyStopActive() ?? false;

    /// <summary>
    /// Gets the remaining time until rate limit expires
    /// </summary>
    public TimeSpan RateLimitRemaining => _rateLimiter?.GetEmergencyStopRemaining() ?? TimeSpan.Zero;

    /// <summary>
    /// Helper to raise SyncStatusChanged event
    /// </summary>
    private void RaiseSyncStatus(string message, bool isSyncing = true)
    {
        SyncStatusChanged?.Invoke(this, new SyncStatusEventArgs { IsSyncing = isSyncing, Message = message });
    }

    /// <summary>
    /// Waits for rate limit to clear before making API request.
    /// Returns false if cancelled, true if ready to proceed.
    /// </summary>
    private async Task<(bool canProceed, Guid reservationId)> WaitForRateLimitAsync(CancellationToken ct)
    {
        if (_rateLimiter == null)
            return (true, Guid.Empty);

        // Check if emergency stop is active
        if (_rateLimiter.IsEmergencyStopActive())
        {
            var remaining = _rateLimiter.GetEmergencyStopRemaining();
            var minutes = (int)Math.Ceiling(remaining.TotalMinutes);
            RaiseSyncStatus($"Rate limited. Waiting {minutes} minutes...");

            // Don't wait - just return false and let caller decide whether to skip or retry later
            return (false, Guid.Empty);
        }

        // Reserve a slot before making the request
        try
        {
            var (waitTime, reservationId) = await _rateLimiter.ReserveRequestSlotAsync("merchant_history", ct);
            if (waitTime > TimeSpan.Zero)
            {
                RaiseSyncStatus($"Waiting {waitTime.TotalSeconds:F0}s for rate limit...");
                await Task.Delay(waitTime, ct);
            }
            return (true, reservationId);
        }
        catch (OperationCanceledException)
        {
            return (false, Guid.Empty);
        }
    }

    /// <summary>
    /// Parses rate limit headers from response and updates the rate limiter.
    /// </summary>
    private void UpdateRateLimiterFromResponse(HttpResponseMessage response, string endpoint)
    {
        if (_rateLimiter == null) return;

        // Parse rate limit headers (same format as NetService)
        string[] rulesKind = ["Ip", "Account", "Client"];
        int mostRestrictiveLimit = int.MaxValue;
        int correspondingWindow = 0;
        int currentUsage = 0;
        int penaltyTime = 0;

        foreach (string ruleKind in rulesKind)
        {
            string headerName = Strings.Net.XrateLimit + ruleKind;
            if (response.Headers.TryGetValues(headerName, out var values))
            {
                var parts = values.First().Split(',')[0].Split(':');
                if (parts.Length >= 3 &&
                    int.TryParse(parts[0], out int maxHits) &&
                    int.TryParse(parts[1], out int periodSeconds))
                {
                    int currentHits = 0;
                    int activePenalty = 0;

                    // Parse state header
                    if (response.Headers.TryGetValues(headerName + Strings.Net.State, out var stateValues))
                    {
                        var stateParts = stateValues.First().Split(',')[0].Split(':');
                        if (stateParts.Length >= 3)
                        {
                            int.TryParse(stateParts[0], out currentHits);
                            int.TryParse(stateParts[2], out activePenalty);
                        }
                    }

                    if (maxHits < mostRestrictiveLimit)
                    {
                        mostRestrictiveLimit = maxHits;
                        correspondingWindow = periodSeconds;
                        currentUsage = currentHits;
                        penaltyTime = activePenalty;
                    }
                }
            }
        }

        if (mostRestrictiveLimit != int.MaxValue)
        {
            _rateLimiter.UpdateFromHeaders("merchant_history", mostRestrictiveLimit, correspondingWindow, currentUsage, penaltyTime);
        }
    }

    #region API Fetching

    /// <summary>
    /// Fetches trade history for a specific league.
    /// IMPORTANT: This method does NOT retry on rate limits to avoid extended bans.
    /// GGG's trade API has strict rate limits (~1 req/sec) and will ban for 1+ hours if exceeded.
    /// </summary>
    /// <param name="league">League name (e.g., "Standard", "Settlers")</param>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="cancellationToken">Cancellation token</param>
    /// <returns>List of trade transactions</returns>
    public async Task<List<TradeTransaction>> FetchHistoryAsync(
        string league,
        bool isPoe2,
        CancellationToken cancellationToken = default)
    {
        if (!_sessionService.IsLoggedIn)
        {
            DebugLogger.WriteLine("[MerchantHistory] Cannot fetch - not logged in");
            return new List<TradeTransaction>();
        }

        var transactions = new List<TradeTransaction>();
        var endpoint = string.Format(isPoe2 ? Poe2HistoryEndpoint : Poe1HistoryEndpoint, league);
        var gameVersion = isPoe2 ? 2 : 1;

        // Check rate limit before making request
        var (canProceed, reservationId) = await WaitForRateLimitAsync(cancellationToken);
        if (!canProceed)
        {
            DebugLogger.WriteLine("[MerchantHistory] Skipping fetch - rate limited");
            return transactions;
        }

        try
        {
            DebugLogger.WriteLine($"[MerchantHistory] Fetching history from: {endpoint}");

            using var client = CreateHttpClient();
            var response = await client.GetAsync(endpoint, cancellationToken);

            // Log rate limit headers for debugging and update rate limiter
            LogRateLimitHeaders(response);
            UpdateRateLimiterFromResponse(response, endpoint);

            if (response.StatusCode == System.Net.HttpStatusCode.Unauthorized ||
                response.StatusCode == System.Net.HttpStatusCode.Forbidden)
            {
                // ROLLBACK: Auth failure
                _rateLimiter?.RollbackRequest("merchant_history", reservationId);
                DebugLogger.WriteLine($"[MerchantHistory] Auth failed: {response.StatusCode}");
                return transactions;
            }

            if (response.StatusCode == System.Net.HttpStatusCode.TooManyRequests)
            {
                // ROLLBACK: Failed due to rate limit
                _rateLimiter?.RollbackRequest("merchant_history", reservationId);

                // Get retry-after time (default to 3600 seconds / 1 hour if not provided)
                int waitSeconds = 3600;
                if (response.Headers.TryGetValues("Retry-After", out var retryAfterValues))
                {
                    var retryAfter = retryAfterValues.FirstOrDefault();
                    if (int.TryParse(retryAfter, out int parsed))
                    {
                        waitSeconds = parsed;
                    }
                }

                DebugLogger.WriteLine($"[MerchantHistory] Rate limited (429) - must wait {waitSeconds} seconds. DO NOT RETRY.");

                // Trigger emergency stop for ALL endpoints (shared quota)
                _rateLimiter?.TriggerEmergencyStop(waitSeconds);

                // Notify UI about rate limit
                var minutes = waitSeconds / 60;
                RaiseSyncStatus($"Rate limited - try again in {minutes} minutes", isSyncing: false);

                return transactions;
            }

            if (!response.IsSuccessStatusCode)
            {
                // ROLLBACK: Non-success status
                _rateLimiter?.RollbackRequest("merchant_history", reservationId);
                DebugLogger.WriteLine($"[MerchantHistory] Request failed: {response.StatusCode}");
                return transactions;
            }

            // SUCCESS: Confirm the reservation (request completed successfully)
            _rateLimiter?.ConfirmRequest("merchant_history", reservationId);

            var json = await response.Content.ReadAsStringAsync(cancellationToken);
            DebugLogger.WriteLine($"[MerchantHistory] Received {json.Length} bytes");
            DebugLogger.WriteLine($"[MerchantHistory] Response preview: {json.Substring(0, Math.Min(500, json.Length))}");

            // Parse response
            var historyResponse = JsonSerializer.Deserialize<TradeHistoryResponse>(json);
            DebugLogger.WriteLine($"[MerchantHistory] Parsed response - Entries null? {historyResponse?.Entries == null}, Count: {historyResponse?.Entries?.Count ?? 0}, Total: {historyResponse?.Total ?? 0}");

            if (historyResponse?.Entries != null)
            {
                foreach (var entry in historyResponse.Entries)
                {
                    try
                    {
                        var transaction = entry.ToTransaction(league, gameVersion, json);
                        transactions.Add(transaction);
                    }
                    catch (Exception ex)
                    {
                        DebugLogger.WriteException("[MerchantHistory] Failed to parse entry", ex);
                    }
                }

                DebugLogger.WriteLine($"[MerchantHistory] Parsed {transactions.Count} transactions");
            }
            else
            {
                DebugLogger.WriteLine("[MerchantHistory] No entries in response - check JSON structure");
            }
        }
        catch (OperationCanceledException)
        {
            // ROLLBACK: Cancelled
            _rateLimiter?.RollbackRequest("merchant_history", reservationId);
            DebugLogger.WriteLine("[MerchantHistory] Fetch cancelled");
        }
        catch (Exception ex)
        {
            // ROLLBACK: Any exception
            _rateLimiter?.RollbackRequest("merchant_history", reservationId);
            DebugLogger.WriteException("[MerchantHistory] Fetch error", ex);
        }

        return transactions;
    }

    /// <summary>
    /// Logs rate limit headers from the response for debugging purposes.
    /// </summary>
    private void LogRateLimitHeaders(HttpResponseMessage response)
    {
        if (response.Headers.TryGetValues("X-Rate-Limit-Policy", out var policy))
            DebugLogger.WriteLine($"[MerchantHistory] Rate-Limit-Policy: {string.Join(",", policy)}");
        if (response.Headers.TryGetValues("X-Rate-Limit-Rules", out var rules))
            DebugLogger.WriteLine($"[MerchantHistory] Rate-Limit-Rules: {string.Join(",", rules)}");
        if (response.Headers.TryGetValues("X-Rate-Limit-Ip", out var ip))
            DebugLogger.WriteLine($"[MerchantHistory] Rate-Limit-Ip: {string.Join(",", ip)}");
        if (response.Headers.TryGetValues("X-Rate-Limit-Ip-State", out var ipState))
            DebugLogger.WriteLine($"[MerchantHistory] Rate-Limit-Ip-State: {string.Join(",", ipState)}");
    }

    /// <summary>
    /// Creates an HttpClient configured with session cookie and required headers
    /// </summary>
    private HttpClient CreateHttpClient()
    {
        var client = new HttpClient();
        client.Timeout = TimeSpan.FromSeconds(30);

        // Required headers (based on XileHUD analysis)
        client.DefaultRequestHeaders.Add("Accept", "application/json");
        client.DefaultRequestHeaders.Add("User-Agent", Strings.Net.UserAgent);
        client.DefaultRequestHeaders.Add("X-Requested-With", "XMLHttpRequest");

        // Add session cookie
        var cookieHeader = _sessionService.GetCookieHeader();
        if (!string.IsNullOrEmpty(cookieHeader))
        {
            client.DefaultRequestHeaders.Add("Cookie", cookieHeader);
        }

        // Referer based on game version
        client.DefaultRequestHeaders.Add("Referer", "https://www.pathofexile.com/trade2");

        return client;
    }

    #endregion

    #region Data Access (via Repository)

    /// <summary>
    /// Queries transactions from local storage
    /// </summary>
    public Task<List<TradeTransaction>> GetTransactionsAsync(MerchantHistoryFilter filter = null)
    {
        return _repository.QueryAsync(filter);
    }

    /// <summary>
    /// Gets summary statistics
    /// </summary>
    public Task<MerchantHistorySummary> GetSummaryAsync(string league = null, int? gameVersion = null)
    {
        return _repository.GetSummaryAsync(league, gameVersion);
    }

    /// <summary>
    /// Gets list of currencies used in transactions
    /// </summary>
    public Task<List<string>> GetCurrenciesAsync(int? gameVersion = null)
    {
        return _repository.GetCurrenciesAsync(gameVersion);
    }

    #endregion

    #region Background Sync

    /// <summary>
    /// Starts the background sync timer
    /// </summary>
    public void StartBackgroundSync()
    {
        var intervalMinutes = _dataManager?.Config?.Options?.MerchantHistorySyncIntervalMinutes ?? 15;
        if (intervalMinutes <= 0)
        {
            DebugLogger.WriteLine("[MerchantHistory] Background sync disabled (interval = 0)");
            return;
        }

        lock (_syncLock)
        {
            StopBackgroundSyncInternal();

            var interval = TimeSpan.FromMinutes(intervalMinutes);
            _syncCts = new CancellationTokenSource();

            // Start timer - first sync after 1 minute, then at interval
            _syncTimer = new Timer(
                OnSyncTimerElapsed,
                null,
                TimeSpan.FromMinutes(1),
                interval);

            DebugLogger.WriteLine($"[MerchantHistory] Background sync started (interval: {intervalMinutes} min)");
        }
    }

    /// <summary>
    /// Stops the background sync timer
    /// </summary>
    public void StopBackgroundSync()
    {
        lock (_syncLock)
        {
            StopBackgroundSyncInternal();
        }
        DebugLogger.WriteLine("[MerchantHistory] Background sync stopped");
    }

    private void StopBackgroundSyncInternal()
    {
        _syncCts?.Cancel();
        _syncCts?.Dispose();
        _syncCts = null;

        _syncTimer?.Dispose();
        _syncTimer = null;
    }

    private async void OnSyncTimerElapsed(object state)
    {
        if (!_sessionService.IsLoggedIn)
        {
            DebugLogger.WriteLine("[MerchantHistory] Skipping sync - not logged in");
            return;
        }

        // Skip if rate limited - will retry on next timer tick
        if (_rateLimiter?.IsEmergencyStopActive() == true)
        {
            var remaining = _rateLimiter.GetEmergencyStopRemaining();
            DebugLogger.WriteLine($"[MerchantHistory] Skipping background sync - rate limited for {remaining.TotalMinutes:F0} more minutes");
            return;
        }

        await SyncAllAsync(_syncCts?.Token ?? CancellationToken.None);
    }

    /// <summary>
    /// Manually triggers a sync of all leagues
    /// </summary>
    public async Task<SyncResult> SyncAllAsync(CancellationToken cancellationToken = default)
    {
        lock (_syncLock)
        {
            if (_isSyncing)
            {
                DebugLogger.WriteLine("[MerchantHistory] Sync already in progress");
                return new SyncResult { Success = false, Message = "Sync already in progress" };
            }
            _isSyncing = true;
        }

        var result = new SyncResult();
        var allTransactions = new List<TradeTransaction>();

        try
        {
            SyncStatusChanged?.Invoke(this, new SyncStatusEventArgs { IsSyncing = true, Message = "Starting sync..." });

            // Get active leagues from config/data manager
            var leagues = GetActiveLeagues();

            foreach (var (league, isPoe2) in leagues)
            {
                if (cancellationToken.IsCancellationRequested)
                    break;

                SyncStatusChanged?.Invoke(this, new SyncStatusEventArgs
                {
                    IsSyncing = true,
                    Message = $"Syncing {league} ({(isPoe2 ? "PoE2" : "PoE1")})..."
                });

                var transactions = await FetchHistoryAsync(league, isPoe2, cancellationToken);
                allTransactions.AddRange(transactions);

                // Delay between requests to avoid rate limiting (5 seconds)
                // GGG's trade API allows ~1 req/sec, but trade history may be stricter
                await Task.Delay(5000, cancellationToken);
            }

            // Save to repository
            if (allTransactions.Count > 0)
            {
                SyncStatusChanged?.Invoke(this, new SyncStatusEventArgs
                {
                    IsSyncing = true,
                    Message = $"Saving {allTransactions.Count} transactions..."
                });

                await _repository.UpsertTransactionsAsync(allTransactions);
            }

            // Update last sync time
            if (_dataManager?.Config?.Options != null)
            {
                _dataManager.Config.Options.MerchantHistoryLastSync = DateTime.UtcNow;
                _dataManager.SaveConfiguration();
            }

            result.Success = true;
            result.TransactionCount = allTransactions.Count;
            result.Message = $"Synced {allTransactions.Count} transactions";

            DebugLogger.WriteLine($"[MerchantHistory] Sync completed: {allTransactions.Count} transactions");
        }
        catch (OperationCanceledException)
        {
            result.Message = "Sync cancelled";
            DebugLogger.WriteLine("[MerchantHistory] Sync cancelled");
        }
        catch (Exception ex)
        {
            result.Message = $"Sync failed: {ex.Message}";
            DebugLogger.WriteException("[MerchantHistory] Sync error", ex);
        }
        finally
        {
            lock (_syncLock)
            {
                _isSyncing = false;
            }

            SyncStatusChanged?.Invoke(this, new SyncStatusEventArgs { IsSyncing = false, Message = result.Message });
            SyncCompleted?.Invoke(this, new SyncCompletedEventArgs
            {
                Success = result.Success,
                TransactionCount = result.TransactionCount,
                Transactions = allTransactions
            });
        }

        return result;
    }

    /// <summary>
    /// Gets the list of active leagues to sync
    /// </summary>
    private List<(string League, bool IsPoe2)> GetActiveLeagues()
    {
        var leagues = new List<(string, bool)>();

        // Add current league from config
        // Use Strings.GetIsPoe2() for runtime-detected game version
        var currentLeague = _dataManager?.Config?.Options?.League;
        var isPoe2 = Shared.Strings.GetIsPoe2();

        if (!string.IsNullOrEmpty(currentLeague))
        {
            leagues.Add((currentLeague, isPoe2));
        }

        // Only sync current league - don't add Standard
        // Standard sync can be triggered manually if needed, but automatic sync
        // should minimize API requests to avoid rate limiting

        // Remove duplicates
        var seen = new HashSet<string>();
        var unique = new List<(string, bool)>();
        foreach (var (league, poe2) in leagues)
        {
            var key = $"{league}_{poe2}";
            if (seen.Add(key))
            {
                unique.Add((league, poe2));
            }
        }

        return unique;
    }

    #endregion

    public void Dispose()
    {
        StopBackgroundSync();
    }
}

/// <summary>
/// Result of a sync operation
/// </summary>
public sealed class SyncResult
{
    public bool Success { get; set; }
    public string Message { get; set; }
    public int TransactionCount { get; set; }
}

/// <summary>
/// Event args for sync status updates
/// </summary>
public sealed class SyncStatusEventArgs : EventArgs
{
    public bool IsSyncing { get; set; }
    public string Message { get; set; }
}

/// <summary>
/// Event args for sync completion
/// </summary>
public sealed class SyncCompletedEventArgs : EventArgs
{
    public bool Success { get; set; }
    public int TransactionCount { get; set; }
    public List<TradeTransaction> Transactions { get; set; }
}
