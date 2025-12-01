using System;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Agora.Library.Models.Enums;
using Agora.Library.Shared;

namespace Agora.Library.ViewModels.Main;

/// <summary>
/// ViewModel for a single waystone mod row in the Mods tab.
/// Supports three-tier highlighting with click-to-cycle functionality.
/// </summary>
public sealed partial class WaystoneModViewModel : ViewModelBase
{
    private readonly Action _onTierChanged;

    [ObservableProperty]
    private string modText;

    [ObservableProperty]
    private string statId;

    [ObservableProperty]
    private ModHighlightTier currentTier;

    /// <summary>
    /// Gets the ModKind string for XAML binding (maps tier to color trigger value).
    /// </summary>
    public string ModKind => CurrentTier switch
    {
        ModHighlightTier.Good => Strings.ModKind.GoodMod,
        ModHighlightTier.Warning => Strings.ModKind.WarningMod,
        ModHighlightTier.Dangerous => Strings.ModKind.DangerousMod,
        _ => string.Empty
    };

    public WaystoneModViewModel(string modText, string statId, ModHighlightTier tier, Action onTierChanged)
    {
        ModText = modText;
        StatId = statId;
        CurrentTier = tier;
        _onTierChanged = onTierChanged;
    }

    /// <summary>
    /// Cycles through tiers: None -> Good -> Warning -> Dangerous -> None
    /// </summary>
    [RelayCommand]
    private void CycleTier()
    {
        CurrentTier = CurrentTier switch
        {
            ModHighlightTier.None => ModHighlightTier.Good,
            ModHighlightTier.Good => ModHighlightTier.Warning,
            ModHighlightTier.Warning => ModHighlightTier.Dangerous,
            ModHighlightTier.Dangerous => ModHighlightTier.None,
            _ => ModHighlightTier.None
        };

        // Notify property change for ModKind (derived from CurrentTier)
        OnPropertyChanged(nameof(ModKind));

        // Trigger save callback
        _onTierChanged?.Invoke();
    }
}
