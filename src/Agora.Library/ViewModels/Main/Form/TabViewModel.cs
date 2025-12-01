using CommunityToolkit.Mvvm.ComponentModel;
using System;

namespace Agora.Library.ViewModels.Main.Form;

public sealed partial class TabViewModel(bool useBulk) : ViewModelBase
{
    [ObservableProperty]
    private bool quickEnable;

    [ObservableProperty]
    private bool quickSelected = !useBulk;

    [ObservableProperty]
    private bool bulkEnable = useBulk;

    [ObservableProperty]
    private bool bulkSelected = useBulk;

    [ObservableProperty]
    private bool shopEnable = useBulk;

    [ObservableProperty]
    private bool shopSelected;

    [ObservableProperty]
    private bool currencyValuationEnable;

    [ObservableProperty]
    private bool currencyValuationSelected;

    [ObservableProperty]
    private bool modsEnable;

    [ObservableProperty]
    private bool modsSelected;

    /// <summary>
    /// Indicates that the initial trade search was deferred (for waystones).
    /// When true, selecting the Quick tab should trigger the search.
    /// </summary>
    [ObservableProperty]
    private bool searchDeferred;

    /// <summary>
    /// Action to invoke when deferred search should be executed.
    /// </summary>
    public Action OnDeferredSearchRequested { get; set; }

    partial void OnQuickSelectedChanged(bool value)
    {
        if (value && SearchDeferred)
        {
            SearchDeferred = false;
            OnDeferredSearchRequested?.Invoke();
        }
    }
}
