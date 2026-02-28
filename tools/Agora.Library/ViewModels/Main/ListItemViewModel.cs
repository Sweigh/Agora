using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;

namespace Agora.Library.ViewModels.Main;

public sealed partial class ListItemViewModel : ViewModelBase
{
    // Set to true only when debugging tier calculations - significantly impacts performance when enabled
    private const bool ENABLE_TIER_DEBUG = false;

    [ObservableProperty]
    private string content;

    [ObservableProperty]
    private string toolTip;

    [ObservableProperty]
    private string tag;

    [ObservableProperty]
    private int index;

    [ObservableProperty]
    private string fgColor;

    [ObservableProperty]
    private Models.Serializable.FetchDataItem itemData;
    
    [ObservableProperty]
    private Models.SimpleItemData simpleItemData;
    
    // New properties for enhanced display
    [ObservableProperty]
    private bool isExpanded;
    
    [ObservableProperty]
    private decimal priceValue;
    
    [ObservableProperty]
    private string currency = "chaos";
    
    [ObservableProperty]
    private string priceConfidence = "Average";
    
    [ObservableProperty]
    private int itemQualityScore;
    
    [ObservableProperty]
    private int t1Count;

    [ObservableProperty]
    private int t2Count;

    [ObservableProperty]
    private int t3Count;
    
    [ObservableProperty]
    private string listedTime;
    
    [ObservableProperty]
    private string sellerName;
    
    [ObservableProperty]
    private bool isFavoriteSeller;
    
    [ObservableProperty]
    private bool isPoe2;

    [ObservableProperty]
    private string tradeUrl;

    [ObservableProperty]
    private ObservableCollection<ModInfo> explicitModsWithInfo;
    
    [ObservableProperty]
    private ObservableCollection<ModInfo> implicitModsWithInfo;
    
    [ObservableProperty]
    private ObservableCollection<ModInfo> desecratedModsWithInfo;

    [ObservableProperty]
    private bool hasProperties;

    [ObservableProperty]
    private bool hasImplicitMods;

    [ObservableProperty]
    private bool hasExplicitMods;
    
    [ObservableProperty]
    private bool hasDesecratedMods;

    [ObservableProperty]
    private bool hasLogbookMods;

    [ObservableProperty]
    private ObservableCollection<LogbookLocationInfo> logbookLocations;

    [ObservableProperty]
    private bool hasSockets;
    
    // Performance optimization properties for lazy loading
    private bool _isFullyLoaded = false;
    public bool IsFullyLoaded 
    { 
        get => _isFullyLoaded;
        set => SetProperty(ref _isFullyLoaded, value);
    }
    
    private bool _detailsLoaded = false;
    public bool DetailsLoaded
    {
        get => _detailsLoaded;
        set => SetProperty(ref _detailsLoaded, value);
    }
    
    private bool _isLoadingDetails = false;
    public bool IsLoadingDetails
    {
        get => _isLoadingDetails;
        set => SetProperty(ref _isLoadingDetails, value);
    }

    /// <summary>
    /// Display name for trade results. Falls back to TypeLine when Name is empty (Normal/Magic items).
    /// </summary>
    public string DisplayName => !string.IsNullOrEmpty(ItemData?.Name)
        ? ItemData.Name
        : ItemData?.TypeLine ?? "Unknown Item";

    partial void OnItemDataChanged(Models.Serializable.FetchDataItem value)
    {
        if (value != null)
        {
            UpdateItemInfo();
        }
    }
    
    partial void OnSimpleItemDataChanged(Models.SimpleItemData value)
    {
        if (value != null)
        {
            CalculateQualityScoreFromSimpleData();
            // Also update explicit mods now that we have tier data
            UpdateExplicitMods();
            // Update desecrated mods
            UpdateDesecratedMods();
        }
    }
    
    /// <summary>
    /// Ensures all properties are fully initialized. Called to prevent crashes during visual tree reconstruction.
    /// </summary>
    public void EnsureFullyInitialized()
    {
        try
        {
            // Force initialization of all properties to prevent null reference during layout
            if (ItemData != null)
            {
                try
                {
                    UpdateItemInfo();
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[ListItemViewModel] Error updating item info: {ex.Message}");
                }
            }
            if (SimpleItemData != null)
            {
                try
                {
                    CalculateQualityScoreFromSimpleData();
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[ListItemViewModel] Error calculating quality score: {ex.Message}");
                    ItemQualityScore = 0;
                }
                
                try
                {
                    UpdateExplicitMods();
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[ListItemViewModel] Error updating explicit mods: {ex.Message}");
                }
                
                try
                {
                    UpdateDesecratedMods();
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[ListItemViewModel] Error updating desecrated mods: {ex.Message}");
                }
            }
            
            // Ensure collections are initialized
            ExplicitModsWithInfo ??= new ObservableCollection<ModInfo>();
            ImplicitModsWithInfo ??= new ObservableCollection<ModInfo>();
            DesecratedModsWithInfo ??= new ObservableCollection<ModInfo>();
            
            // Ensure string properties have default values
            Content ??= string.Empty;
            ToolTip ??= string.Empty;
            Tag ??= string.Empty;
            FgColor ??= string.Empty;
            Currency ??= "chaos";
            PriceConfidence ??= "Average";
            ListedTime ??= string.Empty;
            SellerName ??= string.Empty;
            TradeUrl ??= string.Empty;
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[ListItemViewModel] Critical error in EnsureFullyInitialized: {ex.Message}");
            // Ensure minimum initialization even on error
            ExplicitModsWithInfo ??= new ObservableCollection<ModInfo>();
            ImplicitModsWithInfo ??= new ObservableCollection<ModInfo>();
            DesecratedModsWithInfo ??= new ObservableCollection<ModInfo>();
            LogbookLocations ??= new ObservableCollection<LogbookLocationInfo>();
            Content ??= string.Empty;
            FgColor ??= string.Empty;
            Currency ??= "chaos";
            TradeUrl ??= string.Empty;
        }
    }

    private void UpdateItemInfo()
    {
        HasProperties = ItemData?.Properties?.Any() == true;
        HasImplicitMods = ItemData?.ImplicitMods?.Any() == true;
        HasExplicitMods = ItemData?.ExplicitMods?.Any() == true;
        HasDesecratedMods = SimpleItemData?.DesecratedMods?.Any() == true || SimpleItemData?.DesecratedModGroups?.Any() == true;
        HasSockets = ItemData?.Sockets?.Any() == true;
        
        // Parse explicit mods (will use SimpleItemData if available)
        UpdateExplicitMods();
        
        // Parse implicit mods with tier info
        if (ItemData?.ImplicitMods != null)
        {
            ImplicitModsWithInfo = new ObservableCollection<ModInfo>();

            for (int i = 0; i < ItemData.ImplicitMods.Length; i++)
            {
                var mod = ItemData.ImplicitMods[i];
                var modInfo = new ModInfo
                {
                    ModText = mod,
                    Tier = -1, // -1 for implicit
                    TierDisplay = "I", // Always "I" for implicits
                    IsPrefix = false // Implicit mods don't have prefix/suffix distinction
                };
                ImplicitModsWithInfo.Add(modInfo);
            }
        }

        // Parse logbook mods (locations with factions and their mods)
        HasLogbookMods = ItemData?.LogbookMods?.Any() == true;
        if (HasLogbookMods)
        {
            LogbookLocations = new ObservableCollection<LogbookLocationInfo>();

            foreach (var logbookMod in ItemData.LogbookMods)
            {
                var locationInfo = new LogbookLocationInfo
                {
                    LocationName = logbookMod.Name ?? string.Empty,
                    FactionName = logbookMod.Faction?.Name ?? string.Empty,
                    Mods = logbookMod.Mods?.ToList() ?? new List<string>()
                };
                LogbookLocations.Add(locationInfo);
            }
        }

        // Calculate item quality score
        CalculateQualityScore();
        
        // Parse price from content or other source
        ParsePriceInfo();
    }
    
    private void UpdateExplicitMods()
    {
        // Don't update if we don't have ItemData
        if (ItemData?.ExplicitMods == null)
            return;
            
        // Check if item is unique (FrameType 3)
        bool isUnique = ItemData.FrameType == 3;
        
        // Collect mods into separate lists for sorting
        var prefixMods = new List<ModInfo>();
        var suffixMods = new List<ModInfo>();
        int prefixCount = 0;
        int suffixCount = 0;
        
        for (int i = 0; i < ItemData.ExplicitMods.Length; i++)
        {
            var mod = ItemData.ExplicitMods[i];
            
            if (isUnique)
            {
                // Unique items don't have tiers - just add in order
                var modInfo = new ModInfo
                {
                    ModText = mod,
                    Tier = -2, // -2 for unique
                    TierDisplay = "U",
                    IsPrefix = false // Doesn't matter for uniques
                };
                prefixMods.Add(modInfo); // Add all unique mods to prefix list to maintain order
            }
            else
            {
                // Regular items - get tier and prefix/suffix from API data
                var tierInfo = GetActualTierInfoForExplicitMod(mod, i);
                bool isPrefix;
                
                // If we have definitive prefix/suffix info from API, use it
                if (tierInfo.isPrefix.HasValue)
                {
                    isPrefix = tierInfo.isPrefix.Value;
                    // Update counters
                    if (isPrefix)
                        prefixCount++;
                    else
                        suffixCount++;
                }
                else
                {
                    // Fall back to heuristic if no API data
                    isPrefix = DetermineIfPrefix(mod, ref prefixCount, ref suffixCount);
                }
                
                var modInfo = new ModInfo
                {
                    ModText = mod,
                    Tier = tierInfo.tier,
                    TierDisplay = GetTierDisplayString(tierInfo.tier, false, false, isPrefix),
                    IsPrefix = isPrefix
                };
                
                // Add to appropriate list
                if (isPrefix)
                    prefixMods.Add(modInfo);
                else
                    suffixMods.Add(modInfo);
            }
        }
        
        // Sort each list by tier (lower tier number = better = should be first)
        // For unknown tiers (0), put them at the end
        if (!isUnique)
        {
            prefixMods.Sort((a, b) => 
            {
                if (a.Tier == 0 && b.Tier == 0) return 0;
                if (a.Tier == 0) return 1;
                if (b.Tier == 0) return -1;
                return a.Tier.CompareTo(b.Tier);
            });
            
            suffixMods.Sort((a, b) => 
            {
                if (a.Tier == 0 && b.Tier == 0) return 0;
                if (a.Tier == 0) return 1;
                if (b.Tier == 0) return -1;
                return a.Tier.CompareTo(b.Tier);
            });
        }
        
        // Combine lists: prefixes first, then suffixes
        ExplicitModsWithInfo = new ObservableCollection<ModInfo>();
        foreach (var mod in prefixMods)
            ExplicitModsWithInfo.Add(mod);
        foreach (var mod in suffixMods)
            ExplicitModsWithInfo.Add(mod);
    }
    
    private string GetTierDisplayString(int tier, bool isUnique, bool isImplicitOrDesecrated, bool isPrefix)
    {
        if (isImplicitOrDesecrated && tier == -1) return "I"; // Implicit
        if (isImplicitOrDesecrated && tier == -3) return "D"; // Desecrated without tier
        if (isUnique) return "U";
        
        // For non-unique, non-implicit mods (including desecrated with tiers), ALWAYS show P# or S#
        if (tier > 0)
            return isPrefix ? $"P{tier}" : $"S{tier}";
        else
            return isPrefix ? "P?" : "S?"; // Show P? or S? when tier unknown (but should never happen for non-unique items)
    }
    
    private void CalculateQualityScoreFromSimpleData()
    {
        if (SimpleItemData == null)
        {
            ItemQualityScore = 0;
            return;
        }
        
        var tiers = new List<int>();
        T1Count = 0;
        T2Count = 0;
        T3Count = 0;

        // Debug logging (disabled by default for performance)
        if (ENABLE_TIER_DEBUG)
        {
            System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Item: {SimpleItemData.Name ?? "Unknown"}");
            System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] ExplicitModGroups count: {SimpleItemData.ExplicitModGroups?.Count ?? 0}");
            System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] ExplicitModsWithTiers count: {SimpleItemData.ExplicitModsWithTiers?.Count ?? 0}");
        }

        // Extract tiers from ExplicitModGroups (preferred as it has grouped tier info)
        if (SimpleItemData.ExplicitModGroups?.Count > 0)
        {
            foreach (var group in SimpleItemData.ExplicitModGroups)
            {
                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Group tier raw: '{group.Tier}'");
                if (!string.IsNullOrWhiteSpace(group.Tier))
                {
                    int tierNum = ExtractTierNumber(group.Tier);
                    if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Extracted tier number: {tierNum}");
                    if (tierNum > 0)
                    {
                        // Count each mod text within the group (a group can contain multiple mods with the same tier)
                        int modCount = group.ModTexts?.Count(t => !string.IsNullOrWhiteSpace(t)) ?? 1;
                        if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Mod count in group: {modCount}");
                        for (int i = 0; i < modCount; i++)
                        {
                            tiers.Add(tierNum);
                            if (tierNum == 1) T1Count++;
                            else if (tierNum == 2) T2Count++;
                            else if (tierNum == 3) T3Count++;
                        }
                    }
                }
            }
        }
        // Fallback to ExplicitModsWithTiers if no grouped data
        else if (SimpleItemData.ExplicitModsWithTiers?.Count > 0)
        {
            if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine("[TIER DEBUG] Using fallback ExplicitModsWithTiers");
            foreach (var mod in SimpleItemData.ExplicitModsWithTiers)
            {
                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Mod tier raw: '{mod.Tier}'");
                if (!string.IsNullOrWhiteSpace(mod.Tier))
                {
                    int tierNum = ExtractTierNumber(mod.Tier);
                    if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Extracted tier number: {tierNum}");
                    if (tierNum > 0)
                    {
                        tiers.Add(tierNum);
                        if (tierNum == 1) T1Count++;
                        else if (tierNum == 2) T2Count++;
                        else if (tierNum == 3) T3Count++;
                    }
                }
            }
        }

        // Also include desecrated mod tiers in quality calculation
        if (SimpleItemData.DesecratedModGroups?.Count > 0)
        {
            if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] DesecratedModGroups count: {SimpleItemData.DesecratedModGroups.Count}");
            foreach (var group in SimpleItemData.DesecratedModGroups)
            {
                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Desecrated group tier raw: '{group.Tier}'");
                if (!string.IsNullOrWhiteSpace(group.Tier))
                {
                    int tierNum = ExtractTierNumber(group.Tier);
                    if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Extracted desecrated tier number: {tierNum}");
                    if (tierNum > 0)
                    {
                        // Count each mod text within the group (a group can contain multiple mods with the same tier)
                        int modCount = group.ModTexts?.Count(t => !string.IsNullOrWhiteSpace(t)) ?? 1;
                        if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Desecrated mod count in group: {modCount}");
                        for (int i = 0; i < modCount; i++)
                        {
                            tiers.Add(tierNum);
                            if (tierNum == 1) T1Count++;
                            else if (tierNum == 2) T2Count++;
                            else if (tierNum == 3) T3Count++;
                        }
                    }
                }
            }
        }

        if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER DEBUG] Final T1Count: {T1Count}, T2Count: {T2Count}, T3Count: {T3Count}");
        
        // Calculate quality score based on average tier
        if (tiers.Count > 0)
        {
            double avgTier = tiers.Average();
            
            // For PoE2: T1-T13 scale, for PoE1: T1-T10 scale
            int maxTier = IsPoe2 ? 13 : 10;
            ItemQualityScore = Math.Max(0, Math.Min(100, (int)((maxTier - avgTier) / (maxTier - 1) * 100)));
        }
        else
        {
            // No tier data available, base quality on number of mods
            int explicitModCount = SimpleItemData.ExplicitMods?.Length ?? 0;
            int desecratedModCount = SimpleItemData.DesecratedMods?.Length ?? 0;
            int totalModCount = explicitModCount + desecratedModCount;
            ItemQualityScore = Math.Min(100, totalModCount * 15); // Basic scoring based on mod count
        }
    }
    
    private int ExtractTierNumber(string tierString)
    {
        if (string.IsNullOrWhiteSpace(tierString))
            return 0;
            
        // Handle formats like "T1", "T2", "P1", "S1", "1", "2", etc.
        // P = Prefix, S = Suffix (PoE2 format)
        string cleaned = tierString.ToUpperInvariant()
            .Replace("T", "")
            .Replace("P", "")
            .Replace("S", "")
            .Trim();
        
        if (int.TryParse(cleaned, out int tierNum))
        {
            return tierNum;
        }
        return 0;
    }
    
    private (int tier, bool? isPrefix) ExtractTierInfo(string tierString)
    {
        if (string.IsNullOrWhiteSpace(tierString))
            return (0, null);
        
        string upper = tierString.ToUpperInvariant().Trim();
        
        // Check for P# format (prefix)
        if (upper.StartsWith("P"))
        {
            string numPart = upper.Substring(1);
            if (int.TryParse(numPart, out int tierNum))
                return (tierNum, true);
        }
        // Check for S# format (suffix)
        else if (upper.StartsWith("S"))
        {
            string numPart = upper.Substring(1);
            if (int.TryParse(numPart, out int tierNum))
                return (tierNum, false);
        }
        // Check for T# format (legacy, no prefix/suffix info)
        else if (upper.StartsWith("T"))
        {
            string numPart = upper.Substring(1);
            if (int.TryParse(numPart, out int tierNum))
                return (tierNum, null);
        }
        // Just a number
        else if (int.TryParse(upper, out int tierNum))
        {
            return (tierNum, null);
        }
        
        return (0, null);
    }

    private void CalculateQualityScore()
    {
        // Combine explicit and desecrated mods for quality calculation
        var allMods = new List<ModInfo>();
        if (ExplicitModsWithInfo != null && ExplicitModsWithInfo.Any())
        {
            allMods.AddRange(ExplicitModsWithInfo.Where(m => m.Tier > 0)); // Only include mods with valid tiers
        }
        if (DesecratedModsWithInfo != null && DesecratedModsWithInfo.Any())
        {
            allMods.AddRange(DesecratedModsWithInfo.Where(m => m.Tier > 0)); // Only include mods with valid tiers
        }
        
        if (!allMods.Any())
        {
            ItemQualityScore = 0;
            return;
        }

        // Calculate average tier (lower tier number = better)
        double avgTier = allMods.Average(m => m.Tier);
        
        // For PoE2: T1-T13 scale, for PoE1: T1-T10 scale
        int maxTier = IsPoe2 ? 13 : 10;
        ItemQualityScore = Math.Max(0, Math.Min(100, (int)((maxTier - avgTier) / (maxTier - 1) * 100)));
    }

    private void ParsePriceInfo()
    {
        // Only parse if price data wasn't already set directly
        if (PriceValue > 0)
            return;
            
        // Fallback: Parse price from the Content string
        // Format: "{0,5} {1,-12} {2,3} {3,-23} {4} {6}"
        // where {0} = amount, {1} = currency
        if (!string.IsNullOrEmpty(Content))
        {
            var parts = Content.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length > 0)
            {
                // Try to parse the first part as the price value
                if (decimal.TryParse(parts[0].Trim(), out decimal price))
                {
                    PriceValue = price;
                }
                
                // Try to find currency in the second part
                if (parts.Length > 1)
                {
                    string currencyPart = parts[1].Trim();
                    Currency = currencyPart;
                    
                    // Map common currency abbreviations
                    if (currencyPart.Contains("c") || currencyPart.Contains("chaos"))
                        Currency = IsPoe2 ? "chaos_poe2" : "chaos";
                    else if (currencyPart.Contains("ex") || currencyPart.Contains("exalt"))
                        Currency = IsPoe2 ? "exalt_poe2" : "exalt";
                    else if (currencyPart.Contains("div") || currencyPart.Contains("divine"))
                        Currency = IsPoe2 ? "divine_poe2" : "divine";
                }
            }
        }
    }

    private (int tier, bool? isPrefix) GetActualTierInfoForExplicitMod(string modText, int modIndex)
    {
        try
        {
            if (SimpleItemData == null)
            {
                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] No SimpleItemData available");
                return (0, null);
            }

            if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Looking for mod at index {modIndex}: '{modText}'");

            // PRIMARY METHOD: Use index-based matching since both arrays come from same item
            // This is much more reliable than text matching
            if (SimpleItemData.ExplicitModsWithTiers != null &&
                modIndex >= 0 &&
                modIndex < SimpleItemData.ExplicitModsWithTiers.Count)
            {
                var modWithTier = SimpleItemData.ExplicitModsWithTiers[modIndex];
                if (modWithTier != null && !string.IsNullOrWhiteSpace(modWithTier.Tier))
                {
                    var tierInfo = ExtractTierInfo(modWithTier.Tier);
                    if (ENABLE_TIER_DEBUG)
                    {
                        System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Found by index! Tier: {modWithTier.Tier} -> tier={tierInfo.tier}, isPrefix={tierInfo.isPrefix}");
                        System.Diagnostics.Debug.WriteLine($"[TIER MATCH] SimpleData mod text: '{modWithTier.Text}' vs ItemData mod text: '{modText}'");
                    }
                    return tierInfo;
                }
            }

            // FALLBACK 1: Check if we have explicit mods array and it matches by index
            if (SimpleItemData.ExplicitMods != null &&
                modIndex >= 0 &&
                modIndex < SimpleItemData.ExplicitMods.Length)
            {
                string simpleModText = SimpleItemData.ExplicitMods[modIndex];
                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Checking SimpleItemData.ExplicitMods[{modIndex}]: '{simpleModText}'");

                // Now try to find this mod in the groups to get its tier
                if (SimpleItemData.ExplicitModGroups?.Count > 0)
                {
                    foreach (var group in SimpleItemData.ExplicitModGroups)
                    {
                        if (group.ModTexts != null && group.ModTexts.Contains(simpleModText))
                        {
                            if (!string.IsNullOrWhiteSpace(group.Tier))
                            {
                                var tierInfo = ExtractTierInfo(group.Tier);
                                if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Found in group by index lookup! Tier: {group.Tier} -> tier={tierInfo.tier}, isPrefix={tierInfo.isPrefix}");
                                return tierInfo;
                            }
                        }
                    }
                }
            }

            // FALLBACK 2: Try text matching (less reliable but worth trying)
            if (SimpleItemData.ExplicitModGroups?.Count > 0)
            {
                foreach (var group in SimpleItemData.ExplicitModGroups)
                {
                    if (group.ModTexts != null)
                    {
                        foreach (var groupMod in group.ModTexts)
                        {
                            if (groupMod == modText || NormalizeModText(groupMod) == NormalizeModText(modText))
                            {
                                if (!string.IsNullOrWhiteSpace(group.Tier))
                                {
                                    var tierInfo = ExtractTierInfo(group.Tier);
                                    if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Found by text match! Tier: {group.Tier} -> tier={tierInfo.tier}, isPrefix={tierInfo.isPrefix}");
                                    return tierInfo;
                                }
                            }
                        }
                    }
                }
            }

            if (ENABLE_TIER_DEBUG) System.Diagnostics.Debug.WriteLine($"[TIER MATCH] No match found, returning (0, null)");
            return (0, null);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[TIER MATCH] Error getting tier info: {ex.Message}");
            return (0, null);
        }
    }
    
    private string NormalizeModText(string text)
    {
        if (string.IsNullOrWhiteSpace(text))
            return string.Empty;
        
        // Remove extra spaces, normalize line breaks, trim
        return System.Text.RegularExpressions.Regex.Replace(text.Trim(), @"\s+", " ");
    }
    
    private int GetActualTierForImplicitMod(string modText, int modIndex)
    {
        // Implicit mods typically don't have tiers in PoE
        // Return 0 to hide the tier badge
        return 0;
    }

    private bool DetermineIfPrefix(string mod, ref int prefixCount, ref int suffixCount)
    {
        // Simple heuristic: if mod contains "of the", it's likely a suffix
        bool isSuffix = mod.Contains("of the", StringComparison.OrdinalIgnoreCase);
        
        if (isSuffix && suffixCount < 3)
        {
            suffixCount++;
            return false;
        }
        else if (!isSuffix && prefixCount < 3)
        {
            prefixCount++;
            return true;
        }
        
        return prefixCount <= suffixCount;
    }
    
    private void UpdateDesecratedMods()
    {
        // Don't update if we don't have SimpleItemData
        if (SimpleItemData == null)
            return;
            
        DesecratedModsWithInfo = new ObservableCollection<ModInfo>();
        
        // Process desecrated mod groups if available (with tier info)
        if (SimpleItemData.DesecratedModGroups?.Any() == true)
        {
            foreach (var group in SimpleItemData.DesecratedModGroups)
            {
                foreach (var modText in group.ModTexts)
                {
                    if (!string.IsNullOrWhiteSpace(modText))
                    {
                        // Extract tier info from group tier
                        var tierInfo = ExtractTierInfo(group.Tier);
                        
                        var modInfo = new ModInfo
                        {
                            ModText = modText,
                            Tier = tierInfo.tier,
                            TierDisplay = GetTierDisplayString(tierInfo.tier, false, true, tierInfo.isPrefix ?? false),
                            IsPrefix = tierInfo.isPrefix ?? false
                        };
                        DesecratedModsWithInfo.Add(modInfo);
                    }
                }
            }
        }
        // Fallback to basic desecrated mods if no groups
        else if (SimpleItemData.DesecratedMods?.Any() == true)
        {
            foreach (var mod in SimpleItemData.DesecratedMods)
            {
                if (!string.IsNullOrWhiteSpace(mod))
                {
                    var modInfo = new ModInfo
                    {
                        ModText = mod,
                        Tier = -3, // -3 for desecrated without tier info
                        TierDisplay = "D", // "D" for desecrated
                        IsPrefix = false
                    };
                    DesecratedModsWithInfo.Add(modInfo);
                }
            }
        }
        
        HasDesecratedMods = DesecratedModsWithInfo?.Any() == true;
    }
}

public class ModInfo : ObservableObject
{
    public string ModText { get; set; }
    public int Tier { get; set; }
    public string TierDisplay { get; set; } = "T0"; // Display string: "T1", "T2", "I", "U", etc.
    public bool IsPrefix { get; set; }
    public string AffixType => IsPrefix ? "P" : "S";
}

/// <summary>
/// Represents a logbook location with its faction and mods for display in the item popup.
/// </summary>
public class LogbookLocationInfo : ObservableObject
{
    /// <summary>
    /// The location/area name (e.g., "Frigid Bluffs", "Barren Atoll")
    /// </summary>
    public string LocationName { get; set; } = string.Empty;

    /// <summary>
    /// The faction name (e.g., "Black Scythe Mercenaries", "Knights of the Sun")
    /// </summary>
    public string FactionName { get; set; } = string.Empty;

    /// <summary>
    /// The mods for this location
    /// </summary>
    public List<string> Mods { get; set; } = new();
}
