using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Agora.Library.Models.Enums;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>Service used to handle http requests and responses for Agora.</summary>
public sealed class NetService
{
    private const string USERAGENT = "User-Agent";
    private static IServiceProvider _serviceProvider;
    private static RateLimiterService _rateLimiter;

    private HttpClient Default { get; } = new();
    private HttpClient Update { get; } = new();
    private HttpClient Ninja { get; } = new();
    private HttpClient GitHub { get; } = new();
    private HttpClient Trade { get; set; }

    public NetService(IServiceProvider service)
    {
        _serviceProvider = service;
        _rateLimiter = _serviceProvider.GetService<RateLimiterService>();

        Default.Timeout = TimeSpan.FromSeconds(10);
        Default.DefaultRequestHeaders.Add(USERAGENT, Strings.Net.UserAgent);
        /*
        Trade.Timeout = TimeSpan.FromSeconds(5);
        Trade.DefaultRequestHeaders.Add("User-Agent", Strings.Net.UserAgent);
        */
        Update.Timeout = TimeSpan.FromSeconds(1000);
        Update.DefaultRequestHeaders.Add(USERAGENT, Strings.Net.UserAgent);

        Ninja.Timeout = TimeSpan.FromSeconds(10);
        Ninja.DefaultRequestHeaders.Add(USERAGENT, Strings.Net.UserAgent);

        GitHub.Timeout = TimeSpan.FromSeconds(5);
        GitHub.DefaultRequestHeaders.Add(USERAGENT, Strings.Net.UserAgent);
        //GitHub.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("AutoUpdaterApp", "1.0"));

        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        InitTradeClient(dm.Config.Options.TimeoutTradeApi);
    }

    internal void InitTradeClient(int timeout)
    {
        if (timeout >= 5 && timeout <= 120)
        {
            Trade = new()
            {
                Timeout = TimeSpan.FromSeconds(timeout)
            };
            Trade.DefaultRequestHeaders.Add(USERAGENT, Strings.Net.UserAgent);
        }
    }

    internal async Task<string> SendHTTP(string entity, string urlString, Client idClient, CancellationToken cancellationToken = default)
    {
        string result = string.Empty;
        var client = GetClient(idClient);
        Guid reservationId = Guid.Empty;
        string endpointType = string.Empty;

        try
        {
            // Apply rate limiting for trade API calls with two-phase tracking
            if (idClient == Client.Trade && _rateLimiter != null)
            {
                endpointType = RateLimiterService.GetEndpointType(urlString);
                var (waitTime, resId) = await _rateLimiter.ReserveRequestSlotAsync(endpointType, cancellationToken);
                reservationId = resId;
                
                if (waitTime > TimeSpan.Zero)
                {
                    System.Diagnostics.Debug.WriteLine($"Rate limit wait: {waitTime.TotalMilliseconds}ms for {endpointType}");
                }
            }
            HttpRequestMessage request = CreateRequest(entity, urlString);

            var response = await client.SendAsync(request);

            // Log error responses (4xx/5xx) before throwing exception
            if (!response.IsSuccessStatusCode && (int)response.StatusCode != 429)
            {
                var errorBody = await response.Content.ReadAsStringAsync();
                System.Diagnostics.Debug.WriteLine($"[API ERROR] Status: {response.StatusCode}, Body: {errorBody}");
                System.Diagnostics.Debug.WriteLine($"[API ERROR] Request URL: {urlString}");
                System.Diagnostics.Debug.WriteLine($"[API ERROR] Request Body: {entity?.Substring(0, Math.Min(entity?.Length ?? 0, 2000)) ?? "null"}");

                // Also log to file for easier debugging
                try
                {
                    string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "api_errors.log");
                    var logEntry = $"\n[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] API Error\n" +
                                   $"Status: {response.StatusCode}\n" +
                                   $"URL: {urlString}\n" +
                                   $"Response: {errorBody}\n" +
                                   $"Request Body: {entity ?? "null"}\n" +
                                   $"-------------------------------------------\n";
                    System.IO.File.AppendAllText(debugPath, logEntry);
                }
                catch { /* Ignore logging errors */ }
            }

            // Handle rate limit exceeded (429) with retry logic
            if ((int)response.StatusCode == 429)
            {
                var retryAfter = GetRetryAfterSeconds(response);
                bool isPoe2 = urlString.Contains("/trade2/") || urlString.Contains("/api/trade2/");
                
                System.Diagnostics.Debug.WriteLine($"[RATE LIMIT HIT] {(isPoe2 ? "PoE2" : "PoE1")} endpoint: {endpointType}");
                System.Diagnostics.Debug.WriteLine($"[RATE LIMIT HIT] URL: {urlString}");
                System.Diagnostics.Debug.WriteLine($"[RATE LIMIT HIT] Retry after: {retryAfter} seconds");
                
                // Log all rate limit headers for debugging
                foreach (var header in response.Headers)
                {
                    if (header.Key.Contains("Rate", StringComparison.OrdinalIgnoreCase))
                    {
                        System.Diagnostics.Debug.WriteLine($"[RATE LIMIT HIT] {header.Key}: {string.Join(", ", header.Value)}");
                    }
                }
                
                if (_rateLimiter != null)
                {
                    // Rollback the reservation since we hit rate limit
                    if (reservationId != Guid.Empty)
                    {
                        _rateLimiter.RollbackRequest(endpointType, reservationId);
                        reservationId = Guid.Empty; // Clear so we don't confirm it later
                    }
                    
                    // Trigger emergency stop to prevent any further requests
                    _rateLimiter.TriggerEmergencyStop(retryAfter > 0 ? retryAfter : 60);
                    
                    // Throw a specific exception that can be caught and handled properly
                    var rateLimitEx = new HttpRequestException($"Rate limit exceeded. API locked for {retryAfter} seconds. Please wait before trying again.");
                    rateLimitEx.Data["IsRateLimit"] = true;
                    rateLimitEx.Data["RetryAfter"] = retryAfter;
                    throw rateLimitEx;
                }
            }

            response.EnsureSuccessStatusCode(); // if Http response failed : throw HttpRequestException

            // Confirm the reservation only after successful response
            if (_rateLimiter != null && reservationId != Guid.Empty)
            {
                _rateLimiter.ConfirmRequest(endpointType, reservationId);
                reservationId = Guid.Empty; // Mark as confirmed
            }

            if (response.Content is not null)
            {
                result = await response.Content.ReadAsStringAsync();
                //if error : {"error":{"code":3,"message":"Rate limit exceeded"}}
                if (response.Headers.Contains(Strings.Net.XrateLimitPolicy))
                {
                    var service = _serviceProvider?.GetRequiredService<PoeApiService>();
                    service?.UpdateCooldown(GetResponseTimeouts(response));
                    
                    // Update rate limiter with actual limits from headers
                    if (_rateLimiter != null && idClient == Client.Trade)
                    {
                        UpdateRateLimiterFromHeaders(response, urlString);
                    }
                }
            }
        }
        catch (HttpRequestException)
        {
            // Rollback reservation on failure
            if (_rateLimiter != null && reservationId != Guid.Empty)
            {
                _rateLimiter.RollbackRequest(endpointType, reservationId);
            }
            throw;
        }
        catch (TaskCanceledException ex)
        {
            // Rollback reservation on cancellation
            if (_rateLimiter != null && reservationId != Guid.Empty)
            {
                _rateLimiter.RollbackRequest(endpointType, reservationId);
            }
            
            // Check if this was a timeout or user cancellation
            if (ex.InnerException is TimeoutException)
            {
                throw new TimeoutException("The request was canceled due to the configured timeout.", ex);
            }
            
            // This was a user cancellation (likely due to rate limit)
            System.Diagnostics.Debug.WriteLine("[NetService] Request cancelled - likely due to rate limit or user action");
            throw new TaskCanceledException("Request was cancelled. This may be due to hitting API rate limits.", ex);
        }
        catch (Exception ex) // not done : ArgumentNullException / InvalidOperationException / AggregateException
        {
            // Rollback reservation on any other failure
            if (_rateLimiter != null && reservationId != Guid.Empty)
            {
                _rateLimiter.RollbackRequest(endpointType, reservationId);
            }
            throw ex.InnerException is ThreadAbortException || ex.Message.ToLowerInvariant().Contain("thread") ?
                 new Exception("Abort called before the end, Application thread error", ex)
                 : ex.InnerException is TimeoutException ? new TimeoutException("The request was canceled due to the configured timeout (inner).", ex)
                 //: ex.InnerException is TaskCanceledException ? new TaskCanceledException("A task was canceled (inner).", ex)
                 : new Exception("Unidentified exception.", ex);
        }
        return result;
    }

    public HttpClient GetClient(Client idClient)
    {
        return idClient switch
        {
            Client.Trade => Trade,
            Client.Update => Update,
            Client.Ninja => Ninja,
            Client.GitHub => GitHub,
            _ => Default,
        };
    }

    private static string GetResponseTimeouts(HttpResponseMessage response) // return 'Retry After' in seconds or 0
    {
        int retrySeconds = 0, cdSearch = -1, cdFetch = -1, cdBulk = -1;

        if (response.Headers.TryGetValues(Strings.Net.XrateLimitPolicy, out IEnumerable<string> values))
        {
            string policy = values.First();
            bool isTradeSearch = policy is Strings.Net.TradeSearchRequestLimit;
            bool isTradeFetch = policy is Strings.Net.TradeFetchRequestLimit;
            bool isTradeBulk = policy is Strings.Net.TradeExchangeRequestLimit;
            if (isTradeSearch || isTradeFetch || isTradeBulk)
            {
                string[] rulesKind = ["Ip", "Account", "Client"];
                string rule = string.Empty;
                foreach (string ruleK in rulesKind)
                {
                    string searchtRule = Strings.Net.XrateLimit + ruleK;
                    var seekRule = response.Headers.Where(x => x.Key.Contain(searchtRule));
                    if (seekRule.Any())
                    {
                        rule = searchtRule;
                        break;
                    }
                }
                if (rule.Length > 0)
                {
                    if (response.Headers.TryGetValues(rule + Strings.Net.State, out IEnumerable<string> state))
                    {
                        if (response.Headers.TryGetValues(rule, out IEnumerable<string> rateLim))
                        {
                            string[] rateLimit = rateLim.First().Split(',');
                            string[] rateLimitState = state.First().Split(',');
                            if (rateLimit.Length == rateLimitState.Length)
                            {
                                int cooldown = 0;
                                for (int i = 0; i < rateLimit.Length; i++)
                                {
                                    _ = int.TryParse(rateLimit[i].Split(':')[0], NumberStyles.Any, CultureInfo.InvariantCulture, out int rLimit);
                                    _ = int.TryParse(rateLimitState[i].Split(':')[0], NumberStyles.Any, CultureInfo.InvariantCulture, out int rState);
                                    if (rLimit > 0 && rState >= rLimit) // put (rState+1) if timeouts detected
                                    {
                                        _ = int.TryParse(rateLimit[i].Split(':')[1], NumberStyles.Any, CultureInfo.InvariantCulture, out int cdLimit);
                                        if (cdLimit > cooldown) cooldown = cdLimit;
                                    }
                                }
                                // Think : multiple couldowns can still be applied. 
                                if (isTradeSearch) cdSearch = cooldown;
                                if (isTradeFetch) cdFetch = cooldown;
                                if (isTradeBulk) cdBulk = cooldown;
                            }
                        }

                        if (response.Headers.TryGetValues(Strings.Net.RetryAfter, out IEnumerable<string> retry))
                        {
                            _ = int.TryParse(retry.First(), NumberStyles.Any, CultureInfo.InvariantCulture, out retrySeconds); // Time to wait (in seconds) until the rate limit expires.
                        }
                    }
                }
            }
        }
        StringBuilder sbReturn = new();
        sbReturn.Append(retrySeconds).Append(':').Append(cdSearch).Append(':').Append(cdFetch).Append(':').Append(cdBulk);
        return sbReturn.ToString();
    }

    private static HttpRequestMessage CreateRequest(string entity, string urlString)
    {
        HttpRequestMessage request = new()
        {
            RequestUri = new Uri(urlString)
        };
        request.Headers.ProxyAuthorization = null;

        request.Method = entity is not null ? HttpMethod.Post : HttpMethod.Get;
        if (entity is not null)
        {
            StringContent content = new(entity, Encoding.UTF8, "application/json");
            request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
            request.Content = content;
        }

        return request;
    }

    private static int GetRetryAfterSeconds(HttpResponseMessage response)
    {
        if (response.Headers.TryGetValues(Strings.Net.RetryAfter, out IEnumerable<string> values))
        {
            if (int.TryParse(values.First(), out int seconds))
            {
                return seconds;
            }
        }
        return 10; // Default retry after 10 seconds
    }

    private static void UpdateRateLimiterFromHeaders(HttpResponseMessage response, string urlString)
    {
        var endpointType = RateLimiterService.GetEndpointType(urlString);
        bool isPoe2 = urlString.Contains("/trade2/") || urlString.Contains("/api/trade2/");
        
        // Parse rate limit headers according to documentation:
        // X-Rate-Limit-{Rule}: "max_hits:period_seconds:penalty_seconds"
        // X-Rate-Limit-{Rule}-State: "current_hits:period_seconds:active_penalty"
        string[] rulesKind = ["Ip", "Account", "Client"];
        int mostRestrictiveLimit = int.MaxValue;
        int correspondingWindow = 0;
        int currentUsage = 0;
        int penaltyTime = 0;
        
        foreach (string ruleKind in rulesKind)
        {
            string headerName = Strings.Net.XrateLimit + ruleKind;
            if (response.Headers.TryGetValues(headerName, out IEnumerable<string> values))
            {
                // Parse limit header: "max_hits:period_seconds:penalty_seconds"
                var parts = values.First().Split(',')[0].Split(':');
                if (parts.Length >= 3)
                {
                    if (int.TryParse(parts[0], out int maxHits) && 
                        int.TryParse(parts[1], out int periodSeconds) &&
                        int.TryParse(parts[2], out int penaltySeconds))
                    {
                        int currentHits = 0;
                        int activePenalty = 0;
                        
                        // Parse state header: "current_hits:period_seconds:active_penalty"
                        if (response.Headers.TryGetValues(headerName + Strings.Net.State, out IEnumerable<string> stateValues))
                        {
                            var stateParts = stateValues.First().Split(',')[0].Split(':');
                            if (stateParts.Length >= 3)
                            {
                                int.TryParse(stateParts[0], out currentHits);
                                // stateParts[1] is the period (should match)
                                int.TryParse(stateParts[2], out activePenalty);
                            }
                        }
                        
                        // Track the most restrictive limit
                        if (maxHits < mostRestrictiveLimit)
                        {
                            mostRestrictiveLimit = maxHits;
                            correspondingWindow = periodSeconds;
                            currentUsage = currentHits;
                            penaltyTime = activePenalty;
                        }
                        
                        int remaining = Math.Max(0, maxHits - currentHits);
                        System.Diagnostics.Debug.WriteLine($"[RateLimit Header] {(isPoe2 ? "PoE2" : "PoE1")} {ruleKind}: max={maxHits}, period={periodSeconds}s, penalty={penaltySeconds}s, current={currentHits}, remaining={remaining}, activePenalty={activePenalty}s");
                    }
                }
            }
        }
        
        // Apply the most restrictive limit found
        if (mostRestrictiveLimit != int.MaxValue)
        {
            // Pass the actual values - let the rate limiter decide on safety margins
            _rateLimiter?.UpdateFromHeaders(endpointType, mostRestrictiveLimit, correspondingWindow, currentUsage, penaltyTime);
            
            System.Diagnostics.Debug.WriteLine($"[RateLimit] Updated {(isPoe2 ? "PoE2" : "PoE1")} {endpointType}: limit={mostRestrictiveLimit}/{correspondingWindow}s, current usage={currentUsage}, penalty={penaltyTime}s");
        }
    }
}
