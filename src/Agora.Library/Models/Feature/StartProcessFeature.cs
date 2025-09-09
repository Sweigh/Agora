using System;
using System.Diagnostics;
using Agora.Library.Models.Serializable;

namespace Agora.Library.Models.Feature;

internal class StartProcessFeature(IServiceProvider service, ConfigShortcut shortcut, string stringValue) 
    : BaseFeature(service, shortcut, stringValue)
{
    internal override void Launch()
    {
        if (StringValue is not null && Uri.IsWellFormedUriString(StringValue, UriKind.Absolute))
        {
            Process.Start(new ProcessStartInfo { FileName = StringValue, UseShellExecute = true });
        }
    }
}
