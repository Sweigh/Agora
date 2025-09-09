using CommunityToolkit.Mvvm.ComponentModel;

namespace Agora.Library.ViewModels.Main.Result;

public sealed partial class ResultListIndexViewModel : ViewModelBase
{
    [ObservableProperty]
    private int bulk;

    [ObservableProperty]
    private int shop;
}
