using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Xiletrade.Library.Models.Enums;
using Xiletrade.Library.Models.Serializable;
using Xiletrade.Library.Shared;

namespace Xiletrade.Library.Services;

/// <summary>Service to interact with POE2Scout API for currency valuation data.</summary>
public sealed class Poe2ScoutService
{
    private const string BASE_URL = "https://poe2scout.com/api";
    private readonly IServiceProvider _serviceProvider;
    private readonly NetService _netService;
    private readonly DataManagerService _dataManager;
    
    private Dictionary<string, Poe2ScoutCurrencySnapshot> _snapshotCache = new();
    private Dictionary<string, DateTime> _cacheExpiry = new();
    private readonly TimeSpan _cacheValidDuration = TimeSpan.FromMinutes(5);
    
    // JSON serialization options for more robust parsing
    private static readonly JsonSerializerOptions _jsonOptions = new JsonSerializerOptions
    {
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        NumberHandling = JsonNumberHandling.AllowReadingFromString
    };

    public Poe2ScoutService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _netService = serviceProvider.GetRequiredService<NetService>();
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
    }

    // Define the categories we want to fetch (using API names)
    public static readonly string[] CurrencyCategories = new[]
    {
        "currency",        // Basic currency orbs
        "fragments",       // Map fragments
        "runes",          // Runes
        "essences",       // Essences
        "ultimatum",      // Soul Cores (API uses 'ultimatum')
        "breach",         // Breach splinters
        "uncutgems",      // Uncut gems
        "delirium",       // Delirium orbs
        "talismans",      // Talismans
        "expedition",     // Expedition artifacts
        "ritual",         // Ritual omens
        "vaultkeys",      // Reliquary Keys (API uses 'vaultkeys')
        "abyss",          // Abyssal Bones (API uses 'abyss')
        "lineagesupportgems" // Lineage support gems
    };
    
    // Display names for the UI
    public static readonly Dictionary<string, string> CategoryDisplayNames = new Dictionary<string, string>
    {
        { "currency", "Currency" },
        { "fragments", "Fragments" },
        { "runes", "Runes" },
        { "essences", "Essences" },
        { "ultimatum", "Soul Cores" },
        { "breach", "Breach" },
        { "uncutgems", "Uncut Gems" },
        { "delirium", "Delirium" },
        { "talismans", "Talismans" },
        { "expedition", "Expedition Coinage & Artifacts" },
        { "ritual", "Ritual Omens" },
        { "vaultkeys", "Reliquary Keys" },
        { "abyss", "Abyssal Bones" },
        { "lineagesupportgems", "Lineage Support Gems" }
    };

    /// <summary>
    /// Gets the current currency exchange snapshot for a specific league.
    /// Now fetches from multiple categories and aggregates the results.
    /// </summary>
    public async Task<Poe2ScoutCurrencySnapshot> GetCurrencySnapshotAsync(string league)
    {
        try
        {
            DebugLogger.WriteLine($"[POE2Scout] Fetching currency snapshot for league: {league}");
            
            // Map league names if needed
            var apiLeague = MapLeagueName(league);
            DebugLogger.WriteLine($"[POE2Scout] Using API league name: {apiLeague}");
            
            // Check cache
            var cacheKey = $"{apiLeague}_aggregate";
            if (_snapshotCache.TryGetValue(cacheKey, out var cached) && 
                _cacheExpiry.TryGetValue(cacheKey, out var expiry) && 
                DateTime.UtcNow < expiry)
            {
                DebugLogger.WriteLine($"[POE2Scout] Returning cached data for league: {apiLeague}");
                return cached;
            }

            var allItems = new List<Poe2ScoutCurrencyItem>();
            decimal? chaosOrbExaltedValue = null;
            
            // Fetch from each category
            foreach (var category in CurrencyCategories)
            {
                try
                {
                    DebugLogger.WriteLine($"[POE2Scout] Fetching category: {category}");
                    var categoryItems = await FetchCategoryItemsAsync(category, apiLeague);
                    if (categoryItems != null && categoryItems.Length > 0)
                    {
                        // Set category for each item
                        foreach (var item in categoryItems)
                        {
                            item.Category = category;
                            
                            // Capture Chaos Orb's value in Exalted for conversion
                            if (item.Name == "Chaos Orb" && item.PriceInExalted.HasValue)
                            {
                                chaosOrbExaltedValue = item.PriceInExalted.Value;
                                DebugLogger.WriteLine($"[POE2Scout] Found Chaos Orb exchange rate: 1 Chaos = {chaosOrbExaltedValue} Exalted");
                            }
                        }
                        allItems.AddRange(categoryItems);
                        DebugLogger.WriteLine($"[POE2Scout] Added {categoryItems.Length} items from {category}");
                    }
                }
                catch (Exception ex)
                {
                    DebugLogger.WriteException($"[POE2Scout] Error fetching category {category}", ex);
                    // Continue with other categories even if one fails
                }
            }
            
            // Now calculate Chaos values for all items using the Chaos Orb exchange rate
            if (chaosOrbExaltedValue.HasValue && chaosOrbExaltedValue.Value > 0)
            {
                foreach (var item in allItems)
                {
                    if (item.PriceInExalted.HasValue)
                    {
                        // Calculate how many Chaos Orbs this item is worth
                        // If 1 Chaos = X Exalted, then Y Exalted = Y/X Chaos
                        item.PriceInChaos = item.PriceInExalted.Value / chaosOrbExaltedValue.Value;
                    }
                }
                DebugLogger.WriteLine($"[POE2Scout] Calculated Chaos values using rate: 1 Chaos = {chaosOrbExaltedValue} Exalted");
            }
            else
            {
                DebugLogger.WriteLine("[POE2Scout] Warning: Could not find Chaos Orb exchange rate, Chaos values will be missing");
            }
            
            // Create a snapshot with all items
            var snapshot = new Poe2ScoutCurrencySnapshot
            {
                Epoch = DateTimeOffset.UtcNow.ToUnixTimeSeconds(),
                CurrencyItems = allItems.ToArray()
            };
            
            DebugLogger.WriteLine($"[POE2Scout] Total items fetched: {snapshot.CurrencyItems.Length}");
            
            // Update cache
            _snapshotCache[cacheKey] = snapshot;
            _cacheExpiry[cacheKey] = DateTime.UtcNow.Add(_cacheValidDuration);
            
            return snapshot;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[POE2Scout] Unexpected error in GetCurrencySnapshotAsync", ex);
        }

        return null;
    }
    
    /// <summary>
    /// Maps league names from the game to API-compatible names
    /// </summary>
    private string MapLeagueName(string league)
    {
        // For now, try to use the league as-is, but we might need to map specific leagues
        // POE2 leagues might need different names for the API
        if (string.IsNullOrEmpty(league))
        {
            return "Standard";
        }
        
        // You might need to add specific mappings here
        // For example: "Rise of the Abyssal" -> "Standard" or another valid league
        
        return league;
    }
    
    /// <summary>
    /// Fetches currency items from a specific category
    /// </summary>
    private async Task<Poe2ScoutCurrencyItem[]> FetchCategoryItemsAsync(string category, string league)
    {
        try
        {
            var url = $"{BASE_URL}/items/currency/{Uri.EscapeDataString(category)}?league={Uri.EscapeDataString(league)}&perPage=100";
            DebugLogger.WriteLine($"[POE2Scout] Calling API: {url}");
            
            var response = await _netService.SendHTTP(null, url, Client.Default);
            
            if (!string.IsNullOrEmpty(response))
            {
                // Log first 500 chars of response for debugging
                DebugLogger.WriteLine($"[POE2Scout] Response for {category} (first 500 chars): {response.Substring(0, Math.Min(500, response.Length))}");
                
                // Check for error response
                if (response.Contains("\"detail\"") && response.Contains("Invalid league"))
                {
                    DebugLogger.WriteLine($"[POE2Scout] Invalid league error for category {category}");
                    return Array.Empty<Poe2ScoutCurrencyItem>();
                }
                
                var paginatedResponse = JsonSerializer.Deserialize<Poe2ScoutPaginatedResponse>(response, _jsonOptions);
                if (paginatedResponse?.Items != null)
                {
                    // Convert extended items to simple currency items
                    var items = new List<Poe2ScoutCurrencyItem>();
                    foreach (var extItem in paginatedResponse.Items)
                    {
                        // Calculate 24h volume and change from price logs
                        decimal volume24h = 0;
                        decimal? change24h = null;
                        
                        if (extItem.PriceLogs != null && extItem.PriceLogs.Length > 0)
                        {
                            var now = DateTime.UtcNow;
                            var twentyFourHoursAgo = now.AddHours(-24);
                            
                            // Calculate 24h volume (sum of quantities)
                            foreach (var log in extItem.PriceLogs)
                            {
                                if (log != null && DateTime.TryParse(log.Time, out var logTime) && logTime >= twentyFourHoursAgo)
                                {
                                    volume24h += log.Quantity * log.Price;
                                }
                            }
                            
                            // Calculate 24h price change
                            if (extItem.CurrentPrice.HasValue)
                            {
                                // Find the oldest price within 24h window for comparison
                                decimal? oldestPrice = null;
                                foreach (var log in extItem.PriceLogs)
                                {
                                    if (log != null && DateTime.TryParse(log.Time, out var logTime) && logTime >= twentyFourHoursAgo)
                                    {
                                        oldestPrice = log.Price;
                                    }
                                }
                                
                                if (oldestPrice.HasValue && oldestPrice.Value > 0)
                                {
                                    change24h = ((extItem.CurrentPrice.Value - oldestPrice.Value) / oldestPrice.Value) * 100;
                                }
                            }
                        }
                        
                        var item = new Poe2ScoutCurrencyItem
                        {
                            Id = extItem.ApiId ?? extItem.Text,
                            Name = extItem.ItemMetadata?.Name ?? extItem.Text,
                            Icon = extItem.ItemMetadata?.Icon ?? extItem.IconUrl,
                            // API's currentPrice is in Exalted Orbs
                            PriceInExalted = extItem.CurrentPrice,
                            // Chaos value will be calculated later when we have the Chaos-to-Exalted rate
                            PriceInChaos = null,
                            Volume24h = volume24h,
                            Change24h = change24h ?? 0,
                            Category = category  // Will be set by the caller
                        };
                        items.Add(item);
                    }
                    DebugLogger.WriteLine($"[POE2Scout] Successfully parsed {items.Count} items from {category}");
                    return items.ToArray();
                }
                else
                {
                    DebugLogger.WriteLine($"[POE2Scout] No items found in response for category {category} - paginatedResponse?.Items is null");
                }
            }
            else
            {
                DebugLogger.WriteLine($"[POE2Scout] Empty response for category {category}");
            }
        }
        catch (JsonException jsonEx)
        {
            DebugLogger.WriteException($"[POE2Scout] JSON deserialization error for category {category}", jsonEx);
            DebugLogger.WriteLine($"[POE2Scout] Failed to deserialize response - check if response structure is different for {category}");
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException($"[POE2Scout] Error fetching items from category {category}", ex);
        }
        
        return Array.Empty<Poe2ScoutCurrencyItem>();
    }

    /// <summary>
    /// Gets all available currency exchange pairs for a specific league.
    /// </summary>
    public async Task<Poe2ScoutCurrencyPair[]> GetCurrencyPairsAsync(string league)
    {
        try
        {
            var url = $"{BASE_URL}/currencyExchange/SnapshotPairs?league={Uri.EscapeDataString(league)}";
            var response = await _netService.SendHTTP(null, url, Client.Default);
            
            if (!string.IsNullOrEmpty(response))
            {
                return JsonSerializer.Deserialize<Poe2ScoutCurrencyPair[]>(response);
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[POE2Scout] Error fetching currency pairs", ex);
        }

        return Array.Empty<Poe2ScoutCurrencyPair>();
    }

    /// <summary>
    /// Gets the price history for a specific item.
    /// </summary>
    public async Task<Poe2ScoutPriceHistory> GetItemHistoryAsync(string itemId, string league, int logCount = 100)
    {
        try
        {
            var url = $"{BASE_URL}/items/{Uri.EscapeDataString(itemId)}/history?league={Uri.EscapeDataString(league)}&logCount={logCount}";
            var response = await _netService.SendHTTP(null, url, Client.Default);
            
            if (!string.IsNullOrEmpty(response))
            {
                return JsonSerializer.Deserialize<Poe2ScoutPriceHistory>(response);
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[POE2Scout] Error fetching item history", ex);
        }

        return null;
    }

    /// <summary>
    /// Gets currency items for a specific category.
    /// </summary>
    public async Task<Poe2ScoutCurrencyItem[]> GetCurrencyItemsAsync(string category, string league, int page = 0, int pageSize = 50)
    {
        try
        {
            var url = $"{BASE_URL}/items/currency/{Uri.EscapeDataString(category)}?league={Uri.EscapeDataString(league)}&page={page}&pageSize={pageSize}";
            var response = await _netService.SendHTTP(null, url, Client.Default);
            
            if (!string.IsNullOrEmpty(response))
            {
                var result = JsonSerializer.Deserialize<CurrencyItemsResponse>(response);
                return result?.Items ?? Array.Empty<Poe2ScoutCurrencyItem>();
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[POE2Scout] Error fetching currency items", ex);
        }

        return Array.Empty<Poe2ScoutCurrencyItem>();
    }

    /// <summary>
    /// Converts a value from one currency to another using POE2Scout exchange rates.
    /// </summary>
    public async Task<decimal?> ConvertCurrencyAsync(string fromCurrency, string toCurrency, decimal amount, string league)
    {
        try
        {
            var snapshot = await GetCurrencySnapshotAsync(league);
            if (snapshot?.CurrencyItems == null)
                return null;

            Poe2ScoutCurrencyItem fromItem = null;
            Poe2ScoutCurrencyItem toItem = null;

            foreach (var item in snapshot.CurrencyItems)
            {
                if (item.Name?.Equals(fromCurrency, StringComparison.OrdinalIgnoreCase) == true ||
                    item.Id?.Equals(fromCurrency, StringComparison.OrdinalIgnoreCase) == true)
                {
                    fromItem = item;
                }
                if (item.Name?.Equals(toCurrency, StringComparison.OrdinalIgnoreCase) == true ||
                    item.Id?.Equals(toCurrency, StringComparison.OrdinalIgnoreCase) == true)
                {
                    toItem = item;
                }
            }

            if (fromItem?.PriceInChaos == null || toItem?.PriceInChaos == null)
                return null;

            // Convert through chaos as intermediate currency
            var valueInChaos = amount * fromItem.PriceInChaos.Value;
            return valueInChaos / toItem.PriceInChaos.Value;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[POE2Scout] Error converting currency", ex);
        }

        return null;
    }

    /// <summary>
    /// Clears the cache for all leagues or a specific league.
    /// </summary>
    public void ClearCache(string league = null)
    {
        if (string.IsNullOrEmpty(league))
        {
            _snapshotCache.Clear();
            _cacheExpiry.Clear();
        }
        else
        {
            var apiLeague = MapLeagueName(league);
            var cacheKey = $"{apiLeague}_aggregate";
            _snapshotCache.Remove(cacheKey);
            _cacheExpiry.Remove(cacheKey);
        }
    }

    private class CurrencyItemsResponse
    {
        [JsonPropertyName("items")]
        public Poe2ScoutCurrencyItem[] Items { get; set; }

        [JsonPropertyName("totalCount")]
        public int TotalCount { get; set; }
    }
}