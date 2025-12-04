using System;
using System.Collections.Generic;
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
            }

            // Auto-update game data during splash screen (parallel if both configured)
            if (pathStatus.HasAnyValidPath)
            {
                UpdateGameDataDuringSplash(dm, nav);
            }

            // MainWindow need to be instantiated
            nav.InstantiateMainView();

            // Skip StartView - no longer needed (English only, game auto-detected)

            if (dm.Config.Options.CheckFilters)
            {
                _serviceProvider.GetRequiredService<DataUpdaterService>().Update();
            }
            if (dm.Config.Options.CheckUpdates)
            {
                _serviceProvider.GetRequiredService<IAutoUpdaterService>().CheckUpdate();
            }
            _ = dm.LoadNinjaStateAsync();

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
                nav.CloseSplashView();
            }
        }
        catch (Exception ex)
        {
            var message = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            message.Show("Failed to launch Agora :\n" + ex.Message, Resources.Resources.Main187_Fatalerror, MessageStatus.Exclamation);
            _serviceProvider.GetRequiredService<INavigationService>().ShutDownAgora();
        }
    }

    /// <summary>
    /// Updates game data during splash screen. Runs PoE1 and PoE2 updates in parallel if both paths are configured.
    /// </summary>
    private void UpdateGameDataDuringSplash(DataManagerService dm, INavigationService nav)
    {
        try
        {
            var versionService = _serviceProvider.GetRequiredService<DataVersionService>();
            var updateTasks = new List<Task<(bool Success, string Message)>>();

            bool hasPoe1 = dm.HasPoe1PathConfigured();
            bool hasPoe2 = dm.HasPoe2PathConfigured();

            nav.UpdateSplashStatus("Synchronizing item data...");

            // Build update tasks for configured paths
            if (hasPoe1)
            {
                updateTasks.Add(Task.Run(() => versionService.UpdateDataAsync(isPoe2: false, dm.Config.Options.Poe1InstallPath)));
            }

            if (hasPoe2)
            {
                updateTasks.Add(Task.Run(() => versionService.UpdateDataAsync(isPoe2: true, dm.Config.Options.Poe2InstallPath)));
            }

            // Run updates in parallel and wait for all to complete
            // Use WaitForTaskWithPump to keep UI responsive during wait
            if (updateTasks.Count > 0)
            {
                nav.WaitForTaskWithPump(Task.WhenAll(updateTasks));
            }

            // Reinitialize data after updates
            nav.UpdateSplashStatus("Initializing price check engine...");
            dm.TryInit();
        }
        catch (Exception)
        {
            // Silently handle errors - don't block startup on update failure
            // Data will use whatever was previously available
        }
    }

    // Not used for now
    public void DelegateToUi(Action action) => UiThreadContext.Send(_ => action(), null);
    public void DelegateToUiASync(Action action) => UiThreadContext.Post(_ => action(), null);
}
