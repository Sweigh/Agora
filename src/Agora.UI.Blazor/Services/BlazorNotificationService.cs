using Agora.Library.Models.Enums;
using Agora.Library.Services.Interface;
using Hardcodet.Wpf.TaskbarNotification;
using Microsoft.Extensions.DependencyInjection;
using Notification.Wpf;
using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Shapes;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Notification service for showing system tray notifications.
/// Uses Hardcodet.NotifyIcon.Wpf for native Windows notifications.
/// </summary>
public class BlazorNotificationService : INotificationService, IDisposable
{
    // Win32 API to set window as topmost
    [DllImport("user32.dll")]
    private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

    private static readonly IntPtr HWND_TOPMOST = new(-1);
    private const uint SWP_NOACTIVATE = 0x0010;
    private const uint SWP_NOMOVE = 0x0002;
    private const uint SWP_NOSIZE = 0x0001;

    // Notification manager for toast notifications (appears on top)
    private static readonly NotificationManager _notificationManager = new();
    private const int ToastDisplaySeconds = 3;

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

                    // Set up context menu with topmost handling
                    var contextMenu = new ContextMenu();
                    contextMenu.Items.Add(CreateMenuItem("Settings", OpenSettings));
                    contextMenu.Items.Add(CreateMenuItem("Check for Updates", CheckUpdates));
                    contextMenu.Items.Add(new Separator());
                    contextMenu.Items.Add(CreateMenuItem("Exit", ExitApplication));

                    // Ensure context menu appears above taskbar
                    contextMenu.Opened += OnContextMenuOpened;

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

    /// <summary>
    /// Ensure the context menu popup appears above the taskbar.
    /// </summary>
    private void OnContextMenuOpened(object sender, RoutedEventArgs e)
    {
        if (sender is not ContextMenu contextMenu) return;

        // Find the popup that contains the context menu
        var popup = contextMenu.Parent as Popup;
        if (popup?.Child is FrameworkElement element)
        {
            // Get the HwndSource for the popup
            var source = PresentationSource.FromVisual(element) as HwndSource;
            if (source?.Handle != IntPtr.Zero)
            {
                // Set as topmost without activating
                SetWindowPos(source.Handle, HWND_TOPMOST, 0, 0, 0, 0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    private void OpenSettings()
    {
        try
        {
            var nav = _serviceProvider.GetRequiredService<INavigationService>();
            nav.ShowSettingsView();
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

        Application.Current?.Dispatcher.BeginInvoke(() =>
        {
            try
            {
                // Create icon based on notification type
                var iconColor = type switch
                {
                    Notify.Ok => Colors.LimeGreen,
                    Notify.Ko => Colors.Red,
                    Notify.Error => Colors.Orange,
                    _ => Colors.Gray
                };

                // Simple icon using Ellipse
                var iconElement = new Ellipse
                {
                    Width = 16,
                    Height = 16,
                    Fill = new SolidColorBrush(iconColor)
                };

                var content = new NotificationContent
                {
                    Title = title,
                    Message = message,
                    RowsCount = 1,
                    Background = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#FF252525")),
                    Foreground = new SolidColorBrush(Colors.White),
                    Icon = iconElement
                };

                _notificationManager.Show(content,
                    expirationTime: TimeSpan.FromSeconds(ToastDisplaySeconds),
                    ShowXbtn: false);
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
