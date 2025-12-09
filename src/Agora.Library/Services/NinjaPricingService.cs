using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Threading.Tasks;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Service to interact with poe.ninja/poe2.ninja API for currency valuation data.
/// Automatically switches between PoE1 and PoE2 APIs based on current game.
/// </summary>
public sealed class NinjaPricingService
{
    private readonly IServiceProvider _serviceProvider;
    private readonly NetService _netService;
    private readonly DataManagerService _dataManager;
    private Poe2ScoutService _poe2ScoutService;

    private Dictionary<string, NinjaPricingSnapshot> _snapshotCache = new();
    private Dictionary<string, DateTime> _cacheExpiry = new();
    private TimeSpan _cacheValidDuration = TimeSpan.FromMinutes(5);

    private static readonly JsonSerializerOptions _jsonOptions = new JsonSerializerOptions
    {
        PropertyNameCaseInsensitive = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        NumberHandling = JsonNumberHandling.AllowReadingFromString
    };

    // PoE1 Categories (poe.ninja)
    public static readonly string[] Poe1Categories = new[]
    {
        "Currency",
        "Fragment",
        "Oil",
        "Incubator",
        "Scarab",
        "Fossil",
        "Resonator",
        "Essence",
        "DivinationCard",
        "Artifact",
        "Omen"
    };

    // PoE2 Categories (poe2.ninja)
    public static readonly string[] Poe2Categories = new[]
    {
        "Currency",
        "Fragment",
        "Rune",
        "Essence",
        "SoulCore",
        "Breach",
        "UncutGem",
        "Delirium",
        "Talisman",
        "Expedition",
        "Omen",
        "ReliquaryKey",
        "Abyss"
    };

    // Display names for the UI
    public static readonly Dictionary<string, string> CategoryDisplayNames = new Dictionary<string, string>
    {
        // Common
        { "Currency", "Currency" },
        { "Fragment", "Fragments" },
        { "Essence", "Essences" },
        { "Omen", "Omens" },
        // PoE1 specific
        { "Oil", "Oils" },
        { "Incubator", "Incubators" },
        { "Scarab", "Scarabs" },
        { "Fossil", "Fossils" },
        { "Resonator", "Resonators" },
        { "DivinationCard", "Divination Cards" },
        { "Artifact", "Artifacts" },
        // PoE2 specific
        { "Rune", "Runes" },
        { "SoulCore", "Soul Cores" },
        { "Breach", "Breach" },
        { "UncutGem", "Uncut Gems" },
        { "Delirium", "Delirium" },
        { "Talisman", "Talismans" },
        { "Expedition", "Expedition" },
        { "ReliquaryKey", "Reliquary Keys" },
        { "Abyss", "Abyssal Bones" }
    };

    public NinjaPricingService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _netService = serviceProvider.GetRequiredService<NetService>();
        _dataManager = serviceProvider.GetRequiredService<DataManagerService>();
        _poe2ScoutService = serviceProvider.GetRequiredService<Poe2ScoutService>();
    }

    /// <summary>
    /// Sets the cache duration from config
    /// </summary>
    public void SetCacheDuration(int minutes)
    {
        _cacheValidDuration = TimeSpan.FromMinutes(Math.Max(1, minutes));
    }

    /// <summary>
    /// Gets the current categories based on the active game
    /// </summary>
    public string[] GetCurrentCategories()
    {
        return Strings.GetIsPoe2() ? Poe2Categories : Poe1Categories;
    }

    /// <summary>
    /// Gets the API base URL - poe.ninja only (PoE2 API not publicly available)
    /// </summary>
    private string GetApiBaseUrl()
    {
        // Note: poe2.ninja redirects to poe.ninja and there's no public API for PoE2 currency data
        // The poe.ninja API only works with PoE1 league names
        return "https://poe.ninja/api/data";
    }

    /// <summary>
    /// Gets the high-tier currency name based on current game
    /// PoE1: Divine Orb, PoE2: Exalted Orb
    /// </summary>
    public string GetHighTierCurrencyName()
    {
        return Strings.GetIsPoe2() ? "Exalted Orb" : "Divine Orb";
    }

    /// <summary>
    /// Gets the currency snapshot for a specific league from poe.ninja
    /// Note: poe.ninja only has public API access for PoE1. PoE2 will return an error message.
    /// </summary>
    public async Task<NinjaPricingSnapshot> GetCurrencySnapshotAsync(string league)
    {
        try
        {
            var isPoe2 = Strings.GetIsPoe2();
            DebugLogger.WriteLine($"[NinjaPricing] Fetching currency snapshot for league: {league} (PoE{(isPoe2 ? "2" : "1")})");

            // PoE2 uses Poe2Scout API instead of poe.ninja
            if (isPoe2)
            {
                DebugLogger.WriteLine("[NinjaPricing] Delegating to Poe2Scout for PoE2 currency data");
                return await _poe2ScoutService.GetCurrencySnapshotAsync(league);
            }

            // Check cache
            var cacheKey = $"{league}_{(isPoe2 ? "poe2" : "poe1")}";
            if (_snapshotCache.TryGetValue(cacheKey, out var cached) &&
                _cacheExpiry.TryGetValue(cacheKey, out var expiry) &&
                DateTime.UtcNow < expiry)
            {
                DebugLogger.WriteLine($"[NinjaPricing] Returning cached data for {cacheKey}");
                return cached;
            }

            var allItems = new List<NinjaPricingItem>();
            var categories = GetCurrentCategories();
            var baseUrl = GetApiBaseUrl();
            decimal? highTierCurrencyValue = null;
            string highTierCurrencyName = GetHighTierCurrencyName();
            int failedCategories = 0;
            int totalCategories = categories.Length;

            foreach (var category in categories)
            {
                try
                {
                    DebugLogger.WriteLine($"[NinjaPricing] Fetching category: {category}");
                    var categoryItems = await FetchCategoryAsync(category, league, baseUrl);

                    if (categoryItems != null && categoryItems.Count > 0)
                    {
                        foreach (var item in categoryItems)
                        {
                            item.Category = category;

                            // Capture high-tier currency value for later conversion
                            if (item.Name == highTierCurrencyName && item.ChaosValue > 0)
                            {
                                highTierCurrencyValue = (decimal)item.ChaosValue;
                                DebugLogger.WriteLine($"[NinjaPricing] Found {highTierCurrencyName} value: {highTierCurrencyValue} chaos");
                            }
                        }
                        allItems.AddRange(categoryItems);
                        DebugLogger.WriteLine($"[NinjaPricing] Added {categoryItems.Count} items from {category}");
                    }
                    else
                    {
                        // Empty response counts as failed
                        failedCategories++;
                        DebugLogger.WriteLine($"[NinjaPricing] No items returned for category: {category}");
                    }
                }
                catch (Exception ex)
                {
                    failedCategories++;
                    DebugLogger.WriteException($"[NinjaPricing] Error fetching category {category}", ex);
                }
            }

            // Check if all categories failed
            if (allItems.Count == 0 && failedCategories > 0)
            {
                DebugLogger.WriteLine($"[NinjaPricing] All {failedCategories} categories failed or returned empty");
                return new NinjaPricingSnapshot
                {
                    FetchTime = DateTime.UtcNow,
                    League = league,
                    IsPoe2 = isPoe2,
                    Items = Array.Empty<NinjaPricingItem>(),
                    HighTierCurrencyName = highTierCurrencyName,
                    ErrorMessage = $"Failed to fetch currency data from poe.ninja. The league \"{league}\" may not be supported or the service may be unavailable."
                };
            }

            // Calculate high-tier currency values
            if (highTierCurrencyValue.HasValue && highTierCurrencyValue.Value > 0)
            {
                foreach (var item in allItems)
                {
                    if (item.ChaosValue > 0)
                    {
                        item.HighTierValue = (decimal)item.ChaosValue / highTierCurrencyValue.Value;
                    }
                }
            }

            var snapshot = new NinjaPricingSnapshot
            {
                FetchTime = DateTime.UtcNow,
                League = league,
                IsPoe2 = isPoe2,
                Items = allItems.ToArray(),
                HighTierCurrencyName = highTierCurrencyName
            };

            DebugLogger.WriteLine($"[NinjaPricing] Total items fetched: {snapshot.Items.Length}");

            // Update cache only if we have data
            if (snapshot.Items.Length > 0)
            {
                _snapshotCache[cacheKey] = snapshot;
                _cacheExpiry[cacheKey] = DateTime.UtcNow.Add(_cacheValidDuration);
            }

            return snapshot;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[NinjaPricing] Unexpected error in GetCurrencySnapshotAsync", ex);
            return new NinjaPricingSnapshot
            {
                FetchTime = DateTime.UtcNow,
                League = league,
                IsPoe2 = Strings.GetIsPoe2(),
                Items = Array.Empty<NinjaPricingItem>(),
                HighTierCurrencyName = GetHighTierCurrencyName(),
                ErrorMessage = $"Error fetching currency data: {ex.Message}"
            };
        }
    }

    /// <summary>
    /// Fetches items from a specific category
    /// </summary>
    private async Task<List<NinjaPricingItem>> FetchCategoryAsync(string category, string league, string baseUrl)
    {
        try
        {
            // Determine if this is a currency type (uses currencyoverview) or item type (uses itemoverview)
            bool isCurrencyType = category is "Currency" or "Fragment";
            string endpoint = isCurrencyType ? "currencyoverview" : "itemoverview";
            string url = $"{baseUrl}/{endpoint}?league={Uri.EscapeDataString(league)}&type={category}";

            DebugLogger.WriteLine($"[NinjaPricing] Calling API: {url}");

            var response = await _netService.SendHTTP(null, url, Client.Ninja);

            if (string.IsNullOrEmpty(response))
            {
                DebugLogger.WriteLine($"[NinjaPricing] Empty response for category {category}");
                return new List<NinjaPricingItem>();
            }

            var items = new List<NinjaPricingItem>();

            if (isCurrencyType)
            {
                var contract = JsonSerializer.Deserialize<NinjaCurrencyContract>(response, _jsonOptions);
                if (contract?.Lines != null)
                {
                    // Build icon lookup from details
                    var iconLookup = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                    if (contract.Details != null)
                    {
                        foreach (var detail in contract.Details)
                        {
                            if (!string.IsNullOrEmpty(detail.Name) && !string.IsNullOrEmpty(detail.Icon))
                            {
                                iconLookup[detail.Name] = detail.Icon;
                            }
                        }
                    }

                    foreach (var line in contract.Lines)
                    {
                        var item = new NinjaPricingItem
                        {
                            Id = line.Id ?? line.Name,
                            Name = line.Name,
                            ChaosValue = line.ChaosPrice,
                            // Try API icon first, fall back to bundled data
                            Icon = iconLookup.GetValueOrDefault(line.Name, null) ?? GetIconFromBundledData(line.Name, category)
                        };
                        items.Add(item);
                    }
                }
            }
            else
            {
                var contract = JsonSerializer.Deserialize<NinjaItemContract>(response, _jsonOptions);
                if (contract?.Lines != null)
                {
                    foreach (var line in contract.Lines)
                    {
                        var item = new NinjaPricingItem
                        {
                            Id = line.Id ?? line.Name,
                            Name = line.Name,
                            ChaosValue = line.ChaosPrice,
                            HighTierValue = (decimal)(line.DivinePrice > 0 ? line.DivinePrice : line.ExaltPrice),
                            // NinjaItemLines doesn't include icons - fall back to bundled Currency.json data
                            Icon = GetIconFromBundledData(line.Name, category)
                        };
                        items.Add(item);
                    }
                }
            }

            DebugLogger.WriteLine($"[NinjaPricing] Successfully parsed {items.Count} items from {category}");
            return items;
        }
        catch (JsonException jsonEx)
        {
            DebugLogger.WriteException($"[NinjaPricing] JSON deserialization error for category {category}", jsonEx);
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException($"[NinjaPricing] Error fetching items from category {category}", ex);
        }

        return new List<NinjaPricingItem>();
    }

    /// <summary>
    /// Converts a value from one currency to another using cached rates
    /// </summary>
    public async Task<decimal?> ConvertCurrencyAsync(string fromCurrency, string toCurrency, decimal amount, string league)
    {
        try
        {
            var snapshot = await GetCurrencySnapshotAsync(league);
            if (snapshot?.Items == null)
                return null;

            NinjaPricingItem fromItem = null;
            NinjaPricingItem toItem = null;

            foreach (var item in snapshot.Items)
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

            if (fromItem?.ChaosValue == null || fromItem.ChaosValue <= 0 ||
                toItem?.ChaosValue == null || toItem.ChaosValue <= 0)
                return null;

            // Convert through chaos as intermediate currency
            var valueInChaos = amount * (decimal)fromItem.ChaosValue;
            return valueInChaos / (decimal)toItem.ChaosValue;
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[NinjaPricing] Error converting currency", ex);
        }

        return null;
    }

    /// <summary>
    /// Clears the cache for all leagues or a specific league
    /// </summary>
    public void ClearCache(string league = null)
    {
        if (string.IsNullOrEmpty(league))
        {
            _snapshotCache.Clear();
            _cacheExpiry.Clear();
            DebugLogger.WriteLine("[NinjaPricing] Cleared all cache");
        }
        else
        {
            var poe1Key = $"{league}_poe1";
            var poe2Key = $"{league}_poe2";
            _snapshotCache.Remove(poe1Key);
            _snapshotCache.Remove(poe2Key);
            _cacheExpiry.Remove(poe1Key);
            _cacheExpiry.Remove(poe2Key);
            DebugLogger.WriteLine($"[NinjaPricing] Cleared cache for league: {league}");
        }
    }

    /// <summary>
    /// Looks up icon URL from bundled currency data when API doesn't provide one.
    /// Falls back to Currency.json/CurrencyTwo.json which contains icons for all items.
    /// </summary>
    private string GetIconFromBundledData(string itemName, string category = null)
    {
        if (string.IsNullOrEmpty(itemName))
        {
            DebugLogger.WriteLine($"[NinjaPricing] GetIconFromBundledData: itemName is null/empty");
            return null;
        }

        var currencies = _dataManager.Currencies;
        if (currencies == null)
        {
            DebugLogger.WriteLine($"[NinjaPricing] GetIconFromBundledData: Currencies is NULL - cannot look up icon for '{itemName}'");
            return null;
        }

        int categoryCount = 0;
        int entryCount = 0;

        foreach (var cat in currencies)
        {
            categoryCount++;
            if (cat.Entries == null)
                continue;

            foreach (var entry in cat.Entries)
            {
                entryCount++;
                // Match by display text (e.g., "Chaos Orb") or ID (e.g., "chaos")
                if (string.Equals(entry.Text, itemName, StringComparison.OrdinalIgnoreCase) ||
                    string.Equals(entry.Id, itemName, StringComparison.OrdinalIgnoreCase))
                {
                    if (!string.IsNullOrEmpty(entry.Img))
                    {
                        var url = Strings.Cdn.Url + entry.Img;
                        DebugLogger.WriteLine($"[NinjaPricing] FOUND icon for '{itemName}': {url}");
                        return url;
                    }
                    else
                    {
                        DebugLogger.WriteLine($"[NinjaPricing] Found '{itemName}' in category '{cat.Id}' but Img is empty");
                    }
                }
            }
        }

        // For divination cards, try with "The " prefix (poe.ninja API often omits it)
        if (category == "DivinationCard" && !itemName.StartsWith("The ", StringComparison.OrdinalIgnoreCase))
        {
            var withPrefix = "The " + itemName;
            foreach (var cat in currencies)
            {
                if (cat.Entries == null) continue;
                foreach (var entry in cat.Entries)
                {
                    if (string.Equals(entry.Text, withPrefix, StringComparison.OrdinalIgnoreCase))
                    {
                        if (!string.IsNullOrEmpty(entry.Img))
                        {
                            var url = Strings.Cdn.Url + entry.Img;
                            DebugLogger.WriteLine($"[NinjaPricing] FOUND icon for '{itemName}' (as '{withPrefix}'): {url}");
                            return url;
                        }
                    }
                }
            }
        }

        // Generic fallback for divination cards
        if (category == "DivinationCard")
        {
            DebugLogger.WriteLine($"[NinjaPricing] Using generic card icon for '{itemName}'");
            return Strings.Cdn.Cards;
        }

        DebugLogger.WriteLine($"[NinjaPricing] NO icon found for '{itemName}' (searched {categoryCount} categories, {entryCount} entries)");
        return null;
    }
}

/// <summary>
/// Snapshot of currency pricing data from poe.ninja
/// </summary>
public sealed class NinjaPricingSnapshot
{
    public DateTime FetchTime { get; set; }
    public string League { get; set; }
    public bool IsPoe2 { get; set; }
    public NinjaPricingItem[] Items { get; set; }
    public string HighTierCurrencyName { get; set; }
    public string ErrorMessage { get; set; }

    /// <summary>
    /// When the API service last collected data from PoE (from priceLogs timestamp).
    /// For Poe2Scout, this shows when they last queried PoE's servers.
    /// </summary>
    public DateTime? DataTimestamp { get; set; }
}

/// <summary>
/// Individual currency/item pricing data
/// </summary>
public sealed class NinjaPricingItem
{
    public string Id { get; set; }
    public string Name { get; set; }
    public string Icon { get; set; }
    public string Category { get; set; }
    public double ChaosValue { get; set; }
    public decimal HighTierValue { get; set; } // Divine for PoE1, Exalted for PoE2
}
