using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Models.Enums;
using Agora.Library.Services.Interface;

namespace Agora.Library.Services;

/// <summary>Main service used to launch Agora application.</summary>
/// <remarks>Initialize all services.</remarks>
public sealed class AgoraService
{
    private static IServiceProvider _serviceProvider;

    // public members
    public static SynchronizationContext UiThreadContext { get; } = SynchronizationContext.Current;
    public nint MainHwnd { get; set; }

    // constructor
    public AgoraService(IServiceProvider serviceProvider, string args)
    {
        _serviceProvider = serviceProvider;
        try
        {
            var dm = _serviceProvider.GetRequiredService<DataManagerService>();
            var nav = _serviceProvider.GetRequiredService<INavigationService>();
            var pathValidator = _serviceProvider.GetRequiredService<PathValidationService>();

            // Validate configured paths on disk (not just check if configured)
            var pathStatus = pathValidator.GetStartupPathStatus(
                dm.Config.Options.Poe1InstallPath,
                dm.Config.Options.Poe2InstallPath);

            // Show path config if needed (first run OR invalid paths)
            if (pathStatus.RequiresConfiguration)
            {
                var mode = pathStatus.HasAnyPath
                    ? PathConfigMode.InvalidPath
                    : PathConfigMode.FirstRun;

                // Show path configuration dialog (blocking)
                nav.ShowPathConfigView(mode);

                // After dialog closes, reinitialize config with new paths
                dm.TryInit();

                // Re-validate after dialog
                pathStatus = pathValidator.GetStartupPathStatus(
                    dm.Config.Options.Poe1InstallPath,
                    dm.Config.Options.Poe2InstallPath);
            }

            // Show splash for data update if we have valid paths
            if (pathStatus.HasAnyValidPath)
            {
                nav.ShowSplashView();
                nav.UpdateSplashStatus("Starting Agora...");
            }

            // Auto-update game data during splash screen (parallel if both configured)
            DataUpdateResult dataUpdateResult = null;
            if (pathStatus.HasAnyValidPath)
            {
                dataUpdateResult = UpdateGameDataDuringSplash(dm, nav);
            }

            // MainWindow need to be instantiated
            if (pathStatus.HasAnyValidPath)
            {
                nav.UpdateSplashStatus("Loading main interface...");
            }
            nav.InstantiateMainView();

            // Skip StartView - no longer needed (English only, game auto-detected)

            if (dm.Config.Options.CheckFilters)
            {
                if (pathStatus.HasAnyValidPath)
                {
                    nav.UpdateSplashStatus("Refreshing trade filters...");
                }
                _serviceProvider.GetRequiredService<DataUpdaterService>().Update();
            }
            if (dm.Config.Options.CheckUpdates)
            {
                _serviceProvider.GetRequiredService<IAutoUpdaterService>().CheckUpdate();
            }
            _ = dm.LoadNinjaStateAsync();

            if (pathStatus.HasAnyValidPath)
            {
                nav.UpdateSplashStatus("Registering hotkeys...");
            }
            _serviceProvider.GetRequiredService<HotKeyService>();
            _serviceProvider.GetRequiredService<ClipboardService>();

            // Automatically register or update the custom protocol handler in the registry
            _serviceProvider.GetRequiredService<IProtocolRegisterService>().RegisterOrUpdateProtocol();

            // Starts pipe server.
            _serviceProvider.GetRequiredService<IProtocolHandlerService>().StartListening();

            // If a protocol URL was passed on first launch, handle it now
            if (!string.IsNullOrEmpty(args))
            {
                _serviceProvider.GetRequiredService<IProtocolHandlerService>().HandleUrl(args);
            }

            // Close splash screen if it was shown
            if (pathStatus.HasAnyValidPath)
            {
                nav.UpdateSplashStatus("Ready!");
                nav.CloseSplashView();
            }

            // Send consolidated notification about all startup updates (after splash closes)
            SendDataUpdateNotification(dataUpdateResult, dm.Config.Options.CheckFilters);
        }
        catch (Exception ex)
        {
            var message = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            message.Show("Failed to launch Agora :\n" + ex.Message, Resources.Resources.Main187_Fatalerror, MessageStatus.Exclamation);
            _serviceProvider.GetRequiredService<INavigationService>().ShutDownAgora();
        }
    }

    /// <summary>
    /// Result of game data update operation.
    /// </summary>
    private record DataUpdateResult(
        List<string> SkippedGames,      // Games skipped because client is running
        List<string> FailedGames,       // Games where update failed
        List<string> SuccessfulGames,   // Games successfully updated
        bool HadException);

    /// <summary>
    /// Updates game data during splash screen. Runs PoE1 and PoE2 updates in parallel if both paths are configured.
    /// Only regenerates data when local data version doesn't match installed game version.
    /// </summary>
    private DataUpdateResult UpdateGameDataDuringSplash(DataManagerService dm, INavigationService nav)
    {
        var skippedGames = new List<string>();
        var failedGames = new List<string>();
        var successfulGames = new List<string>();

        try
        {
            var versionService = _serviceProvider.GetRequiredService<DataVersionService>();
            var updateTasks = new List<Task<(bool Success, string Message)>>();
            var taskLabels = new List<string>(); // Track which task is which for logging

            bool hasPoe1 = dm.HasPoe1PathConfigured();
            bool hasPoe2 = dm.HasPoe2PathConfigured();

            DebugLogger.WriteLine($"[DataUpdate] hasPoe1={hasPoe1}, hasPoe2={hasPoe2}");
            DebugLogger.WriteLine($"[DataUpdate] Poe1Path={dm.Config.Options.Poe1InstallPath}");
            DebugLogger.WriteLine($"[DataUpdate] Poe2Path={dm.Config.Options.Poe2InstallPath}");

            nav.UpdateSplashStatus("Checking game data versions...");

            // Build update tasks only for games that need updating AND are not running
            if (hasPoe1)
            {
                var poe1Running = IsGameRunning(isPoe2: false);
                DebugLogger.WriteLine($"[DataUpdate] PoE1 running={poe1Running}");

                if (poe1Running)
                {
                    var needsUpdate = !versionService.IsDataUpToDate(isPoe2: false, dm.Config.Options.Poe1InstallPath);
                    if (needsUpdate)
                    {
                        skippedGames.Add("PoE1");
                        DebugLogger.WriteLine("[DataUpdate] PoE1 skipped - game client is running (files locked)");
                    }
                }
                else
                {
                    var needsUpdate = !versionService.IsDataUpToDate(isPoe2: false, dm.Config.Options.Poe1InstallPath);
                    DebugLogger.WriteLine($"[DataUpdate] PoE1 needsUpdate={needsUpdate}");

                    if (needsUpdate)
                    {
                        nav.UpdateSplashStatus("Synchronizing PoE1 item data...");
                        updateTasks.Add(Task.Run(() => versionService.UpdateDataAsync(isPoe2: false, dm.Config.Options.Poe1InstallPath)));
                        taskLabels.Add("PoE1");
                    }
                }
            }

            if (hasPoe2)
            {
                var poe2Running = IsGameRunning(isPoe2: true);
                DebugLogger.WriteLine($"[DataUpdate] PoE2 running={poe2Running}");

                if (poe2Running)
                {
                    var needsUpdate = !versionService.IsDataUpToDate(isPoe2: true, dm.Config.Options.Poe2InstallPath);
                    if (needsUpdate)
                    {
                        skippedGames.Add("PoE2");
                        DebugLogger.WriteLine("[DataUpdate] PoE2 skipped - game client is running (files locked)");
                    }
                }
                else
                {
                    var needsUpdate = !versionService.IsDataUpToDate(isPoe2: true, dm.Config.Options.Poe2InstallPath);
                    DebugLogger.WriteLine($"[DataUpdate] PoE2 needsUpdate={needsUpdate}");

                    if (needsUpdate)
                    {
                        nav.UpdateSplashStatus("Synchronizing PoE2 item data...");
                        updateTasks.Add(Task.Run(() => versionService.UpdateDataAsync(isPoe2: true, dm.Config.Options.Poe2InstallPath)));
                        taskLabels.Add("PoE2");
                    }
                }
            }

            // Run updates in parallel and wait for all to complete
            // Use WaitForTaskWithPump to keep UI responsive during wait
            if (updateTasks.Count > 0)
            {
                // Show which games are being updated
                var gamesUpdating = string.Join(" & ", taskLabels);
                nav.UpdateSplashStatus($"Generating {gamesUpdating} item database...");
                nav.WaitForTaskWithPump(Task.WhenAll(updateTasks));

                // Log results after completion and track success/failure
                for (int i = 0; i < updateTasks.Count; i++)
                {
                    var result = updateTasks[i].Result;
                    var label = taskLabels[i];
                    DebugLogger.WriteLine($"[DataUpdate] {label}: Success={result.Success}, Message={result.Message}");

                    if (result.Success)
                    {
                        successfulGames.Add(label);
                    }
                    else
                    {
                        failedGames.Add(label);
                    }
                }
            }
            else
            {
                nav.UpdateSplashStatus("Verifying item data...");
                DebugLogger.WriteLine("[DataUpdate] No updates needed - all data is up to date");
            }

            // Reinitialize data after updates
            nav.UpdateSplashStatus("Loading item databases...");
            dm.TryInit();

            return new DataUpdateResult(skippedGames, failedGames, successfulGames, HadException: false);
        }
        catch (Exception ex)
        {
            // Log the error for diagnosis, but don't block startup
            DebugLogger.WriteLine($"[DataUpdate] Exception: {ex.Message}");
            DebugLogger.WriteLine($"[DataUpdate] StackTrace: {ex.StackTrace}");
            // Data will use whatever was previously available
            return new DataUpdateResult(skippedGames, failedGames, successfulGames, HadException: true);
        }
    }

    /// <summary>
    /// Sends a consolidated notification about all startup update status.
    /// Shows info about API data updates, skipped, failed, and successful game data updates.
    /// </summary>
    /// <param name="result">Game data update result (can be null)</param>
    /// <param name="apiDataUpdated">True if league/filter data was refreshed from API</param>
    private void SendDataUpdateNotification(DataUpdateResult result, bool apiDataUpdated)
    {
        DebugLogger.WriteLine($"[Notification] SendDataUpdateNotification called: apiDataUpdated={apiDataUpdated}");
        DebugLogger.WriteLine($"[Notification] result is null: {result == null}");

        // Check if there's anything to report
        bool hasSkipped = result?.SkippedGames.Count > 0;
        bool hasFailed = result?.FailedGames.Count > 0;
        bool hasSuccess = result?.SuccessfulGames.Count > 0;
        bool hadException = result?.HadException == true;

        DebugLogger.WriteLine($"[Notification] hasSkipped={hasSkipped}, hasFailed={hasFailed}, hasSuccess={hasSuccess}, hadException={hadException}");

        if (!apiDataUpdated && !hasSkipped && !hasFailed && !hasSuccess && !hadException)
        {
            // Nothing noteworthy happened (all data was up to date)
            DebugLogger.WriteLine("[Notification] Early return - nothing to report");
            return;
        }

        try
        {
            var notification = _serviceProvider.GetRequiredService<INotificationService>();
            var nav = _serviceProvider.GetRequiredService<INavigationService>();

            // Build the message
            var messageParts = new List<string>();
            Notify notifyType = Notify.Ok;

            // API data update (leagues, filters, currency from GGG servers)
            if (apiDataUpdated)
            {
                messageParts.Add("League and filter data updated");
            }

            // Game content updates (item data from game files)
            if (hasSuccess)
            {
                messageParts.Add($"Game data updated: {string.Join(", ", result.SuccessfulGames)}");
            }

            if (hasSkipped)
            {
                messageParts.Add($"Skipped (game running): {string.Join(", ", result.SkippedGames)}");
                notifyType = Notify.Error; // Warning level
            }

            if (hasFailed)
            {
                messageParts.Add($"Failed: {string.Join(", ", result.FailedGames)}");
                notifyType = Notify.Ko; // Error level
            }

            if (hadException)
            {
                messageParts.Add("An error occurred during update");
                notifyType = Notify.Ko;
            }

            string title = notifyType == Notify.Ok ? "Agora : Startup Complete" : "Agora : Startup Notice";
            string message = string.Join("\n", messageParts);

            DebugLogger.WriteLine($"[Notification] Sending: title='{title}', message='{message}', type={notifyType}");

            // Use DelegateActionToUiThread to ensure notification shows on UI thread
            nav.DelegateActionToUiThread(() =>
            {
                DebugLogger.WriteLine("[Notification] DelegateActionToUiThread executing");
                notification.Send(title, message, notifyType);
                DebugLogger.WriteLine("[Notification] notification.Send completed");
            });
        }
        catch (Exception ex)
        {
            DebugLogger.WriteLine($"[Notification] Failed to send data update notification: {ex.Message}");
        }
    }

    /// <summary>
    /// Checks if a game client is currently running.
    /// </summary>
    /// <param name="isPoe2">True to check for PoE2, false for PoE1</param>
    /// <returns>True if the game process is running</returns>
    private bool IsGameRunning(bool isPoe2)
    {
        try
        {
            var dm = _serviceProvider.GetRequiredService<DataManagerService>();
            var targetInstallPath = isPoe2
                ? dm.Config.Options.Poe2InstallPath
                : dm.Config.Options.Poe1InstallPath;

            if (string.IsNullOrWhiteSpace(targetInstallPath))
                return false;

            // All possible process names (shared between PoE1 and PoE2 Steam versions)
            var processNames = new[] {
                "PathOfExile",
                "PathOfExile2",
                "PathOfExileSteam",
                "PathOfExile_x64Steam",
                "PathOfExile_x64",
                "PathOfExileD3D11"
            };

            foreach (var name in processNames)
            {
                var processes = Process.GetProcessesByName(name);
                foreach (var process in processes)
                {
                    try
                    {
                        var processPath = process.MainModule?.FileName;
                        if (processPath != null)
                        {
                            var processDir = Path.GetDirectoryName(processPath);
                            if (string.Equals(processDir, targetInstallPath, StringComparison.OrdinalIgnoreCase))
                            {
                                return true;
                            }
                        }
                    }
                    catch
                    {
                        // Access denied or process exited - continue checking others
                    }
                    finally
                    {
                        process.Dispose();
                    }
                }
            }
            return false;
        }
        catch
        {
            return false; // Assume not running if we can't check
        }
    }

    // Not used for now
    public void DelegateToUi(Action action) => UiThreadContext.Send(_ => action(), null);
    public void DelegateToUiASync(Action action) => UiThreadContext.Post(_ => action(), null);
}
