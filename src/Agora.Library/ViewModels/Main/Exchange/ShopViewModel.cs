using CommunityToolkit.Mvvm.ComponentModel;
using System;
using Agora.Library.Models.Collections;

namespace Agora.Library.ViewModels.Main.Exchange;

public sealed partial class ShopViewModel(IServiceProvider serviceProvider) : ViewModelBase
{
    [ObservableProperty]
    private string stock = "1";

    [ObservableProperty]
    private ExchangeViewModel exchange = new(serviceProvider);

    [ObservableProperty]
    private AsyncObservableCollection<ListItemViewModel> getList = new();

    [ObservableProperty]
    private AsyncObservableCollection<ListItemViewModel> payList = new();
}
