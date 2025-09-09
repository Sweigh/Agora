using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.ViewModels.Main;

namespace Agora.Library.Models.Feature;

internal class OpenBulkFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        var vm = ServiceProvider.GetRequiredService<MainViewModel>();
        var service = ServiceProvider.GetRequiredService<PoeApiService>();
        if (service.IsCooldownEnabled)
        {
            ServiceProvider.GetRequiredService<INavigationService>().ShowMainView();
            return;
        }
        vm.InitViewModels(true);
        ServiceProvider.GetRequiredService<INavigationService>().ShowMainView();
    }
}
