using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Net.Http;
using System.Text;
using System.Threading.Tasks;
using System.Threading;
using Agora.Library.Models;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.ViewModels.Main;

namespace Agora.Library.ViewModels.Command;

public sealed partial class MainCommand : ViewModelBase
{
    private static IServiceProvider _serviceProvider;

    // Rate limit prevention for refresh button
    private static DateTime _lastRefreshTime = DateTime.MinValue;
    
    // Cooldown progress tracking
    private static Timer _cooldownTimer;
    private static DateTime _cooldownStartTime;
    private static TimeSpan _cooldownDuration;

    private readonly MainViewModel _vm;
    private readonly DataManagerService _dm;

    public MainCommand(MainViewModel vm, IServiceProvider serviceProvider)
    {
        _vm = vm;
        _serviceProvider = serviceProvider;
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
    }

    [RelayCommand]
    private async Task OpenSearch(object commandParameter)
    {
        string market = Strings.Status.GetApiValue(_vm.Form.MarketIndex);
        string league = _vm.Form.League[_vm.Form.LeagueIndex];

        if (_vm.Form.Tab.QuickSelected)
        {
            try
            {
                var sEntity = Json.GetSerialized(_dm, _vm.Form.GetAgoraItem(), _vm.Item, false, market);
                if (sEntity?.Length > 0)
                {
                    await OpenSearchTask(sEntity, league);
                }
            }
            catch (Exception ex)
            {
                var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                service.Show(string.Format("{0} Error:  {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "JSON serialization error", MessageStatus.Error);
            }
        }
    }

    private static Task OpenSearchTask(string sEntity, string league)
    {
        return Task.Run(async () =>
        {
            string result = string.Empty;
            try
            {
                var service = _serviceProvider.GetRequiredService<NetService>();
                result = await service.SendHTTP(sEntity, Strings.TradeApi + league, Client.Trade);
                if (result.Length > 0)
                {
                    var resultData = Json.Deserialize<ResultData>(result);
                    string url = Strings.TradeUrl + league + "/" + resultData.Id;
                    Process.Start(new ProcessStartInfo { FileName = url, UseShellExecute = true });
                }
            }
            catch (HttpRequestException exception)
            {
                var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                service.Show("Cannot open search in browser : \n" + exception.Message, "ERROR Code : " + exception.StatusCode, MessageStatus.Error);
            }
            catch (TaskCanceledException)
            {
                // Request was cancelled - don't show error
            }
            catch (Exception ex)
            {
                if (ex.InnerException is HttpRequestException httpEx)
                {
                    var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                    service.Show("Cannot open search in browser : \n" + httpEx.Message, "ERROR Code : " + httpEx.StatusCode, MessageStatus.Error);
                }
                else if (!(ex.InnerException is TaskCanceledException))
                {
                    var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                    service.Show("Search error: " + ex.Message, "Search Failed", MessageStatus.Error);
                }
            }
        });
    }


    [RelayCommand]
    private void OpenNinja(object commandParameter) => _vm.OpenUrlTask(_vm.Ninja.GetFullUrl(), UrlType.Ninja);

    [RelayCommand]
    private void OpenWiki(object commandParameter)
    {
        var poeWiki = new PoeWiki(_dm, _vm.Item);
        _vm.OpenUrlTask(poeWiki.Link, UrlType.PoeWiki);
    }

    [RelayCommand]
    private void OpenPoeDb(object commandParameter)
    {
        var poeDb = new PoeDb(_dm, _vm.Item);
        _vm.OpenUrlTask(poeDb.Link, UrlType.PoeDb);
    }

    [RelayCommand]
    private void OpenCraftOfExile(object commandParameter)
    {
        var coe = new CoE(_vm.ClipboardText);
        _vm.OpenUrlTask(coe.Link, UrlType.CraftOfExile);
    }

    [RelayCommand]
    private static void OpenDonateUrl(object commandParameter)
    {
        try
        {
            Process.Start(new ProcessStartInfo { FileName = Strings.UrlPaypalDonate, UseShellExecute = true });
        }
        catch (Exception)
        {
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(Resources.Resources.Main126_PaypalFail, "Redirection to paypal failed ", MessageStatus.Warning);
        }
    }

    [RelayCommand]
    private void RefreshSearch(object commandParameter)
    {
        try
        {
            // Check rate limit restrictions
            var poeApiService = _serviceProvider.GetService<PoeApiService>();
            if (poeApiService != null && _vm.Form.IsRateLimitRestricted)
            {
                var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
                service.Show(_vm.Form.RateLimitStatusMessage ?? "Rate limit active - please wait before refreshing", "Rate Limit Active", MessageStatus.Warning);
                return;
            }
            
            // Check refresh throttling
            var cooldownDelayMs = _dm.Config.Options.RateLimitRetryDelayMs;
            var cooldownDelay = TimeSpan.FromMilliseconds(cooldownDelayMs);
            var timeSinceLastRefresh = DateTime.Now - _lastRefreshTime;
            
            if (timeSinceLastRefresh < cooldownDelay)
            {
                // Still in cooldown period - ignore click
                return;
            }
            
            // Update last refresh time and start visual cooldown for next click
            _lastRefreshTime = DateTime.Now;
            _serviceProvider.GetRequiredService<INavigationService>().ClearKeyboardFocus();
            _vm.Result.InitData();
            
            // Start visual cooldown after every successful refresh
            StartRefreshCooldown(cooldownDelay);
            
            if (_vm.Form.Tab.QuickSelected)
            {
                _vm.UpdatePrices(minimumStock: 1);
            }
        }
        catch (Exception ex)
        {
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(String.Format("{0} Error:  {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "Refreshing search error", MessageStatus.Error);
        }
    }

    [RelayCommand]
    private async Task Fetch(object commandParameter)
    {
        _vm.Form.FetchDetailIsEnabled = false;
        _vm.Result.Detail.Total = "Fetching new results...";
        var market = Strings.Status.GetApiValue(_vm.Form.MarketIndex);
        var sameUser = _vm.Form.SameUser;
        var token = _vm.TaskManager.GetPriceToken();

        ResultBar result = null;
        try
        {
            result = await Task.Run(async () => await _vm.Result.FetchWithApiAsync(20, market, sameUser, token), token); // maxFetch is set to 20 by default !
        }
        catch (InvalidOperationException ex)
        {
            result = new(emptyLine: true);
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(string.Format("{0} Error : {1}\r\n\r\n{2}\r\n\r\n", ex.Source, ex.Message, ex.StackTrace), "Invalid operation", MessageStatus.Error);
        }
        catch (Exception ex)
        {
            if (ex.InnerException is HttpRequestException exception)
            {
                result = new(exception, false);
            }
        }
        _vm.Result.RefreshResultBar(false, result);
    }

    [RelayCommand]
    private void SetModCurrent(object commandParameter) => _vm.Form.SetModCurrent();

    [RelayCommand]
    private void SetModTier(object commandParameter) => _vm.Form.SetModTier();

    [RelayCommand]
    public void CheckCondition(object commandParameter)
    {
        if (!_vm.Form.Condition.FreePrefix && !_vm.Form.Condition.FreeSuffix && !_vm.Form.Condition.SocketColors)
        {
            _vm.Form.CheckComboCondition.Text = Resources.Resources.Main036_None;
            _vm.Form.CheckComboCondition.ToolTip = null;
            return;
        }

        bool prefixOnly = _vm.Form.Condition.FreePrefix && !_vm.Form.Condition.FreeSuffix && !_vm.Form.Condition.SocketColors;
        bool suffixOnly = _vm.Form.Condition.FreeSuffix && !_vm.Form.Condition.FreePrefix && !_vm.Form.Condition.SocketColors;
        bool colorsOnly = _vm.Form.Condition.SocketColors && !_vm.Form.Condition.FreePrefix && !_vm.Form.Condition.FreeSuffix;
        if (prefixOnly)
        {
            _vm.Form.CheckComboCondition.Text = _vm.Form.Condition.FreePrefixText;
            _vm.Form.CheckComboCondition.ToolTip = _vm.Form.Condition.FreePrefixToolTip;
            return;
        }
        if (suffixOnly)
        {
            _vm.Form.CheckComboCondition.Text = _vm.Form.Condition.FreeSuffixText;
            _vm.Form.CheckComboCondition.ToolTip = _vm.Form.Condition.FreeSuffixToolTip;
            return;
        }
        if (colorsOnly)
        {
            _vm.Form.CheckComboCondition.Text = _vm.Form.Condition.SocketColorsText;
            _vm.Form.CheckComboCondition.ToolTip = _vm.Form.Condition.SocketColorsToolTip;
            return;
        }

        List<KeyValuePair<bool, string>> condList = new();
        condList.Add(new(_vm.Form.Condition.FreePrefix, _vm.Form.Condition.FreePrefixToolTip));
        condList.Add(new(_vm.Form.Condition.FreeSuffix, _vm.Form.Condition.FreeSuffixToolTip));
        condList.Add(new(_vm.Form.Condition.SocketColors, _vm.Form.Condition.SocketColorsToolTip));

        int nbCond = 0;
        StringBuilder toolTip = new();
        foreach (var cond in condList)
        {
            if (cond.Key)
            {
                nbCond++;
                if (toolTip.Length > 0)
                {
                    toolTip.AppendLine(); // "\n"
                }
                toolTip.Append(cond.Value);
            }
        }

        if (nbCond > 0)
        {
            _vm.Form.CheckComboCondition.Text = nbCond.ToString();
            _vm.Form.CheckComboCondition.ToolTip = toolTip.ToString();
        }
    }

    [RelayCommand]
    public void CheckInfluence(object commandParameter)
    {

        string influences = _vm.Form.Influence.GetSate(" & ");
        int checks = influences.AsSpan().Count('&');
        if (influences.Length > 0)
        {
            _vm.Form.CheckComboInfluence.Text = checks is 0 ? influences : (checks + 1).ToString();
            _vm.Form.CheckComboInfluence.ToolTip = influences;
            return;
        }
        _vm.Form.CheckComboInfluence.Text = Resources.Resources.Main036_None;
        _vm.Form.CheckComboInfluence.ToolTip = null;
    }

    [RelayCommand]
    private static void ClearFocus(object commandParameter) => _serviceProvider.GetRequiredService<INavigationService>().ClearKeyboardFocus();

    [RelayCommand]
    public static void WheelIncrement(object commandParameter)
        => WheelAdjustValue(commandParameter, 1);

    [RelayCommand]
    public static void WheelIncrementTenth(object commandParameter) 
        => WheelAdjustValue(commandParameter, 0.1);

    [RelayCommand]
    public static void WheelIncrementHundredth(object commandParameter) 
        => WheelAdjustValue(commandParameter, 0.01);

    [RelayCommand]
    public static void WheelDecrement(object commandParameter) 
        => WheelAdjustValue(commandParameter, -1);

    [RelayCommand]
    public static void WheelDecrementTenth(object commandParameter) 
        => WheelAdjustValue(commandParameter, -0.1);

    [RelayCommand]
    public static void WheelDecrementHundredth(object commandParameter) 
        => WheelAdjustValue(commandParameter, -0.01);

    private static void WheelAdjustValue(object param, double value) 
        => _serviceProvider.GetRequiredService<INavigationService>().UpdateControlValue(param, value);

    [RelayCommand]
    private static void SelectMod(object commandParameter)
        => _serviceProvider.GetRequiredService<INavigationService>().UpdateControlValue(commandParameter);

    [RelayCommand]
    private void AutoClose(object commandParameter)
    {
        _dm.Config.Options.Autoclose = _vm.Form.AutoClose;
        var configToSave = Json.Serialize<ConfigData>(_dm.Config);
        _dm.SaveConfiguration(configToSave);
    }

    [RelayCommand]
    private void UpdateOpacity(object commandParameter)
    {
        if (_dm.Config is not null)
        {
            _dm.Config.Options.Opacity = _vm.Form.Opacity;
            var configToSave = Json.Serialize<ConfigData>(_dm.Config);
            _dm.SaveConfiguration(configToSave);
        }
    }

    [RelayCommand]
    private void ExpanderCollapse(object commandParameter)
    {
        var configToSave = Json.Serialize<ConfigData>(_dm.Config);
        _dm.SaveConfiguration(configToSave);
    }

    [RelayCommand]
    private void CheckAllMods(object commandParameter)
    {
        if (_vm.Form.ModList.Count is 0)
        {
            return;
        }
        foreach (var mod in _vm.Form.ModList)
        {
            mod.Selected = _vm.Form.AllCheck;
        }
    }

    [RelayCommand]
    private void ShowMinMaxMods(object commandParameter)
    {
        if (_vm.Form.ModList.Count is 0)
        {
            return;
        }
        foreach (var mod in _vm.Form.ModList)
        {
            if (mod.Min.Length > 0)
            {
                mod.PreferMinMax = _vm.ShowMinMax;
            }
        }
    }

    [RelayCommand]
    private void UpdateMinimized(object commandParameter)
    {
        _vm.Form.Minimized = !_vm.Form.Minimized;
    }

    [RelayCommand]
    private static void WindowLoaded(object commandParameter)
    {
        _serviceProvider.GetRequiredService<INavigationService>().SetMainHandle(commandParameter);
    }

    [RelayCommand]
    private static void WindowClosed(object commandParameter)
    {
        //nothing
    }

    [RelayCommand]
    private void WindowDeactivated(object commandParameter)
    {
        if (_vm.Form is not null && _dm.Config.Options.Autoclose)
        {
            _serviceProvider.GetRequiredService<INavigationService>().CloseMainView();
        }
    }

    [RelayCommand]
    private static void WindowActivated(object commandParameter)
    {
        //nothing
    }

    /// <summary>
    /// Starts the visual cooldown indicator for the refresh button
    /// </summary>
    /// <param name="duration">Duration of the cooldown</param>
    private void StartRefreshCooldown(TimeSpan duration)
    {
        // Stop existing timer if running
        _cooldownTimer?.Dispose();
        
        // Initialize cooldown tracking
        _cooldownStartTime = DateTime.Now;
        _cooldownDuration = duration;
        
        // Set initial UI state
        _vm.Form.IsRefreshOnCooldown = true;
        _vm.Form.RefreshCooldownProgress = 100.0; // Start at 100%, diminish to 0
        
        // Create and start timer for smooth updates
        _cooldownTimer = new Timer(OnCooldownTimerTick, null, 0, 50); // 50ms for smooth animation
    }

    /// <summary>
    /// Updates the cooldown progress and handles completion
    /// </summary>
    private void OnCooldownTimerTick(object state)
    {
        var elapsed = DateTime.Now - _cooldownStartTime;
        var progress = 1.0 - (elapsed.TotalMilliseconds / _cooldownDuration.TotalMilliseconds);
        
        if (progress <= 0)
        {
            // Cooldown completed
            _cooldownTimer?.Dispose();
            _cooldownTimer = null;
            _vm.Form.IsRefreshOnCooldown = false;
            _vm.Form.RefreshCooldownProgress = 0.0;
        }
        else
        {
            // Update progress (100 = full, 0 = empty)
            _vm.Form.RefreshCooldownProgress = Math.Max(0, progress * 100.0);
        }
    }
}
