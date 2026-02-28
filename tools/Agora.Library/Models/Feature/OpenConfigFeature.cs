using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;

namespace Agora.Library.Models.Feature;

internal class OpenConfigFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        // Open the standalone Settings window (not the old in-app config panel)
        var service = ServiceProvider.GetRequiredService<INavigationService>();
        service.ShowSettingsView();
    }
}
