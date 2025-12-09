using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;
using System.Threading;
using Agora.Library.Models;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;
using Agora.Library.Services;
using Agora.Library.Shared;
using System.Text.Json;

namespace Agora.Library.ViewModels.Main.Result;

// ICollection
public sealed partial class ResultViewModel : ViewModelBase
{
    private static IServiceProvider _serviceProvider;
    private readonly MainViewModel _vm;
    private readonly DataManagerService _dm;
    private readonly BatchFetchService _batchFetchService;

    private int language = -1;

    [ObservableProperty]
    private AsyncObservableCollection<ListItemViewModel> detailList = new();

    [ObservableProperty]
    private AsyncObservableCollection<ListItemViewModel> quickList = new();

    [ObservableProperty]
    private ResultBarViewModel quick = new(price: string.Empty, total: string.Empty);

    [ObservableProperty]
    private ResultBarViewModel detail = new(price: string.Empty, total: string.Empty);

    [ObservableProperty]
    private ResultRateViewModel rate = new();

    [ObservableProperty]
    private ResultListIndexViewModel selectedIndex = new();

    [ObservableProperty]
    private bool isSearching = false;

    [ObservableProperty]
    private bool hasSearched = false;

    /// <summary>
    /// True while fetching item from clipboard and parsing - before API search begins.
    /// Used to show skeleton loading UI immediately when window opens.
    /// </summary>
    [ObservableProperty]
    private bool isLoadingItem = false;

    /// <summary>
    /// Loading phase message for user feedback during initial load.
    /// </summary>
    [ObservableProperty]
    private string loadingMessage = string.Empty;
    
    // Result count display property - compact format
    public string ResultCountDisplay => 
        Data?.ResultData?.Total > 0 
            ? $"{QuickList.Count}/{Data.ResultData.Total}"
            : QuickList.Count > 0 
                ? $"{QuickList.Count}"
                : string.Empty;

    // model
    internal PricingData Data { get; private set; } = new();

    public ResultViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _vm = _serviceProvider.GetRequiredService<MainViewModel>();
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
        _batchFetchService = _serviceProvider.GetService<BatchFetchService>();

        // Collection change handler removed - using direct binding with virtualization
    }

    /// <summary>
    /// Clears all properties to initial state for reuse.
    /// This avoids recreating the ViewModel on each lookup.
    /// </summary>
    internal void Clear()
    {
        // Clear collections
        DetailList.Clear();
        QuickList.Clear();

        // Clear nested ViewModels
        Quick.Clear();
        Detail.Clear();
        Rate.Clear();
        SelectedIndex.Clear();

        // Reset state flags
        IsSearching = false;
        HasSearched = false;
        // NOTE: IsLoadingItem is NOT cleared here - it's managed externally by GetItemInfoFeature
        // to prevent blank flash during lookups (loading state is set BEFORE Clear() is called)
        LoadingMessage = string.Empty;

        // Reset data model
        Data = new PricingData();
    }

    // Direct binding with virtualization - no pagination needed

    // internal methods
    internal void InitData()
    {
        Data = new();
        Rate.ShowMin = false;
    }
    
    internal void UpdateWithApi(PricingInfo pricingInfo)
    {
        string urlApi = string.Empty;
        string sEntity = null;
        try
        {
            if (pricingInfo.IsTradeEntity)
            {
                sEntity = pricingInfo.TradeEntity;
                urlApi = Strings.TradeApi;
                Data.StatDetail = new();
            }
            if (sEntity is null || sEntity.Length is 0)
            {
                return;
            }
            RunPriceTask(pricingInfo, sEntity, urlApi);
        }
        catch(Exception ex)
        {
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(string.Format("{0} Exception raised : {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "Error encountered while fetching price data...", MessageStatus.Error);
        }
    }

    internal async Task<ResultBar> FetchWithApiAsync(int maxFetch, string market, bool hideSameUser, CancellationToken token)
    {
        CurrencyFetch currencys = new();
        try
        {
            int fetchNbMax = 10; // previously 5
            int beginFetch = Data.StatDetail.Begin;
            var dataToFetch = Data.ResultData;
            int resultCount = dataToFetch.Result.Length;
            if (dataToFetch.Result.Length > 0)
            {
                int nbFetch = 0;
                while (nbFetch < maxFetch)
                {
                    token.ThrowIfCancellationRequested();
                    var data = new string[fetchNbMax];
                    if (beginFetch >= dataToFetch.Result.Length)
                        break;

                    for (int i = 0; i < fetchNbMax; i++)
                    {
                        if (beginFetch >= dataToFetch.Result.Length)
                            break;

                        data[i] = dataToFetch.Result[beginFetch];
                        nbFetch++;
                        beginFetch++;
                    }

                    _serviceProvider.GetRequiredService<PoeApiService>().ApplyCooldown();
                    
                    string sResult;
                    // Use batch fetch service if available for better rate limiting
                    if (_batchFetchService != null && _dm.Config.Options.RateLimitBatchFetch)
                    {
                        sResult = await _batchFetchService.QueueFetchAsync(data, dataToFetch.Id, Strings.FetchApi);
                    }
                    else
                    {
                        string url = Strings.FetchApi + string.Join(",", data) + "?query=" + dataToFetch.Id;
                        var service = _serviceProvider.GetRequiredService<NetService>();
                        sResult = await service.SendHTTP(null, url, Client.Trade); // use cooldown
                    }

                    if (sResult.Length > 0)
                    {
                        currencys.Add(FillDetailVm(market, hideSameUser, sResult, token));
                    }
                    
                    // Add spacing between requests to ensure rate limiter can track properly
                    if (nbFetch < maxFetch)
                    {
                        await Task.Delay(200, token); // Reduced from 500ms - rate limiter handles throttling
                    }
                }
            }

            Data.StatDetail.Begin = beginFetch;
            Data.StatDetail.ResultCount = resultCount;
            Data.StatDetail.Unpriced += currencys.Unpriced;
            Data.StatDetail.Total += currencys.Total;

            if (dataToFetch.Total is 0 || currencys.ListCur.Count is 0)
            {
                return new(state: ResultBarSate.NoResult); // useSecondLine: false
            }
        }
        catch (Exception ex)
        {
            if (ex is TaskCanceledException or OperationCanceledException)
            {
                return new(ex, abort: true);
            }
            bool abort = ex.Message.ToLowerInvariant().Contain("thread");
            if (abort || ex is HttpRequestException || ex.InnerException is ThreadAbortException or HttpRequestException or TimeoutException)
            {
                return new(ex, abort);
            }
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(string.Format("{0} Exception raised : {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "FetchResults() : Error encountered while fetching data...", MessageStatus.Error);
            return new(state: ResultBarSate.NoResult); // added
        }
        return new(_dm, currencys.ListCur);
    }

    internal void RefreshResultBar(bool exchange, ResultBar result)
    {
        if (UpdateResultBar(exchange, result))
        {
            return;
        }

        int removed = Data.StatDetail.Total - Data.StatDetail.ResultLoaded;
        int unpriced = Data.StatDetail.Unpriced;

        if (Data.ResultBar is null)
        {
            Data.ResultBar = result;
        }
        else
        {
            Data.ResultBar.Update(_dm, result);
        }

        Rate.ShowMin = Data.ResultBar.IsFetched;
        if (Data.ResultBar.IsFetched)
        {
            Rate.MinAmount = Data.ResultBar.Min.Amount.ToString();
            Rate.MinCurrency = Data.ResultBar.Min.Label;
            Rate.MinImage = Data.ResultBar.Min.Uri;
        }

        Rate.ShowMax = Data.ResultBar.IsMany;
        if (Data.ResultBar.IsMany)
        {
            Rate.MaxAmount = Data.ResultBar.Max.Amount.ToString();
            Rate.MaxCurrency = Data.ResultBar.Max.Label;
            Rate.MaxImage = Data.ResultBar.Max.Uri;
        }

        // Update the price range display with min/max values
        Rate.UpdatePriceRangeDisplay();

        Quick.RightString = Detail.RightString = Data.ResultBar.FirstLine;
        Quick.LeftString = Data.ResultBar.SecondLine;

        if (Data.StatDetail.Begin > 0)
        {
            Detail.LeftString = Resources.Resources.Main017_Results + " : " + (Data.StatDetail.Begin - (removed + unpriced))
                + " " + Resources.Resources.Main018_ResultsDisplay + " / " + Data.StatDetail.Begin + " " + Resources.Resources.Main019_ResultsFetched;
            bool isRemoved = removed > 0;
            bool isUnpriced = unpriced > 0;
            if (isRemoved || isUnpriced)
            {
                Detail.LeftString += Strings.LF + Resources.Resources.Main010_PriceProcessed + " : ";
                if (isRemoved)
                {
                    Detail.LeftString += removed + " " + Resources.Resources.Main025_ResultsAgregate;
                    if (unpriced > 0) Detail.LeftString += Strings.LF + "          ";
                }
                if (isUnpriced)
                {
                    Detail.LeftString += unpriced + " " + Resources.Resources.Main026_ResultsUnpriced;
                }
            }
        }
        else
        {
            Detail.LeftString = string.Empty;
        }

        // Enable "Fetch More" button if there are more results available to fetch
        _vm.Form.FetchDetailIsEnabled = Data.StatDetail.Begin < Data.StatDetail.ResultCount;

        Detail.Total = Data.ResultData is null ? "ERROR : Can not retreive data from official website !" : string.Empty;
        
        if (Data.ResultData is not null)
        {
            Detail.LeftString += Strings.LF + Resources.Resources.Main027_ResultsTotal + " : " 
                + Data.StatDetail.ResultCount + " " + Resources.Resources.Main020_ResultsListed
                + " / " + Data.ResultData.Total + " " + Resources.Resources.Main021_ResultsMatch;
        }

        Quick.Total = Data.StatDetail.Total > 0
            /*&& !Quick.Total.Contain(Resources.Resources.Main011_PriceBase)*/ ?
            Resources.Resources.Main011_PriceBase + " " + (Data.StatDetail.Begin - (removed + unpriced)) + " "
            + Resources.Resources.Main017_Results.ToLowerInvariant() : string.Empty;
    }

    // private methods
    private void RunPriceTask(PricingInfo pricingInfo, string sEntity, string urlApi)
    {
        // Clear previous results on UI thread to prevent concurrent modification
        var syncContext = SynchronizationContext.Current ?? Services.AgoraService.UiThreadContext;
        if (syncContext != null && SynchronizationContext.Current != syncContext)
        {
            syncContext.Send(_ =>
            {
                QuickList.Clear();
                DetailList.Clear();
            }, null);
        }
        else
        {
            // Already on UI thread or no sync context available
            QuickList.Clear();
            DetailList.Clear();
        }
        
        // Set loading state
        IsSearching = true;
        HasSearched = false;
        
        var token = _vm.TaskManager.GetPriceToken(initCts: true);
        _vm.TaskManager.PriceTask = Task.Run(async () =>
        {
            ResultBar result = null;
            try
            {
                _serviceProvider.GetRequiredService<PoeApiService>().ApplyCooldown();
                var netService = _serviceProvider.GetRequiredService<NetService>();
                //var sResult = TestGetEmptyResult();
                var sResult = await netService.SendHTTP(sEntity, urlApi + pricingInfo.League, Client.Trade); // use cooldown
                token.ThrowIfCancellationRequested();
                if (sResult.Length > 0)
                {
                    if (sResult.Contain("total\":false"))
                    {
                        result = new(state: ResultBarSate.BadLeague);
                        return;
                    }
                    if (sResult.Contain("total\":0"))
                    {
                        result = new(state: ResultBarSate.NoResult);
                        return;
                    }

                    Data.ResultData = Json.Deserialize<ResultData>(sResult);
                    OnPropertyChanged(nameof(ResultCountDisplay));
                    result = await FetchWithApiAsync(pricingInfo.MaximumFetch, pricingInfo.Market, pricingInfo.HideSameUser, token);
                    return;
                }
                result = new(state: ResultBarSate.NoData);
            }
            catch (Exception ex)
            {
                if (ex is TaskCanceledException or OperationCanceledException)
                {
                    result = new(ex, abort: true);
                    return;
                }
                if (ex is HttpRequestException || ex.InnerException is HttpRequestException or TimeoutException)
                {
                    result = new(ex, false);
                    return;
                }

                result = new(emptyLine: true);
                var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                service.Show(string.Format("{0} Exception raised : {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "Error encountered while updating price...", MessageStatus.Error);
            }
            finally
            {
                // Ensure UI updates happen on UI thread
                var syncContext = SynchronizationContext.Current ?? Services.AgoraService.UiThreadContext;
                if (syncContext != null && SynchronizationContext.Current != syncContext)
                {
                    syncContext.Send(_ =>
                    {
                        RefreshResultBar(pricingInfo.IsExchangeEntity, result);
                        IsSearching = false;
                        HasSearched = true;
                        
                        // Loading complete
                        IsSearching = false;
                        HasSearched = true;
                    }, null);
                }
                else
                {
                    RefreshResultBar(pricingInfo.IsExchangeEntity, result);
                    IsSearching = false;
                    HasSearched = true;
                    
                    // Loading complete
                    IsSearching = false;
                    HasSearched = true;
                }
            }
        }, token);
        GC.Collect();
    }

    private CurrencyFetch FillDetailVm(string market, bool hideSameUser, string sResult, CancellationToken token)
    {
        var cur = new CurrencyFetch();
        StringBuilder sbJson = new(sResult);
        // Handle bad stash names, cryptisk does not resolve :
        sbJson.Replace("\\\\\",", "\",").Replace("name:,", "\"name\":\"\",");
        
        // Write raw JSON to debug log
        try
        {
            string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
            System.IO.File.AppendAllText(debugPath, $"\n[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] FillDetailVm Raw JSON Response:\n{sbJson}\n");
        }
        catch { }
        
        var fetchData = Json.DeserializeWithoutSourceGen<FetchData>(sbJson.ToString());

        // Early cancellation check after JSON parsing
        token.ThrowIfCancellationRequested();

        // Debug: Check if any items have item data
        System.Diagnostics.Debug.WriteLine($"FetchData has {fetchData.Result.Length} results");
        string logMessage = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] FetchData has {fetchData.Result.Length} results\n";
        
        // Manual JSON parsing to extract item data
        var jsonString = sbJson.ToString();
        var simpleItemDataList = new List<SimpleItemData>();
        
        try
        {
            using var doc = System.Text.Json.JsonDocument.Parse(jsonString);
            var resultArray = doc.RootElement.GetProperty("result");
            
            foreach (var result in resultArray.EnumerateArray())
            {
                if (result.TryGetProperty("item", out var itemElement))
                {
                    var simpleItem = new SimpleItemData();
                    
                    if (itemElement.TryGetProperty("name", out var nameEl))
                        simpleItem.Name = nameEl.GetString() ?? string.Empty;
                    
                    if (itemElement.TryGetProperty("typeLine", out var typeEl))
                        simpleItem.TypeLine = typeEl.GetString() ?? string.Empty;
                    
                    if (itemElement.TryGetProperty("frameType", out var frameEl))
                        simpleItem.FrameType = frameEl.GetInt32();
                    
                    if (itemElement.TryGetProperty("ilvl", out var ilvlEl))
                        simpleItem.ItemLevel = ilvlEl.GetInt32();
                    
                    if (itemElement.TryGetProperty("corrupted", out var corrEl))
                        simpleItem.Corrupted = corrEl.GetBoolean();
                    
                    if (itemElement.TryGetProperty("explicitMods", out var expEl) && expEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                    {
                        var mods = new List<string>();
                        foreach (var mod in expEl.EnumerateArray())
                        {
                            mods.Add(mod.GetString() ?? string.Empty);
                        }
                        simpleItem.ExplicitMods = mods.ToArray();
                    }
                    
                    // Try to extract tier information from extended.mods.explicit
                    if (itemElement.TryGetProperty("extended", out var extendedEl))
                    {
                        if (extendedEl.TryGetProperty("mods", out var modsEl))
                        {
                            if (modsEl.TryGetProperty("explicit", out var explicitModsEl) && explicitModsEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                            {
                                // Build array of all tiers from the explicit mods
                                var tierList = new List<string>();
                                foreach (var modInfo in explicitModsEl.EnumerateArray())
                                {
                                    if (modInfo.TryGetProperty("tier", out var tierEl))
                                    {
                                        var tierStr = tierEl.GetString() ?? string.Empty;
                                        tierList.Add(tierStr);
                                        System.Diagnostics.Debug.WriteLine($"[JSON TIER] Found tier: '{tierStr}'");
                                    }
                                }
                                
                                // Use hash mappings to properly group mods by affix
                                try
                                {
                                    if (extendedEl.TryGetProperty("hashes", out var hashesEl) && 
                                        hashesEl.TryGetProperty("explicit", out var explicitHashesEl) && 
                                        explicitHashesEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                                    {
                                        // Build mapping from mod index to tier index based on hash structure
                                        // hashes.explicit format: [["stat_hash", [tierIndex]], ...]
                                        // Each hash entry corresponds to one explicitMod in order
                                        var modToTierIndex = new Dictionary<int, int>();
                                        int modIndex = 0;
                                        
                                        foreach (var hashEntry in explicitHashesEl.EnumerateArray())
                                        {
                                            if (modIndex >= simpleItem.ExplicitMods.Length)
                                                break; // Don't process more hashes than we have mods
                                                
                                            if (hashEntry.ValueKind == System.Text.Json.JsonValueKind.Array && hashEntry.GetArrayLength() >= 2)
                                            {
                                                // hashEntry[0] is the stat hash, hashEntry[1] is array containing tierIndex
                                                if (hashEntry[1].ValueKind == System.Text.Json.JsonValueKind.Array)
                                                {
                                                    var tierIndexArray = hashEntry[1];
                                                    if (tierIndexArray.GetArrayLength() > 0 && 
                                                        tierIndexArray[0].ValueKind == System.Text.Json.JsonValueKind.Number)
                                                    {
                                                        int tierIndex = tierIndexArray[0].GetInt32();
                                                        modToTierIndex[modIndex] = tierIndex;
                                                    }
                                                }
                                            }
                                            modIndex++; // Each hash entry corresponds to one mod
                                        }
                                        
                                        // Group mods by their tier index (affixes that create multiple mods will have same tier index)
                                        var tierGroups = new Dictionary<int, List<int>>(); // tierIndex -> list of mod indices
                                        
                                        for (int currentModIndex = 0; currentModIndex < simpleItem.ExplicitMods.Length; currentModIndex++)
                                        {
                                            if (modToTierIndex.TryGetValue(currentModIndex, out int tierIndex))
                                            {
                                                if (!tierGroups.ContainsKey(tierIndex))
                                                    tierGroups[tierIndex] = new List<int>();
                                                tierGroups[tierIndex].Add(currentModIndex);
                                            }
                                            else
                                            {
                                                // Mod without tier mapping - use unique negative index to avoid conflicts
                                                int unmappedTierIndex = -1000 - currentModIndex; // Use -1000 offset to avoid any conflicts
                                                tierGroups[unmappedTierIndex] = new List<int> { currentModIndex };
                                            }
                                        }
                                    
                                        // Create ModGroups from the tier groups, ordered by tier index
                                        var sortedTierIndices = tierGroups.Keys.Where(x => x >= 0).OrderBy(x => x)
                                            .Concat(tierGroups.Keys.Where(x => x < 0).OrderBy(x => x)).ToList();
                                            
                                        foreach (int tierIndex in sortedTierIndices)
                                        {
                                            var modIndices = tierGroups[tierIndex];
                                            var group = new ModGroup();
                                            
                                            // Set tier if we have valid tier info
                                            if (tierIndex >= 0 && tierIndex < tierList.Count)
                                            {
                                                group.Tier = tierList[tierIndex];
                                            }
                                            
                                            // Add all mod texts for this group
                                            foreach (int modIdx in modIndices)
                                            {
                                                if (modIdx < simpleItem.ExplicitMods.Length)
                                                {
                                                    group.ModTexts.Add(simpleItem.ExplicitMods[modIdx]);
                                                    
                                                    // Also populate ExplicitModsWithTiers for compatibility
                                                    simpleItem.ExplicitModsWithTiers.Add(new ModWithTier
                                                    {
                                                        Text = simpleItem.ExplicitMods[modIdx],
                                                        Tier = group.Tier
                                                    });
                                                }
                                            }
                                            
                                            if (group.ModTexts.Count > 0)
                                            {
                                                simpleItem.ExplicitModGroups.Add(group);
                                            }
                                        }
                                    }
                                    else
                                    {
                                        // No hash information, use fallback
                                        throw new InvalidOperationException("No hash information available");
                                    }
                                }
                                catch (Exception groupEx)
                                {
                                    // Log error and use fallback logic
                                    logMessage += $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Mod grouping error: {groupEx.Message}\n";
                                    
                                    // Fallback: create simple one-mod-per-group structure
                                    for (int i = 0; i < simpleItem.ExplicitMods.Length; i++)
                                    {
                                        var group = new ModGroup
                                        {
                                            Tier = i < tierList.Count ? tierList[i] : string.Empty,
                                            ModTexts = new List<string> { simpleItem.ExplicitMods[i] }
                                        };
                                        simpleItem.ExplicitModGroups.Add(group);
                                        
                                        // Also maintain old structure for compatibility
                                        var modWithTier = new ModWithTier
                                        {
                                            Text = simpleItem.ExplicitMods[i],
                                            Tier = i < tierList.Count ? tierList[i] : string.Empty
                                        };
                                        simpleItem.ExplicitModsWithTiers.Add(modWithTier);
                                    }
                                }
                            }
                        }
                    }
                    
                    // If we couldn't get tier info at all, still populate ModGroups and ExplicitModsWithTiers for consistency
                    if (simpleItem.ExplicitModGroups.Count == 0 && simpleItem.ExplicitMods.Length > 0)
                    {
                        foreach (var mod in simpleItem.ExplicitMods)
                        {
                            // Create single-mod groups
                            var group = new ModGroup
                            {
                                Tier = string.Empty,
                                ModTexts = new List<string> { mod }
                            };
                            simpleItem.ExplicitModGroups.Add(group);
                            
                            // Maintain old structure for compatibility
                            simpleItem.ExplicitModsWithTiers.Add(new ModWithTier { Text = mod, Tier = string.Empty });
                        }
                    }
                    
                    if (itemElement.TryGetProperty("implicitMods", out var impEl) && impEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                    {
                        var mods = new List<string>();
                        foreach (var mod in impEl.EnumerateArray())
                        {
                            mods.Add(mod.GetString() ?? string.Empty);
                        }
                        simpleItem.ImplicitMods = mods.ToArray();
                    }
                    
                    // Parse desecrated mods
                    if (itemElement.TryGetProperty("desecratedMods", out var desEl) && desEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                    {
                        var mods = new List<string>();
                        foreach (var mod in desEl.EnumerateArray())
                        {
                            mods.Add(mod.GetString() ?? string.Empty);
                        }
                        simpleItem.DesecratedMods = mods.ToArray();
                    }
                    
                    // Try to extract tier information for desecrated mods from extended.mods.desecrated
                    if (extendedEl.ValueKind != System.Text.Json.JsonValueKind.Undefined)
                    {
                        if (extendedEl.TryGetProperty("mods", out var modsElDes))
                        {
                            if (modsElDes.TryGetProperty("desecrated", out var desecratedModsEl) && desecratedModsEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                            {
                                // Build array of all tiers from the desecrated mods
                                var tierList = new List<string>();
                                foreach (var modInfo in desecratedModsEl.EnumerateArray())
                                {
                                    if (modInfo.TryGetProperty("tier", out var tierEl))
                                    {
                                        var tierStr = tierEl.GetString() ?? string.Empty;
                                        tierList.Add(tierStr);
                                        System.Diagnostics.Debug.WriteLine($"[JSON TIER DESECRATED] Found tier: '{tierStr}'");
                                    }
                                }
                                
                                // Use hash mappings to properly group desecrated mods by affix
                                try
                                {
                                    if (extendedEl.TryGetProperty("hashes", out var hashesEl) && 
                                        hashesEl.TryGetProperty("desecrated", out var desecratedHashesEl) && 
                                        desecratedHashesEl.ValueKind == System.Text.Json.JsonValueKind.Array)
                                    {
                                        // Build mapping from mod index to tier index based on hash structure
                                        var modToTierIndex = new Dictionary<int, int>();
                                        int modIndex = 0;
                                        
                                        foreach (var hashEntry in desecratedHashesEl.EnumerateArray())
                                        {
                                            if (modIndex >= simpleItem.DesecratedMods.Length)
                                                break;
                                                
                                            if (hashEntry.ValueKind == System.Text.Json.JsonValueKind.Array && hashEntry.GetArrayLength() >= 2)
                                            {
                                                if (hashEntry[1].ValueKind == System.Text.Json.JsonValueKind.Array)
                                                {
                                                    var tierIndexArray = hashEntry[1];
                                                    if (tierIndexArray.GetArrayLength() > 0 && 
                                                        tierIndexArray[0].ValueKind == System.Text.Json.JsonValueKind.Number)
                                                    {
                                                        int tierIndex = tierIndexArray[0].GetInt32();
                                                        modToTierIndex[modIndex] = tierIndex;
                                                    }
                                                }
                                            }
                                            modIndex++;
                                        }
                                        
                                        // Group mods by their tier index
                                        var tierGroups = new Dictionary<int, List<int>>();
                                        
                                        for (int currentModIndex = 0; currentModIndex < simpleItem.DesecratedMods.Length; currentModIndex++)
                                        {
                                            if (modToTierIndex.TryGetValue(currentModIndex, out int tierIndex))
                                            {
                                                if (!tierGroups.ContainsKey(tierIndex))
                                                    tierGroups[tierIndex] = new List<int>();
                                                tierGroups[tierIndex].Add(currentModIndex);
                                            }
                                            else
                                            {
                                                int unmappedTierIndex = -2000 - currentModIndex; // Use -2000 offset for desecrated
                                                tierGroups[unmappedTierIndex] = new List<int> { currentModIndex };
                                            }
                                        }
                                    
                                        // Create ModGroups from the tier groups
                                        var sortedTierIndices = tierGroups.Keys.Where(x => x >= 0).OrderBy(x => x)
                                            .Concat(tierGroups.Keys.Where(x => x < 0).OrderBy(x => x)).ToList();
                                            
                                        foreach (int tierIndex in sortedTierIndices)
                                        {
                                            var modIndices = tierGroups[tierIndex];
                                            var group = new ModGroup();
                                            
                                            if (tierIndex >= 0 && tierIndex < tierList.Count)
                                            {
                                                group.Tier = tierList[tierIndex];
                                            }
                                            
                                            foreach (int modIdx in modIndices)
                                            {
                                                if (modIdx < simpleItem.DesecratedMods.Length)
                                                {
                                                    group.ModTexts.Add(simpleItem.DesecratedMods[modIdx]);
                                                }
                                            }
                                            
                                            if (group.ModTexts.Count > 0)
                                            {
                                                simpleItem.DesecratedModGroups.Add(group);
                                            }
                                        }
                                    }
                                    else
                                    {
                                        throw new InvalidOperationException("No desecrated hash information available");
                                    }
                                }
                                catch (Exception groupEx)
                                {
                                    logMessage += $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Desecrated mod grouping error: {groupEx.Message}\n";
                                    
                                    // Fallback: create simple one-mod-per-group structure
                                    for (int i = 0; i < simpleItem.DesecratedMods.Length; i++)
                                    {
                                        var group = new ModGroup
                                        {
                                            Tier = i < tierList.Count ? tierList[i] : string.Empty,
                                            ModTexts = new List<string> { simpleItem.DesecratedMods[i] }
                                        };
                                        simpleItem.DesecratedModGroups.Add(group);
                                    }
                                }
                            }
                        }
                    }
                    
                    // If we couldn't get tier info for desecrated mods, still populate ModGroups for consistency
                    if (simpleItem.DesecratedModGroups.Count == 0 && simpleItem.DesecratedMods.Length > 0)
                    {
                        foreach (var mod in simpleItem.DesecratedMods)
                        {
                            var group = new ModGroup
                            {
                                Tier = string.Empty,
                                ModTexts = new List<string> { mod }
                            };
                            simpleItem.DesecratedModGroups.Add(group);
                        }
                    }
                    
                    simpleItemDataList.Add(simpleItem);
                    logMessage += $"Manual parse: Name={simpleItem.Name}, Type={simpleItem.TypeLine}, Frame={simpleItem.FrameType}\n";
                }
                else
                {
                    simpleItemDataList.Add(null);
                }
            }
        }
        catch (Exception ex)
        {
            logMessage += $"Manual parse error: {ex.Message}\n";
        }
        
        if (fetchData.Result.Length > 0 && fetchData.Result[0] != null)
        {
            var firstItem = fetchData.Result[0].Item;
            System.Diagnostics.Debug.WriteLine($"First result Item is {(firstItem != null ? "NOT NULL" : "NULL")}");
            logMessage += $"First result Item is {(firstItem != null ? "NOT NULL" : "NULL")}\n";
            
            if (firstItem != null)
            {
                logMessage += $"  Name: {firstItem.Name}\n  TypeLine: {firstItem.TypeLine}\n  FrameType: {firstItem.FrameType}\n";
            }
        }
        
        try
        {
            string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
            System.IO.File.AppendAllText(debugPath, logMessage);
        }
        catch { }

        // Don't process if there are no results
        if (fetchData.Result.Length == 0)
        {
            return cur;
        }
        
        // Batch items to add to prevent layout thrashing
        var itemsToAdd = new List<ListItemViewModel>();
        
        // Process all results - pagination will handle display
        for (int i = 0; i < fetchData.Result.Length; i++)
        {
            token.ThrowIfCancellationRequested();

            var info = fetchData.Result[i];
            if (info is null)
                break;
            
            // Get the manually parsed item data
            SimpleItemData simpleItemData = i < simpleItemDataList.Count ? simpleItemDataList[i] : null;

            if (info.Listing.Price is null)
            {
                cur.Unpriced++;
            }

            var cond = info.Listing.Price is not null && info.Listing.Price.Amount > 0;
            if (!cond)
            {
                continue;
            }

            string account = info.Listing.Account.Name;
            string onlineStatus = GetOnlineStatusFromJson(market, info.Listing.Account.Online);
            bool addedData = false;
            string ageIndex = GetAgeIndex(info.Listing.Indexed);
            string key = info.Listing.Price.Currency;
            string keyName = key;
            double amount = 0; // int val formating
            amount = info.Listing.Price.Amount;
            int tempFetch = Data.StatDetail.ResultLoaded;
            string curShort = ReplaceCurrencyChars(keyName);
            // Defensive splitting - ensure we have at least 2 parts
            var ageParts = ageIndex.Split('-');
            string[] age = ageParts.Length >= 2 ? ageParts : new[] { ageParts.Length > 0 ? ageParts[0] : "?", "?" };
            
            string pad = age.Length > 1 && (age[1] is "?" or "?" or "?" or "?") ? string.Empty.PadRight(1)
                : age.Length > 1 && age[1] is "???????" ? string.Empty.PadRight(2)
                : string.Empty;
            // need non-async
            bool addItem = true;
            if (_vm.Form.SameUser && DetailList.Count >= 1)
            {
                var lbi = DetailList[^1]; // liPriceDetail.Items.Count - 1]
                if (lbi.Content.Contain(account))
                {
                    addItem = false;
                }
            }

            if (addItem)
            {
                string content = string.Format(Strings.DetailListFormat1, amount, curShort, age[0], age[1], pad, Resources.Resources.Main013_ListName, account);
                DetailList.Add(new() { Content = content, FgColor = onlineStatus == Strings.Online ? Strings.Color.LimeGreen : Strings.Color.Red });
                
                // Debug logging to check if item data is present
                string itemLog = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Adding to QuickList - ";
                if (simpleItemData != null)
                {
                    System.Diagnostics.Debug.WriteLine($"SimpleItemData present: Name={simpleItemData.Name}, Type={simpleItemData.TypeLine}");
                    itemLog += $"SimpleItemData present: Name={simpleItemData.Name}, Type={simpleItemData.TypeLine}, FrameType={simpleItemData.FrameType}\n";
                }
                else
                {
                    System.Diagnostics.Debug.WriteLine("SimpleItemData is NULL for listing");
                    itemLog += "SimpleItemData is NULL for listing\n";
                }
                
                try
                {
                    string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
                    System.IO.File.AppendAllText(debugPath, itemLog);
                }
                catch { }
                
                // Add to QuickList with SimpleItemData for display
                string displayContent = content;
                if (simpleItemData != null && !string.IsNullOrWhiteSpace(simpleItemData.DisplayText))
                {
                    displayContent += $"\n    {simpleItemData.DisplayText}";
                    if (!string.IsNullOrWhiteSpace(simpleItemData.AllModsFormatted))
                    {
                        displayContent += $"\n{simpleItemData.AllModsFormatted}";
                    }
                }
                
                try
                {
                    // Special logging for problematic items
                    bool isPandemonium = simpleItemData?.Name?.Contains("Pandemonium", StringComparison.OrdinalIgnoreCase) == true ||
                                        info.Item?.Name?.Contains("Pandemonium", StringComparison.OrdinalIgnoreCase) == true;
                    
                    if (isPandemonium)
                    {
                        string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
                        var logMsg = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Creating Pandemonium Strike item:\n";
                        logMsg += $"  ItemData.Name: {info.Item?.Name ?? "null"}\n";
                        logMsg += $"  ItemData.TypeLine: {info.Item?.TypeLine ?? "null"}\n";
                        logMsg += $"  SimpleItemData.Name: {simpleItemData?.Name ?? "null"}\n";
                        logMsg += $"  SimpleItemData.TypeLine: {simpleItemData?.TypeLine ?? "null"}\n";
                        logMsg += $"  Price: {amount} {curShort}\n";
                        logMsg += $"  Account: {account}\n";
                        logMsg += $"  Age Index: {ageIndex}\n";
                        logMsg += $"  QuickList.Count before add: {QuickList.Count}\n";
                        try { System.IO.File.AppendAllText(debugPath, logMsg); } catch { }
                    }
                    
                    var listItem = new ListItemViewModel
                    {
                        Content = displayContent,
                        FgColor = onlineStatus == Strings.Online ? Strings.Color.LimeGreen : Strings.Color.Red,
                        ItemData = info.Item,
                        SimpleItemData = simpleItemData,
                        // Set price data directly
                        PriceValue = (decimal)amount,
                        Currency = curShort,
                        ListedTime = ageIndex,
                        SellerName = account,
                        IsPoe2 = _dm.Config.Options.GameVersion == 1, // 1 = PoE2, 0 = PoE1
                        // Set trade URL for Visit Trade functionality
                        TradeUrl = BuildTradeUrl()
                    };

                    // Initialize item fully to prevent crashes
                    listItem.EnsureFullyInitialized();
                    
                    // Add to batch list instead of directly to collection
                    itemsToAdd.Add(listItem);
                    
                    if (isPandemonium)
                    {
                        string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
                        try { System.IO.File.AppendAllText(debugPath, $"  Added Pandemonium Strike to batch. Batch count: {itemsToAdd.Count}\n"); } catch { }
                    }
                }
                catch (Exception ex)
                {
                    System.Diagnostics.Debug.WriteLine($"[ResultViewModel] Error creating list item: {ex.Message}");
                    string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
                    try
                    {
                        var itemName = simpleItemData?.Name ?? info.Item?.Name ?? "Unknown";
                        System.IO.File.AppendAllText(debugPath, $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Error creating list item '{itemName}': {ex.Message}\n{ex.StackTrace}\n");
                    }
                    catch { }
                    // Skip this item and continue
                }
                
                Data.StatDetail.ResultLoaded++;
            }
            else
            {
                int iLastInd = DetailList.Count - 1;
                if (iLastInd >= 0)
                {
                    var lbi = DetailList[^1]; // liPriceDetail.Items.Count - 1]
                    int itemCount = 0;
                    int idCount = lbi.Content.IndexOf(Resources.Resources.Main015_ListCount, StringComparison.Ordinal);
                    if (idCount > 0)
                    {
                        var idx = idCount + Resources.Resources.Main015_ListCount.Length;
                        string trimmed = lbi.Content.AsSpan(idx, lbi.Content.Length - idx).ToString().Trim();
                        itemCount = int.Parse(trimmed.AsSpan(0, trimmed.IndexOf(' ')).ToString(), System.Globalization.CultureInfo.InvariantCulture);
                    }

                    itemCount = itemCount is 0 ? 2 : itemCount + 1;
                    pad = _dm.Config.Options.Language is 0 or 5 or 6 ? pad.PadRight(2)  // en, ru, pt
                        : _dm.Config.Options.Language is 2 or 3 ? pad.PadRight(4) // fr, es
                        : _dm.Config.Options.Language is 4 or 8 or 9 ? pad.PadRight(1) // de, tw, cn
                        : _dm.Config.Options.Language is 7 ? pad.PadRight(5) // th
                        : pad;

                    string content = string.Format(Strings.DetailListFormat2, amount, curShort, age[0], age[1], pad, Resources.Resources.Main015_ListCount, itemCount, Resources.Resources.Main013_ListName, account);
                    DetailList.RemoveAt(iLastInd); // Remove last record from same user account found
                    DetailList.Add(new() { Content = content, FgColor = onlineStatus == Strings.Online ? Strings.Color.LimeGreen : Strings.Color.Red });
                    
                    // For grouped items, we need to update the last item in batch
                    if (itemsToAdd.Count > 0)
                    {
                        // Debug logging for grouped items
                        if (simpleItemData != null)
                        {
                            System.Diagnostics.Debug.WriteLine($"[Grouped] SimpleItemData present: Name={simpleItemData.Name}, Type={simpleItemData.TypeLine}");
                        }
                        else
                        {
                            System.Diagnostics.Debug.WriteLine("[Grouped] SimpleItemData is NULL for listing");
                        }
                        
                        // Add grouped content with SimpleItemData
                        string displayContent = content;
                        if (simpleItemData != null && !string.IsNullOrWhiteSpace(simpleItemData.DisplayText))
                        {
                            displayContent += $"\n    {simpleItemData.DisplayText}";
                            if (!string.IsNullOrWhiteSpace(simpleItemData.AllModsFormatted))
                            {
                                displayContent += $"\n{simpleItemData.AllModsFormatted}";
                            }
                        }
                        
                        try
                        {
                            // Remove the last item from batch and replace with grouped item
                            if (itemsToAdd.Count > 0)
                            {
                                itemsToAdd.RemoveAt(itemsToAdd.Count - 1);
                            }
                            
                            var groupedItem = new ListItemViewModel
                            {
                                Content = displayContent,
                                FgColor = onlineStatus == Strings.Online ? Strings.Color.LimeGreen : Strings.Color.Red,
                                ItemData = info.Item,
                                SimpleItemData = simpleItemData,
                                // Set price data directly for grouped items
                                PriceValue = (decimal)amount,
                                Currency = curShort,
                                ListedTime = ageIndex,
                                SellerName = account,
                                IsPoe2 = _dm.Config.Options.GameVersion == 1, // 1 = PoE2, 0 = PoE1
                                // Set trade URL for Visit Trade functionality
                                TradeUrl = BuildTradeUrl()
                            };
                            
                            // Initialize item fully to prevent crashes
                            groupedItem.EnsureFullyInitialized();
                            itemsToAdd.Add(groupedItem);
                        }
                        catch (Exception ex)
                        {
                            System.Diagnostics.Debug.WriteLine($"[ResultViewModel] Error creating grouped item: {ex.Message}");
                            string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "debug.log");
                            try
                            {
                                System.IO.File.AppendAllText(debugPath, $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] Error creating grouped item: {ex.Message}\n{ex.StackTrace}\n");
                            }
                            catch { }
                            // Skip this item and continue
                        }
                    }
                }
            }

            //key = Math.Round(amount - 0.1) + " " + key;
            key = amount + " " + key; // not using round
            if (tempFetch < Data.StatDetail.ResultLoaded) addedData = true;

            if (!hideSameUser || addedData && !token.IsCancellationRequested)
            {
                if (cur.ListCur.TryGetValue(key, out int value))
                    cur.ListCur[key] = ++value;
                else
                    cur.ListCur.Add(key, 1);
            }
            cur.Total++;
        }
        
        // Use batch loading with AddRange for better performance
        // AddRange fires a single CollectionChanged notification instead of one per item
        if (itemsToAdd.Count > 0)
        {
            // Check for cancellation before updating UI
            token.ThrowIfCancellationRequested();

            System.Diagnostics.Debug.WriteLine($"[ResultViewModel] Batch loading {itemsToAdd.Count} items to QuickList");

            // Add first batch immediately for instant display (single notification)
            const int INITIAL_BATCH_SIZE = 20;
            var firstBatch = itemsToAdd.Take(INITIAL_BATCH_SIZE).ToList();

            // Use AddRange for single notification instead of multiple Add calls
            QuickList.AddRange(firstBatch);
            OnPropertyChanged(nameof(ResultCountDisplay));

            // Add remaining items in background if there are more
            if (itemsToAdd.Count > INITIAL_BATCH_SIZE)
            {
                var remainingItems = itemsToAdd.Skip(INITIAL_BATCH_SIZE).ToList();
                _ = Task.Run(async () =>
                {
                    try
                    {
                        const int BACKGROUND_BATCH_SIZE = 50;
                        for (int i = 0; i < remainingItems.Count; i += BACKGROUND_BATCH_SIZE)
                        {
                            var batch = remainingItems.Skip(i).Take(BACKGROUND_BATCH_SIZE).ToList();
                            if (batch.Any())
                            {
                                await Task.Delay(50); // Small delay to prevent UI overload
                                // Use AddRange for single notification per batch
                                QuickList.AddRange(batch);
                                OnPropertyChanged(nameof(ResultCountDisplay));
                            }
                        }
                    }
                    catch (Exception ex)
                    {
                        System.Diagnostics.Debug.WriteLine($"[ResultViewModel] Error in background loading: {ex.Message}");
                    }
                });
            }
        }
        
        return cur;
    }

    //temp:TODO proper json converter
    private static string GetOnlineStatusFromJson(string market, object status)
    {
        string onlineStatus = market is not Strings.any || status is null
                || (status is JsonElement &&
                ((JsonElement)status).ValueKind is JsonValueKind.Object) ?
            Strings.Online : Strings.Offline;
        return onlineStatus;
    }

    private static string GetStatusFromJson(object status)
    {
        return status is null || (status is JsonElement &&
            ((JsonElement)status).ValueKind is JsonValueKind.Object) ?
            Strings.Online : Strings.Offline;
    }

    /// <summary>
    /// Update Result bar viewmodel
    /// </summary>
    /// <remarks>
    /// Return true to stop the update process
    /// </remarks>
    /// <param name="exchange"></param>
    /// <param name="result"></param>
    /// <returns></returns>
    private bool UpdateResultBar(bool exchange, ResultBar result)
    {
        if (result is null)
        {
            return true;
        }

        if (result.IsEmpty)
        {
            if (Data.StatDetail.Total > 0)
            {
                return false;
            }
            Quick.RightString = Detail.RightString = result.FirstLine;
            Quick.LeftString = Detail.LeftString = result.SecondLine;
            Detail.Total = string.Empty;

            // Don't add any items to QuickList when there are no results
            // The XAML will automatically show the "No results" message when QuickList.Count == 0

            return true;
        }

        return false;
    }

    private static string GetAgeIndex(string indexTime)
    {
        DateTime indexTimeDate = DateTime.Parse(indexTime);
        TimeSpan intervalIndex = DateTime.Now - indexTimeDate;

        if (intervalIndex.Days > 0)
        {
            int daysCount = intervalIndex.Days;
            if (daysCount >= 365)
            {
                double yearCount = Math.Round((double)daysCount / 365, MidpointRounding.ToEven);
                return yearCount.ToString() + "-" + (yearCount > 1 ? Resources.Resources.Main140_Years : Resources.Resources.Main139_Year);// + " ago";
            }
            if (daysCount >= 30)
            {
                double monthCount = Math.Round((double)daysCount / 30, MidpointRounding.ToEven);
                return monthCount.ToString() + "-" + (monthCount > 1 ? Resources.Resources.Main138_Months : Resources.Resources.Main137_Month);// + " ago";
            }
            if (daysCount >= 1 && daysCount < 30)
            {
                return daysCount.ToString() + "-" + (daysCount > 1 ? Resources.Resources.Main136_Days : Resources.Resources.Main135_Day);// + " ago";
            }
        }
        if (intervalIndex.Hours > 0)
        {
            int hoursCount = intervalIndex.Hours;
            return hoursCount.ToString() + "-" + (hoursCount > 1 ? Resources.Resources.Main134_Hours : Resources.Resources.Main133_Hour);// + " ago";
        }
        if (intervalIndex.Minutes > 0)
        {
            int minutesCount = intervalIndex.Minutes;
            return minutesCount.ToString() + "-" + (minutesCount > 1 ? Resources.Resources.Main132_Minutes : Resources.Resources.Main131_Minute);// + " ago";
        }
        if (intervalIndex.Seconds > 0)
        {
            int secondsCount = intervalIndex.Seconds;
            return secondsCount.ToString() + "-" + (secondsCount > 1 ? Resources.Resources.Main130_Seconds : Resources.Resources.Main129_Second);// + " ago";
        }
        return "0-error";
    }

    private static string ReplaceCurrencyChars(string entry)
    {
        StringBuilder sb = new(entry);

        foreach (var item in Strings.dicCurrencyChars.Keys)
        {
            sb.Replace(item, Strings.dicCurrencyChars[item]);
        }

        return sb.ToString();
    }

    private static string TestGetEmptyResult()
    {
        return @"{""id"":""jm5EqYlFX"",""complexity"":30,""result"":[],""total"":0}";
    }

    private string BuildTradeUrl()
    {
        try
        {
            var searchId = Data.ResultData?.Id;
            if (string.IsNullOrEmpty(searchId))
                return string.Empty;

            var leagueCollection = _vm.Form.League;
            var leagueIndex = _vm.Form.LeagueIndex;
            var league = (leagueCollection != null && leagueIndex >= 0 && leagueIndex < leagueCollection.Count)
                ? leagueCollection[leagueIndex]
                : string.Empty;

            if (string.IsNullOrEmpty(league))
                return string.Empty;

            return Strings.TradeUrl + league + "/" + searchId;
        }
        catch
        {
            // Ignore errors - return empty string
        }
        return string.Empty;
    }

    /// <summary>
    /// Creates a new trade search that uniquely identifies a specific listing.
    /// Uses account name + item name/type + exact price to narrow results.
    /// Returns the full trade website URL if successful, null otherwise.
    /// </summary>
    public async Task<string> CreateSingleItemSearchUrlAsync(ListItemViewModel item, CancellationToken token = default)
    {
        try
        {
            if (item == null)
                return null;

            // Only unique items (FrameType 3) can be precisely searched by name.
            // Rare/magic/normal items have random or no names that can't be searched,
            // so we skip the single-item search and use the fallback TradeUrl.
            var isUnique = item.ItemData?.FrameType == 3;
            if (!isUnique)
            {
                // Return null to trigger fallback to TradeUrl in TradeResultRow.xaml.cs
                return null;
            }

            var league = GetCurrentLeague();
            if (string.IsNullOrEmpty(league))
                return null;

            // Build a minimal query targeting this specific listing
            // Using status: securable for instant buyout instead of separate sale_type filter
            // At this point isUnique is always true (we returned early for non-unique items)
            var query = new JsonDataTwo_SingleItem
            {
                Query = new QueryTwo_SingleItem
                {
                    Status = new OptionTxt("securable"),  // instant buyout only
                    Name = item.ItemData?.Name,  // Unique items always have a searchable name
                    Type = item.ItemData?.TypeLine ?? item.ItemData?.BaseType,
                    Filters = new FiltersTwo_SingleItem
                    {
                        Trade = new TradeTwo_SingleItem
                        {
                            Disabled = false,
                            Filters = new TradeFiltersTwo_SingleItem
                            {
                                Account = new AccountInput { Input = item.SellerName },
                                Price = new MinMax
                                {
                                    Min = (double)item.PriceValue,
                                    Max = (double)item.PriceValue,
                                    Option = GetCurrencyOption(item.Currency)
                                }
                                // sale_type removed - using status: securable instead
                            }
                        }
                    }
                },
                Sort = new Sort { Price = "asc" }
            };

            // Apply cooldown before making request
            _serviceProvider.GetRequiredService<PoeApiService>().ApplyCooldown();

            // Serialize and send to trade API
            var json = System.Text.Json.JsonSerializer.Serialize(query, new System.Text.Json.JsonSerializerOptions
            {
                DefaultIgnoreCondition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull,
                PropertyNamingPolicy = System.Text.Json.JsonNamingPolicy.CamelCase
            });

            // Debug: log the JSON being sent
            try
            {
                string debugPath = System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "visit_trade_debug.log");
                var debugMsg = $"[{DateTime.Now:yyyy-MM-dd HH:mm:ss}] CreateSingleItemSearchUrlAsync\n";
                debugMsg += $"  SellerName: {item.SellerName}\n";
                debugMsg += $"  ItemName: {item.ItemData?.Name}\n";
                debugMsg += $"  ItemType: {item.ItemData?.TypeLine ?? item.ItemData?.BaseType}\n";
                debugMsg += $"  FrameType: {item.ItemData?.FrameType} (isUnique: {isUnique})\n";
                debugMsg += $"  Price: {item.PriceValue} {item.Currency}\n";
                debugMsg += $"  League: {league}\n";
                debugMsg += $"  JSON:\n{json}\n\n";
                System.IO.File.AppendAllText(debugPath, debugMsg);
            }
            catch { }

            var netService = _serviceProvider.GetRequiredService<NetService>();
            var result = await netService.SendHTTP(json, Strings.TradeApi + league, Client.Trade, token);

            if (string.IsNullOrEmpty(result))
                return null;

            // Parse response to get search ID
            var resultData = Json.Deserialize<ResultData>(result);
            if (string.IsNullOrEmpty(resultData?.Id))
                return null;

            // Return the full trade website URL
            return Strings.TradeUrl + league + "/" + resultData.Id;
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"[CreateSingleItemSearchUrlAsync] Error: {ex.Message}");
            return null;
        }
    }

    /// <summary>
    /// Gets the currently selected league.
    /// </summary>
    internal string GetCurrentLeague()
    {
        var leagueCollection = _vm.Form.League;
        var leagueIndex = _vm.Form.LeagueIndex;
        return (leagueCollection != null && leagueIndex >= 0 && leagueIndex < leagueCollection.Count)
            ? leagueCollection[leagueIndex]
            : string.Empty;
    }

    /// <summary>
    /// Maps currency short names to API option values.
    /// </summary>
    private static string GetCurrencyOption(string currency)
    {
        if (string.IsNullOrEmpty(currency))
            return null;

        // Map common currency abbreviations to API values
        var lower = currency.ToLowerInvariant();
        return lower switch
        {
            "c" or "chaos" or "chaos_poe2" => "chaos",
            "ex" or "exalt" or "exalt_poe2" => "exalted",
            "div" or "divine" or "divine_poe2" => "divine",
            "alch" or "alchemy" => "alch",
            "alt" or "alteration" => "alt",
            "fuse" or "fusing" => "fuse",
            "jew" or "jeweller" => "jeweller",
            "chance" => "chance",
            "chisel" => "chisel",
            "scour" or "scouring" => "scour",
            "blessed" => "blessed",
            "regret" => "regret",
            "regal" => "regal",
            "gcp" or "gemcutter" => "gcp",
            "chrome" or "chromatic" => "chrome",
            "vaal" => "vaal",
            "mirror" => "mirror",
            _ => currency // Use as-is if no mapping found
        };
    }

    /// <summary>
    /// Strips the discriminator (#number) from PoE2 account names.
    /// Example: "siren83#1109" -> "siren83"
    /// </summary>
    private static string StripDiscriminator(string accountName)
    {
        if (string.IsNullOrEmpty(accountName))
            return accountName;

        var hashIndex = accountName.IndexOf('#');
        return hashIndex > 0 ? accountName.Substring(0, hashIndex) : accountName;
    }
}

// Simplified query models for single-item search (no stats, minimal filters)
internal class JsonDataTwo_SingleItem
{
    [System.Text.Json.Serialization.JsonPropertyName("query")]
    public QueryTwo_SingleItem Query { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("sort")]
    public Sort Sort { get; set; }
}

internal class QueryTwo_SingleItem
{
    [System.Text.Json.Serialization.JsonPropertyName("status")]
    public OptionTxt Status { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("name")]
    [System.Text.Json.Serialization.JsonIgnore(Condition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)]
    public string Name { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("type")]
    [System.Text.Json.Serialization.JsonIgnore(Condition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)]
    public string Type { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("filters")]
    public FiltersTwo_SingleItem Filters { get; set; }
}

internal class FiltersTwo_SingleItem
{
    [System.Text.Json.Serialization.JsonPropertyName("trade_filters")]
    public TradeTwo_SingleItem Trade { get; set; }
}

internal class TradeTwo_SingleItem
{
    [System.Text.Json.Serialization.JsonPropertyName("disabled")]
    public bool Disabled { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("filters")]
    public TradeFiltersTwo_SingleItem Filters { get; set; }
}

internal class TradeFiltersTwo_SingleItem
{
    [System.Text.Json.Serialization.JsonPropertyName("account")]
    [System.Text.Json.Serialization.JsonIgnore(Condition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)]
    public AccountInput Account { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("price")]
    [System.Text.Json.Serialization.JsonIgnore(Condition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)]
    public MinMax Price { get; set; }

    [System.Text.Json.Serialization.JsonPropertyName("sale_type")]
    [System.Text.Json.Serialization.JsonIgnore(Condition = System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt SaleType { get; set; }
}
