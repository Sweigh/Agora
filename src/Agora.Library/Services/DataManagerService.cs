using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.ViewModels;

namespace Agora.Library.Services;

/// <summary>Service (singleton) handling all serializable data in memory for Agora.</summary>
/// <remarks></remarks>
public sealed class DataManagerService
{
    private static IServiceProvider _serviceProvider;

    /// <summary>
    /// Gets the AppData path for storing user configuration.
    /// Returns %APPDATA%\Agora\Config.json
    /// </summary>
    private static string GetAppDataConfigPath()
    {
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        return Path.Combine(appData, "Agora", Strings.File.Config);
    }

    /// <summary>
    /// Gets the AppData path for storing data files (filters, leagues, generated files).
    /// Returns %APPDATA%\Agora\Data\
    /// </summary>
    internal static string GetAppDataDataPath()
    {
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        return Path.Combine(appData, "Agora", "Data");
    }

    /// <summary>
    /// Resolves the path to a data file, checking AppData first then falling back to bundled.
    /// </summary>
    /// <param name="fileName">The file name to resolve (e.g., "Bases.json")</param>
    /// <param name="bundledPath">The bundled path to fall back to (e.g., "Data\Lang\en-US\")</param>
    /// <returns>The resolved file path (AppData if exists, otherwise bundled)</returns>
    private static string ResolveDataFilePath(string fileName, string bundledPath)
    {
        var appDataPath = Path.Combine(GetAppDataDataPath(), fileName);
        if (File.Exists(appDataPath))
            return appDataPath;
        return Path.Combine(bundledPath, fileName);
    }

    /// <summary>
    /// Migrates config to AppData during initialization (before services are available).
    /// </summary>
    private static void MigrateConfigToAppData(string configJson, string appDataConfigPath)
    {
        try
        {
            var appDataDir = Path.GetDirectoryName(appDataConfigPath);
            if (!Directory.Exists(appDataDir))
            {
                Directory.CreateDirectory(appDataDir);
            }
            File.WriteAllText(appDataConfigPath, configJson, Encoding.UTF8);
        }
        catch
        {
            // Silently fail during migration - will use in-memory config
            // User can save explicitly later to create the file
        }
    }

    /// <summary>
    /// Merges missing shortcuts from DefaultConfig.json into the user's config.
    /// This ensures users get new shortcuts added in updates (like ESC to close).
    /// </summary>
    private void MergeMissingShortcuts(string appPath)
    {
        try
        {
            var defaultConfigPath = appPath + Strings.File.DefaultConfig;
            if (!File.Exists(defaultConfigPath) || Config?.Shortcuts == null)
                return;

            var defaultConfigJson = File.ReadAllText(defaultConfigPath, Encoding.UTF8);
            var defaultConfig = Json.Deserialize<ConfigData>(defaultConfigJson);

            if (defaultConfig?.Shortcuts == null || defaultConfig.Shortcuts.Length == 0)
                return;

            // Find shortcuts in DefaultConfig that don't exist in user config (by fonction name)
            var existingFonctions = new HashSet<string>(
                Config.Shortcuts.Select(s => s.Fonction ?? ""),
                StringComparer.OrdinalIgnoreCase);

            var missingShortcuts = defaultConfig.Shortcuts
                .Where(s => !string.IsNullOrEmpty(s.Fonction) && !existingFonctions.Contains(s.Fonction))
                .ToList();

            if (missingShortcuts.Count > 0)
            {
                // Add missing shortcuts to user config
                var updatedShortcuts = Config.Shortcuts.ToList();
                updatedShortcuts.AddRange(missingShortcuts);
                Config.Shortcuts = updatedShortcuts.ToArray();

                // Save the updated config to persist the new shortcuts
                var appDataConfigPath = GetAppDataConfigPath();
                var updatedJson = Json.Serialize<ConfigData>(Config);
                MigrateConfigToAppData(updatedJson, appDataConfigPath);
            }
        }
        catch
        {
            // Silently fail - user can manually configure shortcuts
        }
    }

    public ConfigData Config { get; private set; }
    internal FilterData Filter { get; private set; }
    internal FilterData FilterEn { get; private set; }

    /// <summary>
    /// Pre-materialized list of all filter entries for fast lookups.
    /// Avoids repeated SelectMany calls which has significant overhead.
    /// </summary>
    internal IReadOnlyList<FilterResultEntrie> AllFilterEntries { get; private set; }

    /// <summary>
    /// Pre-materialized list of all English filter entries for fast lookups.
    /// </summary>
    internal IReadOnlyList<FilterResultEntrie> AllFilterEntriesEn { get; private set; }
    internal ParserData Parser { get; private set; }
    internal LeagueData League { get; private set; }
    internal LeagueData LeaguePoe1 { get; private set; }
    internal LeagueData LeaguePoe2 { get; private set; }
    internal NinjaState NinjaState { get; private set; }

    /// <summary>
    /// Event fired when game version changes (for tooltip and UI updates).
    /// Parameter is true for PoE2, false for PoE1.
    /// </summary>
    public event Action<bool> GameVersionChanged;
    
    internal IEnumerable<BaseResultData> Bases { get; private set; } = null;
    internal IEnumerable<BaseResultData> Mods { get; private set; } = null;
    internal IEnumerable<WordResultData> Words { get; private set; } = null;
    internal IEnumerable<GemResultData> Gems { get; private set; }
    internal IEnumerable<BaseResultData> Monsters { get; private set; } = null;
    internal IEnumerable<CurrencyResultData> Currencies { get; private set; } = null;
    internal IEnumerable<CurrencyResultData> CurrenciesEn { get; private set; } = null;
    internal IEnumerable<DivTiersResult> DivTiers { get; private set; } = null;
    internal IEnumerable<DustLevel> DustLevel { get; private set; }

    //temp
    internal IEnumerable<WordResultData> WordsGateway { get; private set; } = null;
    internal IEnumerable<BaseResultData> BasesGateway { get; private set; } = null;
    internal IEnumerable<CurrencyResultData> CurrenciesGateway { get; private set; } = null;

    public DataManagerService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        TryInit(refreshLeagues: true);  // Refresh league data from API on startup
    }

    /// <summary>
    /// Will initialize all data settings and shutdown application if an error is encountered.
    /// </summary>
    /// <param name="serviceProvider">Optional service provider to set</param>
    /// <param name="refreshLeagues">If true, starts async league refresh from GGG API after init</param>
    internal void TryInit(IServiceProvider serviceProvider = null, bool refreshLeagues = false)
    {
        if (serviceProvider is not null)
        {
            _serviceProvider = serviceProvider;
        }
        if (!InitSettings())
        {
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(Resources.Resources.Main118_Closing, Resources.Resources.Main187_Fatalerror, MessageStatus.Exclamation);
            _serviceProvider.GetRequiredService<INavigationService>().ShutDownAgora();
            return;
        }

        // Fire-and-forget API data refresh if requested (startup refresh)
        if (refreshLeagues)
        {
            _ = RefreshApiDataAsync();
        }
    }

    /// <summary>
    /// Refreshes all API data (Leagues, Filters, Currency) from GGG servers.
    /// Runs all updates in parallel for faster loading.
    /// </summary>
    public async Task RefreshApiDataAsync()
    {
        try
        {
            int gateway = Config.Options.Gateway;

            // Run all API updates in parallel for faster loading
            // Download data for BOTH PoE1 and PoE2 regardless of which client is running
            var tasks = new List<Task>
            {
                // League updates (both games)
                DataUpdaterService.LeaguesUpdateForGame(gateway, isPoe2: false, _serviceProvider),
                DataUpdaterService.LeaguesUpdateForGame(gateway, isPoe2: true, _serviceProvider),
                // Filter updates (both games)
                DataUpdaterService.FilterDataUpdatesAsync(gateway, isPoe2: false, _serviceProvider),
                DataUpdaterService.FilterDataUpdatesAsync(gateway, isPoe2: true, _serviceProvider),
                // Currency updates (both games)
                DataUpdaterService.CurrencyUpdateAsync(gateway, isPoe2: false, _serviceProvider),
                DataUpdaterService.CurrencyUpdateAsync(gateway, isPoe2: true, _serviceProvider)
            };

            await Task.WhenAll(tasks);

            // Reload all data into memory after updates complete
            ReloadApiData(gateway);
        }
        catch (Exception ex)
        {
            // Log error but don't fail - use cached data
            System.Diagnostics.Debug.WriteLine($"Failed to refresh API data: {ex.Message}");
        }
    }

    /// <summary>
    /// Reloads API data (Leagues, Filters, Currency) from disk into memory.
    /// Called after API updates complete.
    /// </summary>
    private void ReloadApiData(int gateway)
    {
        try
        {
            string basePath = Path.GetFullPath("Data\\");
            string lang = $"Lang\\{Strings.Culture[Config.Options.Language]}\\";
            var filterPath = basePath + lang;

            // Reload leagues
            InitLeague(gateway);

            // Reload filters
            Filter = LoadFilter(ResolveDataFilePath(Strings.File.Filters, filterPath), Config.Options.GameVersion);
            var englishPath = basePath + $"Lang\\{Strings.Culture[0]}\\";
            FilterEn = LoadFilter(ResolveDataFilePath(Strings.File.Filters, englishPath), Config.Options.GameVersion);

            // Pre-materialize filter entries for fast lookups (avoids SelectMany overhead)
            MaterializeFilterEntries();

            // Reload currency
            Currencies = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, filterPath));
            CurrenciesEn = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, englishPath));

            if (Config.Options.Gateway != Config.Options.Language)
            {
                var langGateway = $"Lang\\{Strings.Culture[Config.Options.Gateway]}\\";
                var gatewayPath = basePath + langGateway;
                CurrenciesGateway = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, gatewayPath));
            }
        }
        catch (Exception ex)
        {
            System.Diagnostics.Debug.WriteLine($"Failed to reload API data: {ex.Message}");
        }
    }

    public bool InitConfig()
    {
        string configJson;
        var appDataConfigPath = GetAppDataConfigPath();
        string appPath = Path.GetFullPath("Data\\");

        // Check AppData first (persists across updates)
        if (File.Exists(appDataConfigPath))
        {
            configJson = File.ReadAllText(appDataConfigPath, Encoding.UTF8);
        }
        // Fall back to app directory Config.json (legacy location)
        else if (File.Exists(appPath + Strings.File.Config))
        {
            configJson = File.ReadAllText(appPath + Strings.File.Config, Encoding.UTF8);
            // Migrate to AppData immediately (SaveConfiguration may fail during init)
            MigrateConfigToAppData(configJson, appDataConfigPath);
        }
        // Fall back to DefaultConfig.json (fresh install)
        else
        {
            if (!File.Exists(appPath + Strings.File.DefaultConfig))
            {
                return false;
            }
            configJson = File.ReadAllText(appPath + Strings.File.DefaultConfig, Encoding.UTF8);
            // Save initial config to AppData
            MigrateConfigToAppData(configJson, appDataConfigPath);
        }

        Config = Json.Deserialize<ConfigData>(configJson);

        // Merge missing shortcuts from DefaultConfig (handles upgrades with new shortcuts)
        MergeMissingShortcuts(appPath);

        if (Config.Options.SearchFetchDetail > 80)
            Config.Options.SearchFetchDetail = 80;
        if (Config.Options.SearchFetchBulk > 80)
            Config.Options.SearchFetchBulk = 80;

        // Run game detection to determine active game
        // This allows auto-switching when a game client changes
        var detectedGameVersion = DetectActiveGameVersion();

        // Update in-memory config to detected game (does NOT save to disk)
        Config.Options.GameVersion = detectedGameVersion;

        var isPoe2 = detectedGameVersion == 1;
        var gateway = Config.Options.Gateway;
        Strings.Initialize(isPoe2, gateway);

        return true;
    }

    /// <summary>
    /// Detects which game version should be active based on running/focused PoE windows.
    /// Falls back to saved config if no game is detected.
    /// </summary>
    private int DetectActiveGameVersion()
    {
        try
        {
            // Create a local instance for detection (DI may not be fully set up yet at startup)
            var gameDetection = new GameDetectionService();
            gameDetection.RefreshState();

            // Priority 1: If a game is focused, use that one
            if (gameDetection.IsPoe1Focused)
                return 0;
            if (gameDetection.IsPoe2Focused)
                return 1;

            // Priority 2: If only one game is running, use that one
            if (gameDetection.IsPoe1Running && !gameDetection.IsPoe2Running)
                return 0;
            if (gameDetection.IsPoe2Running && !gameDetection.IsPoe1Running)
                return 1;

            // Priority 3: Use saved config value (or default based on configured paths)
            if (gameDetection.IsPoe1Running && gameDetection.IsPoe2Running)
            {
                // Both running - use config value
                return Config.Options.GameVersion;
            }

            // No game running - use saved config value
            return Config.Options.GameVersion;
        }
        catch
        {
            // If detection fails, fall back to saved config
            return Config.Options.GameVersion;
        }
    }
    
    public void InitLeague(int gateway)
    {
        string basePath = Path.GetFullPath("Data\\");
        string langGateway = "Lang\\" + Strings.Culture[gateway] + "\\";
        string bundledPath = basePath + langGateway;

        // Load both PoE1 and PoE2 leagues - check AppData first, fallback to bundled
        string poe1LeaguesFile = Strings.File.GetLeaguesFile(isPoe2: false);
        string poe1FilePath = ResolveDataFilePath(poe1LeaguesFile, bundledPath);
        string poe1Json = File.ReadAllText(poe1FilePath);
        LeaguePoe1 = Json.Deserialize<LeagueData>(poe1Json);

        string poe2LeaguesFile = Strings.File.GetLeaguesFile(isPoe2: true);
        string poe2FilePath = ResolveDataFilePath(poe2LeaguesFile, bundledPath);
        string poe2Json = File.ReadAllText(poe2FilePath);
        LeaguePoe2 = Json.Deserialize<LeagueData>(poe2Json);

        // Set active league based on current game version
        League = Strings.GetIsPoe2() ? LeaguePoe2 : LeaguePoe1;

        // Ensure Config.Options.League is valid for the active game
        // This handles startup when detected game differs from saved config
        if (League?.Result?.Length > 0)
        {
            var currentLeague = Config.Options.League;
            var leagueExists = League.Result.Any(l => l.Id == currentLeague);
            if (!leagueExists)
            {
                Config.Options.League = League.Result[0].Id;
            }
        }
    }

    /// <summary>
    /// Switches the active league list based on game version.
    /// Call this when game detection switches between PoE1 and PoE2.
    /// Also updates Config.Options.League if the current league isn't valid for the new game.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    public void SwitchActiveLeague(bool isPoe2)
    {
        League = isPoe2 ? LeaguePoe2 : LeaguePoe1;

        // Update Config.Options.League to a valid league from the new list
        if (League?.Result?.Length > 0)
        {
            var currentLeague = Config.Options.League;
            var leagueExists = League.Result.Any(l => l.Id == currentLeague);
            if (!leagueExists)
            {
                // Set to first league in the new list
                Config.Options.League = League.Result[0].Id;
            }
        }

        GameVersionChanged?.Invoke(isPoe2);
    }

    private bool InitSettings()
    {
        if (!InitConfig())
            return false;

        try
        {
            string basePath = Path.GetFullPath("Data\\");
            string lang = $"Lang\\{Strings.Culture[Config.Options.Language]}\\";            
            string langEn = $"Lang\\{Strings.Culture[0]}\\";

            var culture = System.Globalization.CultureInfo.CreateSpecificCulture(Strings.Culture[Config.Options.Language]);
            Thread.CurrentThread.CurrentUICulture = culture;
            TranslationViewModel.Instance.CurrentCulture = culture;

            // Static files - always load from bundled (no AppData override)
            DivTiers = LoadDivTiers(basePath + Strings.File.Divination);
            DustLevel = LoadDustLevel(basePath + Strings.File.DustLevel);

            var filterPath = basePath + lang;

            // Generated/downloaded files - check AppData first, fallback to bundled
            Bases = LoadBaseResults(ResolveDataFilePath(Strings.File.Bases, filterPath));
            Mods = LoadBaseResults(ResolveDataFilePath(Strings.File.Mods, filterPath));
            Words = LoadWordResults(ResolveDataFilePath(Strings.File.Words, filterPath));
            Filter = LoadFilter(ResolveDataFilePath(Strings.File.Filters, filterPath), Config.Options.GameVersion);
            Currencies = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, filterPath));

            // Static files - always load from bundled (no AppData override)
            Monsters = LoadBaseResults(filterPath + Strings.File.Monsters);
            Gems = LoadGemResults(filterPath + Strings.File.Gems);
            Parser = LoadParser(filterPath + Strings.File.ParsingRules);

            InitLeague(Config.Options.Gateway);

            if (Config.Options.Gateway != Config.Options.Language)
            {
                var langGateway = $"Lang\\{Strings.Culture[Config.Options.Gateway]}\\";
                var gatewayPath = basePath + langGateway;
                // Gateway files - check AppData first, fallback to bundled
                BasesGateway = LoadBaseResults(ResolveDataFilePath(Strings.File.Bases, gatewayPath));
                WordsGateway = LoadWordResults(ResolveDataFilePath(Strings.File.Words, gatewayPath));
                CurrenciesGateway = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, gatewayPath));
            }
            var englishPath = basePath + langEn;
            // English files - check AppData first, fallback to bundled
            FilterEn = LoadFilter(ResolveDataFilePath(Strings.File.Filters, englishPath), Config.Options.GameVersion);
            CurrenciesEn = LoadCurrencyResults(ResolveDataFilePath(Strings.File.Currency, englishPath));

            // Pre-materialize filter entries for fast lookups (avoids SelectMany overhead)
            MaterializeFilterEntries();
        }
        catch
        {
            return false;
        }

        return true;
    }

    /// <summary>
    /// Pre-materializes all filter entries into flat lists for fast lookups.
    /// This avoids the overhead of calling SelectMany repeatedly during item parsing.
    /// </summary>
    private void MaterializeFilterEntries()
    {
        AllFilterEntries = Filter?.Result?
            .SelectMany(r => r.Entries ?? Array.Empty<FilterResultEntrie>())
            .ToList()
            ?? new List<FilterResultEntrie>();

        AllFilterEntriesEn = FilterEn?.Result?
            .SelectMany(r => r.Entries ?? Array.Empty<FilterResultEntrie>())
            .ToList()
            ?? new List<FilterResultEntrie>();
    }

    private static List<BaseResultData> LoadBaseResults(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var baseData = Json.Deserialize<BaseData>(json);
        if (baseData is null || baseData.Result is null
            || baseData.Result.Length is 0 || baseData.Result[0].Data is null)
        {
            return new();
        }
        return [.. baseData.Result[0].Data];
    }

    private static List<CurrencyResultData> LoadCurrencyResults(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var currencyData = Json.Deserialize<CurrencyResult>(json);
        if (currencyData is null || currencyData.Result is null)
        {
            return new();
        }
        return [.. currencyData.Result];
    }

    private static FilterData LoadFilter(string filePath, int gameVersion)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var filterData = Json.Deserialize<FilterData>(json);
        if (filterData is null)
        {
            return new();
        }
        return filterData.ArrangeFilter(gameVersion);
    }

    private static List<DivTiersResult> LoadDivTiers(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var divData = Json.Deserialize<DivTiersData>(json);
        if (divData is null || divData.Result is null)
        {
            return new();
        }
        return [.. divData.Result];
    }

    private static List<DustLevel> LoadDustLevel(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var dustData = Json.Deserialize<DustData>(json);
        if (dustData is null || dustData.Level is null)
        {
            return new();
        }
        return [.. dustData.Level];
    }

    private static List<WordResultData> LoadWordResults(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var wordData = Json.Deserialize<WordData>(json);
        if (wordData is null || wordData.Result is null
            || wordData.Result.Length is 0 || wordData.Result[0].Data is null)
        {
            return new();
        }
        return [.. wordData.Result[0].Data];
    }

    private static List<GemResultData> LoadGemResults(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var gemData = Json.Deserialize<GemData>(json);
        if (gemData is null || gemData.Result is null
            || gemData.Result.Length is 0 || gemData.Result[0].Data is null)
        {
            return new();
        }
        return [.. gemData.Result[0].Data];
    }

    private static ParserData LoadParser(string filePath)
    {
        if (!File.Exists(filePath))
            throw new FileNotFoundException(filePath);

        var json = File.ReadAllText(filePath);
        var parserData = Json.Deserialize<ParserData>(json);
        if (parserData is null)
        {
            return new();
        }
        return parserData;
    }

    internal Task LoadNinjaStateAsync()
    {
        // poe.ninja removed their /api/data/index-state endpoint, so we generate
        // league state from the official PoE API league data instead
        NinjaState = GenerateCustomState();
        return Task.CompletedTask;
    }

    private NinjaState GenerateCustomState()
    {
        string leagueKind = League.Result[0].Id;
        var eventLeague = League.Result.FirstOrDefault(x => x.Text.Contain('(')
            && x.Text.Contain(')') && x.Text.Contain("00")) is not null;
        NinjaState state = new()
        {
            Leagues = [
                new() { Name = leagueKind, DisplayName = leagueKind, Url = leagueKind.ToLowerInvariant(), Hardcore = false, Indexed = true },
                new() { Name = "Hardcore " + leagueKind, DisplayName = "Hardcore " + leagueKind, Url = leagueKind.ToLowerInvariant() + "hc", Hardcore = true, Indexed = false },
                new() { Name = "Standard", DisplayName = "Standard", Url = "standard", Hardcore = false, Indexed = false },
                new() { Name = "Hardcore", DisplayName = "Hardcore", Url = "hardcore", Hardcore = true, Indexed = false }
            ]
        };
        if (eventLeague)
        {
            state = new()
            {
                Leagues = [..state.Leagues,
                    new() { Name = "Event", DisplayName = "Event", Url = "event", Hardcore = false, Indexed = false },
                    new() { Name = "EventHC", DisplayName = "EventHC", Url = "eventhc", Hardcore = true, Indexed = false }
                ]
            };
        }
        return state;
    }

    internal string LoadConfiguration(string configfile)
    {
        string config;
        try
        {
            string pathFile;

            // For Config.json, check AppData first (where user settings are stored)
            if (configfile == Strings.File.Config)
            {
                var appDataPath = GetAppDataConfigPath();
                if (File.Exists(appDataPath))
                {
                    pathFile = appDataPath;
                }
                else
                {
                    // Fall back to Data folder
                    pathFile = Path.GetFullPath("Data\\") + configfile;
                }
            }
            else
            {
                pathFile = Path.GetFullPath("Data\\") + configfile;
            }

            if (!File.Exists(pathFile))
                throw new FileNotFoundException(pathFile);

            config = File.ReadAllText(pathFile);
        }
        catch (Exception ex)
        {
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(ex.Message, Resources.Resources.Main118_Closing, MessageStatus.Exclamation);
            _serviceProvider.GetRequiredService<INavigationService>().ShutDownAgora();
            return null;
        }
        return config;
    }

    internal async Task<bool> SaveFileAsync(string content, string filePath)
    {
        try
        {
            await File.WriteAllTextAsync(filePath, content, Encoding.UTF8);
            return true;
        }
        catch (Exception ex)
        {
            var messageService = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            messageService.Show(ex.Message, "Error: file cannot be saved", MessageStatus.Exclamation);
            return false;
        }
    }

    /// <summary>
    /// Saves the current Config to disk.
    /// </summary>
    public bool SaveConfiguration()
    {
        var configToSave = Json.Serialize<ConfigData>(Config);
        return SaveConfiguration(configToSave);
    }

    internal bool SaveConfiguration(string configToSave)
    {
        var filePath = GetAppDataConfigPath();
        string configBackup = string.Empty;
        try
        {
            // Ensure AppData directory exists
            var appDataDir = Path.GetDirectoryName(filePath);
            if (!Directory.Exists(appDataDir))
            {
                Directory.CreateDirectory(appDataDir);
            }

            if (File.Exists(filePath))
            {
                configBackup = File.ReadAllText(filePath, Encoding.UTF8);
            }

            var newConfig = Json.Deserialize<ConfigData>(configToSave);
            string serialized = Json.Serialize<ConfigData>(newConfig);

            File.WriteAllText(filePath, serialized, Encoding.UTF8);
            Config = newConfig;

            return true;
        }
        catch (Exception ex)
        {
            try
            {
                if (configBackup.Length > 0)
                    File.WriteAllText(filePath, configBackup, Encoding.UTF8);
            }
            catch
            {
                //ignore
            }
            var service = _serviceProvider.GetRequiredService<IMessageAdapterService>();
            service.Show(ex.Message, "Error while saving configuration", MessageStatus.Exclamation);
        }
        return false;
    }

    internal AsyncObservableCollection<string> GetLeagueAsyncCollection()
    {
        AsyncObservableCollection<string> listLeague = new();

        if (League.Result.Length >= 2)
        {
            foreach (var league in League.Result)
            {
                listLeague.Add(league.Id);
            }
        }

        return listLeague;
    }

    internal int GetDefaultLeagueIndex()
    {
        var tempLeague = GetLeagueAsyncCollection();
        int idx = tempLeague.IndexOf(Config.Options.League);
        return idx > -1 ? idx : 0;
    }

    /// <summary>
    /// Returns true if at least one game path (PoE1 or PoE2) is configured.
    /// </summary>
    internal bool HasAnyGamePathConfigured()
    {
        return !string.IsNullOrEmpty(Config?.Options?.Poe1InstallPath)
            || !string.IsNullOrEmpty(Config?.Options?.Poe2InstallPath);
    }

    /// <summary>
    /// Returns true if PoE1 install path is configured.
    /// </summary>
    internal bool HasPoe1PathConfigured()
        => !string.IsNullOrEmpty(Config?.Options?.Poe1InstallPath);

    /// <summary>
    /// Returns true if PoE2 install path is configured.
    /// </summary>
    internal bool HasPoe2PathConfigured()
        => !string.IsNullOrEmpty(Config?.Options?.Poe2InstallPath);

    /// <summary>
    /// Determines the default game version based on configured paths.
    /// If both configured, defaults to PoE1 (0). If only one, uses that one.
    /// </summary>
    /// <returns>0 for PoE1, 1 for PoE2</returns>
    internal int GetDefaultGameFromPaths()
    {
        bool hasPoe1 = HasPoe1PathConfigured();
        bool hasPoe2 = HasPoe2PathConfigured();

        if (hasPoe2 && !hasPoe1)
            return 1; // Only PoE2 configured

        return 0; // PoE1 configured, or both, or neither (default to PoE1)
    }
}
