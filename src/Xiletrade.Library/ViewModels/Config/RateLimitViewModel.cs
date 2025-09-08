using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Microsoft.Extensions.DependencyInjection;
using System;
using Xiletrade.Library.Services;

namespace Xiletrade.Library.ViewModels.Config;

public sealed partial class RateLimitViewModel : ViewModelBase
{
    private readonly DataManagerService _dm;
    private readonly IServiceProvider _serviceProvider;

    [ObservableProperty]
    private bool rateLimitEnabled = true;

    [ObservableProperty]
    private int maxRequestsPerWindow = 8;

    [ObservableProperty]
    private int windowSizeSeconds = 5;

    [ObservableProperty]
    private int retryDelayMs = 1000;

    [ObservableProperty]
    private int maxRetries = 3;

    [ObservableProperty]
    private double backoffMultiplier = 2.0;

    [ObservableProperty]
    private bool batchFetchEnabled = true;

    public RateLimitViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
        LoadFromConfig();
    }

    private void LoadFromConfig()
    {
        if (_dm?.Config?.Options != null)
        {
            var options = _dm.Config.Options;
            RateLimitEnabled = options.RateLimitEnabled;
            MaxRequestsPerWindow = options.RateLimitMaxRequests;
            WindowSizeSeconds = options.RateLimitWindowSeconds;
            RetryDelayMs = options.RateLimitRetryDelayMs;
            MaxRetries = options.RateLimitMaxRetries;
            BackoffMultiplier = options.RateLimitBackoffMultiplier;
            BatchFetchEnabled = options.RateLimitBatchFetch;
        }
    }

    public void SaveToConfig()
    {
        if (_dm?.Config?.Options != null)
        {
            var options = _dm.Config.Options;
            options.RateLimitEnabled = RateLimitEnabled;
            options.RateLimitMaxRequests = MaxRequestsPerWindow;
            options.RateLimitWindowSeconds = WindowSizeSeconds;
            options.RateLimitRetryDelayMs = RetryDelayMs;
            options.RateLimitMaxRetries = MaxRetries;
            options.RateLimitBackoffMultiplier = BackoffMultiplier;
            options.RateLimitBatchFetch = BatchFetchEnabled;
            
            // Update the rate limiter service with new settings
            var rateLimiter = _serviceProvider.GetService<RateLimiterService>();
            rateLimiter?.SetEnabled(RateLimitEnabled);
        }
    }

    [RelayCommand]
    private void ResetToDefaults()
    {
        RateLimitEnabled = true;
        MaxRequestsPerWindow = 8;
        WindowSizeSeconds = 5;
        RetryDelayMs = 1000;
        MaxRetries = 3;
        BackoffMultiplier = 2.0;
        BatchFetchEnabled = true;
    }
}