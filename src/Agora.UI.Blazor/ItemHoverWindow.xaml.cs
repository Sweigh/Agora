using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using Agora.Library.ViewModels.Main;

namespace Agora.UI.Blazor;

/// <summary>
/// Lightweight hover popup window for item details.
/// No title bar - just displays item info and disappears on mouse leave.
/// </summary>
public partial class ItemHoverWindow : Window
{
    private static readonly Dictionary<int, SolidColorBrush> FrameTypeColors = new()
    {
        { 0, new SolidColorBrush(Color.FromRgb(200, 200, 200)) },  // Normal (white)
        { 1, new SolidColorBrush(Color.FromRgb(136, 136, 255)) },  // Magic (blue)
        { 2, new SolidColorBrush(Color.FromRgb(255, 255, 119)) },  // Rare (yellow)
        { 3, new SolidColorBrush(Color.FromRgb(175, 96, 37)) },    // Unique (orange/brown)
        { 4, new SolidColorBrush(Color.FromRgb(27, 162, 155)) },   // Gem (teal)
        { 5, new SolidColorBrush(Color.FromRgb(170, 158, 130)) },  // Currency
        { 6, new SolidColorBrush(Color.FromRgb(170, 158, 130)) },  // Divination Card
        { 7, new SolidColorBrush(Color.FromRgb(208, 32, 144)) },   // Quest Item
        { 8, new SolidColorBrush(Color.FromRgb(170, 158, 130)) },  // Prophecy
        { 9, new SolidColorBrush(Color.FromRgb(139, 69, 19)) },    // Foil/Relic
    };

    private static readonly SolidColorBrush PrefixBrush = new(Color.FromRgb(136, 136, 255));
    private static readonly SolidColorBrush SuffixBrush = new(Color.FromRgb(136, 255, 136));
    private static readonly SolidColorBrush ImplicitBrush = new(Color.FromRgb(175, 96, 37));
    private static readonly SolidColorBrush DesecratedBrush = new(Color.FromRgb(208, 32, 144));
    private static readonly SolidColorBrush T1Brush = new(Color.FromRgb(175, 96, 37));
    private static readonly SolidColorBrush T2Brush = new(Color.FromRgb(255, 255, 119));
    private static readonly SolidColorBrush T3Brush = new(Color.FromRgb(136, 136, 255));

    /// <summary>
    /// The item being displayed in this window.
    /// </summary>
    public ListItemViewModel? Item { get; private set; }

    /// <summary>
    /// Event fired when mouse enters the popup (to cancel hide timer).
    /// </summary>
    public event Action? MouseEnteredPopup;

    /// <summary>
    /// Event fired when mouse leaves the popup (to request hide).
    /// </summary>
    public event Action? MouseLeftPopup;

    /// <summary>
    /// Target opacity for fade animations. Set via SetTargetOpacity() to respect user's opacity setting.
    /// </summary>
    private double _targetOpacity = 1.0;

    public ItemHoverWindow()
    {
        InitializeComponent();
    }

    public void SetItem(ListItemViewModel item)
    {
        if (item == null) return;

        // Store the item reference
        Item = item;

        // Seller info
        SellerName.Text = item.SellerName ?? "";
        ListedTime.Text = !string.IsNullOrEmpty(item.ListedTime) ? $"Listed: {item.ListedTime}" : "";

        // Item header
        ItemName.Text = item.ItemData?.Name ?? "";
        ItemName.Foreground = GetFrameTypeColor(item.ItemData?.FrameType ?? 0);
        ItemType.Text = item.ItemData?.TypeLine ?? "";

        // Item level
        if (item.ItemData?.ItemLevel > 0)
        {
            ItemLevel.Text = $"iLvl: {item.ItemData.ItemLevel}";
            ItemLevel.Visibility = Visibility.Visible;
        }
        else
        {
            ItemLevel.Visibility = Visibility.Collapsed;
        }

        // Corrupted
        if (item.ItemData?.Corrupted == true)
        {
            Corrupted.Text = "Corrupted";
            Corrupted.Visibility = Visibility.Visible;
        }
        else
        {
            Corrupted.Visibility = Visibility.Collapsed;
        }

        // Tier summary
        if (item.HasExplicitMods)
        {
            TierSummaryPanel.Visibility = Visibility.Visible;

            if (item.T1Count > 0)
            {
                T1Badge.Visibility = Visibility.Visible;
                T1Count.Text = $"T1: {item.T1Count}";
            }
            else
            {
                T1Badge.Visibility = Visibility.Collapsed;
            }

            if (item.T2Count > 0)
            {
                T2Badge.Visibility = Visibility.Visible;
                T2Count.Text = $"T2: {item.T2Count}";
            }
            else
            {
                T2Badge.Visibility = Visibility.Collapsed;
            }

            if (item.T3Count > 0)
            {
                T3Badge.Visibility = Visibility.Visible;
                T3Count.Text = $"T3: {item.T3Count}";
            }
            else
            {
                T3Badge.Visibility = Visibility.Collapsed;
            }
        }
        else
        {
            TierSummaryPanel.Visibility = Visibility.Collapsed;
        }

        // Properties
        if (item.HasProperties && item.ItemData?.Properties != null)
        {
            PropertiesPanel.Visibility = Visibility.Visible;
            var propList = new List<string>();
            foreach (var prop in item.ItemData.Properties)
            {
                var value = GetPropertyValue(prop);
                propList.Add($"{prop.Name}: {value}");
            }
            PropertiesList.ItemsSource = propList;
        }
        else
        {
            PropertiesPanel.Visibility = Visibility.Collapsed;
        }

        // Implicit mods
        if (item.HasImplicitMods && item.ImplicitModsWithInfo != null)
        {
            ImplicitModsPanel.Visibility = Visibility.Visible;
            ImplicitModsList.ItemsSource = null;
            ImplicitModsList.Items.Clear();
            foreach (var mod in item.ImplicitModsWithInfo)
            {
                ImplicitModsList.Items.Add(CreateModLine(mod, isImplicit: true));
            }
        }
        else
        {
            ImplicitModsPanel.Visibility = Visibility.Collapsed;
        }

        // Explicit mods
        if (item.HasExplicitMods && item.ExplicitModsWithInfo != null)
        {
            ExplicitModsPanel.Visibility = Visibility.Visible;
            ExplicitModsList.ItemsSource = null;
            ExplicitModsList.Items.Clear();
            foreach (var mod in item.ExplicitModsWithInfo)
            {
                ExplicitModsList.Items.Add(CreateModLine(mod, isImplicit: false));
            }
        }
        else
        {
            ExplicitModsPanel.Visibility = Visibility.Collapsed;
        }

        // Desecrated mods
        if (item.HasDesecratedMods && item.DesecratedModsWithInfo != null)
        {
            DesecratedModsPanel.Visibility = Visibility.Visible;
            DesecratedModsList.ItemsSource = null;
            DesecratedModsList.Items.Clear();
            foreach (var mod in item.DesecratedModsWithInfo)
            {
                DesecratedModsList.Items.Add(CreateModLine(mod, isDesecrated: true));
            }
        }
        else
        {
            DesecratedModsPanel.Visibility = Visibility.Collapsed;
        }

        // Logbook locations and mods
        if (item.HasLogbookMods && item.LogbookLocations != null)
        {
            LogbookModsPanel.Visibility = Visibility.Visible;
            LogbookModsList.ItemsSource = null;
            LogbookModsList.Items.Clear();
            foreach (var location in item.LogbookLocations)
            {
                LogbookModsList.Items.Add(CreateLogbookLocationElement(location));
            }
        }
        else
        {
            LogbookModsPanel.Visibility = Visibility.Collapsed;
        }
    }

    private static SolidColorBrush GetFrameTypeColor(int frameType)
    {
        return FrameTypeColors.GetValueOrDefault(frameType, FrameTypeColors[0]);
    }

    private static string GetPropertyValue(Library.Models.Serializable.ItemProperty prop)
    {
        if (prop.Values == null || prop.Values.Length == 0) return "";
        if (prop.Values[0] == null || prop.Values[0].Length == 0) return "";
        return prop.Values[0][0]?.ToString() ?? "";
    }

    private static UIElement CreateModLine(ModInfo mod, bool isImplicit = false, bool isDesecrated = false)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(45) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.Margin = new Thickness(0, 2, 0, 2);

        // Tier display
        var tierText = new TextBlock
        {
            Text = mod.TierDisplay ?? "",
            FontSize = 10,
            FontWeight = FontWeights.SemiBold,
            VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 0, 4, 0)
        };

        if (isDesecrated)
        {
            tierText.Foreground = DesecratedBrush;
        }
        else if (isImplicit)
        {
            tierText.Foreground = ImplicitBrush;
        }
        else if (mod.Tier == 1)
        {
            tierText.Foreground = T1Brush;
        }
        else if (mod.Tier == 2)
        {
            tierText.Foreground = T2Brush;
        }
        else if (mod.Tier == 3)
        {
            tierText.Foreground = T3Brush;
        }
        else if (mod.IsPrefix)
        {
            tierText.Foreground = PrefixBrush;
        }
        else
        {
            tierText.Foreground = SuffixBrush;
        }

        Grid.SetColumn(tierText, 0);
        grid.Children.Add(tierText);

        // Mod text
        var modText = new TextBlock
        {
            Text = mod.ModText ?? "",
            FontSize = 11,
            TextWrapping = TextWrapping.Wrap,
            VerticalAlignment = VerticalAlignment.Top
        };

        if (isDesecrated)
        {
            modText.Foreground = DesecratedBrush;
        }
        else if (isImplicit)
        {
            modText.Foreground = ImplicitBrush;
        }
        else if (mod.IsPrefix)
        {
            modText.Foreground = PrefixBrush;
        }
        else
        {
            modText.Foreground = SuffixBrush;
        }

        Grid.SetColumn(modText, 1);
        grid.Children.Add(modText);

        // Highlight background for T1/T2/T3 mods
        if (!isImplicit && !isDesecrated && mod.Tier >= 1 && mod.Tier <= 3)
        {
            var bgColor = mod.Tier switch
            {
                1 => Color.FromArgb(35, 175, 96, 37),    // Orange for T1 (Unique)
                2 => Color.FromArgb(25, 255, 255, 119),  // Yellow for T2 (Rare)
                _ => Color.FromArgb(20, 136, 136, 255)   // Blue for T3 (Magic)
            };

            var border = new Border
            {
                Background = new SolidColorBrush(bgColor),
                CornerRadius = new CornerRadius(2),
                Margin = new Thickness(-4, -2, -4, -2),
                Padding = new Thickness(4, 2, 4, 2),
                Child = grid
            };
            return border;
        }

        return grid;
    }

    private static UIElement CreateLogbookLocationElement(LogbookLocationInfo location)
    {
        var panel = new StackPanel { Margin = new Thickness(0, 4, 0, 4) };

        // Location name header
        var locationHeader = new TextBlock
        {
            Text = location.LocationName,
            FontSize = 12,
            FontWeight = FontWeights.SemiBold,
            Foreground = new SolidColorBrush(Color.FromRgb(212, 175, 55)), // Gold
            Margin = new Thickness(0, 0, 0, 2)
        };
        panel.Children.Add(locationHeader);

        // Faction name
        if (!string.IsNullOrEmpty(location.FactionName))
        {
            var factionText = new TextBlock
            {
                Text = location.FactionName,
                FontSize = 11,
                Foreground = new SolidColorBrush(Color.FromRgb(175, 96, 37)), // Implicit/Unique color
                Margin = new Thickness(8, 0, 0, 2)
            };
            panel.Children.Add(factionText);
        }

        // Mods for this location
        if (location.Mods != null && location.Mods.Count > 0)
        {
            foreach (var mod in location.Mods)
            {
                var modText = new TextBlock
                {
                    Text = mod,
                    FontSize = 10,
                    Foreground = new SolidColorBrush(Color.FromRgb(136, 136, 255)), // Blue/prefix color
                    Margin = new Thickness(12, 1, 0, 1),
                    TextWrapping = TextWrapping.Wrap
                };
                panel.Children.Add(modText);
            }
        }

        return panel;
    }

    private void Border_MouseEnter(object sender, System.Windows.Input.MouseEventArgs e)
    {
        // Notify service to cancel hide timer
        MouseEnteredPopup?.Invoke();
    }

    private void Border_MouseLeave(object sender, System.Windows.Input.MouseEventArgs e)
    {
        // Notify service to request hide
        MouseLeftPopup?.Invoke();
    }

    /// <summary>
    /// Set the target opacity for this window's fade animations.
    /// Called before FadeIn() to respect user's opacity setting from config.
    /// </summary>
    /// <param name="opacity">Normalized opacity value (0.0-1.0). Will be clamped to min 0.05.</param>
    public void SetTargetOpacity(double opacity)
    {
        _targetOpacity = Math.Clamp(opacity, 0.05, 1.0);
    }

    /// <summary>
    /// Fade in the window with a quick animation to the target opacity.
    /// </summary>
    public void FadeIn()
    {
        this.Opacity = 0;
        var fadeIn = new DoubleAnimation(0, _targetOpacity, TimeSpan.FromMilliseconds(100));
        fadeIn.EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut };
        this.BeginAnimation(OpacityProperty, fadeIn);
    }

    /// <summary>
    /// Fade out the window with a quick animation, then execute callback.
    /// </summary>
    public void FadeOut(Action onComplete)
    {
        var fadeOut = new DoubleAnimation(_targetOpacity, 0, TimeSpan.FromMilliseconds(100));
        fadeOut.EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseIn };
        fadeOut.Completed += (s, e) => onComplete();
        this.BeginAnimation(OpacityProperty, fadeOut);
    }

    /// <summary>
    /// Force close the window (for cleanup during dispose)
    /// </summary>
    public void ForceClose()
    {
        Close();
    }
}
