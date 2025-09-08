using CommunityToolkit.Mvvm.ComponentModel;
using System.Collections.Generic;
using System.Linq;
using Xiletrade.Library.Models.Serializable;

namespace Xiletrade.Library.ViewModels.Main;

public sealed partial class ItemTooltipViewModel : ViewModelBase
{
    [ObservableProperty]
    private string itemName;

    [ObservableProperty]
    private string itemType;

    [ObservableProperty]
    private string iconUrl;

    [ObservableProperty]
    private int frameType;

    [ObservableProperty]
    private int itemLevel;

    [ObservableProperty]
    private bool isCorrupted;

    [ObservableProperty]
    private bool isIdentified;

    [ObservableProperty]
    private List<string> properties = new();

    [ObservableProperty]
    private List<string> implicitMods = new();

    [ObservableProperty]
    private List<string> explicitMods = new();

    [ObservableProperty]
    private List<string> utilityMods = new();

    [ObservableProperty]
    private string socketsDisplay;

    [ObservableProperty]
    private string rarityColor;

    [ObservableProperty]
    private bool hasProperties;

    [ObservableProperty]
    private bool hasImplicitMods;

    [ObservableProperty]
    private bool hasExplicitMods;

    [ObservableProperty]
    private bool hasUtilityMods;

    [ObservableProperty]
    private bool hasSockets;

    public void UpdateFromItem(FetchDataItem item)
    {
        if (item == null)
        {
            ClearData();
            return;
        }

        ItemName = item.Name;
        ItemType = item.TypeLine;
        IconUrl = item.Icon;
        FrameType = item.FrameType;
        ItemLevel = item.ItemLevel;
        IsCorrupted = item.Corrupted;
        IsIdentified = item.Identified;

        // Set rarity color based on frame type
        // 0 = Normal, 1 = Magic, 2 = Rare, 3 = Unique, 4 = Gem, 5 = Currency, 6 = Divination Card
        RarityColor = FrameType switch
        {
            0 => "#C8C8C8", // Normal - gray
            1 => "#8888FF", // Magic - blue
            2 => "#FFFF77", // Rare - yellow
            3 => "#AF6025", // Unique - orange/brown
            4 => "#1BA29B", // Gem - teal
            5 => "#AA9E82", // Currency - tan
            6 => "#EEEEEE", // Divination Card - white
            _ => "#FFFFFF"  // Default - white
        };

        // Parse properties
        Properties.Clear();
        if (item.Properties != null && item.Properties.Length > 0)
        {
            foreach (var prop in item.Properties)
            {
                string propText = prop.Name;
                if (prop.Values != null && prop.Values.Length > 0)
                {
                    var values = string.Join(", ", prop.Values.Select(v => v[0]?.ToString() ?? ""));
                    if (!string.IsNullOrEmpty(values))
                    {
                        propText = $"{prop.Name}: {values}";
                    }
                }
                Properties.Add(propText);
            }
        }
        HasProperties = Properties.Count > 0;

        // Parse implicit mods
        ImplicitMods.Clear();
        if (item.ImplicitMods != null && item.ImplicitMods.Length > 0)
        {
            ImplicitMods.AddRange(item.ImplicitMods);
        }
        HasImplicitMods = ImplicitMods.Count > 0;

        // Parse explicit mods
        ExplicitMods.Clear();
        if (item.ExplicitMods != null && item.ExplicitMods.Length > 0)
        {
            ExplicitMods.AddRange(item.ExplicitMods);
        }
        HasExplicitMods = ExplicitMods.Count > 0;

        // Parse utility mods (flasks, etc.)
        UtilityMods.Clear();
        if (item.UtilityMods != null && item.UtilityMods.Length > 0)
        {
            UtilityMods.AddRange(item.UtilityMods);
        }
        HasUtilityMods = UtilityMods.Count > 0;

        // Parse sockets
        if (item.Sockets != null && item.Sockets.Length > 0)
        {
            var socketGroups = item.Sockets.GroupBy(s => s.Group);
            var socketStrings = new List<string>();
            
            foreach (var group in socketGroups.OrderBy(g => g.Key))
            {
                var groupSockets = group.Select(s => GetSocketChar(s.SocketColor)).ToArray();
                socketStrings.Add(string.Join("-", groupSockets));
            }
            
            SocketsDisplay = string.Join(" ", socketStrings);
            HasSockets = true;
        }
        else
        {
            SocketsDisplay = string.Empty;
            HasSockets = false;
        }
    }

    private void ClearData()
    {
        ItemName = string.Empty;
        ItemType = string.Empty;
        IconUrl = string.Empty;
        FrameType = 0;
        ItemLevel = 0;
        IsCorrupted = false;
        IsIdentified = true;
        Properties.Clear();
        ImplicitMods.Clear();
        ExplicitMods.Clear();
        UtilityMods.Clear();
        SocketsDisplay = string.Empty;
        RarityColor = "#FFFFFF";
        HasProperties = false;
        HasImplicitMods = false;
        HasExplicitMods = false;
        HasUtilityMods = false;
        HasSockets = false;
    }

    private static string GetSocketChar(string socketColor)
    {
        return socketColor?.ToUpperInvariant() switch
        {
            "R" => "R", // Red
            "G" => "G", // Green
            "B" => "B", // Blue
            "W" => "W", // White
            "A" => "A", // Abyss
            "D" => "D", // Delve
            _ => "?"
        };
    }
}