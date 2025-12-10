using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Threading;
using Agora.Library.Services;
using Agora.Library.ViewModels.Main;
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

    // Win32 constants for resize hit testing
    private const int WM_NCHITTEST = 0x0084;
    private const int HTLEFT = 10;
    private const int HTRIGHT = 11;
    private const int HTTOP = 12;
    private const int HTTOPLEFT = 13;
    private const int HTTOPRIGHT = 14;
    private const int HTBOTTOM = 15;
    private const int HTBOTTOMLEFT = 16;
    private const int HTBOTTOMRIGHT = 17;
    private const int HTCLIENT = 1;

    private const int RESIZE_BORDER = 10; // Pixels for resize grip area
    private const double DEFAULT_MAP_CHECK_HEIGHT = 350; // Default fallback for map check mode

    private readonly DataManagerService? _dataManager;
    private readonly MainViewModel? _mainViewModel;
    private DispatcherTimer? _savePositionTimer;
    private double _originalHeight = 700; // Default height from XAML

    public MainWindow()
    {
        InitializeComponent();

        // Set up services for BlazorWebView
        BlazorWebView.Services = App.ServiceProvider;

        // Get DataManagerService for config persistence
        _dataManager = App.ServiceProvider.GetService<DataManagerService>();

        // Get MainViewModel to listen for map check mode changes
        _mainViewModel = App.ServiceProvider.GetService<MainViewModel>();
        if (_mainViewModel != null)
        {
            _mainViewModel.PropertyChanged += MainViewModel_PropertyChanged;
        }

        // Set MainWindow reference for screen position calculations
        var screenPositionService = App.ServiceProvider.GetService<ScreenPositionService>();
        screenPositionService?.SetMainWindow(this);

        // Subscribe to WebView2 initialization to set up message handler
        BlazorWebView.BlazorWebViewInitialized += BlazorWebView_Initialized;

        // Subscribe to window events for position persistence
        Loaded += MainWindow_Loaded;
        LocationChanged += MainWindow_LocationChanged;

        // Hook into window messages for resize support
        SourceInitialized += MainWindow_SourceInitialized;
    }

    private void MainViewModel_PropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainViewModel.IsMapCheckMode))
        {
            Dispatcher.BeginInvoke(() =>
            {
                if (_mainViewModel?.IsMapCheckMode == true)
                {
                    // Entering map check mode - save current height
                    // Actual resize happens from JS measurement after ModsTab renders
                    if (Height > 250)
                    {
                        _originalHeight = Height;
                    }
                }
                else
                {
                    // Exiting map check mode - restore to configured size from settings
                    // This ensures proper restoration even if _originalHeight got corrupted
                    var config = _dataManager?.Config?.Options;
                    if (config != null && config.WindowHeight > 0)
                    {
                        // Use configured size from Display settings
                        Width = Math.Clamp(config.WindowWidth, 400, 1200);
                        Height = Math.Clamp(config.WindowHeight, 400, 1000);
                        _originalHeight = Height;
                    }
                    else
                    {
                        // Fallback to saved original height
                        Height = _originalHeight;
                    }
                }
            });
        }
    }

    private void MainWindow_SourceInitialized(object? sender, EventArgs e)
    {
        var hwndSource = HwndSource.FromHwnd(new WindowInteropHelper(this).Handle);
        hwndSource?.AddHook(WndProc);
    }

    private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (msg == WM_NCHITTEST)
        {
            handled = true;
            var result = GetHitTestResult(lParam);
            return new IntPtr(result);
        }
        return IntPtr.Zero;
    }

    private int GetHitTestResult(IntPtr lParam)
    {
        // Get mouse position in screen coordinates
        int x = (short)(lParam.ToInt32() & 0xFFFF);
        int y = (short)((lParam.ToInt32() >> 16) & 0xFFFF);

        // Convert to window coordinates
        var point = PointFromScreen(new Point(x, y));

        // Check resize borders
        bool left = point.X < RESIZE_BORDER;
        bool right = point.X > ActualWidth - RESIZE_BORDER;
        bool top = point.Y < RESIZE_BORDER;
        bool bottom = point.Y > ActualHeight - RESIZE_BORDER;

        if (top && left) return HTTOPLEFT;
        if (top && right) return HTTOPRIGHT;
        if (bottom && left) return HTBOTTOMLEFT;
        if (bottom && right) return HTBOTTOMRIGHT;
        if (left) return HTLEFT;
        if (right) return HTRIGHT;
        if (top) return HTTOP;
        if (bottom) return HTBOTTOM;

        return HTCLIENT;
    }

    private void MainWindow_Loaded(object sender, RoutedEventArgs e)
    {
        RestoreWindowPosition();
    }

    private void RestoreWindowPosition()
    {
        var config = _dataManager?.Config?.Options;
        if (config == null) return;

        // Restore window size from config
        if (config.WindowWidth > 0 && config.WindowHeight > 0)
        {
            SetWindowSize(config.WindowWidth, config.WindowHeight);
        }

        // Restore window opacity from config
        if (config.Opacity > 0)
        {
            SetWindowOpacity(config.Opacity);
        }

        // Restore window position from config
        if (config.WindowLeft.HasValue && config.WindowTop.HasValue)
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

        // Set WebView2 background to transparent after a delay (setting immediately can crash)
        // This allows CSS rgba() backgrounds to show through to the desktop
        Dispatcher.BeginInvoke(System.Windows.Threading.DispatcherPriority.Loaded, () =>
        {
            try
            {
                BlazorWebView.WebView.DefaultBackgroundColor = System.Drawing.Color.Transparent;

                // Apply saved opacity to CSS when WebView2 is ready
                var opacity = _dataManager?.Config?.Options?.Opacity ?? 100;
                if (opacity < 100)
                {
                    BlazorWebView.WebView.CoreWebView2?.ExecuteScriptAsync(
                        $"window.setWindowOpacity && window.setWindowOpacity({opacity})");
                }
            }
            catch
            {
                // If transparent background fails, fall back to matching theme color
                try
                {
                    BlazorWebView.WebView.DefaultBackgroundColor = System.Drawing.Color.FromArgb(255, 12, 12, 12);
                }
                catch { }
            }
        });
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
            else if (message.Contains("resizeWindow"))
            {
                // Parse height from JSON: {"type":"resizeWindow","height":123}
                var match = System.Text.RegularExpressions.Regex.Match(message, @"""height""\s*:\s*(\d+(?:\.\d+)?)");
                if (match.Success && double.TryParse(match.Groups[1].Value, out double height))
                {
                    Dispatcher.Invoke(() =>
                    {
                        // Store original height before resizing (only once)
                        if (Height > 400) // Don't store if already in compact mode
                        {
                            _originalHeight = Height;
                        }
                        // Resize to fit content, respecting min/max height bounds
                        Height = Math.Clamp(height, 200, SystemParameters.WorkArea.Height * 0.85);
                    });
                }
            }
            else if (message.Contains("restoreWindowSize"))
            {
                Dispatcher.Invoke(() =>
                {
                    Height = _originalHeight;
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
    /// Set window opacity from config value (0-100 percentage).
    /// Uses dual approach: WPF Window.Opacity for edges/border, CSS variable for WebView2 content.
    /// WebView2 uses its own compositor, so Window.Opacity alone doesn't affect content backgrounds.
    /// CSS minimum is 55% to prevent click-through issues with transparent WebView2 backgrounds.
    /// </summary>
    public void SetWindowOpacity(double opacityPercent)
    {
        Dispatcher.BeginInvoke(() =>
        {
            // WPF window opacity (affects edges/border) - minimum 5%
            var normalizedOpacity = Math.Clamp(opacityPercent / 100.0, 0.05, 1.0);
            Opacity = normalizedOpacity;

            // CSS opacity for WebView2 content backgrounds (minimum 55% enforced in JS)
            try
            {
                BlazorWebView.WebView?.CoreWebView2?.ExecuteScriptAsync(
                    $"window.setWindowOpacity && window.setWindowOpacity({opacityPercent})");
            }
            catch
            {
                // Ignore if WebView not ready yet
            }
        });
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

    /// <summary>
    /// Set window size with clamping to valid bounds
    /// </summary>
    public void SetWindowSize(double width, double height)
    {
        Dispatcher.BeginInvoke(() =>
        {
            // Clamp to reasonable bounds (matching slider min/max)
            width = Math.Clamp(width, 400, 1200);
            height = Math.Clamp(height, 400, 1000);

            Width = width;
            Height = height;

            // Update the original height tracking for map check mode restore
            _originalHeight = height;
        });
    }

    /// <summary>
    /// Set map check mode window height (for live preview from settings)
    /// </summary>
    public void SetMapCheckWindowHeight(double height)
    {
        Dispatcher.BeginInvoke(() =>
        {
            height = Math.Clamp(height, 200, 600);
            // Only apply immediately if currently in map check mode
            if (_mainViewModel?.IsMapCheckMode == true)
            {
                Height = height;
            }
        });
    }
}
