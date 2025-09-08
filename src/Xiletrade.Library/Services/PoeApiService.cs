using Microsoft.Extensions.DependencyInjection;
using System;
using System.Linq;
using System.Timers;
using Xiletrade.Library.Services.Interface;
using Xiletrade.Library.ViewModels.Main;

namespace Xiletrade.Library.Services;

/// <summary>Service used to handle behaviours when querying PoE trade APIs.</summary>
public sealed class PoeApiService
{
    private static IServiceProvider _serviceProvider;
    private static RateLimiterService _rateLimiter;

    // static members != DI
    private static MainViewModel _vm;
    private static Timer CooldownTimer { get; } = new(1000);

    private static int TimerValue { get; set; } = 0;
    private static int Search { get; set; } = 0;
    private static int Bulk { get; set; } = 0;
    private static int Fetch { get; set; } = 0;

    internal bool IsCooldownEnabled => CooldownTimer.Enabled;

    /// <summary>Get current rate limit usage information.</summary>
    internal (double searchUsage, double fetchUsage, double exchangeUsage) GetRateLimitUsage()
    {
        if (_rateLimiter == null)
            return (0, 0, 0);

        return (
            _rateLimiter.GetUsagePercentage("trade_search"),
            _rateLimiter.GetUsagePercentage("trade_fetch"),
            _rateLimiter.GetUsagePercentage("trade_exchange")
        );
    }

    /// <summary>Check if rate limiting is active and approaching limits.</summary>
    internal bool IsApproachingRateLimit()
    {
        if (_rateLimiter == null)
            return false;

        var (searchUsage, fetchUsage, exchangeUsage) = GetRateLimitUsage();
        return searchUsage > 70 || fetchUsage > 70 || exchangeUsage > 70;
    }

    /// <summary>Update rate limit usage properties in the UI.</summary>
    private static void UpdateRateLimitUsage()
    {
        if (_rateLimiter != null && _vm?.Form != null)
        {
            _vm.Form.SearchRateLimitUsage = _rateLimiter.GetUsagePercentage("trade_search");
            _vm.Form.FetchRateLimitUsage = _rateLimiter.GetUsagePercentage("trade_fetch");
            _vm.Form.ExchangeRateLimitUsage = _rateLimiter.GetUsagePercentage("trade_exchange");
            
            // Update enabled status from config
            var dm = _serviceProvider?.GetService<DataManagerService>();
            if (dm?.Config?.Options != null)
            {
                _vm.Form.RateLimitEnabled = dm.Config.Options.RateLimitEnabled;
            }
        }
    }

    /// <summary>Start periodic rate limit usage updates.</summary>
    internal static void StartRateLimitMonitoring()
    {
        // Update rate limit usage every 500ms for smooth UI updates
        var timer = new Timer(500);
        timer.Elapsed += (sender, e) => 
        {
            _serviceProvider?.GetRequiredService<INavigationService>()?.DelegateActionToUiThread(UpdateRateLimitUsage);
        };
        timer.Start();
    }

    public PoeApiService(IServiceProvider service)
    {
        _serviceProvider = service;
        _vm = _serviceProvider.GetRequiredService<MainViewModel>();
        _rateLimiter = _serviceProvider.GetService<RateLimiterService>();
        CooldownTimer.Elapsed += Cooldown_Tick;
        StartRateLimitMonitoring();
    }

    internal void UpdateCooldown(string timeout)
    {
        var timeouts = timeout.Split(':');
        if (timeouts.Length is 4)
        {
            int searchCd = StringToInt(timeouts[1]);
            if (searchCd >= 0) Search = searchCd;
            int fetchCd = StringToInt(timeouts[2]);
            if (fetchCd >= 0) Fetch = fetchCd;
            int bulkCd = StringToInt(timeouts[3]);
            if (bulkCd >= 0) Bulk = bulkCd;
        }
    }

    internal void ApplyCooldown()
    {
        int cooldown = GetMaxCooldown();
        if (cooldown > TimerValue)
        {
            if (CooldownTimer.Enabled)
            {
                CooldownTimer.Stop();
            }

            TimerValue = cooldown;
            CooldownTimer.Start();
            _vm.Form.Freeze = true;

            // If rate limiter is available, also reset its tracking for the affected endpoints
            if (_rateLimiter != null)
            {
                if (Search > 0) _rateLimiter.ResetEndpoint("trade_search");
                if (Fetch > 0) _rateLimiter.ResetEndpoint("trade_fetch");
                if (Bulk > 0) _rateLimiter.ResetEndpoint("trade_exchange");
            }

            System.Threading.Thread.Sleep(1000 * (cooldown + 1));
        }
    }

    private static readonly Action cooldownAction = new(() =>
    {
        DecrementCooldown();
        UpdateRateLimitUsage();

        if (TimerValue > 0)
        {
            // Show both cooldown and rate limit usage if available
            string rateText = Resources.Resources.Main184_rateLimit + " " + TimerValue + "s";
            if (_rateLimiter != null)
            {
                var searchUsage = _rateLimiter.GetUsagePercentage("trade_search");
                var fetchUsage = _rateLimiter.GetUsagePercentage("trade_fetch");
                if (searchUsage > 70 || fetchUsage > 70)
                {
                    rateText += $" (Usage: S:{searchUsage:F0}% F:{fetchUsage:F0}%)";
                }
            }
            _vm.Form.RateText = rateText;
            TimerValue--;
            return;
        }
        _vm.Form.RateText = string.Empty;
        _vm.Form.Freeze = false;
        CooldownTimer.Stop();
    });

    private static void Cooldown_Tick(object sender, EventArgs e)
    {
        _serviceProvider.GetRequiredService<INavigationService>().DelegateActionToUiThread(cooldownAction);
    }

    private static int GetMaxCooldown()
    {
        int[] allCooldowns = [Fetch, Bulk, Search];
        return allCooldowns.Max();
    }

    private static void DecrementCooldown()
    {
        if (Fetch > 0) --Fetch;
        if (Bulk > 0) --Bulk;
        if (Search > 0) --Search;
        System.Diagnostics.Debug.WriteLine("COOLDOWN - Timer:" + TimerValue
            + " Fetch:" + Fetch + " Bulk:" + Bulk + " Search:" + Search);
    }

    private static int StringToInt(string timeout)
    {
        bool ok = int.TryParse(timeout, System.Globalization.NumberStyles.Any,
                System.Globalization.CultureInfo.InvariantCulture, out int cd);
        return ok ? cd : -1;
    }
}
