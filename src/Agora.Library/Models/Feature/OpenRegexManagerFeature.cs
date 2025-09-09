using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Models.Feature;

internal class OpenRegexManagerFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        nint pHwnd = Native.FindWindow(null, Strings.WindowName.Regex);
        if (pHwnd.ToInt32() > 0)
        {
            Native.SendMessage(pHwnd, Native.WM_CLOSE, nint.Zero, nint.Zero);
        }
        var service = ServiceProvider.GetRequiredService<INavigationService>();
        service.CloseMainView();
        service.ShowRegexView();
    }
}
