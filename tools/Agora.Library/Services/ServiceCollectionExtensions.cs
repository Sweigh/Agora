using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Services.Interface;
using Agora.Library.ViewModels;
using Agora.Library.ViewModels.Config;
using Agora.Library.ViewModels.Main;

namespace Agora.Library.Services;

public static class ServiceCollectionExtensions
{
    /// <summary>
    /// Add all library services.
    /// </summary>
    /// <remarks>
    /// Here we pass all cross platform related implementations
    /// </remarks>
    /// <param name="services"></param>
    /// <returns></returns>
    public static IServiceCollection AddLibraryServices(this IServiceCollection services, string args)
    {
        services.AddSingleton(s => new AgoraService(s, args))
            .AddSingleton<DataManagerService>()
            .AddSingleton<DataUpdaterService>()
            .AddSingleton<DataVersionService>()
            .AddSingleton<GameDetectionService>()
            .AddSingleton<PathValidationService>()
            .AddSingleton<WndProcService>()
            .AddSingleton<RateLimiterService>()
            .AddSingleton<NetService>()
            .AddSingleton<BatchFetchService>()
            .AddSingleton<PoeApiService>()
            .AddSingleton<Poe2ScoutService>()
            .AddSingleton<NinjaPricingService>()
            .AddSingleton<OAuthService>()
            .AddSingleton<CurrencyExchangeService>()
            .AddSingleton<HotKeyService>()
            .AddSingleton<ClipboardService>()
            .AddSingleton<IUpdateDownloader, UpdateDownloader>()
            .AddSingleton<IProtocolHandlerService, ProtocolHandlerService>()
            // Merchant History services
            .AddSingleton<PoeSessionService>()
            .AddSingleton<MerchantHistoryRepository>()
            .AddSingleton<MerchantHistoryService>()
            // viewmodels
            .AddSingleton<MainViewModel>()
            .AddScoped<ConfigViewModel>()
            .AddTransient<EditorViewModel>()
            .AddTransient<RegexManagerViewModel>();
        return services;
    }
}
