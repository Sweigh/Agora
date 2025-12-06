using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using Agora.Library.Services;
using Agora.UI.Blazor.Services;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Web.WebView2.Core;

namespace Agora.UI.Blazor;

/// <summary>
/// Main window hosting the BlazorWebView
/// </summary>
public partial class MainWindow : Window
{
    // Win32 API for reliable window dragging
    [DllImport("user32.dll")]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll")]
    private static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    // Win32 API for showing window without stealing focus
    [DllImport("user32.dll")]
    private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

    private static readonly IntPtr HWND_TOPMOST = new(-1);
    private const uint SWP_NOACTIVATE = 0x0010;
    private const uint SWP_NOMOVE = 0x0002;
    private const uint SWP_NOSIZE = 0x0001;
    private const uint SWP_SHOWWINDOW = 0x0040;

    private const uint WM_NCLBUTTONDOWN = 0xA1;
    private const uint HT_CAPTION = 0x2;

    private readonly DataManagerService? _dataManager;
    private DispatcherTimer? _savePositionTimer;

    public MainWindow()
    {
        InitializeComponent();

        // Set up services for BlazorWebView
        BlazorWebView.Services = App.ServiceProvider;

        // Get DataManagerService for config persistence
        _dataManager = App.ServiceProvider.GetService<DataManagerService>();

        // Set MainWindow reference for screen position calculations
        var screenPositionService = App.ServiceProvider.GetService<ScreenPositionService>();
        screenPositionService?.SetMainWindow(this);

        // Subscribe to WebView2 initialization to set up message handler
        BlazorWebView.BlazorWebViewInitialized += BlazorWebView_Initialized;

        // Subscribe to window events for position persistence
        Loaded += MainWindow_Loaded;
        LocationChanged += MainWindow_LocationChanged;
    }

    private void MainWindow_Loaded(object sender, RoutedEventArgs e)
    {
        RestoreWindowPosition();
    }

    private void RestoreWindowPosition()
    {
        var config = _dataManager?.Config?.Options;
        if (config?.WindowLeft.HasValue == true && config?.WindowTop.HasValue == true)
        {
            double left = config.WindowLeft.Value;
            double top = config.WindowTop.Value;

            if (IsPositionOnScreen(left, top))
            {
                SetPosition(left, top);
            }
        }
    }

    private bool IsPositionOnScreen(double left, double top)
    {
        // Check if position is within virtual screen bounds (covers all monitors)
        return left >= SystemParameters.VirtualScreenLeft &&
               top >= SystemParameters.VirtualScreenTop &&
               left < SystemParameters.VirtualScreenLeft + SystemParameters.VirtualScreenWidth - 50 &&
               top < SystemParameters.VirtualScreenTop + SystemParameters.VirtualScreenHeight - 50;
    }

    private void MainWindow_LocationChanged(object? sender, EventArgs e)
    {
        // Debounce: restart timer on each move, only save after window stops moving
        _savePositionTimer?.Stop();
        _savePositionTimer = new DispatcherTimer
        {
            Interval = TimeSpan.FromMilliseconds(500)
        };
        _savePositionTimer.Tick += (s, args) =>
        {
            _savePositionTimer.Stop();
            SaveWindowPosition();
        };
        _savePositionTimer.Start();
    }

    private void SaveWindowPosition()
    {
        var config = _dataManager?.Config?.Options;
        if (config != null)
        {
            config.WindowLeft = Left;
            config.WindowTop = Top;
            _dataManager?.SaveConfiguration();
        }
    }

    private void BlazorWebView_Initialized(object? sender, Microsoft.AspNetCore.Components.WebView.BlazorWebViewInitializedEventArgs e)
    {
        // Subscribe to messages from JavaScript (for window drag)
        e.WebView.CoreWebView2.WebMessageReceived += CoreWebView2_WebMessageReceived;
    }

    private void CoreWebView2_WebMessageReceived(object? sender, CoreWebView2WebMessageReceivedEventArgs e)
    {
        try
        {
            var message = e.WebMessageAsJson;
            if (message.Contains("dragWindow"))
            {
                // Use Win32 API for reliable dragging - this works even with async timing
                Dispatcher.Invoke(() =>
                {
                    ReleaseCapture();
                    var hwnd = new WindowInteropHelper(this).Handle;
                    SendMessage(hwnd, WM_NCLBUTTONDOWN, (IntPtr)HT_CAPTION, IntPtr.Zero);
                });
            }
        }
        catch
        {
            // Ignore parse errors
        }
    }

    /// <summary>
    /// Show the window and bring to foreground (use when user explicitly requests the window)
    /// </summary>
    public void ShowAndActivate()
    {
        Show();
        Activate();
        Topmost = true;
    }

    /// <summary>
    /// Show the window without stealing focus from the currently active window.
    /// Used during hotkey lookups so the game client keeps focus for subsequent lookups.
    /// </summary>
    public void ShowWithoutFocus()
    {
        // First make window visible (ShowActivated="False" prevents activation)
        Show();
        Topmost = true;

        // Use Win32 API to ensure window is shown topmost without activation
        var hwnd = new WindowInteropHelper(this).Handle;
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }

    /// <summary>
    /// Hide the window
    /// </summary>
    public void HideWindow()
    {
        Hide();
    }

    /// <summary>
    /// Set window position
    /// </summary>
    public void SetPosition(double left, double top)
    {
        Left = left;
        Top = top;
    }

    /// <summary>
    /// Set window opacity - currently disabled as all approaches break input.
    /// Kept as no-op to avoid crashes from Settings panel calls.
    /// </summary>
    public void SetWindowOpacity(double opacityPercent)
    {
        // Disabled - opacity changes not supported currently
    }

    /// <summary>
    /// Set UI scale - currently disabled as all approaches break input.
    /// Kept as no-op to avoid crashes from Settings panel calls.
    /// </summary>
    public void SetUIScale(double scale)
    {
        // Disabled - content scaling breaks BlazorWebView input
        // See CLAUDE.md for details on why ZoomFactor, LayoutTransform, and CSS transforms all fail
    }
}
