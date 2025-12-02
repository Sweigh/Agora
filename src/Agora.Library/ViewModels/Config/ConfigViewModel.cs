using CommunityToolkit.Mvvm.ComponentModel;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Threading;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Serializable;
using Agora.Library.Services;
using Agora.Library.Services.Interface;
using Agora.Library.Shared;
using Agora.Library.ViewModels.Command;
using Agora.Library.ViewModels.Main;

namespace Agora.Library.ViewModels.Config;

public sealed partial class ConfigViewModel : ViewModelBase
{
    private static IServiceProvider _serviceProvider;
    private readonly DataManagerService _dm;

    [ObservableProperty]
    private bool canSave = true;

    [ObservableProperty]
    private double viewScale = 1;

    [ObservableProperty]
    private string version = Common.GetFileVersion();

    [ObservableProperty]
    private GeneralViewModel general = new();

    [ObservableProperty]
    private CommonKeysViewModel commonKeys;

    [ObservableProperty]
    private AdditionalKeysViewModel additionalKeys;

    [ObservableProperty]
    private RateLimitViewModel rateLimit;

    public ConfigCommand Commands { get; private set; }

    // members
    internal ConfigData Config { get; set; }
    internal string ConfigBackup { get; set; }

    public ConfigViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        Commands = new(this, _serviceProvider);

        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
        ConfigBackup = _dm.LoadConfiguration(Strings.File.Config); //parentWindow
        // Use current in-memory config (which has detected game version from auto-detection)
        // ConfigBackup preserves the original saved state for "revert to default" functionality
        Config = Json.Deserialize<ConfigData>(Json.Serialize<ConfigData>(_dm.Config));

        // English only - other languages removed
        General.Language = new()
        {
            new(Lang.English, "English")
        };

        General.Gateway = new()
        {
            "EN", "KR", "FR", "ES", "DE",
            "BR", "RU", "TH", "TW", "CN",
            "JP"
        };

        RateLimit = new RateLimitViewModel(_serviceProvider);
        
        Initialize();
    }

    internal void Initialize(bool initIndexCollections = true)
    {
        InitLeagueList();
        InitMarketList();

        ViewScale = General.ViewScale = Config.Options.Scale;
        General.OpacityLevel = Config.Options.Opacity;
        General.AutoCloseMain = Config.Options.Autoclose;

        if (initIndexCollections)
        {
            General.LanguageIndex = 0; // Always English
            General.GatewayIndex = Config.Options.Gateway;
            General.GameIndex = Config.Options.GameVersion;
            General.MarketIndex = Config.Options.DefaultMarketIndex;
        }

        General.SearchDayLimit = Config.Options.SearchBeforeDay;
        General.MaxFetch = Config.Options.SearchFetchDetail;
        General.TimeoutRequest = Config.Options.TimeoutTradeApi;

        General.BtnUpdateEnable = true;

        General.StartupMessage = Config.Options.DisableStartupMessage;
        General.RegroupResults = Config.Options.HideSameOccurs;
        General.CheckCorrupted = Config.Options.AutoSelectCorrupt;
        General.CheckPseudoAffix = Config.Options.AutoSelectPseudo;
        General.ByBaseType = Config.Options.SearchByType;
        General.AutoUpdate = Config.Options.CheckUpdates;
        General.AutoFilter = Config.Options.CheckFilters;
        General.CheckTotalLife = Config.Options.AutoSelectLife;
        General.CheckGlobalEs = Config.Options.AutoSelectGlobalEs;
        General.CheckTotalResists = Config.Options.AutoSelectRes;
        General.CheckTotalArmourStats = Config.Options.AutoSelectArEsEva;
        General.CheckTotalDps = Config.Options.AutoSelectDps;
        General.CheckMinTier = Config.Options.AutoSelectMinTierValue;
        General.CheckMinPercentage = Config.Options.AutoSelectMinPercentValue;
        General.CheckExplicitsUniques = Config.Options.AutoCheckUniques;
        General.CheckExplicitsNonUniques = Config.Options.AutoCheckNonUniques;
        General.CheckImplicits = Config.Options.AutoCheckImplicits;
        General.CheckEnchants = Config.Options.AutoCheckEnchants;
        General.CheckCrafted = Config.Options.AutoCheckCrafted;
        General.CheckCorruptions = Config.Options.AutoCheckCorruptions;
        General.DevMode = Config.Options.DevMode;
        General.AutoWhisper = Config.Options.Autopaste;
        General.CtrlWheel = Config.Options.CtrlWheel;

        // Initialize install paths
        General.Poe1InstallPath = Config.Options.Poe1InstallPath ?? "";
        General.Poe2InstallPath = Config.Options.Poe2InstallPath ?? "";

        // Initialize version info
        RefreshVersionInfo();

        InitShortcuts();
    }

    /// <summary>
    /// Refreshes the version information display for both PoE1 and PoE2.
    /// Uses current UI values (not saved config) so updates show immediately.
    /// </summary>
    internal void RefreshVersionInfo()
    {
        var versionService = _serviceProvider.GetRequiredService<DataVersionService>();

        // Pass current UI values instead of relying on saved config
        General.Poe1LocalDataVersion = versionService.GetLocalDataVersion(isPoe2: false);
        General.Poe1InstalledGameVersion = versionService.GetInstalledGameVersion(isPoe2: false, General.Poe1InstallPath);
        General.Poe1DataGeneratedAt = versionService.GetDataGeneratedAt(isPoe2: false);
        General.Poe1UpdateEnabled = !versionService.IsDataUpToDate(isPoe2: false, General.Poe1InstallPath) && !General.Poe1Updating;

        General.Poe2LocalDataVersion = versionService.GetLocalDataVersion(isPoe2: true);
        General.Poe2InstalledGameVersion = versionService.GetInstalledGameVersion(isPoe2: true, General.Poe2InstallPath);
        General.Poe2DataGeneratedAt = versionService.GetDataGeneratedAt(isPoe2: true);
        General.Poe2UpdateEnabled = !versionService.IsDataUpToDate(isPoe2: true, General.Poe2InstallPath) && !General.Poe2Updating;
    }

    internal void InitLeagueList()
    {
        if (_dm.League.Result.Length >= 2)
        {
            General.League.Clear();
            foreach (LeagueResult res in _dm.League.Result)
            {
                General.League.Add(res.Id);
            }
        }
        int leagueIdx = General.League.IndexOf(_dm.Config.Options.League);
        General.LeagueIndex = leagueIdx == -1 ? 0 : leagueIdx;
    }

    internal void InitMarketList()
    {
        General.Market.Clear();
        // Same user-friendly options for both PoE1 and PoE2
        // The index maps to API values via Strings.Status.GetApiValue()
        General.Market.Add("Both");      // API: available - instant buyout OR seller online
        General.Market.Add("In-Person"); // API: online - seller must be online
        General.Market.Add("Instant");   // API: securable - instant buyout only
        General.Market.Add("Any");       // API: any - all listings including offline
    }

    internal void SaveConfigForm()
    {
        Config.Options.Language = General.LanguageIndex;
        Config.Options.Gateway = General.GatewayIndex;
        Config.Options.Scale = General.ViewScale;
        Config.Options.Opacity = General.OpacityLevel;
        Config.Options.Autoclose = General.AutoCloseMain;

        Thread.CurrentThread.CurrentUICulture = new CultureInfo(Strings.Culture[Config.Options.Language]);

        Config.Options.League = General.League[General.LeagueIndex];
        Config.Options.GameVersion = General.GameIndex;
        Config.Options.DefaultMarketIndex = General.MarketIndex;

        Config.Options.SearchBeforeDay = General.SearchDayLimit;
        Config.Options.SearchFetchDetail = General.MaxFetch;
        Config.Options.TimeoutTradeApi = General.TimeoutRequest;

        Config.Options.DisableStartupMessage = General.StartupMessage;
        Config.Options.HideSameOccurs = General.RegroupResults;
        Config.Options.AutoSelectCorrupt = General.CheckCorrupted;
        Config.Options.AutoSelectPseudo = General.CheckPseudoAffix;
        Config.Options.SearchByType = General.ByBaseType;
        Config.Options.CheckUpdates = General.AutoUpdate;
        Config.Options.CheckFilters = General.AutoFilter;


        Config.Options.AutoSelectLife = General.CheckTotalLife;
        Config.Options.AutoSelectGlobalEs = General.CheckGlobalEs;
        Config.Options.AutoSelectRes = General.CheckTotalResists;
        Config.Options.AutoSelectArEsEva = General.CheckTotalArmourStats;
        Config.Options.AutoSelectDps = General.CheckTotalDps;
        Config.Options.AutoSelectMinTierValue = General.CheckMinTier;
        Config.Options.AutoSelectMinPercentValue = General.CheckMinPercentage;

        Config.Options.AutoCheckUniques = General.CheckExplicitsUniques;
        Config.Options.AutoCheckNonUniques = General.CheckExplicitsNonUniques;
        Config.Options.AutoCheckImplicits = General.CheckImplicits;
        Config.Options.AutoCheckEnchants = General.CheckEnchants;
        Config.Options.AutoCheckCrafted = General.CheckCrafted;
        Config.Options.AutoCheckCorruptions = General.CheckCorruptions;
        Config.Options.DevMode = General.DevMode;
        Config.Options.Autopaste = General.AutoWhisper;
        Config.Options.CtrlWheel = General.CtrlWheel;

        // Save install paths
        Config.Options.Poe1InstallPath = General.Poe1InstallPath ?? "";
        Config.Options.Poe2InstallPath = General.Poe2InstallPath ?? "";

        var listKv = GetListHotkey();
        var listKvValue = GetListHotkeyWithValue();
        var listKvChat = GetListHotkeyChat();

        foreach (var item in Config.Shortcuts)
        {
            if (item.Fonction is Strings.Feature.chatkey 
                && AdditionalKeys.ChatKey.Hotkey.Length > 0)
            {
                item.Keycode = VerifyKeycode(AdditionalKeys.ChatKey, item.Keycode);
                continue;
            }
            if (listKv.ContainsKey(item.Fonction))
            {
                var hkVm = listKv.GetValueOrDefault(item.Fonction);
                item.Modifier = GetModCode(hkVm.Hotkey);
                item.Keycode = VerifyKeycode(hkVm, item.Keycode);
                item.Enable = hkVm.IsEnable;
                continue;
            }
            if (listKvValue.ContainsKey(item.Fonction))
            {
                var hkVm = listKvValue.GetValueOrDefault(item.Fonction);
                item.Modifier = GetModCode(hkVm.Hotkey);
                item.Keycode = VerifyKeycode(hkVm, item.Keycode);
                item.Value = hkVm.Val;
                item.Enable = hkVm.IsEnable;
                continue;
            }
            if (listKvChat.ContainsKey(item.Fonction))
            {
                var hkVm = listKvChat.GetValueOrDefault(item.Fonction);
                item.Modifier = GetModCode(hkVm.Hotkey);
                item.Keycode = VerifyKeycode(hkVm, item.Keycode);
                item.Value = hkVm.ListIndex.ToString();
                item.Enable = hkVm.IsEnable;
            }
        }

        // Save rate limit settings
        RateLimit?.SaveToConfig();

        string configToSave = Json.Serialize<ConfigData>(Config);

        var hk = _serviceProvider.GetRequiredService<HotKeyService>();
        hk.DisableHotkeys();
        _dm.SaveConfiguration(configToSave); // parentWindow
        hk.EnableHotkeys();

        // Update taskbar tooltip with new league/game info
        var mainVm = _serviceProvider.GetRequiredService<MainViewModel>();
        mainVm.UpdateNotifyTooltip();
    }

    internal void InitShortcuts()
    {
        CommonKeys = new(_serviceProvider);
        AdditionalKeys = new(_serviceProvider);

        for (int i = 0; i < Config.ChatCommands.Length; i++)
        {
            var cmd = Config.ChatCommands[i]?.Command;
            if (Config.ChatCommands[i] is null || cmd.Length is 0)
            {
                continue;
            }
            cmd = "/" + cmd;
            AdditionalKeys.ChatCommandFirst.List.Add(cmd);
            AdditionalKeys.ChatCommandSecond.List.Add(cmd);
            AdditionalKeys.ChatCommandThird.List.Add(cmd);
        }

        var kc = _serviceProvider.GetRequiredService<System.ComponentModel.TypeConverter>();

        var listKv = GetListHotkey();
        var listKvValue = GetListHotkeyWithValue();
        var listKvChat = GetListHotkeyChat();

        foreach (var item in Config.Shortcuts)
        {
            if (item.Fonction is Strings.Feature.chatkey)
            {
                AdditionalKeys.ChatKey.Hotkey = kc.ConvertToInvariantString(item.Keycode);
                continue;
            }
            if (listKv.ContainsKey(item.Fonction))
            {
                UpdateHotkey(item, listKv.GetValueOrDefault(item.Fonction));
                continue;
            }
            if (listKvValue.ContainsKey(item.Fonction))
            {
                UpdateHotkey(item, listKvValue.GetValueOrDefault(item.Fonction), haveValue: true);
                continue;
            }
            if (listKvChat.ContainsKey(item.Fonction))
            {
                UpdateHotkey(item, listKvChat.GetValueOrDefault(item.Fonction), isChat: true);
            }
        }
    }

    private static void UpdateHotkey(ConfigShortcut item, HotkeyViewModel hkVm, bool haveValue = false, bool isChat = false)
    {
        hkVm.IsEnable = item.Enable;
        if (item.Keycode > 0)
        {
            var kc = _serviceProvider.GetRequiredService<System.ComponentModel.TypeConverter>();
            hkVm.Hotkey = GetModText(item.Modifier) + kc.ConvertToInvariantString(item.Keycode);
            if (isChat)
            {
                hkVm.ListIndex = int.Parse(item.Value, CultureInfo.InvariantCulture);
                return;
            }
            if (haveValue)
            {
                hkVm.Val = item.Value;
                return;
            }
        }
    }

    private Dictionary<string, HotkeyViewModel> GetListHotkey()
    {
        Dictionary<string, HotkeyViewModel> listKv = new()
        {
            { Strings.Feature.run, CommonKeys.PriceCheck },
            { Strings.Feature.bulk, CommonKeys.OpenBulk },
            { Strings.Feature.config, CommonKeys.OpenConfig },
            { Strings.Feature.close, CommonKeys.CloseWindow },
            { Strings.Feature.syndicate, CommonKeys.OpenSyndicate },
            { Strings.Feature.incursion, CommonKeys.OpenIncursion },
            { Strings.Feature.tcp, CommonKeys.TcpLogout },
            { Strings.Feature.wiki, CommonKeys.OpenWiki },
            { Strings.Feature.ninja, CommonKeys.OpenNinja },
            { Strings.Feature.lab, CommonKeys.OpenPoeLab },
            { Strings.Feature.poedb, CommonKeys.OpenPoeDb },
            { Strings.Feature.coe, CommonKeys.OpenCoe },
            { Strings.Feature.regex, CommonKeys.OpenRegexManager },
            { Strings.Feature.hideout, AdditionalKeys.Hideout },
            { Strings.Feature.whispertrade, AdditionalKeys.PasteWhisper },
            { Strings.Feature.exitchar, AdditionalKeys.CharSelection },
            { Strings.Feature.invlast, AdditionalKeys.InviteLast },
            { Strings.Feature.tradelast, AdditionalKeys.TradeLast },
            { Strings.Feature.whoislast, AdditionalKeys.WhoisLast }
        };
        return listKv;
    }

    private Dictionary<string, HotkeyViewModel> GetListHotkeyWithValue()
    {
        Dictionary<string, HotkeyViewModel> listKvValue = new()
        {
            { Strings.Feature.link1, CommonKeys.OpenCustomFirst },
            { Strings.Feature.link2, CommonKeys.OpenCustomSecond },
            { Strings.Feature.replylast, AdditionalKeys.ReplyLast },
            { Strings.Feature.tradechan, AdditionalKeys.TradeChan },
            { Strings.Feature.globalchan, AdditionalKeys.GlobalChan },
            { Strings.Feature.invite, AdditionalKeys.PartyInvite },
            { Strings.Feature.kick, AdditionalKeys.PartyKick },
            { Strings.Feature.leave, AdditionalKeys.PartyLeave },
            { Strings.Feature.afk, AdditionalKeys.SetAfk },
            { Strings.Feature.autoreply, AdditionalKeys.SetAutoReply },
            { Strings.Feature.dnd, AdditionalKeys.SetDnd }
        };

        return listKvValue;
    }

    private Dictionary<string, HotkeyViewModel> GetListHotkeyChat()
    {
        Dictionary<string, HotkeyViewModel> listKvChat = new()
        {
            { Strings.Feature.chat1, AdditionalKeys.ChatCommandFirst },
            { Strings.Feature.chat2, AdditionalKeys.ChatCommandSecond },
            { Strings.Feature.chat3, AdditionalKeys.ChatCommandThird }
        };
        return listKvChat;
    }

    private static int GetModCode(string modifier) => _serviceProvider.GetRequiredService<INavigationService>().GetModifierCode(modifier);

    private static string GetModText(int modifier) => _serviceProvider.GetRequiredService<INavigationService>().GetModifierText(modifier);

    private static int VerifyKeycode(HotkeyViewModel hotkey, int keycode)
    {
        var kc = _serviceProvider.GetRequiredService<System.ComponentModel.TypeConverter>();
        string modRet = string.Empty;
        try
        {
            if (string.IsNullOrEmpty(hotkey.Hotkey)) return 0;

            string key;
            if (hotkey.Hotkey.Contain('+'))
            {
                var idx = hotkey.Hotkey.LastIndexOf('+') + 1;
                modRet = hotkey.Hotkey.AsSpan(0, idx).ToString();
                key = hotkey.Hotkey.AsSpan(idx, hotkey.Hotkey.Length - idx).ToString();
            }
            else
            {
                key = hotkey.Hotkey;
            }
            return (int)kc.ConvertFromString(key);
        }
        catch
        {
            hotkey.Hotkey = modRet + kc.ConvertToString(keycode);
        }
        return keycode;
    }
}
