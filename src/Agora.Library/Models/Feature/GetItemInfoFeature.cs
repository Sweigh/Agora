using Microsoft.Extensions.DependencyInjection;
using System;
using System.Runtime.InteropServices;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;
using Agora.Library.Services;
using Agora.Library.Shared;
using Agora.Library.ViewModels.Main;
using Agora.Library.Models.Enums;

namespace Agora.Library.Models.Feature;

internal sealed class GetItemInfoFeature(IServiceProvider service, ConfigShortcut shortcut) : BaseFeature(service, shortcut)
{
    internal override void Launch()
    {
        var vm = ServiceProvider.GetRequiredService<MainViewModel>();
        var poeApi = ServiceProvider.GetRequiredService<PoeApiService>();
        var dm = ServiceProvider.GetRequiredService<DataManagerService>();

        // Determine window behavior early
        bool openWikiOnly = Shortcut.Fonction is Strings.Feature.wiki;
        bool openNinjaOnly = Shortcut.Fonction is Strings.Feature.ninja;
        bool openCoeOnly = Shortcut.Fonction is Strings.Feature.coe;
        bool mapCheckOnly = Shortcut.Fonction is Strings.Feature.mapcheck;
        // For mapcheck mode, don't show window until we confirm it's a map/waystone
        bool openMainWindow = !openWikiOnly && !openNinjaOnly && !openCoeOnly && !mapCheckOnly;

        // Handle cooldown - just show existing window if on cooldown
        if (poeApi.IsCooldownEnabled)
        {
            if (Shortcut.Fonction is Strings.Feature.run)
            {
                ServiceProvider.GetRequiredService<INavigationService>().ShowMainView();
            }
            return;
        }

        vm.StopWatch.Restart();

        // === PHASE 1: CLIPBOARD OPERATIONS ===
        // MUST happen BEFORE showing window so PoE retains focus to receive the copy command
        var inputService = ServiceProvider.GetRequiredService<ISendInputService>();
        var isEnglish = dm.Config.Options.Language is 0;

        try
        {
            // Send key to copy item from PoE (SendKeys.SendWait blocks here)
            // This must happen while PoE has focus
            if (isEnglish)
            {
                inputService.CopyItemDetailAdvanced();
            }
            else
            {
                inputService.CopyItemDetail();
            }

            var clipService = ServiceProvider.GetRequiredService<ClipboardService>();
            if (!clipService.ContainsAnyTextData())
            {
                return;
            }

            string clipText = clipService.GetClipboard(true);
            if (!isEnglish) // Handle item name/type in non-english, not translated anymore in advanced desc.
            {
                inputService.CopyItemDetailAdvanced();
                if (clipService.ContainsAnyTextData())
                {
                    string clipTextAdvanced = clipService.GetClipboard(true);
                    var firstIdx = clipText.IdxOf(Strings.ItemInfoDelimiterCRLF);
                    var secondIdx = clipTextAdvanced.IdxOf(Strings.ItemInfoDelimiterCRLF);
                    clipText = string.Concat(clipText.AsSpan(0, firstIdx), clipTextAdvanced.AsSpan(secondIdx, clipTextAdvanced.Length - secondIdx));
                }
            }

            // === PHASE 2: IMMEDIATE VISUAL FEEDBACK ===
            // Fire-and-forget cancel previous tasks (non-blocking)
            vm.TaskManager.CancelPreviousTasksFireAndForget();

            // For mapcheck mode, hide the window if it's already visible
            // We'll only show it later if the item turns out to be a map/waystone
            var navService = ServiceProvider.GetRequiredService<INavigationService>();
            if (mapCheckOnly && navService.IsVisibleMainView())
            {
                navService.CloseMainView();
            }

            // Set loading state BEFORE InitViewModels to prevent blank flash
            // When Form.Clear() empties ItemName, the skeleton shows immediately instead of blank
            if (vm.Result != null)
            {
                vm.Result.IsLoadingItem = true;
                vm.Result.LoadingMessage = "Parsing item...";
            }

            // Initialize fresh ViewModels - needed for all modes (wiki/ninja/coe need Item parsed)
            vm.InitViewModels();
            vm.IsMapCheckMode = mapCheckOnly;

            if (openMainWindow)
            {
                // SHOW WINDOW with skeleton UI (loading state already set above)
                ServiceProvider.GetRequiredService<INavigationService>().ShowMainView();
            }

            // === PHASE 3: BACKGROUND PROCESSING ===
            if (clipText is not null && clipText.Length > 0)
            {
                vm.RunMainUpdaterTask(clipText, openMainWindow, mapCheckOnly);
            }
            else
            {
                // No valid clip text - clear loading state
                if (vm.Result != null)
                {
                    vm.Result.IsLoadingItem = false;
                    vm.Result.LoadingMessage = string.Empty;
                }
            }

            // Handle wiki/ninja/coe shortcuts - use lambdas so URL is computed after item is parsed
            if (openWikiOnly)
            {
                vm.OpenUrlTask(() => new PoeWiki(dm, vm.Item).Link, UrlType.PoeWiki);
            }
            if (openNinjaOnly)
            {
                vm.OpenUrlTask(() => vm.Ninja.GetFullUrl(), UrlType.Ninja);
            }
            if (openCoeOnly)
            {
                var coe = new CoE(clipText);
                vm.OpenUrlTask(coe.Link, UrlType.CraftOfExile);
            }
        }
        catch (COMException ex) // for now : do not re-throw exception
        {
            if (ex.Message.Contain("0x800401D0")) // CLIPBRD_E_CANT_OPEN
            {
                if (vm.Result != null)
                {
                    vm.Result.IsLoadingItem = false;
                    vm.Result.LoadingMessage = "Clipboard busy";
                }
                return;
            }
        }
        catch (Exception) // do not re-throw exception
        {
            if (vm.Result != null)
            {
                vm.Result.IsLoadingItem = false;
                vm.Result.LoadingMessage = string.Empty;
            }
        }
    }
}
