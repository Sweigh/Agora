using Microsoft.Extensions.DependencyInjection;
using System;
using System.Globalization;
using Agora.Library.Models.Enums;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.Shared.Interop;

namespace Agora.Library.Services;

/// <summary>Service containing all hotkeys registering management.</summary>
public sealed class HotKeyService
{
    private static IServiceProvider _serviceProvider;
    //private readonly DataManager _dm;
    private const int SHIFTHOTKEYID = 10001;

    //TODO remove static != DI
    private static System.Timers.Timer _registerTimer;
    private static nint _hookHwnd;
    private static bool _isAllHotKeysRegistered = false;
    private static bool _firstHotkeyRegistering = true;
    private static bool _capturingMouse = false;
    private static bool _configViewOpened = false;
    private static string _chatKey = string.Empty;
    private static bool _pathPromptShownThisSession = false;

    internal int ShiftHotkeyId { get { return SHIFTHOTKEYID; } }

    public string ChatKey { get { return _chatKey; } }

    public HotKeyService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        //_dm = _serviceProvider.GetRequiredService<DataManager>();

        _hookHwnd = _serviceProvider.GetRequiredService<IHookService>().Hwnd;

        // If the SynchronizingObject property is null, the handler runs on a thread pool thread.
        _registerTimer?.Stop();
        _registerTimer = new(100);
        _registerTimer.Elapsed += AutoRegisterHotkey_Tick;
        _registerTimer.Start();
    }

    internal Action hotkeyHandler = new(() =>
    {
        // Use GameDetectionService for auto-detection of PoE1/PoE2
        var gameDetection = _serviceProvider.GetRequiredService<GameDetectionService>();
        gameDetection.RefreshState();
        var isPoeFocused = gameDetection.IsAnyPoeFocused();

        // Handle game switching: detect based on what's RUNNING (not just focused)
        // This allows switching even when Agora window is in foreground
        if (gameDetection.IsAnyPoeRunning())
        {
            var dm2 = _serviceProvider.GetRequiredService<DataManagerService>();
            int detectedGame = gameDetection.DetectActiveGame(dm2.GetDefaultGameFromPaths() == 1);
            bool currentIsPoe2 = Strings.GetIsPoe2();
            bool detectedIsPoe2 = detectedGame == 1;

            // Check if detected game has a valid path configured (only prompt once per session)
            if (!_pathPromptShownThisSession)
            {
                var pathValidator = _serviceProvider.GetRequiredService<PathValidationService>();
                bool needsPathConfig = false;

                if (detectedIsPoe2 && !dm2.HasPoe2PathConfigured())
                {
                    // PoE2 is running but no valid path configured
                    var validation = pathValidator.ValidatePoe2Path(dm2.Config.Options.Poe2InstallPath);
                    needsPathConfig = !validation.IsValid;
                }
                else if (!detectedIsPoe2 && !dm2.HasPoe1PathConfigured())
                {
                    // PoE1 is running but no valid path configured
                    var validation = pathValidator.ValidatePoe1Path(dm2.Config.Options.Poe1InstallPath);
                    needsPathConfig = !validation.IsValid;
                }

                if (needsPathConfig)
                {
                    _pathPromptShownThisSession = true;
                    var nav = _serviceProvider.GetRequiredService<INavigationService>();
                    string gameName = detectedIsPoe2 ? "Path of Exile 2" : "Path of Exile";

                    // Show path config dialog (non-blocking to avoid interrupting game)
                    nav.ShowPathConfigView(PathConfigMode.GameDetected,
                        $"{gameName} detected but installation path not configured.");

                    // Reinitialize after dialog closes
                    dm2.TryInit();
                }
            }

            if (currentIsPoe2 != detectedIsPoe2)
            {
                // Game switched! Update Strings and Config.Options.GameVersion, then reinitialize data
                // Note: This only updates in memory, not saved to disk - allows automatic switching
                Strings.SetGameVersion(detectedIsPoe2);
                dm2.Config.Options.GameVersion = detectedGame;
                dm2.TryInit();
                // Fire event for tooltip and UI updates after data is reinitialized
                dm2.SwitchActiveLeague(detectedIsPoe2);
            }
        }

        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        if (!_capturingMouse && isPoeFocused && dm.Config.Options.CtrlWheel)
        {
            _serviceProvider.GetRequiredService<ISendInputService>().StartMouseWheelCapture();
            _capturingMouse = true;
        }
        if (_capturingMouse && !isPoeFocused)
        {
            _serviceProvider.GetRequiredService<ISendInputService>().StopMouseWheelCapture();
            _capturingMouse = false;
        }

        if (Native.FindWindow(null, Strings.WindowName.Config).ToInt32() is not 0)
        {
            if (!_configViewOpened)
            {
                RemoveRegisterHotKey(true);
                _configViewOpened = true;
            }
            return;
        }
        if (_configViewOpened)
        {
            _configViewOpened = false;
        }

        if (_firstHotkeyRegistering || !_isAllHotKeysRegistered && (isPoeFocused || IsAgoraWindowOpened()))
        {
            InstallRegisterHotKey();
            return;
        }

        if (_isAllHotKeysRegistered && !isPoeFocused && !IsAgoraWindowOpened())
        {
            RemoveRegisterHotKey(false);
        }

        if (dm.Config.Options.Autopaste)
        {
            _serviceProvider.GetRequiredService<ClipboardService>().SendWhisperMessage(null);
        }
    });
    /*
    internal static void Initialize(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _hookHwnd = _serviceProvider.GetRequiredService<IHookService>().Hwnd;

        // If the SynchronizingObject property is null, the handler runs on a thread pool thread.
        _registerTimer?.Stop();
        _registerTimer = new(100);
        _registerTimer.Elapsed += AutoRegisterHotkey_Tick;
        _registerTimer.Start();
    }
    */
    private void AutoRegisterHotkey_Tick(object sender, EventArgs e)
    {
        _serviceProvider.GetRequiredService<INavigationService>().DelegateActionToUiThread(hotkeyHandler);
    }

    internal void EnableHotkeys() => InstallRegisterHotKey();

    internal static void InstallRegisterHotKey()
    {
        _isAllHotKeysRegistered = true;
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        for (int i = 0; i < dm.Config.Shortcuts.Length; i++)
        {
            var shortcut = dm.Config.Shortcuts[i];
            var isValidShortcut = shortcut.Keycode > 0;
            if (!isValidShortcut)
            {
                continue;
            }
            string fonction = shortcut.Fonction.ToLowerInvariant();
            var isRegisterable = _firstHotkeyRegistering || Strings.Feature.Unregisterable.Contains(fonction);
            if (!isRegisterable)
            {
                continue;
            }
            if (fonction is Strings.Feature.chatkey)
            {
                var cultureEn = new CultureInfo("en-US");
                var kc = _serviceProvider.GetRequiredService<System.ComponentModel.TypeConverter>();
                _chatKey = "{" + kc.ConvertToString(null, cultureEn, shortcut.Keycode).ToUpper() + "}";
                continue;
            }
            // Note: "close" hotkey is always registered. CloseFeature.Launch() handles
            // the pass-through to PoE when no Agora window is open.
            if (shortcut.Enable)
            {
                Native.RegisterHotKey(_hookHwnd, SHIFTHOTKEYID + i, Convert.ToUInt32(shortcut.Modifier), (uint)Math.Abs(shortcut.Keycode));
            }
        }
        _firstHotkeyRegistering = false;
    }

    internal void DisableHotkeys() => RemoveRegisterHotKey(true);

    internal static void RemoveRegisterHotKey(bool reInit)
    {
        _isAllHotKeysRegistered = false;
        if (reInit)
        {
            _firstHotkeyRegistering = true;
        }
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        for (int i = 0; i < dm.Config.Shortcuts.Length; i++)
        {
            var shortcut = dm.Config.Shortcuts[i];
            var isValidShortcut = shortcut.Keycode > 0;
            if (!isValidShortcut)
            {
                continue;
            }
            string fonction = shortcut.Fonction.ToLowerInvariant();
            if (shortcut.Enable && (reInit || Strings.Feature.Unregisterable.Contains(fonction)))
            {
                if (fonction is Strings.Feature.close && IsAgoraWindowOpened())
                {
                    continue;
                }
                Native.UnregisterHotKey(_hookHwnd, SHIFTHOTKEYID + i);
            }
        }
    }

    private static bool IsAgoraWindowOpened()
    {
        if (_serviceProvider.GetRequiredService<INavigationService>().IsVisibleMainView())
        {
            return true;
        }

        foreach (var win in Strings.WindowName.AgoraWindowList)
        {
            nint findHwnd = Native.FindWindow(null, win);
            if (findHwnd.ToInt32() > 0)
            {
                return true;
            }
        }
        return false;
    }
}
