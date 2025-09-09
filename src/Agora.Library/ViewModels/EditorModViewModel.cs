using CommunityToolkit.Mvvm.ComponentModel;

namespace Agora.Library.ViewModels;

public sealed partial class EditorModViewModel : ViewModelBase
{
    [ObservableProperty]
    private int num;

    [ObservableProperty]
    private string id;

    [ObservableProperty]
    private string type;

    [ObservableProperty]
    private string text;
}
