using System.Windows;
using Agora.Library.Models.Enums;
using Agora.Library.Services.Interface;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Message service for showing message boxes in the Blazor Hybrid UI.
/// Uses native WPF MessageBox for compatibility.
/// </summary>
public class BlazorMessageService : IMessageAdapterService
{
    public void Show(string message, string caption, MessageStatus status)
    {
        var icon = status switch
        {
            MessageStatus.Information => MessageBoxImage.Information,
            MessageStatus.Warning => MessageBoxImage.Warning,
            MessageStatus.Error => MessageBoxImage.Error,
            MessageStatus.Exclamation => MessageBoxImage.Exclamation,
            _ => MessageBoxImage.None
        };

        Application.Current.Dispatcher.BeginInvoke(() =>
        {
            MessageBox.Show(message, caption, MessageBoxButton.OK, icon);
        });
    }

    public bool ShowResult(string message, string caption, MessageStatus status, bool yesNo = false)
    {
        var icon = status switch
        {
            MessageStatus.Information => MessageBoxImage.Information,
            MessageStatus.Warning => MessageBoxImage.Warning,
            MessageStatus.Error => MessageBoxImage.Error,
            MessageStatus.Exclamation => MessageBoxImage.Exclamation,
            _ => MessageBoxImage.None
        };

        var button = yesNo ? MessageBoxButton.YesNo : MessageBoxButton.OKCancel;

        var result = MessageBoxResult.No;
        Application.Current.Dispatcher.Invoke(() =>
        {
            result = MessageBox.Show(message, caption, button, icon);
        });

        return result == MessageBoxResult.OK || result == MessageBoxResult.Yes;
    }
}
