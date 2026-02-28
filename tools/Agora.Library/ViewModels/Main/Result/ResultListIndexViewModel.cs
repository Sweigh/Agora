using CommunityToolkit.Mvvm.ComponentModel;

namespace Agora.Library.ViewModels.Main.Result;

public sealed partial class ResultListIndexViewModel : ViewModelBase
{
    [ObservableProperty]
    private int bulk;

    [ObservableProperty]
    private int shop;

    /// <summary>
    /// Clears index to initial state.
    /// </summary>
    internal void Clear()
    {
        Bulk = 0;
        Shop = 0;
    }
}
