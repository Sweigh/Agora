using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Models.Serializable;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service to interact with GGG's official Currency Exchange API.
/// Provides real market data with trade volumes and ratios for both PoE1 and PoE2.
/// </summary>
public sealed class CurrencyExchangeService
{
    private readonly IServiceProvider _serviceProvider;
    private readonly OAuthService _oauthService;
    private readonly DataManagerService _dataManager;
    private readonly HttpClient _httpClient;

    // API endpoint
    private const string ApiBaseUrl = "https://api.pathofexile.com";

    // Cache
    private Dictionary<string, CurrencyExchangeSnapshot> _snapshotCache = new();
    private Dictionary<string, DateTime> _cacheExpiry = new();
    private TimeSpan _cacheValidDuration = TimeSpan.FromMinutes(60); // Hourly data, cache for 1 hour

    public CurrencyExchangeService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _oauthService = serviceProvider.GetRequiredService<OAuthService>();
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
        _httpClient = new HttpClient
        {
            Timeout = TimeSpan.FromSeconds(30)
        };
    }

    /// <summary>
    /// Gets whether the user is authenticated and can use the API
    /// </summary>
    public bool IsAuthenticated => _oauthService.IsAuthenticated;

    /// <summary>
    /// Gets the realm path for the current game (PoE1 or PoE2)
    /// </summary>
    private string GetRealmPath()
    {
        return Strings.GetIsPoe2() ? "/poe2" : "";
    }

    /// <summary>
    /// Gets the high-tier currency name based on current game
    /// PoE1: Divine Orb, PoE2: Exalted Orb
    /// </summary>
    public string GetHighTierCurrencyName()
    {
        return Strings.GetIsPoe2() ? "exalted" : "divine";
    }

    /// <summary>
    /// Gets currency exchange snapshot from GGG's official API
    /// </summary>
    /// <param name="league">Optional league filter. If null, returns data for all leagues.</param>
    /// <param name="timestampId">Optional timestamp ID for specific hour. If null, returns most recent data.</param>
    public async Task<CurrencyExchangeSnapshot> GetExchangeDataAsync(string league = null, long? timestampId = null)
    {
        try
        {
            var isPoe2 = Strings.GetIsPoe2();
            var cacheKey = $"{league ?? "all"}_{(isPoe2 ? "poe2" : "poe1")}_{timestampId ?? 0}";

            // Check cache
            if (_snapshotCache.TryGetValue(cacheKey, out var cached) &&
                _cacheExpiry.TryGetValue(cacheKey, out var expiry) &&
                DateTime.UtcNow < expiry)
            {
                DebugLogger.WriteLine($"[CurrencyExchange] Returning cached data for {cacheKey}");
                return cached;
            }

            // Check authentication
            var accessToken = await _oauthService.GetAccessTokenAsync();
            if (string.IsNullOrEmpty(accessToken))
            {
                DebugLogger.WriteLine("[CurrencyExchange] Not authenticated - cannot fetch data");
                return new CurrencyExchangeSnapshot
                {
                    FetchTime = DateTime.UtcNow,
                    IsPoe2 = isPoe2,
                    Markets = Array.Empty<CurrencyMarket>(),
                    ErrorMessage = "Not authenticated. Please log in with your Path of Exile account."
                };
            }

            // Build URL
            var realmPath = GetRealmPath();
            var url = $"{ApiBaseUrl}/currency-exchange{realmPath}";
            if (timestampId.HasValue)
            {
                url += $"/{timestampId.Value}";
            }

            DebugLogger.WriteLine($"[CurrencyExchange] Fetching data from: {url}");

            // Make request with OAuth token
            var request = new HttpRequestMessage(HttpMethod.Get, url);
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", accessToken);
            request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));

            var response = await _httpClient.SendAsync(request);
            var responseBody = await response.Content.ReadAsStringAsync();

            if (!response.IsSuccessStatusCode)
            {
                DebugLogger.WriteLine($"[CurrencyExchange] API error: {response.StatusCode} - {responseBody}");

                // Handle specific error codes
                if (response.StatusCode == System.Net.HttpStatusCode.Unauthorized)
                {
                    // Token expired, try to refresh
                    _oauthService.Logout(); // Clear invalid token
                    return new CurrencyExchangeSnapshot
                    {
                        FetchTime = DateTime.UtcNow,
                        IsPoe2 = isPoe2,
                        Markets = Array.Empty<CurrencyMarket>(),
                        ErrorMessage = "Authentication expired. Please log in again."
                    };
                }

                return new CurrencyExchangeSnapshot
                {
                    FetchTime = DateTime.UtcNow,
                    IsPoe2 = isPoe2,
                    Markets = Array.Empty<CurrencyMarket>(),
                    ErrorMessage = $"API error: {response.StatusCode}"
                };
            }

            // Parse response
            var apiResponse = JsonSerializer.Deserialize<CurrencyExchangeApiResponse>(responseBody, new JsonSerializerOptions
            {
                PropertyNameCaseInsensitive = true
            });

            if (apiResponse == null)
            {
                DebugLogger.WriteLine("[CurrencyExchange] Failed to parse API response");
                return new CurrencyExchangeSnapshot
                {
                    FetchTime = DateTime.UtcNow,
                    IsPoe2 = isPoe2,
                    Markets = Array.Empty<CurrencyMarket>(),
                    ErrorMessage = "Failed to parse API response"
                };
            }

            // Convert to snapshot
            var markets = new List<CurrencyMarket>();
            if (apiResponse.Markets != null)
            {
                foreach (var market in apiResponse.Markets)
                {
                    // Filter by league if specified
                    if (!string.IsNullOrEmpty(league) &&
                        !string.Equals(market.League, league, StringComparison.OrdinalIgnoreCase))
                    {
                        continue;
                    }

                    markets.Add(new CurrencyMarket
                    {
                        League = market.League,
                        MarketId = market.MarketId,
                        VolumeTradedFrom = market.VolumeTradedFrom,
                        VolumeTradedTo = market.VolumeTradedTo,
                        LowestStockFrom = market.LowestStockFrom,
                        LowestStockTo = market.LowestStockTo,
                        HighestStockFrom = market.HighestStockFrom,
                        HighestStockTo = market.HighestStockTo,
                        LowestRatioFrom = market.LowestRatioFrom,
                        LowestRatioTo = market.LowestRatioTo,
                        HighestRatioFrom = market.HighestRatioFrom,
                        HighestRatioTo = market.HighestRatioTo
                    });
                }
            }

            var snapshot = new CurrencyExchangeSnapshot
            {
                FetchTime = DateTime.UtcNow,
                IsPoe2 = isPoe2,
                NextChangeId = apiResponse.NextChangeId,
                Markets = markets.ToArray(),
                League = league
            };

            DebugLogger.WriteLine($"[CurrencyExchange] Fetched {markets.Count} markets");

            // Cache the result
            _snapshotCache[cacheKey] = snapshot;
            _cacheExpiry[cacheKey] = DateTime.UtcNow.Add(_cacheValidDuration);

            return snapshot;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[CurrencyExchange] Error fetching data", ex);
            return new CurrencyExchangeSnapshot
            {
                FetchTime = DateTime.UtcNow,
                IsPoe2 = Strings.GetIsPoe2(),
                Markets = Array.Empty<CurrencyMarket>(),
                ErrorMessage = $"Error: {ex.Message}"
            };
        }
    }

    /// <summary>
    /// Converts currency rates to a simplified format for the UI
    /// Groups markets by currency and calculates chaos-equivalent values
    /// </summary>
    public List<CurrencyRate> GetCurrencyRates(CurrencyExchangeSnapshot snapshot)
    {
        if (snapshot?.Markets == null || snapshot.Markets.Length == 0)
        {
            return new List<CurrencyRate>();
        }

        var rates = new Dictionary<string, CurrencyRate>(StringComparer.OrdinalIgnoreCase);

        foreach (var market in snapshot.Markets)
        {
            // Parse market_id (e.g., "chaos|exalted")
            var currencies = market.MarketId?.Split('|');
            if (currencies?.Length != 2)
                continue;

            var from = currencies[0];
            var to = currencies[1];

            // Calculate average ratio (between lowest and highest)
            var avgRatioFrom = (market.LowestRatioFrom + market.HighestRatioFrom) / 2.0;
            var avgRatioTo = (market.LowestRatioTo + market.HighestRatioTo) / 2.0;

            // Add/update currency entries
            if (!rates.ContainsKey(from))
            {
                rates[from] = new CurrencyRate { Name = FormatCurrencyName(from), Id = from };
            }
            if (!rates.ContainsKey(to))
            {
                rates[to] = new CurrencyRate { Name = FormatCurrencyName(to), Id = to };
            }

            // If one currency is chaos, we can derive chaos values
            if (from.Equals("chaos", StringComparison.OrdinalIgnoreCase))
            {
                // 1 chaos = X of 'to' currency, so 'to' is worth 1/X chaos
                if (avgRatioTo > 0)
                {
                    rates[to].ChaosValue = 1.0 / avgRatioTo;
                    rates[to].Volume24h = market.VolumeTradedTo;
                    rates[to].LowestRatio = market.LowestRatioTo;
                    rates[to].HighestRatio = market.HighestRatioTo;
                }
            }
            else if (to.Equals("chaos", StringComparison.OrdinalIgnoreCase))
            {
                // X 'from' currency = 1 chaos, so 'from' is worth ratioFrom chaos
                rates[from].ChaosValue = avgRatioFrom;
                rates[from].Volume24h = market.VolumeTradedFrom;
                rates[from].LowestRatio = market.LowestRatioFrom;
                rates[from].HighestRatio = market.HighestRatioFrom;
            }
        }

        // Ensure chaos itself has value 1
        if (rates.TryGetValue("chaos", out var chaosRate))
        {
            chaosRate.ChaosValue = 1.0;
        }

        // Calculate high-tier values (Divine for PoE1, Exalted for PoE2)
        var highTierName = GetHighTierCurrencyName();
        if (rates.TryGetValue(highTierName, out var highTierRate) && highTierRate.ChaosValue > 0)
        {
            foreach (var rate in rates.Values)
            {
                if (rate.ChaosValue > 0)
                {
                    rate.HighTierValue = rate.ChaosValue / highTierRate.ChaosValue;
                }
            }
        }

        return rates.Values
            .Where(r => r.ChaosValue > 0)
            .OrderByDescending(r => r.ChaosValue)
            .ToList();
    }

    /// <summary>
    /// Converts a value from one currency to another using cached market data
    /// </summary>
    public decimal? ConvertCurrency(CurrencyExchangeSnapshot snapshot, string fromCurrency, string toCurrency, decimal amount)
    {
        if (snapshot?.Markets == null)
            return null;

        var rates = GetCurrencyRates(snapshot);

        var fromRate = rates.FirstOrDefault(r =>
            r.Id?.Equals(fromCurrency, StringComparison.OrdinalIgnoreCase) == true ||
            r.Name?.Equals(fromCurrency, StringComparison.OrdinalIgnoreCase) == true);

        var toRate = rates.FirstOrDefault(r =>
            r.Id?.Equals(toCurrency, StringComparison.OrdinalIgnoreCase) == true ||
            r.Name?.Equals(toCurrency, StringComparison.OrdinalIgnoreCase) == true);

        if (fromRate == null || toRate == null || fromRate.ChaosValue <= 0 || toRate.ChaosValue <= 0)
            return null;

        // Convert through chaos as intermediate currency
        var valueInChaos = amount * (decimal)fromRate.ChaosValue;
        return valueInChaos / (decimal)toRate.ChaosValue;
    }

    /// <summary>
    /// Formats a currency ID into a display name
    /// </summary>
    private string FormatCurrencyName(string currencyId)
    {
        if (string.IsNullOrEmpty(currencyId))
            return currencyId;

        // Convert from snake_case or lowercase to Title Case
        var words = currencyId.Split(new[] { '_', '-' }, StringSplitOptions.RemoveEmptyEntries);
        return string.Join(" ", words.Select(w =>
            char.ToUpper(w[0]) + (w.Length > 1 ? w.Substring(1).ToLower() : "")));
    }

    /// <summary>
    /// Gets available currencies from the cached snapshot
    /// </summary>
    public List<string> GetAvailableCurrencies(CurrencyExchangeSnapshot snapshot)
    {
        if (snapshot?.Markets == null)
            return new List<string>();

        var currencies = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var market in snapshot.Markets)
        {
            var parts = market.MarketId?.Split('|');
            if (parts?.Length == 2)
            {
                currencies.Add(FormatCurrencyName(parts[0]));
                currencies.Add(FormatCurrencyName(parts[1]));
            }
        }

        return currencies.OrderBy(c => c).ToList();
    }

    /// <summary>
    /// Clears the cache
    /// </summary>
    public void ClearCache(string league = null)
    {
        if (string.IsNullOrEmpty(league))
        {
            _snapshotCache.Clear();
            _cacheExpiry.Clear();
            DebugLogger.WriteLine("[CurrencyExchange] Cleared all cache");
        }
        else
        {
            var keysToRemove = _snapshotCache.Keys.Where(k => k.StartsWith(league)).ToList();
            foreach (var key in keysToRemove)
            {
                _snapshotCache.Remove(key);
                _cacheExpiry.Remove(key);
            }
            DebugLogger.WriteLine($"[CurrencyExchange] Cleared cache for league: {league}");
        }
    }
}

/// <summary>
/// API response from GGG's Currency Exchange endpoint
/// </summary>
internal sealed class CurrencyExchangeApiResponse
{
    [JsonPropertyName("next_change_id")]
    public long NextChangeId { get; set; }

    [JsonPropertyName("markets")]
    public CurrencyExchangeApiMarket[] Markets { get; set; }
}

/// <summary>
/// Individual market from API response
/// </summary>
internal sealed class CurrencyExchangeApiMarket
{
    [JsonPropertyName("league")]
    public string League { get; set; }

    [JsonPropertyName("market_id")]
    public string MarketId { get; set; }

    [JsonPropertyName("volume_traded")]
    public Dictionary<string, long> VolumeTradedRaw { get; set; }

    [JsonPropertyName("lowest_stock")]
    public Dictionary<string, long> LowestStockRaw { get; set; }

    [JsonPropertyName("highest_stock")]
    public Dictionary<string, long> HighestStockRaw { get; set; }

    [JsonPropertyName("lowest_ratio")]
    public Dictionary<string, double> LowestRatioRaw { get; set; }

    [JsonPropertyName("highest_ratio")]
    public Dictionary<string, double> HighestRatioRaw { get; set; }

    // Helper properties to extract values
    public long VolumeTradedFrom => VolumeTradedRaw?.Values.FirstOrDefault() ?? 0;
    public long VolumeTradedTo => VolumeTradedRaw?.Values.Skip(1).FirstOrDefault() ?? 0;
    public long LowestStockFrom => LowestStockRaw?.Values.FirstOrDefault() ?? 0;
    public long LowestStockTo => LowestStockRaw?.Values.Skip(1).FirstOrDefault() ?? 0;
    public long HighestStockFrom => HighestStockRaw?.Values.FirstOrDefault() ?? 0;
    public long HighestStockTo => HighestStockRaw?.Values.Skip(1).FirstOrDefault() ?? 0;
    public double LowestRatioFrom => LowestRatioRaw?.Values.FirstOrDefault() ?? 0;
    public double LowestRatioTo => LowestRatioRaw?.Values.Skip(1).FirstOrDefault() ?? 0;
    public double HighestRatioFrom => HighestRatioRaw?.Values.FirstOrDefault() ?? 0;
    public double HighestRatioTo => HighestRatioRaw?.Values.Skip(1).FirstOrDefault() ?? 0;
}

/// <summary>
/// Snapshot of currency exchange data from GGG's API
/// </summary>
public sealed class CurrencyExchangeSnapshot
{
    public DateTime FetchTime { get; set; }
    public bool IsPoe2 { get; set; }
    public long NextChangeId { get; set; }
    public CurrencyMarket[] Markets { get; set; }
    public string League { get; set; }
    public string ErrorMessage { get; set; }
}

/// <summary>
/// Individual market data from the API
/// </summary>
public sealed class CurrencyMarket
{
    public string League { get; set; }
    public string MarketId { get; set; }
    public long VolumeTradedFrom { get; set; }
    public long VolumeTradedTo { get; set; }
    public long LowestStockFrom { get; set; }
    public long LowestStockTo { get; set; }
    public long HighestStockFrom { get; set; }
    public long HighestStockTo { get; set; }
    public double LowestRatioFrom { get; set; }
    public double LowestRatioTo { get; set; }
    public double HighestRatioFrom { get; set; }
    public double HighestRatioTo { get; set; }
}

/// <summary>
/// Simplified currency rate for UI display
/// </summary>
public sealed class CurrencyRate
{
    public string Id { get; set; }
    public string Name { get; set; }
    public double ChaosValue { get; set; }
    public double HighTierValue { get; set; }
    public long Volume24h { get; set; }
    public double LowestRatio { get; set; }
    public double HighestRatio { get; set; }
}
