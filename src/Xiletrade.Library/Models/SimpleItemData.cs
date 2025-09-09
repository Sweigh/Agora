using System.Collections.Generic;
using System.Linq;

namespace Xiletrade.Library.Models;

public class ModWithTier
{
    public string Text { get; set; } = string.Empty;
    public string Tier { get; set; } = string.Empty;
}

public class ModGroup
{
    public string Tier { get; set; } = string.Empty;
    public string AffixName { get; set; } = string.Empty;
    public List<string> ModTexts { get; set; } = new();
}

public class SimpleItemData
{
    public string Name { get; set; } = string.Empty;
    public string TypeLine { get; set; } = string.Empty;
    public int FrameType { get; set; }
    public string[] ExplicitMods { get; set; } = [];
    public string[] ImplicitMods { get; set; } = [];
    public string[] DesecratedMods { get; set; } = [];
    public List<ModWithTier> ExplicitModsWithTiers { get; set; } = new();
    public List<ModGroup> ExplicitModGroups { get; set; } = new();
    public List<ModGroup> DesecratedModGroups { get; set; } = new();
    public int ItemLevel { get; set; }
    public bool Corrupted { get; set; }
    
    public string DisplayText
    {
        get
        {
            var text = string.IsNullOrWhiteSpace(Name) ? TypeLine : $"{Name} - {TypeLine}";
            if (ItemLevel > 0)
                text += $" (iLvl: {ItemLevel})";
            if (Corrupted)
                text += " [Corrupted]";
            return text;
        }
    }
    
    public string ModsText
    {
        get
        {
            var mods = new List<string>();
            if (ImplicitMods?.Length > 0)
                mods.AddRange(ImplicitMods.Take(2));
            if (ExplicitMods?.Length > 0)
                mods.AddRange(ExplicitMods.Take(3));
            return string.Join(" | ", mods);
        }
    }
    
    public string AllModsFormatted
    {
        get
        {
            var lines = new List<string>();
            
            // Add implicit mods if present
            if (ImplicitMods?.Length > 0)
            {
                foreach (var mod in ImplicitMods)
                {
                    if (!string.IsNullOrWhiteSpace(mod))
                        lines.Add($"    • {mod}");
                }
            }
            
            // Add separator if we have both implicit and explicit mods
            if (ImplicitMods?.Length > 0 && (ExplicitModsWithTiers?.Count > 0 || ExplicitMods?.Length > 0))
            {
                lines.Add("    ────────");
            }
            
            // Add explicit mods with tiers - use grouped structure if available
            if (ExplicitModGroups?.Count > 0)
            {
                foreach (var group in ExplicitModGroups)
                {
                    foreach (var modText in group.ModTexts)
                    {
                        if (!string.IsNullOrWhiteSpace(modText))
                        {
                            if (!string.IsNullOrWhiteSpace(group.Tier))
                                lines.Add($"    • [{group.Tier}] {modText}");
                            else
                                lines.Add($"    • {modText}");
                        }
                    }
                }
            }
            else if (ExplicitModsWithTiers?.Count > 0)
            {
                // Fallback to old structure
                foreach (var mod in ExplicitModsWithTiers)
                {
                    if (!string.IsNullOrWhiteSpace(mod.Text))
                    {
                        if (!string.IsNullOrWhiteSpace(mod.Tier))
                            lines.Add($"    • [{mod.Tier}] {mod.Text}");
                        else
                            lines.Add($"    • {mod.Text}");
                    }
                }
            }
            else if (ExplicitMods?.Length > 0)
            {
                // Fallback to regular mods if no tier info available
                foreach (var mod in ExplicitMods)
                {
                    if (!string.IsNullOrWhiteSpace(mod))
                        lines.Add($"    • {mod}");
                }
            }
            
            // Add separator if we have desecrated mods
            if ((ExplicitModGroups?.Count > 0 || ExplicitMods?.Length > 0) && 
                (DesecratedModGroups?.Count > 0 || DesecratedMods?.Length > 0))
            {
                lines.Add("    ════════ [Desecrated] ════════");
            }
            
            // Add desecrated mods with acid green indicator
            if (DesecratedModGroups?.Count > 0)
            {
                foreach (var group in DesecratedModGroups)
                {
                    foreach (var modText in group.ModTexts)
                    {
                        if (!string.IsNullOrWhiteSpace(modText))
                        {
                            if (!string.IsNullOrWhiteSpace(group.Tier))
                                lines.Add($"    ◆ [{group.Tier}] {modText}");  // ◆ for desecrated mods
                            else
                                lines.Add($"    ◆ {modText}");
                        }
                    }
                }
            }
            else if (DesecratedMods?.Length > 0)
            {
                // Fallback to regular desecrated mods if no tier info available
                foreach (var mod in DesecratedMods)
                {
                    if (!string.IsNullOrWhiteSpace(mod))
                        lines.Add($"    ◆ {mod}");  // ◆ for desecrated mods
                }
            }
            
            return lines.Count > 0 ? string.Join("\n", lines) : string.Empty;
        }
    }
}