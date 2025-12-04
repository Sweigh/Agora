using System;
using Agora.Library.Services.Interface;
using Microsoft.Win32;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Protocol registration service for handling custom URI schemes (e.g., agora://).
/// </summary>
public class BlazorProtocolRegisterService : IProtocolRegisterService
{
    private const string PROTOCOL_NAME = "agora";
    private const string PROTOCOL_DESCRIPTION = "Agora Protocol";

    public void RegisterOrUpdateProtocol()
    {
        try
        {
            var exePath = Environment.ProcessPath ?? System.Reflection.Assembly.GetExecutingAssembly().Location;

            using var key = Registry.CurrentUser.CreateSubKey($@"Software\Classes\{PROTOCOL_NAME}");
            key.SetValue("", $"URL:{PROTOCOL_DESCRIPTION}");
            key.SetValue("URL Protocol", "");

            using var iconKey = key.CreateSubKey("DefaultIcon");
            iconKey.SetValue("", $"\"{exePath}\",0");

            using var commandKey = key.CreateSubKey(@"shell\open\command");
            commandKey.SetValue("", $"\"{exePath}\" \"%1\"");
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"Failed to register protocol: {ex.Message}");
        }
    }
}
