using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service to interact with Poe2Scout API for PoE2 currency valuation data.
/// https://poe2scout.com/api/swagger
/// </summary>
public sealed class Poe2ScoutService
{
    private readonly IServiceProvider _serviceProvider;
    private readonly HttpClient _httpClient;

    private const string ApiBaseUrl = "https://poe2scout.com/api";
    private const string UserAgent = "Agora/1.0 (https://github.com/your-repo, contact@email.com)";

    private static readonly JsonSerializerOptions _jsonOptions = new JsonSerializerOptions
    {
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        NumberHandling = JsonNumberHandling.AllowReadingFromString
    };

    // PoE2 API category names for fetching from Items API
    // IMPORTANT: These must match the Poe2Scout API endpoint names exactly
    private static readonly string[] ItemApiCategories = new[]
    {
        "Currency",      // 37 items - includes Mirror, Perfect orbs, etc.
        "Fragments",     // 16 items
        "Runes",         // 64 items
        "Essences",      // 80 items
        "Talismans",     // 18 items
        "Ultimatum",     // 30 items - Soul Cores (API uses "Ultimatum" not "SoulCores")
        "Ritual",        // 32 items - Omens (API uses "Ritual" not "Omens")
        "Expedition",    // 5 items
        "Breach",        // 12 items - Catalysts
        "Delirium",      // 10 items
        "UncutGems"      // 42 items
    };

    // Display names for UI categories (maps API name to friendly name)
    public static readonly Dictionary<string, string> CategoryDisplayNames = new()
    {
        { "Currency", "Currency" },
        { "Fragments", "Fragments" },
        { "Runes", "Runes" },
        { "Essences", "Essences" },
        { "Talismans", "Talismans" },
        { "Ultimatum", "Soul Cores" },
        { "Ritual", "Omens" },
        { "Expedition", "Expedition" },
        { "Breach", "Breach" },
        { "Delirium", "Delirium" },
        { "UncutGems", "Uncut Gems" }
    };

    // Legacy categories for compatibility
    public static readonly string[] Poe2Categories = new[]
    {
        "Currency",
        "Fragments",
        "Runes",
        "Essences",
        "Soul Cores",
        "Omens",
        "Talismans",
        "Expedition",
        "Breach",
        "Delirium",
        "Uncut Gems"
    };

    public Poe2ScoutService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _httpClient = new HttpClient
        {
            Timeout = TimeSpan.FromSeconds(30)
        };
        _httpClient.DefaultRequestHeaders.Add("User-Agent", UserAgent);
    }

    /// <summary>
    /// Gets currency exchange snapshot from Poe2Scout API
    /// Uses Items API as primary source for comprehensive coverage (366+ items)
    /// </summary>
    public async Task<NinjaPricingSnapshot> GetCurrencySnapshotAsync(string league)
    {
        try
        {
            DebugLogger.WriteLine($"[Poe2Scout] Fetching currency snapshot for league: {league}");

            var allItems = new List<NinjaPricingItem>();
            var processedItems = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            DateTime? latestDataTimestamp = null;

            // PRIMARY: Fetch ALL items from Items API (comprehensive - includes Mirror, Perfect orbs, etc.)
            foreach (var category in ItemApiCategories)
            {
                try
                {
                    var (categoryItems, categoryTimestamp) = await FetchItemsByCategoryAsync(league, category);
                    if (categoryItems != null && categoryItems.Count > 0)
                    {
                        // Map API category to display category
                        var displayCategory = CategoryDisplayNames.GetValueOrDefault(category, category);

                        foreach (var item in categoryItems)
                        {
                            // Avoid duplicates
                            if (!processedItems.Contains(item.Name))
                            {
                                item.Category = displayCategory;
                                allItems.Add(item);
                                processedItems.Add(item.Name);
                            }
                        }
                        DebugLogger.WriteLine($"[Poe2Scout] Fetched {categoryItems.Count} items from {category} ({displayCategory})");

                        // Track the most recent data timestamp across all categories
                        if (categoryTimestamp.HasValue &&
                            (latestDataTimestamp == null || categoryTimestamp > latestDataTimestamp))
                        {
                            latestDataTimestamp = categoryTimestamp;
                        }
                    }
                }
                catch (Exception ex)
                {
                    DebugLogger.WriteException($"[Poe2Scout] Error fetching category {category}", ex);
                }
            }

            if (latestDataTimestamp.HasValue)
            {
                DebugLogger.WriteLine($"[Poe2Scout] API data timestamp: {latestDataTimestamp.Value:yyyy-MM-dd HH:mm:ss} UTC");
            }

            // Ensure Chaos Orb is in the list with value 1
            if (!processedItems.Contains("Chaos Orb"))
            {
                allItems.Add(new NinjaPricingItem
                {
                    Id = "chaos",
                    Name = "Chaos Orb",
                    Category = "Currency",
                    ChaosValue = 1.0
                });
            }

            // Calculate Exalted values from chaos values
            // In PoE2, Chaos is premium and Exalted is common
            var exaltedItem = allItems.FirstOrDefault(i =>
                i.Name?.Equals("Exalted Orb", StringComparison.OrdinalIgnoreCase) == true);
            decimal exaltedChaosValue = (decimal)(exaltedItem?.ChaosValue ?? 0.03); // fallback ~0.03 if not found

            DebugLogger.WriteLine($"[Poe2Scout] Exalted Orb chaos value: {exaltedChaosValue}");

            if (exaltedChaosValue > 0)
            {
                foreach (var item in allItems)
                {
                    if (item.ChaosValue > 0)
                    {
                        item.HighTierValue = (decimal)item.ChaosValue / exaltedChaosValue;
                    }
                }
            }

            if (allItems.Count == 0)
            {
                return new NinjaPricingSnapshot
                {
                    FetchTime = DateTime.UtcNow,
                    League = league,
                    IsPoe2 = true,
                    Items = Array.Empty<NinjaPricingItem>(),
                    HighTierCurrencyName = "Exalted Orb",
                    ErrorMessage = $"No currency data available for league \"{league}\". The league may not be active or Poe2Scout may not have data yet.",
                    DataTimestamp = latestDataTimestamp
                };
            }

            DebugLogger.WriteLine($"[Poe2Scout] Total items fetched: {allItems.Count}");

            return new NinjaPricingSnapshot
            {
                FetchTime = DateTime.UtcNow,
                League = league,
                IsPoe2 = true,
                Items = allItems.ToArray(),
                HighTierCurrencyName = "Exalted Orb",
                DataTimestamp = latestDataTimestamp
            };
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[Poe2Scout] Error fetching currency snapshot", ex);
            return new NinjaPricingSnapshot
            {
                FetchTime = DateTime.UtcNow,
                League = league,
                IsPoe2 = true,
                Items = Array.Empty<NinjaPricingItem>(),
                HighTierCurrencyName = "Exalted Orb",
                ErrorMessage = $"Error fetching PoE2 currency data: {ex.Message}"
            };
        }
    }

    /// <summary>
    /// Fetches items from a specific category using the Items API
    /// Returns direct chaos values and the most recent data timestamp
    /// </summary>
    private async Task<(List<NinjaPricingItem> Items, DateTime? DataTimestamp)> FetchItemsByCategoryAsync(string league, string category)
    {
        var allItems = new List<NinjaPricingItem>();
        DateTime? latestDataTimestamp = null;
        int page = 1;
        int totalPages = 1;

        do
        {
            try
            {
                var url = $"{ApiBaseUrl}/items/currency/{category}?league={Uri.EscapeDataString(league)}&referenceCurrency=chaos&perPage=100&page={page}";

                if (page == 1)
                    DebugLogger.WriteLine($"[Poe2Scout] Fetching {category}: {url}");

                var response = await _httpClient.GetStringAsync(url);

                if (string.IsNullOrEmpty(response))
                    break;

                var contract = JsonSerializer.Deserialize<Poe2ScoutItemsResponse>(response, _jsonOptions);
                if (contract?.Items == null || contract.Items.Count == 0)
                    break;

                totalPages = contract.Pages;

                foreach (var item in contract.Items)
                {
                    if (string.IsNullOrEmpty(item.Text))
                        continue;

                    allItems.Add(new NinjaPricingItem
                    {
                        Id = item.ApiId ?? item.Text,
                        Name = item.Text,
                        Icon = item.IconUrl,
                        Category = category, // Will be remapped to display name later
                        ChaosValue = item.Price ?? 0
                    });

                    // Extract the most recent timestamp from priceLogs
                    // Note: priceLogs array may contain null elements (first element is often null)
                    if (item.PriceLogs?.Length > 0)
                    {
                        var mostRecentLog = item.PriceLogs
                            .Where(p => p != null && !string.IsNullOrEmpty(p.Time))
                            .OrderByDescending(p => p.Time)
                            .FirstOrDefault();

                        if (mostRecentLog?.Time != null &&
                            DateTime.TryParse(mostRecentLog.Time, null,
                                System.Globalization.DateTimeStyles.AssumeUniversal |
                                System.Globalization.DateTimeStyles.AdjustToUniversal,
                                out var logTime))
                        {
                            if (latestDataTimestamp == null || logTime > latestDataTimestamp)
                            {
                                latestDataTimestamp = logTime;
                            }
                        }
                    }
                }

                page++;
            }
            catch (HttpRequestException ex)
            {
                DebugLogger.WriteException($"[Poe2Scout] HTTP error fetching {category} page {page}", ex);
                break;
            }
            catch (JsonException ex)
            {
                DebugLogger.WriteException($"[Poe2Scout] JSON error parsing {category} page {page}", ex);
                break;
            }
        } while (page <= totalPages);

        return (allItems, latestDataTimestamp);
    }

    /// <summary>
    /// Fetches currency exchange pairs from Poe2Scout API
    /// </summary>
    private async Task<List<Poe2ScoutExchangePair>> FetchExchangePairsAsync(string league)
    {
        try
        {
            var url = $"{ApiBaseUrl}/currencyExchange/SnapshotPairs?league={Uri.EscapeDataString(league)}";
            DebugLogger.WriteLine($"[Poe2Scout] Calling API: {url}");

            var response = await _httpClient.GetStringAsync(url);

            if (string.IsNullOrEmpty(response))
            {
                DebugLogger.WriteLine("[Poe2Scout] Empty response from exchange pairs endpoint");
                return null;
            }

            var pairs = JsonSerializer.Deserialize<List<Poe2ScoutExchangePair>>(response, _jsonOptions);
            DebugLogger.WriteLine($"[Poe2Scout] Fetched {pairs?.Count ?? 0} exchange pairs");
            return pairs;
        }
        catch (HttpRequestException ex)
        {
            DebugLogger.WriteException("[Poe2Scout] HTTP error fetching exchange pairs", ex);
            return null;
        }
        catch (JsonException ex)
        {
            DebugLogger.WriteException("[Poe2Scout] JSON error parsing exchange pairs", ex);
            return null;
        }
    }

    /// <summary>
    /// Fetches currency items directly from Poe2Scout API (fallback)
    /// </summary>
    private async Task<List<NinjaPricingItem>> FetchCurrencyItemsAsync(string league)
    {
        try
        {
            var url = $"{ApiBaseUrl}/items/currency/Currency?league={Uri.EscapeDataString(league)}&referenceCurrency=exalted";
            DebugLogger.WriteLine($"[Poe2Scout] Calling currency items API: {url}");

            var response = await _httpClient.GetStringAsync(url);

            if (string.IsNullOrEmpty(response))
            {
                return null;
            }

            var contract = JsonSerializer.Deserialize<Poe2ScoutCurrencyItemsResponse>(response, _jsonOptions);
            if (contract?.Items == null)
            {
                return null;
            }

            var items = new List<NinjaPricingItem>();
            foreach (var item in contract.Items)
            {
                items.Add(new NinjaPricingItem
                {
                    Id = item.ApiId ?? item.Text,
                    Name = item.Text,
                    Icon = item.IconUrl,
                    Category = "Currency",
                    ChaosValue = item.Price ?? 0,
                    HighTierValue = item.Price.HasValue ? (decimal)item.Price.Value : 0
                });
            }

            return items;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[Poe2Scout] Error fetching currency items", ex);
            return null;
        }
    }

    /// <summary>
    /// Calculates the chaos value of a currency from an exchange pair
    /// </summary>
    private double CalculateChaosValue(Poe2ScoutExchangePair pair, bool isFirst, List<Poe2ScoutExchangePair> allPairs)
    {
        var currency = isFirst ? pair.CurrencyOne : pair.CurrencyTwo;
        var otherCurrency = isFirst ? pair.CurrencyTwo : pair.CurrencyOne;
        var data = isFirst ? pair.CurrencyOneData : pair.CurrencyTwoData;
        var otherData = isFirst ? pair.CurrencyTwoData : pair.CurrencyOneData;

        if (currency == null || data == null)
            return 0;

        // If this is Chaos Orb, value is 1
        if (currency.Text?.Equals("Chaos Orb", StringComparison.OrdinalIgnoreCase) == true)
            return 1.0;

        // If paired with Chaos, calculate chaos value using: ThisCurrency.RelativePrice / Chaos.RelativePrice
        // In PoE2, if pair shows Chaos=74, Exalted=1, then Exalted's chaos value = 1/74 = 0.0135
        if (otherCurrency?.Text?.Equals("Chaos Orb", StringComparison.OrdinalIgnoreCase) == true)
        {
            if (otherData.RelativePrice > 0)
            {
                return data.RelativePrice / otherData.RelativePrice;
            }
        }

        // Otherwise, try to find a chaos pair for this currency
        var chaosPair = allPairs.FirstOrDefault(p =>
            (p.CurrencyOne?.Text?.Equals(currency.Text, StringComparison.OrdinalIgnoreCase) == true &&
             p.CurrencyTwo?.Text?.Equals("Chaos Orb", StringComparison.OrdinalIgnoreCase) == true) ||
            (p.CurrencyTwo?.Text?.Equals(currency.Text, StringComparison.OrdinalIgnoreCase) == true &&
             p.CurrencyOne?.Text?.Equals("Chaos Orb", StringComparison.OrdinalIgnoreCase) == true));

        if (chaosPair != null)
        {
            if (chaosPair.CurrencyOne?.Text?.Equals(currency.Text, StringComparison.OrdinalIgnoreCase) == true)
            {
                // This currency is CurrencyOne, Chaos is CurrencyTwo
                var thisRel = chaosPair.CurrencyOneData?.RelativePrice ?? 0;
                var chaosRel = chaosPair.CurrencyTwoData?.RelativePrice ?? 0;
                if (chaosRel > 0)
                    return thisRel / chaosRel;
            }
            else
            {
                // This currency is CurrencyTwo, Chaos is CurrencyOne
                var thisRel = chaosPair.CurrencyTwoData?.RelativePrice ?? 0;
                var chaosRel = chaosPair.CurrencyOneData?.RelativePrice ?? 0;
                if (chaosRel > 0)
                    return thisRel / chaosRel;
            }
        }

        return 0;
    }

    /// <summary>
    /// Maps category ID to category name
    /// </summary>
    private string GetCategoryFromId(int? categoryId)
    {
        return categoryId switch
        {
            1 => "Currency",
            2 => "Fragments",
            3 => "Runes",
            4 => "Essences",
            5 => "SoulCores",
            6 => "Breach",
            7 => "UncutGems",
            8 => "Delirium",
            9 => "Talismans",
            10 => "Expedition",
            11 => "Omens",
            12 => "ReliquaryKeys",
            13 => "Abyss",
            _ => "Currency"
        };
    }
}

#region Poe2Scout API Response Models

/// <summary>
/// Currency exchange pair from Poe2Scout API
/// </summary>
internal sealed class Poe2ScoutExchangePair
{
    [JsonPropertyName("currencyExchangeSnapshotPairId")]
    public int PairId { get; set; }

    [JsonPropertyName("currencyExchangeSnapshotId")]
    public int SnapshotId { get; set; }

    [JsonPropertyName("volume")]
    public string Volume { get; set; }

    [JsonPropertyName("currencyOne")]
    public Poe2ScoutCurrency CurrencyOne { get; set; }

    [JsonPropertyName("currencyTwo")]
    public Poe2ScoutCurrency CurrencyTwo { get; set; }

    [JsonPropertyName("currencyOneData")]
    public Poe2ScoutCurrencyData CurrencyOneData { get; set; }

    [JsonPropertyName("currencyTwoData")]
    public Poe2ScoutCurrencyData CurrencyTwoData { get; set; }
}

/// <summary>
/// Currency info from Poe2Scout API
/// </summary>
internal sealed class Poe2ScoutCurrency
{
    [JsonPropertyName("id")]
    public int Id { get; set; }

    [JsonPropertyName("itemId")]
    public int ItemId { get; set; }

    [JsonPropertyName("text")]
    public string Text { get; set; }

    [JsonPropertyName("apiId")]
    public string ApiId { get; set; }

    [JsonPropertyName("currencyCategoryId")]
    public int? CurrencyCategoryId { get; set; }

    [JsonPropertyName("iconUrl")]
    public string IconUrl { get; set; }
}

/// <summary>
/// Currency trading data from Poe2Scout API
/// </summary>
internal sealed class Poe2ScoutCurrencyData
{
    [JsonPropertyName("valueTraded")]
    public double ValueTraded { get; set; }

    [JsonPropertyName("relativePrice")]
    public double RelativePrice { get; set; }

    [JsonPropertyName("stockValue")]
    public double StockValue { get; set; }

    [JsonPropertyName("volumeTraded")]
    public long VolumeTraded { get; set; }

    [JsonPropertyName("highestStock")]
    public long HighestStock { get; set; }
}

/// <summary>
/// Response from /items/currency/{category} endpoint
/// Used for comprehensive data fetching with pagination
/// </summary>
internal sealed class Poe2ScoutItemsResponse
{
    [JsonPropertyName("currentPage")]
    public int CurrentPage { get; set; }

    [JsonPropertyName("pages")]
    public int Pages { get; set; }

    [JsonPropertyName("total")]
    public int Total { get; set; }

    [JsonPropertyName("items")]
    public List<Poe2ScoutCurrencyItem> Items { get; set; }
}

/// <summary>
/// Response from /items/currency endpoint (legacy format)
/// </summary>
internal sealed class Poe2ScoutCurrencyItemsResponse
{
    [JsonPropertyName("items")]
    public List<Poe2ScoutCurrencyItem> Items { get; set; }

    [JsonPropertyName("totalItems")]
    public int TotalItems { get; set; }

    [JsonPropertyName("page")]
    public int Page { get; set; }

    [JsonPropertyName("perPage")]
    public int PerPage { get; set; }
}

/// <summary>
/// Currency item from Poe2Scout API
/// </summary>
internal sealed class Poe2ScoutCurrencyItem
{
    [JsonPropertyName("id")]
    public int Id { get; set; }

    [JsonPropertyName("text")]
    public string Text { get; set; }

    [JsonPropertyName("apiId")]
    public string ApiId { get; set; }

    [JsonPropertyName("iconUrl")]
    public string IconUrl { get; set; }

    [JsonPropertyName("currentPrice")]
    public double? Price { get; set; }

    [JsonPropertyName("listingCount")]
    public int? ListingCount { get; set; }

    [JsonPropertyName("priceLogs")]
    public Poe2ScoutPriceLog[] PriceLogs { get; set; }
}

/// <summary>
/// Historical price log entry from Poe2Scout API.
/// Contains timestamp of when Poe2Scout collected data from PoE.
/// </summary>
internal sealed class Poe2ScoutPriceLog
{
    [JsonPropertyName("price")]
    public double? Price { get; set; }

    [JsonPropertyName("time")]
    public string Time { get; set; }
}

#endregion
