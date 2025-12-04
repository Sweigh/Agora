using Agora.Library.Models.Enums;
using Agora.Library.Services.Interface;
using Hardcodet.Wpf.TaskbarNotification;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Windows;
using System.Windows.Controls;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Notification service for showing system tray notifications.
/// Uses Hardcodet.NotifyIcon.Wpf for native Windows notifications.
/// </summary>
public class BlazorNotificationService : INotificationService, IDisposable
{
    private TaskbarIcon? _taskbarIcon;
    private readonly IServiceProvider _serviceProvider;
    private bool _initialized;

    public BlazorNotificationService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        // Defer initialization - will be called after app is fully ready
    }

    /// <summary>
    /// Initialize the taskbar icon. Called after app startup is complete.
    /// </summary>
    public void Initialize()
    {
        if (_initialized) return;
        _initialized = true;

        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                try
                {
                    _taskbarIcon = new TaskbarIcon
                    {
                        ToolTipText = "Agora",
                        Visibility = Visibility.Visible
                    };

                    // Set icon from embedded resource
                    try
                    {
                        var iconStream = Application.GetResourceStream(
                            new Uri("pack://application:,,,/Assets/AppIcon.ico"));
                        if (iconStream != null)
                        {
                            _taskbarIcon.Icon = new System.Drawing.Icon(iconStream.Stream);
                        }
                    }
                    catch
                    {
                        // Icon not found, continue without icon
                    }

                    // Set up context menu
                    var contextMenu = new ContextMenu();
                    contextMenu.Items.Add(CreateMenuItem("Settings", OpenSettings));
                    contextMenu.Items.Add(CreateMenuItem("Check for Updates", CheckUpdates));
                    contextMenu.Items.Add(new Separator());
                    contextMenu.Items.Add(CreateMenuItem("Exit", ExitApplication));
                    _taskbarIcon.ContextMenu = contextMenu;

                    // Double-click to show main window
                    _taskbarIcon.TrayMouseDoubleClick += (s, e) => ShowMainWindow();
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"Failed to create TaskbarIcon: {ex}");
                }
            });
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"Failed to initialize notification service: {ex}");
        }
    }

    private MenuItem CreateMenuItem(string header, Action action)
    {
        var item = new MenuItem { Header = header };
        item.Click += (s, e) => action();
        return item;
    }

    private void OpenSettings()
    {
        try
        {
            var nav = _serviceProvider.GetRequiredService<INavigationService>();
            nav.ShowMainView();
            nav.ShowConfigView();
        }
        catch { }
    }

    private void CheckUpdates()
    {
        try
        {
            _ = _serviceProvider.GetRequiredService<IAutoUpdaterService>().CheckUpdate(manualCheck: true);
        }
        catch { }
    }

    private void ExitApplication()
    {
        Application.Current?.Shutdown();
    }

    private void ShowMainWindow()
    {
        try
        {
            _serviceProvider.GetRequiredService<INavigationService>().ShowMainView();
        }
        catch { }
    }

    public void Send(string title, string message, Notify type)
    {
        if (!_initialized) return; // Don't initialize from Send to avoid issues

        var icon = type switch
        {
            Notify.Ok => BalloonIcon.Info,
            Notify.Ko => BalloonIcon.Warning,
            Notify.Error => BalloonIcon.Error,
            _ => BalloonIcon.None
        };

        Application.Current?.Dispatcher.BeginInvoke(() =>
        {
            try
            {
                _taskbarIcon?.ShowBalloonTip(title, message, icon);
            }
            catch { }
        });
    }

    public void Dispose()
    {
        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                _taskbarIcon?.Dispose();
                _taskbarIcon = null;
            });
        }
        catch { }
        GC.SuppressFinalize(this);
    }
}
