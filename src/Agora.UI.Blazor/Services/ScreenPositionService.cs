using System.Windows;
using System.Windows.Media;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Service to convert viewport coordinates to screen coordinates using WPF's PointToScreen.
///
/// IMPORTANT: This service exists to solve two critical issues with popup window positioning:
///
/// 1. STALE JAVASCRIPT COORDINATES:
///    JavaScript's window.screenX/screenY are cached by WebView2 and don't update immediately
///    when the WPF window moves. This caused pinned popups to appear at the PREVIOUS window
///    location after moving the Agora UI. WPF's PointToScreen() always returns fresh coordinates.
///
/// 2. DPI SCALING MISMATCH:
///    - PointToScreen() returns DEVICE PIXELS (physical screen coordinates)
///    - Window.Left/Top expects LOGICAL PIXELS (WPF DIUs - Device Independent Units)
///    - At 100% DPI: they're identical, so (0,0) works fine
///    - At higher DPI (e.g., 150%): device pixels = logical × 1.5
///
///    Without DPI conversion, the pinned popup position error grows proportionally with
///    distance from screen origin (0,0). The further from top-left corner, the bigger the offset.
///
///    Solution: Use PresentationSource.CompositionTarget.TransformFromDevice to convert
///    device pixels back to logical pixels before assigning to Window.Left/Top.
///
/// DO NOT use JavaScript's window.screenX/screenY for positioning WPF windows!
/// DO NOT assign PointToScreen() results directly to Window.Left/Top without DPI conversion!
/// </summary>
public class ScreenPositionService
{
    private MainWindow? _mainWindow;

    /// <summary>
    /// Set the MainWindow reference for coordinate conversion.
    /// Must be called after the MainWindow is initialized.
    /// </summary>
    public void SetMainWindow(MainWindow mainWindow)
    {
        _mainWindow = mainWindow;
    }

    /// <summary>
    /// Convert viewport coordinates to screen coordinates suitable for WPF Window.Left/Top.
    /// Handles DPI scaling: PointToScreen returns device pixels, but Window.Left/Top expect logical pixels.
    /// </summary>
    /// <param name="viewportX">X coordinate relative to the WebView content (CSS/logical pixels)</param>
    /// <param name="viewportY">Y coordinate relative to the WebView content (CSS/logical pixels)</param>
    /// <returns>Logical pixel coordinates for WPF Window positioning</returns>
    public Point GetScreenPosition(double viewportX, double viewportY)
    {
        if (_mainWindow == null)
            return new Point(viewportX, viewportY);

        return _mainWindow.Dispatcher.Invoke(() =>
        {
            const double borderOffset = 1.0;

            // Get the MainWindow's top-left corner in device pixels (physical screen coordinates)
            var windowOriginDevice = _mainWindow.PointToScreen(new Point(0, 0));

            // Convert from device pixels to logical pixels (WPF units)
            // This is necessary because Window.Left/Top expect logical pixels, not device pixels
            var source = PresentationSource.FromVisual(_mainWindow);
            if (source?.CompositionTarget != null)
            {
                // TransformFromDevice converts device pixels -> logical pixels
                var transformFromDevice = source.CompositionTarget.TransformFromDevice;
                var windowOriginLogical = transformFromDevice.Transform(windowOriginDevice);

                // Add the border offset and viewport coordinates (all in logical pixels)
                return new Point(
                    windowOriginLogical.X + borderOffset + viewportX,
                    windowOriginLogical.Y + borderOffset + viewportY
                );
            }

            // Fallback if we can't get DPI info (shouldn't happen)
            return new Point(
                windowOriginDevice.X + borderOffset + viewportX,
                windowOriginDevice.Y + borderOffset + viewportY
            );
        });
    }
}
