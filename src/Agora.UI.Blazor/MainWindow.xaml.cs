using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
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
        ApplyDisplaySettings();
    }

    private void ApplyDisplaySettings()
    {
        var config = _dataManager?.Config?.Options;
        if (config != null)
        {
            SetWindowOpacity(config.Opacity);
            SetUIScale(config.Scale);
        }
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
    /// Show the window and bring to foreground
    /// </summary>
    public void ShowAndActivate()
    {
        Show();
        Activate();
        Topmost = true;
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
    /// Set window opacity (50-100 maps to 0.5-1.0)
    /// </summary>
    public void SetWindowOpacity(double opacityPercent)
    {
        // Clamp to valid range
        opacityPercent = Math.Clamp(opacityPercent, 50.0, 100.0);
        Opacity = opacityPercent / 100.0;
    }

    /// <summary>
    /// Set UI scale using a layout transform on the content
    /// </summary>
    public void SetUIScale(double scale)
    {
        // Clamp to valid range
        scale = Math.Clamp(scale, 0.5, 2.0);

        // Apply scale transform to the BlazorWebView content
        BlazorWebView.LayoutTransform = new ScaleTransform(scale, scale);

        // Adjust window size based on scale (base size is 460x600)
        Width = 460 * scale;
        Height = 600 * scale;
    }
}
