using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Text;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Services;

/// <summary>
/// Service for detecting which Path of Exile game (PoE1 or PoE2) is running and/or focused.
/// </summary>
public sealed class GameDetectionService
{
    private const string PoeClass = "POEWindowClass";
    // PoE2 title starts with "Path of Exile 2", PoE1 starts with "Path of Exile" (may include league name)
    private const string Poe2TitlePrefix = "Path of Exile 2";
    private const string Poe1TitlePrefix = "Path of Exile";

    /// <summary>Last diagnostic message from RefreshState for debugging.</summary>
    public string LastDiagnostic { get; private set; } = "Not initialized";

    /// <summary>True if PoE1 window is found.</summary>
    public bool IsPoe1Running { get; private set; }

    /// <summary>True if PoE2 window is found.</summary>
    public bool IsPoe2Running { get; private set; }

    /// <summary>True if PoE1 window is the foreground window.</summary>
    public bool IsPoe1Focused { get; private set; }

    /// <summary>True if PoE2 window is the foreground window.</summary>
    public bool IsPoe2Focused { get; private set; }

    /// <summary>Handle of the focused PoE window, or IntPtr.Zero if none.</summary>
    public nint FocusedPoeHandle { get; private set; }

    /// <summary>Handle of PoE1 window, or IntPtr.Zero if not running.</summary>
    public nint Poe1Handle { get; private set; }

    /// <summary>Handle of PoE2 window, or IntPtr.Zero if not running.</summary>
    public nint Poe2Handle { get; private set; }

    /// <summary>
    /// Refreshes the state by checking for PoE windows.
    /// Uses window enumeration to find windows with partial title matching.
    /// Call this before checking any properties.
    /// </summary>
    public void RefreshState()
    {
        // Use both compile-time and runtime check for Windows
        if (!System.Runtime.InteropServices.RuntimeInformation.IsOSPlatform(
            System.Runtime.InteropServices.OSPlatform.Windows))
        {
            LastDiagnostic = "Not Windows platform";
            return;
        }

#if Windows
        RefreshStateWindows();
#else
        // Fallback: try to run Windows code even if compile-time constant wasn't set
        // This handles cases where DefineConstants might not have been set correctly
        try
        {
            RefreshStateWindows();
        }
        catch (Exception ex)
        {
            LastDiagnostic = $"Windows code failed: {ex.Message}";
        }
#endif
    }

    private void RefreshStateWindows()
    {
        var diagnosticLines = new List<string>();
        diagnosticLines.Add($"RefreshState called at {DateTime.Now:HH:mm:ss.fff}");

        // Reset state
        Poe1Handle = IntPtr.Zero;
        Poe2Handle = IntPtr.Zero;
        IsPoe1Running = false;
        IsPoe2Running = false;
        IsPoe1Focused = false;
        IsPoe2Focused = false;
        FocusedPoeHandle = IntPtr.Zero;

        var foreground = Native.GetForegroundWindow();
        var classNameBuffer = new StringBuilder(256);
        var titleBuffer = new StringBuilder(256);
        int poeWindowsFound = 0;

        // Enumerate all windows to find PoE windows
        Native.EnumWindows((hWnd, lParam) =>
        {
            // Get window class name
            if (Native.GetClassName(hWnd, classNameBuffer, classNameBuffer.Capacity) > 0)
            {
                var className = classNameBuffer.ToString();
                if (className == PoeClass)
                {
                    poeWindowsFound++;
                    // Get window title
                    if (Native.GetWindowText(hWnd, titleBuffer, titleBuffer.Capacity) > 0)
                    {
                        var title = titleBuffer.ToString();
                        diagnosticLines.Add($"Found POE window: '{title}'");

                        // Check if it's PoE2 (must check first - "Path of Exile 2" starts with "Path of Exile")
                        if (title.StartsWith(Poe2TitlePrefix, StringComparison.OrdinalIgnoreCase))
                        {
                            Poe2Handle = hWnd;
                            IsPoe2Running = true;
                            if (foreground.Equals(hWnd))
                            {
                                IsPoe2Focused = true;
                                FocusedPoeHandle = hWnd;
                            }
                            diagnosticLines.Add($"  -> Identified as PoE2, Focused={IsPoe2Focused}");
                        }
                        // Check if it's PoE1 (title starts with "Path of Exile" but NOT "Path of Exile 2")
                        else if (title.StartsWith(Poe1TitlePrefix, StringComparison.OrdinalIgnoreCase))
                        {
                            Poe1Handle = hWnd;
                            IsPoe1Running = true;
                            if (foreground.Equals(hWnd))
                            {
                                IsPoe1Focused = true;
                                FocusedPoeHandle = hWnd;
                            }
                            diagnosticLines.Add($"  -> Identified as PoE1, Focused={IsPoe1Focused}");
                        }
                        else
                        {
                            diagnosticLines.Add($"  -> Title didn't match PoE1 or PoE2 prefix");
                        }
                    }
                    else
                    {
                        diagnosticLines.Add($"Found POE window but GetWindowText failed");
                    }
                }
            }
            return true; // Continue enumeration
        }, IntPtr.Zero);

        diagnosticLines.Add($"Total POE class windows found: {poeWindowsFound}");
        diagnosticLines.Add($"Result: PoE1Running={IsPoe1Running}, PoE2Running={IsPoe2Running}");

        LastDiagnostic = string.Join("\n", diagnosticLines);
        Debug.WriteLine(LastDiagnostic);
    }

    /// <summary>
    /// Returns true if any PoE game (1 or 2) is currently focused.
    /// </summary>
    public bool IsAnyPoeFocused() => IsPoe1Focused || IsPoe2Focused;

    /// <summary>
    /// Returns true if any PoE game (1 or 2) is currently running.
    /// </summary>
    public bool IsAnyPoeRunning() => IsPoe1Running || IsPoe2Running;

    /// <summary>
    /// Detects which game version should be active based on current state.
    /// Priority: focused game > running game > fallback
    /// </summary>
    /// <param name="fallbackIsPoe2">Default value if neither game is running.</param>
    /// <returns>0 for PoE1, 1 for PoE2</returns>
    public int DetectActiveGame(bool fallbackIsPoe2 = false)
    {
        // Priority 1: If a game is focused, use that one
        if (IsPoe1Focused)
            return 0;
        if (IsPoe2Focused)
            return 1;

        // Priority 2: If only one game is running, use that one
        if (IsPoe1Running && !IsPoe2Running)
            return 0;
        if (IsPoe2Running && !IsPoe1Running)
            return 1;

        // Priority 3: If both running (or neither), use fallback
        return fallbackIsPoe2 ? 1 : 0;
    }

    /// <summary>
    /// Gets the window handle for the detected active game.
    /// </summary>
    /// <returns>Window handle, or IntPtr.Zero if no game detected.</returns>
    public nint GetActiveGameHandle()
    {
        if (IsPoe1Focused)
            return Poe1Handle;
        if (IsPoe2Focused)
            return Poe2Handle;
        if (IsPoe1Running)
            return Poe1Handle;
        if (IsPoe2Running)
            return Poe2Handle;
        return IntPtr.Zero;
    }
}
