using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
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

    public MainWindow()
    {
        InitializeComponent();

        // Set up services for BlazorWebView
        BlazorWebView.Services = App.ServiceProvider;

        // Set MainWindow reference for screen position calculations
        var screenPositionService = App.ServiceProvider.GetService<ScreenPositionService>();
        screenPositionService?.SetMainWindow(this);

        // Subscribe to WebView2 initialization to set up message handler
        BlazorWebView.BlazorWebViewInitialized += BlazorWebView_Initialized;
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
}
