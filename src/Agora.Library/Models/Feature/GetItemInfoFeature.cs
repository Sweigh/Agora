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
        if (poeApi.IsCooldownEnabled)
        {
            if (Shortcut.Fonction is Strings.Feature.run)
            {
                ServiceProvider.GetRequiredService<INavigationService>().ShowMainView();
            }
            return;
        }
        var inputService = ServiceProvider.GetRequiredService<ISendInputService>();
        var dm = ServiceProvider.GetRequiredService<DataManagerService>();
        var isEnglish = dm.Config.Options.Language is 0;
        if (isEnglish)
        {
            inputService.CopyItemDetailAdvanced();
        }
        else
        {
            inputService.CopyItemDetail();
        }

        try
        {
            var clipService = ServiceProvider.GetRequiredService<ClipboardService>();
            if (!clipService.ContainsAnyTextData())
            {
                return;
            }
            bool openWikiOnly = Shortcut.Fonction is Strings.Feature.wiki;
            bool openNinjaOnly = Shortcut.Fonction is Strings.Feature.ninja;
            bool openCoeOnly = Shortcut.Fonction is Strings.Feature.coe;
            bool openMainWindow = !openWikiOnly && !openNinjaOnly && !openCoeOnly;

            vm.StopWatch.Restart();
            // Use fire-and-forget cancellation to prevent UI thread deadlock
            // Don't block - background tasks will handle their own cancellation
            vm.TaskManager.CancelPreviousTasksFireAndForget();

            // Immediate visual feedback - clear old results before parsing new item
            if (openMainWindow && vm.Result != null)
            {
                vm.Result.QuickList?.Clear();
                vm.Result.DetailList?.Clear();
                vm.Result.IsSearching = true;
                vm.Result.HasSearched = false;
            }

            vm.InitViewModels();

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
            if (clipText is not null && clipText.Length > 0)
            {
                vm.RunMainUpdaterTask(clipText, openMainWindow);
            }

            if (openWikiOnly)
            {
                var poeWiki = new PoeWiki(dm, vm.Item);
                vm.OpenUrlTask(poeWiki.Link, UrlType.PoeWiki);
            }
            if (openNinjaOnly)
            {
                vm.OpenUrlTask(vm.Ninja.GetFullUrl(), UrlType.Ninja);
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
                return;
            }
        }
        catch (Exception) // do not re-throw exception
        {
        }
    }
}
