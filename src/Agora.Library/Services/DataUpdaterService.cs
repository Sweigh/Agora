using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.Net.Http;
using System.Linq;
using System.Text;
using Agora.Library.Models.Serializable;
using Agora.Library.ViewModels.Config;
using System.IO;
using Agora.Library.Models.Enums;
using Agora.Library.Shared;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Services.Interface;

namespace Agora.Library.Services;

/// <summary>Service used to update all JSON local data files used by Agora.</summary>
/// <remarks>Retrieve source data from Agora Github repository and GGG server.</remarks>
public sealed class DataUpdaterService
{
    private static IServiceProvider _serviceProvider;
    private static string ErrorMsg { get; set; } = string.Empty;

    public DataUpdaterService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
    }
    
    internal Task Update(ConfigViewModel cfgVm = null, bool allLanguages = false)
    {
        return Task.Run(() =>
        {
            List<Task> taskList = new();
            Stopwatch stopWatch = new();
            stopWatch.Start();
            TimeSpan ts;

            if (cfgVm is not null)
            {
                cfgVm.General.BtnUpdateEnable = false;
            }

            var dm = _serviceProvider.GetRequiredService<DataManagerService>();
            var cult = cfgVm is null || allLanguages ? string.Empty : " (" + Strings.Culture[cfgVm.General.LanguageIndex] + ")";
            var cultStart = cfgVm is not null ? allLanguages ? 0 : cfgVm.General.LanguageIndex : dm.Config.Options.Language;
            var cultStop = allLanguages ? Strings.Culture.Length : (cfgVm is not null ? cfgVm.General.LanguageIndex : dm.Config.Options.Language) + 1;

            for (int i = cultStart; i < cultStop; i++)
            {
                if (i < 0 || i >= Strings.Culture.Length)
                {
                    continue;
                }
                // Only GGG API downloads - GitHub downloads removed (use local bundled files)
                taskList.Add(LeaguesUpdate(i));
                taskList.Add(FilterDataUpdates(i));
                taskList.Add(CurrencyUpdate(i));
            }
            // GitHub downloads removed: RuleUpdate, BaseUpdate, GemUpdate, DivinationUpdate, DustLevelUpdate
            // All use local bundled files instead

            bool alive;
            bool aborted = false;

            do
            {
                alive = false;
                foreach (Task task in taskList)
                {
                    if (!task.IsFaulted && !task.IsCompleted && !task.IsCanceled && !task.IsCompletedSuccessfully)
                    {
                        alive = true;
                        break;
                    }
                }
                ts = stopWatch.Elapsed;
                if (ts.Minutes >= 1)
                {
                    stopWatch.Stop();
                    aborted = true;
                    alive = false; //break;
                }
            } while (alive);

            if (cfgVm is not null)
            {
                cfgVm.General.BtnUpdateEnable = true;
            }

            bool isNoError = ErrorMsg.Length is 0;
            if (isNoError)
            {
                dm.TryInit();
                cfgVm?.InitLeagueList();
            }
            var title = isNoError ? "Agora : " + (aborted ? Resources.Resources.Main193_DownloadKo : Resources.Resources.Main192_DownloadOk)
            : "Agora : " + Resources.Resources.Main193_DownloadKo;
            var msg = isNoError ? aborted ? Resources.Resources.Main191_FiltersKo : Resources.Resources.Main190_FiltersOk
            : cult + Resources.Resources.Main191_FiltersKo + Strings.LF + ErrorMsg;
            var type = isNoError ? aborted ? Notify.Ko : Notify.Ok : Notify.Ko;
            ErrorMsg = string.Empty;

            var action = new Action(() => { _serviceProvider.GetRequiredService<INotificationService>().Send(title, msg, type); });
            _serviceProvider.GetRequiredService<INavigationService>().DelegateActionToUiThread(action);
        });
    }

    // all private methods

    /// <summary>
    /// Updates filter data from GGG API for a specific game version.
    /// Can be called directly for startup refresh.
    /// </summary>
    /// <param name="idxLang">Language/gateway index</param>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="serviceProvider">Optional service provider (uses static one if not provided)</param>
    internal static Task FilterDataUpdatesAsync(int idxLang, bool isPoe2, IServiceProvider serviceProvider = null)
    {
        var provider = serviceProvider ?? _serviceProvider;
        return FilterDataUpdatesInternal(idxLang, isPoe2, provider);
    }

    private static Task FilterDataUpdates(int idxLang) => FilterDataUpdatesInternal(idxLang, Strings.GetIsPoe2(), _serviceProvider);

    private static Task FilterDataUpdatesInternal(int idxLang, bool isPoe2, IServiceProvider provider)
    {
        return Task.Run(() =>
        {
            string gameVersion = isPoe2 ? "PoE2" : "PoE1";
            string urlStats = Strings.GetUpdateApi(idxLang, isPoe2) + "stats";
            try
            {
                // Write to AppData (flat structure - no Lang subdirectories)
                string appDataPath = DataManagerService.GetAppDataDataPath();
                if (Uri.TryCreate(Strings.GetUpdateApi(idxLang, isPoe2), UriKind.Absolute, out Uri res)) // res not used
                {
                    Thread.Sleep(200);
                    var service = provider.GetRequiredService<NetService>();
                    string sResult = service.SendHTTP(null, urlStats, Client.Update).Result;

                    if (sResult.Length > 0)
                    {
                        if (idxLang == 5) // portuguese
                        {
                            sResult = sResult.Replace("\\u000b", string.Empty); // remove line tabulation
                        }
                        FilterData filterInfo = Json.Deserialize<FilterData>(sResult);
                        if (filterInfo is not null)
                        {
                            if (filterInfo.Result.Length > 0) // needed for files comparison following leagues updates.
                            {
                                for (int i = 0; i < filterInfo.Result.Length; i++)
                                {
                                    filterInfo.Result[i].Entries = [.. filterInfo.Result[i].Entries.OrderBy(x => x.ID)];
                                }
                            }

                            if (!Directory.Exists(appDataPath))
                            {
                                Directory.CreateDirectory(appDataPath);
                            }
                            // Write to correct file based on game version
                            string fileName = Strings.File.GetFiltersFile(isPoe2);
                            string filePath = Path.Combine(appDataPath, fileName);
                            using StreamWriter writer = new(filePath, false, Encoding.UTF8);
                            writer.Write(Json.Serialize<FilterData>(filterInfo));
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                ErrorMsg += ex.InnerException is not HttpRequestException ? Strings.LF + $"[{gameVersion} FilterData Update] Exception with Json writting : " + Common.GetInnerExceptionMessages(ex) + Strings.LF
                    : idxLang != 9 ? Strings.LF + GetPoeServer(idxLang) + $" Server : {gameVersion} FilterData Update" + Strings.LF + urlStats + " : " + Common.GetInnerExceptionMessages(ex) + Strings.LF : string.Empty;
            }
        });
    }

    private static async Task LeaguesUpdate(int idxLang)
    {
        // Update leagues for both PoE1 and PoE2
        await LeaguesUpdateForGame(idxLang, isPoe2: false);
        await LeaguesUpdateForGame(idxLang, isPoe2: true);
    }

    /// <summary>
    /// Updates league data for a specific game version from GGG API.
    /// Can be called directly for startup refresh or through LeaguesUpdate for manual refresh.
    /// </summary>
    /// <param name="idxLang">Language/gateway index</param>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="serviceProvider">Optional service provider (uses static one if not provided)</param>
    internal static Task LeaguesUpdateForGame(int idxLang, bool isPoe2, IServiceProvider serviceProvider = null)
    {
        // Use provided service provider or fall back to static one
        var provider = serviceProvider ?? _serviceProvider;

        return Task.Run(() =>
        {
            string gameVersion = isPoe2 ? "PoE2" : "PoE1";
            string urlLeagues = Strings.GetUpdateApi(idxLang, isPoe2) + "leagues";
            try
            {
                // Write to AppData (flat structure - no Lang subdirectories)
                string appDataPath = DataManagerService.GetAppDataDataPath();
                if (Uri.TryCreate(Strings.GetUpdateApi(idxLang, isPoe2), UriKind.Absolute, out Uri res)) // res not used
                {
                    Thread.Sleep(200);
                    var service = provider.GetRequiredService<NetService>();
                    string sResult = service.SendHTTP(null, urlLeagues, Client.Update).Result;

                    if (sResult.Length > 0)
                    {
                        LeagueData leaguesInfo = Json.Deserialize<LeagueData>(sResult);
                        if (leaguesInfo is not null)
                        {
                            List<LeagueResult> leagueList = new();
                            foreach (var league in leaguesInfo.Result)
                            {
                                var checkPresence = leagueList.Where(x => x.Id == league.Id);
                                if (!checkPresence.Any())
                                {
                                    leagueList.Add(league);
                                }
                            }

                            if (leagueList.Count > 0)
                            {
                                leaguesInfo.Result = [.. leagueList];

                                if (!Directory.Exists(appDataPath))
                                {
                                    Directory.CreateDirectory(appDataPath);
                                }

                                // Write to correct file based on game version
                                string fileName = Strings.File.GetLeaguesFile(isPoe2);
                                string filePath = Path.Combine(appDataPath, fileName);
                                using StreamWriter writer = new(filePath, false, Encoding.UTF8);
                                writer.Write(Json.Serialize<LeagueData>(leaguesInfo));
                            }
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                ErrorMsg += ex.InnerException is not HttpRequestException ? Strings.LF + $"[{gameVersion} Leagues Update] Exception with Json writing : " + Common.GetInnerExceptionMessages(ex) + Strings.LF
                    : idxLang != 9 ? Strings.LF + GetPoeServer(idxLang) + $" Server : {gameVersion} Leagues Update" + Strings.LF + urlLeagues + " : " + Common.GetInnerExceptionMessages(ex) + Strings.LF : string.Empty;
            }
        });
    }

    /// <summary>
    /// Updates currency data from GGG API for a specific game version.
    /// Can be called directly for startup refresh.
    /// </summary>
    /// <param name="idxLang">Language/gateway index</param>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="serviceProvider">Optional service provider (uses static one if not provided)</param>
    internal static Task CurrencyUpdateAsync(int idxLang, bool isPoe2, IServiceProvider serviceProvider = null)
    {
        var provider = serviceProvider ?? _serviceProvider;
        return CurrencyUpdateInternal(idxLang, isPoe2, provider);
    }

    private static Task CurrencyUpdate(int idxLang) => CurrencyUpdateInternal(idxLang, Strings.GetIsPoe2(), _serviceProvider);

    private static Task CurrencyUpdateInternal(int idxLang, bool isPoe2, IServiceProvider provider)
    {
        return Task.Run(() =>
        {
            string gameVersion = isPoe2 ? "PoE2" : "PoE1";
            string urlStats = Strings.GetUpdateApi(idxLang, isPoe2) + "static";
            try
            {
                // Write to AppData (flat structure - no Lang subdirectories)
                string appDataPath = DataManagerService.GetAppDataDataPath();
                if (Uri.TryCreate(Strings.GetUpdateApi(idxLang, isPoe2), UriKind.Absolute, out Uri res)) // res not used
                {
                    Thread.Sleep(200);
                    var service = provider.GetRequiredService<NetService>();
                    string sResult = service.SendHTTP(null, urlStats, Client.Update).Result;

                    if (sResult.Length > 0)
                    {
                        CurrencyResult CurrencyInfo = Json.Deserialize<CurrencyResult>(sResult);
                        if (CurrencyInfo is not null)
                        {
                            if (!Directory.Exists(appDataPath))
                            {
                                Directory.CreateDirectory(appDataPath);
                            }

                            // Write to correct file based on game version
                            string fileName = Strings.File.GetCurrencyFile(isPoe2);
                            string filePath = Path.Combine(appDataPath, fileName);
                            using StreamWriter writer = new(filePath, false, Encoding.UTF8);
                            writer.Write(Json.Serialize<CurrencyResult>(CurrencyInfo));
                        }
                    }
                }
            }
            catch (Exception ex)
            {
                ErrorMsg += ex.InnerException is not HttpRequestException ? Strings.LF + $"[{gameVersion} Currency Update] Exception with Json writting : " + Common.GetInnerExceptionMessages(ex) + Strings.LF
                    : idxLang != 9 ? Strings.LF + GetPoeServer(idxLang) + $" Server : {gameVersion} Currency Update" + Strings.LF + urlStats + " : " + Common.GetInnerExceptionMessages(ex) + Strings.LF : string.Empty;
            }
        });
    }

    // GitHub download methods removed - using local bundled files only:
    // BaseUpdate, WordUpdate, GemUpdate, RuleUpdate, DivinationUpdate, DustLevelUpdate

    private static string GetPoeServer(int idxLang)
    {
        return idxLang is 9 ? "TENCENT" : idxLang is 8 ? "GARENA" : "GLOBAL";
    }
}
