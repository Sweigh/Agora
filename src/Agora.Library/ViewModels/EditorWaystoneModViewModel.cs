using CommunityToolkit.Mvvm.ComponentModel;
using System;
using Agora.Library.Models.Enums;

namespace Agora.Library.ViewModels;

public sealed partial class EditorWaystoneModViewModel : ViewModelBase
{
    [ObservableProperty]
    private string id = string.Empty;

    [ObservableProperty]
    private string text = string.Empty;

    [ObservableProperty]
    private ModHighlightTier tier = ModHighlightTier.None;

    /// <summary>
    /// Callback invoked when the tier is changed. Used for auto-save.
    /// </summary>
    public Action TierChangedCallback { get; set; }

    partial void OnTierChanged(ModHighlightTier value)
    {
        TierChangedCallback?.Invoke();
    }
}
