using System;
using System.Collections.Generic;
using System.Linq;
using System.Windows;
using Agora.Library.Services;
using Agora.Library.ViewModels.Main;

namespace Agora.UI.Blazor.Services;

/// <summary>
/// Service to manage popup visibility state across components.
/// Supports hover-to-show and click-to-pin behavior.
/// Hover popup uses a WPF window that can extend beyond the main Agora window.
/// When pinned, opens a separate WPF window that can be moved across the desktop.
/// Multiple pinned windows can be open simultaneously.
/// </summary>
public class ItemPopupService : IDisposable
{
    private readonly System.Timers.Timer _hideTimer;
    private readonly ScreenPositionService _screenPositionService;
    private readonly DataManagerService _dataManager;
    private const int HideDelayMs = 100;

    // Hover popup window (single instance, reused)
    private ItemHoverWindow? _hoverWindow;

    // Track all open pinned windows so they can be cleaned up on dispose
    private readonly List<ItemPopupWindow> _pinnedWindows = new();

    public event Action? OnChange;

    public ListItemViewModel? CurrentItem { get; private set; }
    public bool IsVisible { get; private set; }

    // Viewport coords (stored for pinning)
    public double PositionX { get; private set; }
    public double PositionY { get; private set; }

    public ItemPopupService(ScreenPositionService screenPositionService, DataManagerService dataManager)
    {
        _screenPositionService = screenPositionService;
        _dataManager = dataManager;
        _hideTimer = new System.Timers.Timer(HideDelayMs);
        _hideTimer.AutoReset = false;
        _hideTimer.Elapsed += OnHideTimerElapsed;
    }

    /// <summary>
    /// Get the normalized opacity from config (0.0-1.0 range, min 0.05).
    /// </summary>
    private double GetNormalizedOpacity()
    {
        var opacityPercent = _dataManager?.Config?.Options?.Opacity ?? 100;
        return Math.Clamp(opacityPercent / 100.0, 0.05, 1.0);
    }


    /// <summary>
    /// Show the popup for the given item at the specified position.
    /// Uses a WPF window that can extend beyond the main Agora window bounds.
    /// </summary>
    /// <param name="item">The item to display</param>
    /// <param name="x">Viewport X coordinate</param>
    /// <param name="y">Viewport Y coordinate</param>
    public void ShowPopup(ListItemViewModel item, double x, double y)
    {
        CancelHideTimer();
        CurrentItem = item;
        PositionX = x;
        PositionY = y;
        IsVisible = true;

        // Show WPF hover window
        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                // Create hover window if needed
                if (_hoverWindow == null)
                {
                    _hoverWindow = new ItemHoverWindow();
                    _hoverWindow.MouseEnteredPopup += OnHoverWindowMouseEnter;
                    _hoverWindow.MouseLeftPopup += OnHoverWindowMouseLeave;
                }

                // Update content
                _hoverWindow.SetItem(item);

                // Get screen coordinates (handles DPI scaling)
                // JS returns: x = right of button, y = bottom of button
                var screenPos = _screenPositionService.GetScreenPosition(x, y);

                // Show window first to get actual dimensions
                _hoverWindow.Show();

                // Position so bottom-left of popup aligns with cursor (right of button, popup above)
                _hoverWindow.Left = screenPos.X;
                _hoverWindow.Top = screenPos.Y - _hoverWindow.ActualHeight;

                // Don't apply opacity to popups - keeps text fully readable
                // The main window opacity setting only affects the main Blazor UI
                _hoverWindow.FadeIn();
            });
        }
        catch
        {
            // If window creation fails, ignore
        }

        NotifyChange();
    }

    private void OnHoverWindowMouseEnter()
    {
        CancelHide();
    }

    private void OnHoverWindowMouseLeave()
    {
        RequestHide();
    }

    /// <summary>
    /// Pin the currently visible popup by opening a separate WPF window.
    /// The window can be moved freely across the desktop.
    /// Multiple windows can be pinned simultaneously, but not for the same item.
    /// </summary>
    public void PinPopup()
    {
        if (CurrentItem == null) return;

        // Capture the item reference and viewport position
        var itemToShow = CurrentItem;
        var viewportX = PositionX;
        var viewportY = PositionY;

        // Hide the hover popup while pinning
        CancelHideTimer();
        IsVisible = false;
        HideHoverWindow();
        NotifyChange();

        // Open a new WPF popup window at the current position
        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                // Check if this item already has a pinned window
                var existingWindow = _pinnedWindows.FirstOrDefault(w => w.Item == itemToShow);
                if (existingWindow != null)
                {
                    // Bring existing window to front instead of creating duplicate
                    existingWindow.Activate();
                    return;
                }

                // Create a new window for this pinned item
                var pinnedWindow = new ItemPopupWindow();

                // Set the item data on the window
                pinnedWindow.SetItem(itemToShow);

                // IMPORTANT: Use ScreenPositionService for accurate coordinates.
                // DO NOT use JavaScript's window.screenX/screenY (WebView2 caches these, causing stale positions).
                // The service also handles DPI scaling (PointToScreen returns device pixels, Window.Left/Top need logical pixels).
                // See ScreenPositionService.cs and CLAUDE.md "Pinned Popup Window Positioning" for full details.
                var screenPos = _screenPositionService.GetScreenPosition(viewportX, viewportY);

                // Show window first to get actual dimensions
                pinnedWindow.Show();

                // Position so bottom-left of popup aligns with cursor (right of button, popup above)
                pinnedWindow.Left = screenPos.X;
                pinnedWindow.Top = screenPos.Y - pinnedWindow.ActualHeight;

                // Don't apply opacity to popups - keeps text fully readable
                // The main window opacity setting only affects the main Blazor UI

                // Track the window for cleanup
                _pinnedWindows.Add(pinnedWindow);

                // Remove from tracking when closed
                pinnedWindow.Closed += (s, e) =>
                {
                    _pinnedWindows.Remove(pinnedWindow);
                };
            });
        }
        catch
        {
            // If window creation fails, just ignore - hover will work again on next hover
        }
    }

    /// <summary>
    /// Request to hide the hover popup with a delay (for grace period when mouse moves between elements).
    /// </summary>
    public void RequestHide()
    {
        StartHideTimer();
    }

    /// <summary>
    /// Cancel any pending hide request (e.g., when mouse enters popup).
    /// </summary>
    public void CancelHide()
    {
        CancelHideTimer();
    }

    /// <summary>
    /// Immediately hide the hover popup.
    /// Pinned windows are independent and must be closed via their own X button.
    /// </summary>
    public void ForceHide()
    {
        CancelHideTimer();
        IsVisible = false;
        CurrentItem = null;
        HideHoverWindow();
        NotifyChange();
    }

    /// <summary>
    /// Check if the popup is currently showing the specified item.
    /// </summary>
    public bool IsShowingItem(ListItemViewModel? item)
    {
        return IsVisible && CurrentItem != null && item != null && CurrentItem == item;
    }

    private void StartHideTimer()
    {
        _hideTimer.Stop();
        _hideTimer.Start();
    }

    private void CancelHideTimer()
    {
        _hideTimer.Stop();
    }

    private void OnHideTimerElapsed(object? sender, System.Timers.ElapsedEventArgs e)
    {
        IsVisible = false;
        CurrentItem = null;
        HideHoverWindow();
        NotifyChange();
    }

    /// <summary>
    /// Hide the WPF hover window with fade-out animation.
    /// </summary>
    private void HideHoverWindow()
    {
        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                if (_hoverWindow != null && _hoverWindow.IsVisible)
                {
                    _hoverWindow.FadeOut(() =>
                    {
                        Application.Current?.Dispatcher.Invoke(() =>
                        {
                            _hoverWindow?.Hide();
                        });
                    });
                }
            });
        }
        catch
        {
            // Ignore errors during hide
        }
    }

    private void NotifyChange()
    {
        OnChange?.Invoke();
    }

    public void Dispose()
    {
        _hideTimer.Stop();
        _hideTimer.Dispose();

        // Close hover window and all pinned windows
        try
        {
            Application.Current?.Dispatcher.Invoke(() =>
            {
                // Clean up hover window
                if (_hoverWindow != null)
                {
                    _hoverWindow.MouseEnteredPopup -= OnHoverWindowMouseEnter;
                    _hoverWindow.MouseLeftPopup -= OnHoverWindowMouseLeave;
                    _hoverWindow.ForceClose();
                    _hoverWindow = null;
                }

                // Clean up pinned windows
                foreach (var window in _pinnedWindows.ToArray())
                {
                    window.ForceClose();
                }
                _pinnedWindows.Clear();
            });
        }
        catch
        {
            // Ignore disposal errors
        }
    }
}
