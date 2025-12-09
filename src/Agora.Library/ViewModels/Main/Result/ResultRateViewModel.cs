using CommunityToolkit.Mvvm.ComponentModel;
using System;

namespace Agora.Library.ViewModels.Main.Result;

public sealed partial class ResultRateViewModel : ViewModelBase
{
    [ObservableProperty]
    private bool showMin;

    [ObservableProperty]
    private string minAmount = string.Empty;

    [ObservableProperty]
    private string minCurrency = string.Empty;

    [ObservableProperty]
    private Uri minImage = null;

    [ObservableProperty]
    private bool showMax;

    [ObservableProperty]
    private string maxAmount = string.Empty;

    [ObservableProperty]
    private string maxCurrency = string.Empty;

    [ObservableProperty]
    private Uri maxImage = null;

    [ObservableProperty]
    private string priceRangeDisplay = string.Empty;

    public void UpdatePriceRangeDisplay()
    {
        var minDisplay = ShowMin && !string.IsNullOrEmpty(MinAmount) 
            ? $"Min: {MinAmount}{GetCurrencyAbbreviation(MinCurrency)}" 
            : string.Empty;
            
        var maxDisplay = ShowMax && !string.IsNullOrEmpty(MaxAmount)
            ? $"Max: {MaxAmount}{GetCurrencyAbbreviation(MaxCurrency)}"
            : string.Empty;

        if (!string.IsNullOrEmpty(minDisplay) && !string.IsNullOrEmpty(maxDisplay))
        {
            PriceRangeDisplay = $"{minDisplay}  |  {maxDisplay}";
        }
        else if (!string.IsNullOrEmpty(minDisplay))
        {
            PriceRangeDisplay = minDisplay;
        }
        else if (!string.IsNullOrEmpty(maxDisplay))
        {
            PriceRangeDisplay = maxDisplay;
        }
        else
        {
            PriceRangeDisplay = "No price data";
        }
    }

    private static string GetCurrencyAbbreviation(string currency)
    {
        if (string.IsNullOrEmpty(currency))
            return string.Empty;

        // Convert to lowercase for comparison
        var lower = currency.ToLowerInvariant();
        
        // Common currency abbreviations
        return lower switch
        {
            var s when s.Contains("chaos") => "c",
            var s when s.Contains("divine") => "div",
            var s when s.Contains("exalted") || s.Contains("exalt") => "ex",
            var s when s.Contains("alchemy") || s.Contains("alch") => "alch",
            var s when s.Contains("regret") => "reg",
            var s when s.Contains("ancient") => "anc",
            var s when s.Contains("annulment") || s.Contains("annul") => "annul",
            var s when s.Contains("blessed") || s.Contains("bless") => "bless",
            var s when s.Contains("chance") => "chance",
            var s when s.Contains("chromatic") || s.Contains("chrom") => "chrom",
            var s when s.Contains("fusing") || s.Contains("fuse") => "fuse",
            var s when s.Contains("jeweller") => "jew",
            var s when s.Contains("regal") => "regal",
            var s when s.Contains("scouring") || s.Contains("scour") => "scour",
            var s when s.Contains("transmutation") || s.Contains("trans") => "trans",
            var s when s.Contains("augmentation") || s.Contains("aug") => "aug",
            var s when s.Contains("alteration") || s.Contains("alt") => "alt",
            var s when s.Contains("mirror") => "mirror",
            var s when s.Contains("eternal") => "eternal",
            var s when s.Contains("vaal") => "vaal",
            var s when s.Contains("chisel") => "chisel",
            var s when s.Contains("silver") => "silver",
            _ => currency // Return original if no match
        };
    }

    /// <summary>
    /// Clears rate display to initial state.
    /// </summary>
    internal void Clear()
    {
        ShowMin = false;
        MinAmount = string.Empty;
        MinCurrency = string.Empty;
        MinImage = null;
        ShowMax = false;
        MaxAmount = string.Empty;
        MaxCurrency = string.Empty;
        MaxImage = null;
        PriceRangeDisplay = string.Empty;
    }
}
