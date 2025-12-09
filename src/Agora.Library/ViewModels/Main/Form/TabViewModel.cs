using CommunityToolkit.Mvvm.ComponentModel;
using System;

namespace Agora.Library.ViewModels.Main.Form;

public sealed partial class TabViewModel : ViewModelBase
{
    [ObservableProperty]
    private bool quickEnable;

    [ObservableProperty]
    private bool quickSelected = true;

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

    /// <summary>
    /// Clears tab state to initial values.
    /// NOTE: CurrencyValuationEnable is NOT cleared because it's based on config settings
    /// (EnableNinjaPricing) which don't change between lookups. It's only set in FormViewModel constructor.
    /// </summary>
    internal void Clear()
    {
        QuickEnable = false;
        QuickSelected = true;
        // CurrencyValuationEnable - NOT cleared (config-based, set in FormViewModel constructor)
        CurrencyValuationSelected = false;
        ModsEnable = false;
        ModsSelected = false;
        SearchDeferred = false;
        OnDeferredSearchRequested = null;
    }
}
