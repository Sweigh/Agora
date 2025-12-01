using CommunityToolkit.Mvvm.ComponentModel;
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
}
