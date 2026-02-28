using CommunityToolkit.Mvvm.ComponentModel;
using System;

namespace Agora.Library.ViewModels.Main.Currency;

public sealed partial class CurrencyRateViewModel : ObservableObject
{
    [ObservableProperty]
    private string name;

    [ObservableProperty]
    private string icon;
    
    [ObservableProperty]
    private string category;

    [ObservableProperty]
    private decimal chaosValue;

    [ObservableProperty]
    private decimal exaltedValue;

    [ObservableProperty]
    private decimal volume24h;

    [ObservableProperty]
    private decimal change24h;

    [ObservableProperty]
    private string changeColor;

    partial void OnChange24hChanged(decimal value)
    {
        ChangeColor = value > 0 ? "#00FF00" : value < 0 ? "#FF0000" : "#FFFFFF";
    }

    public string FormattedChaosValue => FormatValue(ChaosValue);
    public string FormattedExaltedValue => FormatValue(ExaltedValue);
    public string FormattedVolume => FormatVolume(Volume24h);
    public string FormattedChange => $"{Change24h:+0.##;-0.##;0}%";

    private static string FormatValue(decimal value)
    {
        if (value >= 1000)
            return $"{value:N0}";
        else if (value >= 1)
            return $"{value:F1}";
        else if (value >= 0.01m)
            return $"{value:F2}";
        else if (value >= 0.001m)
            return $"{value:F3}";
        else if (value > 0)
            return $"{value:F4}";
        else
            return "0";
    }

    private static string FormatVolume(decimal volume)
    {
        if (volume >= 1_000_000)
            return $"{volume / 1_000_000:F1}M";
        else if (volume >= 1_000)
            return $"{volume / 1_000:F1}K";
        else
            return $"{volume:F0}";
    }
}