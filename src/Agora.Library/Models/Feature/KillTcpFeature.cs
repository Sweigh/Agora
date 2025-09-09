using System;
using Agora.Library.Models.Serializable;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Models.Feature;

internal class KillTcpFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        var delay = Tcp.KillTCPConnectionForProcess();
        //Shared.Util.Helper.Debug.Trace("Closed connections (took " + delay + " ms)");
    }
}
