using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Parser;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels.Main.Form;

/// <summary>
/// ViewModel for the Mods tab that displays waystone mods with three-tier highlighting.
/// </summary>
public sealed partial class ModsTabViewModel : ViewModelBase
{
    private readonly DataManagerService _dm;
    private bool _isPoe1Map;

    [ObservableProperty]
    private AsyncObservableCollection<WaystoneModViewModel> modItems = new();

    [ObservableProperty]
    private bool isVisible;

    [ObservableProperty]
    private string headerText = "Waystone Mods";

    public ModsTabViewModel(DataManagerService dm)
    {
        _dm = dm;
    }

    /// <summary>
    /// Loads mods from the given item into the view model.
    /// Parses all mods from clipboard data to ensure none are missed.
    /// </summary>
    internal void LoadMods(ItemData item, AsyncObservableCollection<ModLineViewModel> existingMods, string[] clipData)
    {
        ModItems.Clear();

        if (!item.Flag.Waystones && !item.Flag.Map)
        {
            IsVisible = false;
            return;
        }

        _isPoe1Map = item.Flag.Map;
        IsVisible = true;
        HeaderText = _isPoe1Map ? "Map Mods" : "Waystone Mods";

        // Extract all mod text from clipboard data
        var allModTexts = ExtractAllModTexts(clipData);

        // Build a lookup for existing mods by their normalized text
        var existingModsLookup = new Dictionary<string, ModLineViewModel>(StringComparer.OrdinalIgnoreCase);
        foreach (var modLine in existingMods)
        {
            if (!string.IsNullOrEmpty(modLine.Mod))
            {
                var normalizedMod = NormalizeModText(modLine.Mod);
                if (!existingModsLookup.ContainsKey(normalizedMod))
                {
                    existingModsLookup[normalizedMod] = modLine;
                }
            }
        }

        // Process all mod texts
        foreach (var modText in allModTexts)
        {
            if (string.IsNullOrWhiteSpace(modText))
            {
                continue;
            }

            // Clean up the mod text (remove "— Unscalable Value" suffix, etc.)
            var cleanModText = CleanModText(modText);
            var normalizedModText = NormalizeModText(cleanModText);

            // Try to find a matching existing mod for stat ID lookup
            string statId = string.Empty;
            if (existingModsLookup.TryGetValue(normalizedModText, out var matchingMod))
            {
                if (matchingMod.Affix.Count > 0 && matchingMod.Affix[0] != null)
                {
                    var affixId = matchingMod.Affix[0].ID;
                    var idParts = affixId?.Split('.');
                    if (idParts?.Length == 2)
                    {
                        statId = idParts[1];
                    }
                }
            }
            else
            {
                // Try to find stat ID from text lookup in filter data
                statId = FindStatIdFromText(cleanModText);
            }

            // Look up existing tier from config (by stat ID or by text)
            var existingTier = GetExistingTier(statId, cleanModText);

            var waystoneModVm = new WaystoneModViewModel(
                cleanModText,
                statId,
                existingTier,
                SaveWaystoneMods
            );

            ModItems.Add(waystoneModVm);
        }
    }

    /// <summary>
    /// Extracts all mod text lines from the clipboard data.
    /// </summary>
    private List<string> ExtractAllModTexts(string[] clipData)
    {
        var mods = new List<string>();
        bool foundModSection = false;

        // Skip header sections (item name, type, etc.) and find mod sections
        for (int i = 1; i < clipData.Length; i++)
        {
            var section = clipData[i].Trim();
            if (string.IsNullOrEmpty(section))
            {
                continue;
            }

            var lines = section.Split(Strings.CRLF, StringSplitOptions.RemoveEmptyEntries);

            foreach (var line in lines)
            {
                var trimmedLine = line.Trim();
                if (string.IsNullOrEmpty(trimmedLine))
                {
                    continue;
                }

                // Skip known non-mod lines
                if (IsNonModLine(trimmedLine))
                {
                    continue;
                }

                // Skip affix type indicators (Prefix, Suffix, etc.)
                if (IsAffixTypeIndicator(trimmedLine))
                {
                    foundModSection = true;
                    continue;
                }

                // If we've found the mod section or this looks like a mod line, add it
                if (foundModSection || LooksLikeModLine(trimmedLine))
                {
                    foundModSection = true;
                    mods.Add(trimmedLine);
                }
            }
        }

        return mods;
    }

    /// <summary>
    /// Checks if a line is a known non-mod line (item properties, etc.)
    /// </summary>
    private bool IsNonModLine(string line)
    {
        // Skip item property lines (PoE2 Waystones)
        if (line.StartsWith("Waystone Tier:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Revives Available:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Magic Monsters:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Rare Monsters:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Waystone Drop Chance:", StringComparison.OrdinalIgnoreCase) ||
            // PoE1 Maps
            line.StartsWith("Map Tier:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Item Quantity:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Item Rarity:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Quality:", StringComparison.OrdinalIgnoreCase) ||
            // Common
            line.StartsWith("Monster Pack Size:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Item Level:", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Can be used in a Map Device", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Travel to this Map", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("--------", StringComparison.Ordinal))
        {
            return true;
        }

        return false;
    }

    /// <summary>
    /// Checks if a line is an affix type indicator (Prefix, Suffix, etc.)
    /// </summary>
    private bool IsAffixTypeIndicator(string line)
    {
        // Filter out lines like "{ Prefix Modifier "Enfeebling" (Tier: 1) }"
        if (line.StartsWith("{", StringComparison.Ordinal) && line.EndsWith("}", StringComparison.Ordinal))
        {
            return true;
        }

        // Filter out lines that start with "Prefix" or "Suffix" followed by space
        if (line.StartsWith("Prefix ", StringComparison.OrdinalIgnoreCase) ||
            line.StartsWith("Suffix ", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        var indicators = new[] { "(implicit)", "(enchant)", "(crafted)", "(fractured)" };
        return indicators.Any(ind => line.StartsWith(ind, StringComparison.OrdinalIgnoreCase) ||
                                     line.EndsWith(ind, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>
    /// Heuristic to determine if a line looks like a mod line.
    /// </summary>
    private bool LooksLikeModLine(string line)
    {
        // Mod lines typically contain keywords like "Monsters", "Players", "increased", "reduced", etc.
        var modKeywords = new[] { "Monsters", "Players", "increased", "reduced", "more", "less",
            "Cursed", "Damage", "Critical", "Ailment", "Stun", "Area", "Drop", "Chance" };

        return modKeywords.Any(keyword => line.Contains(keyword, StringComparison.OrdinalIgnoreCase));
    }

    /// <summary>
    /// Cleans up mod text by removing suffixes like "— Unscalable Value".
    /// </summary>
    private string CleanModText(string modText)
    {
        // Remove "— Unscalable Value" or similar suffixes
        var cleaned = modText;

        // Remove "— Unscalable Value" suffix
        var unscalableIndex = cleaned.IndexOf("— Unscalable Value", StringComparison.OrdinalIgnoreCase);
        if (unscalableIndex > 0)
        {
            cleaned = cleaned.Substring(0, unscalableIndex).Trim();
        }

        // Also try with regular dash
        unscalableIndex = cleaned.IndexOf("- Unscalable Value", StringComparison.OrdinalIgnoreCase);
        if (unscalableIndex > 0)
        {
            cleaned = cleaned.Substring(0, unscalableIndex).Trim();
        }

        return cleaned;
    }

    /// <summary>
    /// Normalizes mod text for comparison by replacing numbers with #.
    /// </summary>
    private string NormalizeModText(string modText)
    {
        // Replace numbers (including ranges like 70-79) with #
        return RegexUtil.DecimalPattern().Replace(modText, "#");
    }

    /// <summary>
    /// Attempts to find a stat ID from the mod text by searching filter data.
    /// </summary>
    private string FindStatIdFromText(string modText)
    {
        if (_dm.Filter?.Result == null)
        {
            return string.Empty;
        }

        var normalizedSearch = NormalizeModText(modText);

        // Search through filter entries
        foreach (var result in _dm.Filter.Result)
        {
            foreach (var entry in result.Entries)
            {
                if (entry.Text != null)
                {
                    var normalizedEntry = NormalizeModText(entry.Text);
                    if (normalizedEntry.Equals(normalizedSearch, StringComparison.OrdinalIgnoreCase) ||
                        normalizedSearch.Contains(normalizedEntry, StringComparison.OrdinalIgnoreCase) ||
                        normalizedEntry.Contains(normalizedSearch, StringComparison.OrdinalIgnoreCase))
                    {
                        var idParts = entry.ID?.Split('.');
                        if (idParts?.Length == 2)
                        {
                            return idParts[1];
                        }
                    }
                }
            }
        }

        return string.Empty;
    }

    /// <summary>
    /// Gets the existing tier for a stat ID or mod text from the config.
    /// </summary>
    private ModHighlightTier GetExistingTier(string statId, string modText)
    {
        var config = _isPoe1Map ? _dm.Config.DangerousMapMods : _dm.Config.Poe2WaystoneMods;
        if (config == null)
        {
            return ModHighlightTier.None;
        }

        // First try by stat ID
        if (!string.IsNullOrEmpty(statId))
        {
            var existing = config
                .FirstOrDefault(m => m.Id?.IndexOf(statId, StringComparison.Ordinal) > -1);

            if (existing != null)
            {
                return existing.Tier;
            }
        }

        // Fallback: try by mod text
        if (!string.IsNullOrEmpty(modText))
        {
            var normalizedModText = NormalizeModText(modText);
            var existing = config
                .FirstOrDefault(m => m.Text != null &&
                    NormalizeModText(m.Text).Equals(normalizedModText, StringComparison.OrdinalIgnoreCase));

            if (existing != null)
            {
                return existing.Tier;
            }
        }

        return ModHighlightTier.None;
    }

    /// <summary>
    /// Saves all mods to the config file.
    /// Called immediately when a mod tier is changed.
    /// </summary>
    private async void SaveWaystoneMods()
    {
        // Build the list of mods with non-None tiers
        var modsToSave = ModItems
            .Where(m => m.CurrentTier != ModHighlightTier.None)
            .Select(m => new TieredModConfig
            {
                Id = !string.IsNullOrEmpty(m.StatId) ? m.StatId : GenerateTextBasedId(m.ModText),
                Text = m.ModText,
                Tier = m.CurrentTier
            })
            .ToArray();

        // Merge with existing config (keep mods not in current view)
        var existingMods = _isPoe1Map
            ? _dm.Config.DangerousMapMods ?? Array.Empty<TieredModConfig>()
            : _dm.Config.Poe2WaystoneMods ?? Array.Empty<TieredModConfig>();
        var currentIds = ModItems
            .Select(m => !string.IsNullOrEmpty(m.StatId) ? m.StatId : GenerateTextBasedId(m.ModText))
            .ToHashSet();

        // Keep mods from config that aren't in the current view
        var modsNotInView = existingMods
            .Where(m => !currentIds.Contains(m.Id))
            .ToList();

        // Combine: mods not in view + mods from current view
        var mergedMods = modsNotInView.Concat(modsToSave).ToArray();
        if (_isPoe1Map)
        {
            _dm.Config.DangerousMapMods = mergedMods;
        }
        else
        {
            _dm.Config.Poe2WaystoneMods = mergedMods;
        }

        // Save to file
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        var configPath = System.IO.Path.Combine(appData, "Agora", Strings.File.Config);
        var configJson = Json.Serialize<ConfigData>(_dm.Config);
        await _dm.SaveFileAsync(configJson, configPath);
    }

    /// <summary>
    /// Generates a text-based ID for mods without stat IDs.
    /// </summary>
    private string GenerateTextBasedId(string modText)
    {
        // Create a simple hash-like ID from the normalized mod text
        var normalized = NormalizeModText(modText).ToLowerInvariant();
        return "text_" + normalized.GetHashCode().ToString("x8");
    }
}
