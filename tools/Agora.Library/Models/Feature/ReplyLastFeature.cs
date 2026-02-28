using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;

namespace Agora.Library.Models.Feature;

internal class ReplyLastFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        var clipService = ServiceProvider.GetRequiredService<ClipboardService>();

        clipService.Clear();
        clipService.SetClipboard(Shortcut.Value);
        //Thread.Sleep(100);
        ServiceProvider.GetRequiredService<ISendInputService>().ReplyLastWhisper();
        clipService.Clear();
    }
}
