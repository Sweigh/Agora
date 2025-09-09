using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;

namespace Agora.Library.Models.Feature;

internal class WhisperTradeFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        ServiceProvider.GetRequiredService<ClipboardService>().SendWhisperMessage(null);
    }
}
