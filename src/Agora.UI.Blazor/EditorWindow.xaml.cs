using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using Microsoft.Web.WebView2.Core;

namespace Agora.UI.Blazor;

/// <summary>
/// Editor window hosting the Blazor Mod Manager UI
/// </summary>
public partial class EditorWindow : Window
{
    // Win32 API for reliable window dragging
    [DllImport("user32.dll")]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll")]
    private static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    private const uint WM_NCLBUTTONDOWN = 0xA1;
    private const uint HT_CAPTION = 0x2;

    public EditorWindow()
    {
        InitializeComponent();

        // Set up services for BlazorWebView
        BlazorWebView.Services = App.ServiceProvider;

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
                // Use Win32 API for reliable dragging
                Dispatcher.Invoke(() =>
                {
                    ReleaseCapture();
                    var hwnd = new WindowInteropHelper(this).Handle;
                    SendMessage(hwnd, WM_NCLBUTTONDOWN, (IntPtr)HT_CAPTION, IntPtr.Zero);
                });
            }
            else if (message.Contains("closeWindow"))
            {
                // Close the editor window
                Dispatcher.Invoke(() => Close());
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
    }
}
