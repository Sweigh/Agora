using Microsoft.Extensions.DependencyInjection;
using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Models.Feature;

internal class ImagePopupFeature(IServiceProvider service, ConfigShortcut shortcut): BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        var service = ServiceProvider.GetRequiredService<INavigationService>();
        service.CloseMainView();
        nint pHwnd = Native.FindWindow(null, Strings.WindowName.Popup);
        if (pHwnd.ToInt32() is not 0)
        {
            Native.SendMessage(pHwnd, Native.WM_CLOSE, nint.Zero, nint.Zero);
        }
        service.ShowPopupView(Shortcut.Value);
    }
}
