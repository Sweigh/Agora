using System;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Microsoft.Extensions.DependencyInjection;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Service for sending keyboard/mouse input to the game.
/// Uses Windows Forms SendKeys for compatibility.
/// </summary>
public sealed class SendInputService : ISendInputService
{
    private static IServiceProvider _serviceProvider;

    public SendInputService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
    }

    public void PasteClipboard()
    {
        System.Windows.Forms.SendKeys.SendWait("^{V}{ENTER}");
    }

    public void CleanChatAndPasteClipboard()
    {
        System.Windows.Forms.SendKeys.SendWait(GetChatKey() + "+{HOME}{DELETE}");
        PasteClipboard();
    }

    public void ReplyLastWhisper()
    {
        System.Windows.Forms.SendKeys.SendWait("^" + GetChatKey());
        PasteClipboard();
    }

    public void CopyItemDetailAdvanced()
    {
        System.Windows.Forms.SendKeys.SendWait("^%{c}");
    }

    public void CopyItemDetail()
    {
        System.Windows.Forms.SendKeys.SendWait("^{c}");
    }

    public void CutLastWhisperToClipboard()
    {
        System.Windows.Forms.SendKeys.SendWait("^" + GetChatKey());
        System.Windows.Forms.SendKeys.SendWait("+{HOME}^{X}");
    }

    private static string GetChatKey()
    {
        return _serviceProvider.GetRequiredService<HotKeyService>().ChatKey;
    }

    public void StartMouseWheelCapture()
    {
        Agora.Library.Shared.Interop.Mouse.Hook.Start();
    }

    public void StopMouseWheelCapture()
    {
        Agora.Library.Shared.Interop.Mouse.Hook.Stop();
    }

    public void CleanPoeSearchBarAndPasteClipboard()
    {
        System.Windows.Forms.SendKeys.SendWait("^{F}{DELETE}");
        PasteClipboard();
    }
}
