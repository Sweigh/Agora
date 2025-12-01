using System;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Services;

/// <summary>
/// Service for detecting which Path of Exile game (PoE1 or PoE2) is running and/or focused.
/// </summary>
public sealed class GameDetectionService
{
    private const string PoeClass = "POEWindowClass";
    private const string Poe1Caption = "Path of Exile";
    private const string Poe2Caption = "Path of Exile 2";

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
    /// Call this before checking any properties.
    /// </summary>
    public void RefreshState()
    {
#if Windows
        Poe1Handle = Native.FindWindow(PoeClass, Poe1Caption);
        Poe2Handle = Native.FindWindow(PoeClass, Poe2Caption);
        var foreground = Native.GetForegroundWindow();

        IsPoe1Running = Poe1Handle.ToInt64() > 0;
        IsPoe2Running = Poe2Handle.ToInt64() > 0;
        IsPoe1Focused = IsPoe1Running && foreground.Equals(Poe1Handle);
        IsPoe2Focused = IsPoe2Running && foreground.Equals(Poe2Handle);
        FocusedPoeHandle = IsPoe1Focused ? Poe1Handle : (IsPoe2Focused ? Poe2Handle : IntPtr.Zero);
#endif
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
