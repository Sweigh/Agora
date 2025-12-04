using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using Agora.Library.Models.Enums;
using Microsoft.Web.WebView2.Core;

namespace Agora.UI.Blazor;

/// <summary>
/// Path configuration window for first-run or when paths are invalid.
/// Shown as a blocking modal dialog.
/// </summary>
public partial class PathConfigWindow : Window
{
    // Win32 API for reliable window dragging
    [DllImport("user32.dll")]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll")]
    private static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    private const uint WM_NCLBUTTONDOWN = 0xA1;
    private const uint HT_CAPTION = 0x2;

    /// <summary>
    /// The mode in which the path config dialog was opened.
    /// </summary>
    public PathConfigMode Mode { get; }

    /// <summary>
    /// Optional message to display (e.g., "PoE2 detected but no path configured").
    /// </summary>
    public string? Message { get; }

    /// <summary>
    /// Creates a new PathConfigWindow.
    /// </summary>
    /// <param name="mode">The mode determining dialog behavior.</param>
    /// <param name="message">Optional message to display.</param>
    public PathConfigWindow(PathConfigMode mode = PathConfigMode.FirstRun, string? message = null)
    {
        Mode = mode;
        Message = message;

        InitializeComponent();

        // Set up services for BlazorWebView
        BlazorWebView.Services = App.ServiceProvider;

        // Subscribe to WebView2 initialization to set up message handler
        BlazorWebView.BlazorWebViewInitialized += BlazorWebView_Initialized;
    }

    private void BlazorWebView_Initialized(object? sender, Microsoft.AspNetCore.Components.WebView.BlazorWebViewInitializedEventArgs e)
    {
        // Subscribe to messages from JavaScript (for window drag/close)
        e.WebView.CoreWebView2.WebMessageReceived += CoreWebView2_WebMessageReceived;
    }

    private void CoreWebView2_WebMessageReceived(object? sender, CoreWebView2WebMessageReceivedEventArgs e)
    {
        try
        {
            var message = e.TryGetWebMessageAsString();
            switch (message)
            {
                case "close":
                    Dispatcher.Invoke(() =>
                    {
                        DialogResult = true;
                        Close();
                    });
                    break;
                case "cancel":
                    Dispatcher.Invoke(() =>
                    {
                        DialogResult = false;
                        Close();
                    });
                    break;
                case "startDrag":
                    // Use Win32 API for reliable dragging
                    Dispatcher.Invoke(() =>
                    {
                        ReleaseCapture();
                        var hwnd = new WindowInteropHelper(this).Handle;
                        SendMessage(hwnd, WM_NCLBUTTONDOWN, (IntPtr)HT_CAPTION, IntPtr.Zero);
                    });
                    break;
            }
        }
        catch
        {
            // Ignore parse errors
        }
    }
}
