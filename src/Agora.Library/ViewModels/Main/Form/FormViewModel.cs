using CommunityToolkit.Mvvm.ComponentModel;
using Microsoft.Extensions.DependencyInjection;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Threading.Tasks;
using Agora.Library.Models;
using Agora.Library.Models.Collections;
using Agora.Library.Models.Enums;
using Agora.Library.Models.Parser;
using Agora.Library.Services;
using Agora.Library.Shared;
using Agora.Library.ViewModels.Main.Currency;
using Agora.Library.ViewModels.Main.Form.Panel;

namespace Agora.Library.ViewModels.Main.Form;

public sealed partial class FormViewModel : ViewModelBase
{
    private static IServiceProvider _serviceProvider;
    private static bool _showMinMax;
    private readonly DataManagerService _dm;

    /// <summary>Maximum number of mods to display.</summary>
    private const int NB_MAX_MODS = 30;

    [ObservableProperty]
    private string itemName = string.Empty;

    [ObservableProperty]
    private string itemNameColor = string.Empty;

    [ObservableProperty]
    private string itemBaseType = string.Empty;

    [ObservableProperty]
    private string itemBaseTypeColor = string.Empty;

    [ObservableProperty]
    private double baseTypeFontSize = 12; // FontSize cannot be equal to 0

    [ObservableProperty]
    private string dps = string.Empty;

    [ObservableProperty]
    private string dpsTip = string.Empty;

    [ObservableProperty]
    private string dustValue = string.Empty;

    [ObservableProperty]
    private int corruptedIndex = 0;

    [ObservableProperty]
    private string rarityBox;

    [ObservableProperty]
    private bool byBase;

    [ObservableProperty]
    private bool itemTypeSelected; // Don't include item type in search by default

    [ObservableProperty]
    private bool raritySelected; // Don't filter by rarity by default (more flexible search)

    [ObservableProperty]
    private bool allCheck;

    [ObservableProperty]
    private string detail = string.Empty;

    [ObservableProperty]
    private PanelViewModel panel;

    [ObservableProperty]
    private AsyncObservableCollection<ModLineViewModel> modList = new();

    [ObservableProperty]
    private AsyncObservableCollection<string> corruption = new() { Resources.Resources.Main033_Any, Resources.Resources.Main034_No, Resources.Resources.Main035_Yes };

    [ObservableProperty]
    private AsyncObservableCollection<string> alternate = new() { Resources.Resources.General005_Any, Resources.Resources.General001_Anomalous, Resources.Resources.General002_Divergent,
        Resources.Resources.General003_Phantasmal }; // obsolete

    [ObservableProperty]
    private AsyncObservableCollection<string> market;

    [ObservableProperty]
    private int marketIndex;

    [ObservableProperty]
    private AsyncObservableCollection<string> league;

    [ObservableProperty]
    private int leagueIndex;

    [ObservableProperty]
    private InfluenceViewModel influence = new();

    [ObservableProperty]
    private MiscOptionsViewModel miscOptions = new();

    [ObservableProperty]
    private ConditionViewModel condition = new();

    [ObservableProperty]
    private TabViewModel tab;

    [ObservableProperty]
    private ModsTabViewModel modsTab;

    [ObservableProperty]
    private VisibilityViewModel visible;

    [ObservableProperty]
    private CurrencyValuationViewModel currencyValuation;

    [ObservableProperty]
    private RarityViewModel rarity = new();

    [ObservableProperty]
    private double opacity;

    [ObservableProperty]
    private string fillTime = string.Empty;

    [ObservableProperty]
    private CheckComboViewModel checkComboInfluence = new();

    [ObservableProperty]
    private CheckComboViewModel checkComboCondition = new();

    [ObservableProperty]
    private bool freeze;

    [ObservableProperty]
    private string rateText = string.Empty;

    [ObservableProperty]
    private bool minimized;

    [ObservableProperty]
    private bool fetchDetailIsEnabled;

    [ObservableProperty]
    private bool sameUser;

    [ObservableProperty]
    private bool rateLimitEnabled = true;

    [ObservableProperty]
    private double searchRateLimitUsage = 0;

    [ObservableProperty]
    private double fetchRateLimitUsage = 0;

    [ObservableProperty]
    private double exchangeRateLimitUsage = 0;

    [ObservableProperty]
    private bool isRateLimitRestricted = false;

    [ObservableProperty]
    private string rateLimitStatusMessage = string.Empty;

    [ObservableProperty]
    private bool isRefreshOnCooldown = false;

    [ObservableProperty]
    private double refreshCooldownProgress = 0.0; // 0-100 percentage

    [ObservableProperty]
    private bool chaosDiv;

    [ObservableProperty]
    private bool exalt;

    [ObservableProperty]
    private bool chaos;

    [ObservableProperty]
    private bool autoClose;

    [ObservableProperty]
    private bool isPoeTwo;

    [ObservableProperty]
    private bool isSelectionEnabled = true;

    // Waystone-specific properties
    [ObservableProperty]
    private bool isWaystone;

    [ObservableProperty]
    private string waystoneTier = string.Empty;

    [ObservableProperty]
    private bool waystoneTierSelected;

    [ObservableProperty]
    private string magicMonsters = string.Empty;

    [ObservableProperty]
    private bool magicMonstersSelected;

    [ObservableProperty]
    private string rareMonsters = string.Empty;

    [ObservableProperty]
    private bool rareMonstersSelected;

    [ObservableProperty]
    private string waystoneDropChance = string.Empty;

    [ObservableProperty]
    private bool waystoneDropChanceSelected;

    public FormViewModel(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
        _dm = _serviceProvider.GetRequiredService<DataManagerService>();
        _showMinMax = _serviceProvider.GetRequiredService<MainViewModel>().ShowMinMax;

        // Initialize CurrencyValuation only if enabled in config
        try
        {
            if (_dm.Config.Options.EnableNinjaPricing)
            {
                currencyValuation = new(_serviceProvider);
                currencyValuation.SetFormViewModel(this);
                DebugLogger.WriteLine("[FormViewModel] CurrencyValuation initialized and linked");
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[FormViewModel] Failed to initialize CurrencyValuation", ex);
            // Continue without currency valuation feature
        }

        panel = new(_serviceProvider);
        visible = new();

        isPoeTwo = _dm.Config.Options.GameVersion is 1;

        tab = new();

        // Initialize ModsTab for waystone mod highlighting
        modsTab = new(_dm);

        // Enable Currency Valuation tab if ninja pricing is enabled and ViewModel was created successfully
        if (_dm.Config.Options.EnableNinjaPricing && currencyValuation != null)
        {
            tab.CurrencyValuationEnable = true;
        }

        // Same user-friendly options for both PoE1 and PoE2
        // The index maps to API values via Strings.Status.GetApiValue()
        market = new() { "Both", "In-Person", "Instant", "Any" };

        // Set marketIndex from config, with bounds checking
        var configMarketIndex = _dm.Config.Options.DefaultMarketIndex;
        marketIndex = configMarketIndex >= 0 && configMarketIndex < market.Count ? configMarketIndex : 0;

        autoClose = false; // Autoclose functionality removed
        sameUser = _dm.Config.Options.HideSameOccurs;
        opacity = _dm.Config.Options.Opacity;
        leagueIndex = _dm.GetDefaultLeagueIndex();
        league = _dm.GetLeagueAsyncCollection();
        
        // Initialize currency valuation data after leagues are loaded
        if (currencyValuation != null && league != null && league.Count > 0)
        {
            DebugLogger.WriteLine($"[FormViewModel] Leagues loaded, initializing CurrencyValuation. League count: {league.Count}");
            currencyValuation.InitializeData();
        }
    }

    /// <summary>
    /// Clears all properties to initial state for reuse.
    /// This avoids recreating the ViewModel on each lookup.
    /// </summary>
    internal void Clear()
    {
        // Reset display properties
        ItemName = string.Empty;
        ItemNameColor = string.Empty;
        ItemBaseType = string.Empty;
        ItemBaseTypeColor = string.Empty;
        BaseTypeFontSize = 12;
        Dps = string.Empty;
        DpsTip = string.Empty;
        DustValue = string.Empty;
        Detail = string.Empty;
        FillTime = string.Empty;
        RateText = string.Empty;

        // Reset selection states
        CorruptedIndex = 0;
        ByBase = false;
        ItemTypeSelected = false;
        RaritySelected = false;
        AllCheck = false;
        Minimized = false;
        FetchDetailIsEnabled = false;
        Freeze = false;

        // Reset rate limit display
        SearchRateLimitUsage = 0;
        FetchRateLimitUsage = 0;
        ExchangeRateLimitUsage = 0;
        IsRateLimitRestricted = false;
        RateLimitStatusMessage = string.Empty;
        IsRefreshOnCooldown = false;
        RefreshCooldownProgress = 0.0;

        // Reset currency options
        ChaosDiv = false;
        Exalt = false;
        Chaos = false;

        // Reset waystone-specific properties
        IsWaystone = false;
        WaystoneTier = string.Empty;
        WaystoneTierSelected = false;
        MagicMonsters = string.Empty;
        MagicMonstersSelected = false;
        RareMonsters = string.Empty;
        RareMonstersSelected = false;
        WaystoneDropChance = string.Empty;
        WaystoneDropChanceSelected = false;

        // Clear collections
        ModList.Clear();

        // Reset nested ViewModels
        Influence.Clear();
        MiscOptions.Clear();
        Condition.Clear();
        Visible.Clear();
        Rarity.Clear();
        Panel.Clear();
        Tab.Clear();
        ModsTab.Clear();

        // Reset game version flag
        IsPoeTwo = _dm.Config.Options.GameVersion is 1;
        IsSelectionEnabled = true;
    }

    internal void SetModCurrent(bool clear = true)
    {
        if (ModList.Count <= 0)
        {
            return;
        }
        List<bool> sameText = new();
        bool remove = true;

        foreach (var mod in ModList)
        {
            sameText.Add(mod.Min == mod.Current);
            mod.Min = mod.Current;
            mod.SlideValue = mod.Current.ToDoubleDefault();
        }

        foreach (bool same in sameText) remove &= same;
        if (!remove || !clear)
        {
            return;
        }
        foreach (var mod in ModList)
        {
            if (mod.Min.Length > 0)
            {
                mod.Min = string.Empty;
            }
        }
    }

    internal void SetModTier()
    {
        if (ModList.Count <= 0)
        {
            return;
        }
        foreach (var mod in ModList)
        {
            if (mod.TierTip.Count <= 0)
            {
                continue;
            }
            if (Double.TryParse(mod.TierTip[0].Text, out double val))
            {
                mod.Min = val.ToString("G", CultureInfo.InvariantCulture);
                mod.SlideValue = val;
                continue;
            }
            string[] range = mod.TierTip[0].Text.Split("-");
            if (range.Length is 2)
            {
                mod.Min = range[0];
                mod.SlideValue = range[0].ToDoubleEmptyField();
                continue;
            }
            if (range.Length is 3 or 4)
            {
                if (range[0].Length > 0)
                {
                    mod.Min = range[0];
                    mod.SlideValue = range[0].ToDoubleEmptyField();
                    continue;
                }
                if (range[1].Length > 0 && !range[1].Contain('+'))
                {
                    mod.Min = "-" + range[1];
                    mod.SlideValue = - range[1].ToDoubleEmptyField();
                    continue;
                }
            }
            mod.Min = mod.Current;
            mod.SlideValue = mod.Current.ToDoubleEmptyField();
        }
    }

    internal AgoraItem GetAgoraItem()
    {
        var listPanel = Panel.Row.FirstRow.AsEnumerable()
            .Concat(Panel.Row.SecondRow.AsEnumerable())
            .Concat(Panel.Row.ThirdRow.AsEnumerable())
            .Concat(Panel.Row.FourthRow.AsEnumerable());

        var item = new AgoraItem()
        {
            // Use Selected flags (not detection flags) for search query
            InfShaper = Influence.ShaperSelected,
            InfElder = Influence.ElderSelected,
            InfCrusader = Influence.CrusaderSelected,
            InfRedeemer = Influence.RedeemerSelected,
            InfHunter = Influence.HunterSelected,
            InfWarlord = Influence.WarlordSelected,
            InfSearingExarch = Influence.SearingExarchSelected,
            InfEaterOfWorlds = Influence.EaterOfWorldsSelected,

            // Misc filter options - use Selected flags for search query
            Fractured = MiscOptions.FracturedSelected,
            Veiled = MiscOptions.VeiledSelected,
            Crafted = MiscOptions.CraftedSelected,
            Identified = MiscOptions.IdentifiedSelected,
            Crucible = MiscOptions.CrucibleSelected,
            Foulborn = MiscOptions.FoulbornSelected,
            Foreseeing = MiscOptions.ForeseeingSelected,
            Scourged = MiscOptions.ScourgedSelected,
            FoilVariant = MiscOptions.FoilVariantSelected,
            AlternateArt = MiscOptions.AlternateArtSelected,
            Transfigured = MiscOptions.TransfiguredSelected,
            VaalGem = MiscOptions.VaalGemSelected,
            ChkScourgeTier = MiscOptions.ChkScourgeTier,
            ChkTalismanTier = MiscOptions.ChkTalismanTier,
            ChkGemExperience = MiscOptions.ChkGemExperience,
            ScourgeTierMin = MiscOptions.ScourgeTierMin,
            ScourgeTierMax = MiscOptions.ScourgeTierMax,
            TalismanTierMin = MiscOptions.TalismanTierMin,
            TalismanTierMax = MiscOptions.TalismanTierMax,
            GemExperienceMin = MiscOptions.GemExperienceMin,
            GemExperienceMax = MiscOptions.GemExperienceMax,

            //itemOption.Corrupt = (byte)cbCorrupt.SelectedIndex;
            Corrupted = CorruptedIndex switch
            {
                1 => "false",
                2 => "true",
                _ => Strings.any,
            },
            SynthesisBlight = Panel.SynthesisBlight,
            BlightRavaged = Panel.BlighRavaged,
            ByType = ByBase != true,
            ItemTypeSelected = ItemTypeSelected,
            RaritySelected = RaritySelected,

            RewardType = Panel.Reward.Tip.Length > 0 ? Panel.Reward.Tip : null,
            Reward = Panel.Reward.Text.Length > 0 ? Panel.Reward.Text : null,
            ChaosDivOnly = ChaosDiv,
            ExaltOnly = Exalt,
            ChaosOnly = Chaos,
            Rarity = Rarity.Index >= 0 && Rarity.Index < Rarity.ComboBox.Count ?
                Rarity.ComboBox[Rarity.Index] : Rarity.Item,

            PriceMin = 0, // not used

            SocketColors = Condition.SocketColors,

            SocketRed = Panel.Sockets.RedColor.ToDoubleEmptyField(),
            SocketGreen = Panel.Sockets.GreenColor.ToDoubleEmptyField(),
            SocketBlue = Panel.Sockets.BlueColor.ToDoubleEmptyField(),
            SocketWhite = Panel.Sockets.WhiteColor.ToDoubleEmptyField(),
            FacetorExpMin = Panel.FacetorMin.ToDoubleEmptyField(),
            FacetorExpMax = Panel.FacetorMax.ToDoubleEmptyField(),
        };

        // add item filters - only include selected mods
        if (ModList.Count > 0)
        {
            int modLimit = 1;
            foreach (var mod in ModList)
            {
                // Skip unselected mods entirely - don't include them in search
                if (!mod.Selected) continue;

                var itemFilter = new ItemFilter();
                if (mod.Affix.Count > 0)
                {
                    double minValue = mod.PreferMinMax ? mod.Min.ToDoubleEmptyField()
                        : !mod.IsSlideReversed ? mod.SlideValue : mod.Max.ToDoubleEmptyField();
                    double maxValue = mod.PreferMinMax ? mod.Max.ToDoubleEmptyField()
                        : mod.IsSlideReversed ? mod.SlideValue : mod.Max.ToDoubleEmptyField();

                    itemFilter.Text = mod.Mod.Trim();
                    itemFilter.Disabled = false; // Always false since we skip unselected
                    itemFilter.Min = minValue;
                    itemFilter.Max = maxValue;

                    itemFilter.Id = mod.Affix[mod.AffixIndex].ID;
                    if (mod.OptionVisible)
                    {
                        itemFilter.Option = mod.OptionID[mod.OptionIndex];
                        itemFilter.Min = ModFilter.EMPTYFIELD;
                    }
                    item.ItemFilters.Add(itemFilter);
                    if (modLimit >= NB_MAX_MODS)
                    {
                        break;
                    }
                    modLimit++;
                }
            }
        }

        var search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonItemLevel);
        if (search is not null)
        {
            item.ChkLv = search.Selected;
            item.LvMin = search.ItemMin;
            item.LvMax = search.ItemMax;
        }
        // For waystones, use the dedicated WaystoneTier properties instead of CommonItemLevel
        if (IsWaystone && !string.IsNullOrEmpty(WaystoneTier))
        {
            item.ChkLv = WaystoneTierSelected;
            if (double.TryParse(WaystoneTier, out var tier))
            {
                item.LvMin = tier;
                item.LvMax = tier; // Set both min and max to get exact tier match
            }
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonQuality);
        if (search is not null)
        {
            item.ChkQuality = search.Selected;
            item.QualityMin = search.ItemMin;
            item.QualityMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonSocket);
        if (search is not null)
        {
            item.ChkSocket = search.Selected;
            item.SocketMin = search.ItemMin;
            item.SocketMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonLink);
        if (search is not null)
        {
            item.ChkLink = search.Selected;
            item.LinkMin = search.ItemMin;
            item.LinkMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonSocketRune);
        if (search is not null)
        {
            item.ChkRuneSockets = search.Selected;
            item.RuneSocketsMin = search.ItemMin;
            item.RuneSocketsMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonRequiresLevel);
        if (search is not null)
        {
            item.ChkReqLevel = search.Selected;
            item.ReqLevelMin = search.ItemMin;
            item.ReqLevelMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.CommonMemoryStrand);
        if (search is not null)
        {
            item.ChkMemoryStrand = search.Selected;
            item.MemoryStrandMin = search.ItemMin;
            item.MemoryStrandMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DamageElemental);
        if (search is not null)
        {
            item.ChkDpsElem = search.Selected;
            item.DpsElemMin = search.ItemMin;
            item.DpsElemMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DamagePhysical);
        if (search is not null)
        {
            item.ChkDpsPhys = search.Selected;
            item.DpsPhysMin = search.ItemMin;
            item.DpsPhysMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DamageTotal);
        if (search is not null)
        {
            item.ChkDpsTotal = search.Selected;
            item.DpsTotalMin = search.ItemMin;
            item.DpsTotalMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DefenseArmour);
        if (search is not null)
        {
            item.ChkArmour = search.Selected;
            item.ArmourMin = search.ItemMin;
            item.ArmourMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DefenseEnergy);
        if (search is not null)
        {
            item.ChkEnergy = search.Selected;
            item.EnergyMin = search.ItemMin;
            item.EnergyMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DefenseEvasion);
        if (search is not null)
        {
            item.ChkEvasion = search.Selected;
            item.EvasionMin = search.ItemMin;
            item.EvasionMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DefenseWard);
        if (search is not null)
        {
            item.ChkWard = search.Selected;
            item.WardMin = search.ItemMin;
            item.WardMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.WeaponCritChance);
        if (search is not null)
        {
            item.ChkCrit = search.Selected;
            item.CritMin = search.ItemMin;
            item.CritMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.DefenseBlock);
        if (search is not null)
        {
            item.ChkBlock = search.Selected;
            item.BlockMin = search.ItemMin;
            item.BlockMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapPackSize);
        if (search is not null)
        {
            item.ChkMapPack = search.Selected;
            item.MapPackSizeMin = search.ItemMin;
            item.MapPackSizeMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapQuantity);
        if (search is not null)
        {
            item.ChkMapIiq = search.Selected;
            item.MapItemQuantityMin = search.ItemMin;
            item.MapItemQuantityMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapRarity);
        if (search is not null)
        {
            item.ChkMapIir = search.Selected;
            item.MapItemRarityMin = search.ItemMin;
            item.MapItemRarityMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.SanctumAureus);
        if (search is not null)
        {
            item.ChkAureus = search.Selected;
            item.AureusMin = search.ItemMin;
            item.AureusMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.SanctumInspiration);
        if (search is not null)
        {
            item.ChkInspiration = search.Selected;
            item.InspirationMin = search.ItemMin;
            item.InspirationMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.SanctumMaxResolve);
        if (search is not null)
        {
            item.ChkMaxResolve = search.Selected;
            item.MaxResolveMin = search.ItemMin;
            item.MaxResolveMax = search.ItemMax;
        }
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.SanctumResolve);
        if (search is not null)
        {
            item.ChkResolve = search.Selected;
            item.ResolveMin = search.ItemMin;
            item.ResolveMax = search.ItemMax;
        }

        //pseudo
        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.TotalResistance);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ? 
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalResistance, 
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalResistance, 
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }

        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.TotalLife);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalLife,
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalLife,
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }

        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.TotalGlobalEs);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalEs,
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.TotalEs,
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }

        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapMoreScarab);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreScarab,
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreScarab,
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }

        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapMoreCurrency);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreCurrency,
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreCurrency,
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }

        search = listPanel.FirstOrDefault(x => x.Id is StatPanel.MapMoreDivCard);
        if (search is not null && search.Selected)
        {
            var useSlide = search.SlideValue is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreDivCard,
                search.SlideValue, search.Max)
                : new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.MoreDivCard,
                search.Min, search.Max);
            if (filter.Id.Length > 0)
            {
                item.ItemFilters.Add(filter);
            }
        }
        /*
        if (Panel.Map.MoreMap.Selected) // always false, not in view intentionally
        {
            var useSlide = Panel.Map.MoreMap.MinSlide is not ModFilter.EMPTYFIELD;
            var filter = useSlide ?
                new ItemFilter("pseudo.pseudo_map_more_map_drops",
                Panel.Map.MoreMap.MinSlide,
                Panel.Map.MoreMap.Max)
                : new ItemFilter("pseudo.pseudo_map_more_map_drops", 
                Panel.Map.MoreMap.Min, 
                Panel.Map.MoreMap.Max);
            if (filter.Id.Length > 0) // More Maps: #%
            {
                AgoraItem.ItemFilters.Add(filter);
            }
        }
        */
        if (Condition.FreePrefix)
        {
            var filter = new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.EmmptyPrefix, 1, ModFilter.EMPTYFIELD);
            if (filter.Id.Length > 0) 
            {
                item.ItemFilters.Add(filter);
            }
        }

        if (Condition.FreeSuffix)
        {
            var filter = new ItemFilter(_dm.Filter, Strings.Stat.Pseudo.EmptySuffix, 1, ModFilter.EMPTYFIELD);
            if (filter.Id.Length > 0) 
            {
                item.ItemFilters.Add(filter);
            }
        }

        List<string> listInfluence = new();

        // Use *Selected properties (not detection flags) to determine which influences to search for
        // Note: Searing Exarch and Eater of Worlds don't have "Has X Influence" pseudo stats in the trade API
        //       They only have implicit tier pseudo stats (pseudo_searing_implicit_tier, pseudo_tangled_implicit_tier)
        if (Influence.ShaperSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Shaper);
        }
        if (Influence.ElderSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Elder);
        }
        if (Influence.CrusaderSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Crusader);
        }
        if (Influence.RedeemerSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Redeemer);
        }
        if (Influence.HunterSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Hunter);
        }
        if (Influence.WarlordSelected)
        {
            listInfluence.Add(Strings.Stat.Influence.Warlord);
        }

        if (listInfluence.Count > 0)
        {
            foreach (string influence in listInfluence)
            {
                var filter = new ItemFilter(_dm.Filter, "pseudo." + influence, ModFilter.EMPTYFIELD, ModFilter.EMPTYFIELD);
                if (filter.Id.Length > 0)
                {
                    item.ItemFilters.Add(filter);
                }
            }
        }

        return item;
    }

    internal ItemData FillModList(string[] clipData)
    {
        bool isPoe2 = _dm.Config.Options.GameVersion is 1;
        var item = new ItemData(_dm, clipData);

        // Collect all mods in a temp list first
        var tempMods = new List<ModLineViewModel>();

        if (!item.Flag.ShowDetail || item.Flag.Gems || item.Flag.SanctumResearch || item.Flag.TrialCoins
            || item.Flag.AllflameEmber || item.Flag.Corpses || item.Flag.UncutGem)
        {
            for (int i = 1; i < clipData.Length; i++)
            {
                var data = clipData[i].Trim().Split(Strings.CRLF, StringSplitOptions.None);

                // Skip flavor text and usage instruction sections
                if (IsFlavorOrUsageSection(data))
                {
                    continue;
                }

                var sameReward = data.Where(x => x.StartWith(Resources.Resources.General098_DeliriumReward));
                if (sameReward.Any())
                {
                    data = data.Distinct().ToArray();
                }

                if (item.Flag.SanctumResearch && i == clipData.Length - 1) // at the last loop
                {
                    var sanctumMods = item.GetSanctumMods();
                    if (sanctumMods.Length > 0)
                    {
                        Array.Resize(ref data, data.Length + sanctumMods.Length);
                        Array.Copy(sanctumMods, 0, data, data.Length - sanctumMods.Length, sanctumMods.Length);
                    }
                }

                var lSubMods = GetModsFromData(data, item);
                var flaskHeaderMods = (item.Flag.Flask || (item.Flag.Charm && isPoe2)) && i is 1;
                if (lSubMods.Any() && !flaskHeaderMods)
                {
                    tempMods.AddRange(lSubMods);
                }
            }
        }

        // Apply selection logic BEFORE adding to observable collection
        // This ensures UI binds to the correct initial state
        foreach (var mod in tempMods)
        {
            ApplyModSelection(mod, item);
        }

        // Add all mods at once (single UI notification via AddRange)
        ModList.AddRange(tempMods);

        // Load mods into ModsTab for PoE2 Waystones and PoE1 Maps
        // Uses already-parsed ModList - no clipboard re-parsing needed
        if (item.Flag.Waystones || item.Flag.Map)
        {
            ModsTab.LoadMods(item, ModList);
        }

        return item;
    }

    internal bool UpdateModList(ItemData item)
    {
        bool isSocketUnmodifiable = false;
        foreach (var modLine in ModList)
        {
            // Skip mods that don't have any affix data (unfetched mods not in filter database)
            if (modLine.Affix.Count == 0) continue;

            var firstAffix = modLine.Affix[0];
            if (firstAffix is null) continue;

            // Use shared helper for selection logic
            ApplyModSelection(modLine, item);

            // Check for socket unmodifiable (separate from selection logic)
            if (!isSocketUnmodifiable)
            {
                isSocketUnmodifiable = firstAffix.ID.Contain(Strings.Stat.SocketsUnmodifiable);
            }
        }
        return isSocketUnmodifiable;
    }

    private void UpdateDangerousAndRareMods(ItemData item, ModLineViewModel modLine, AffixFilterEntrie affix)
    {
        var idStat = affix.ID.Split('.');
        if (idStat.Length is 2)
        {
            // PoE2 Waystones: Do NOT highlight in main mod list - highlighting is handled by Mods tab only
            // This prevents duplicate highlighting and keeps the main list clean for search filters

            // PoE1 Maps use the same three-tier system as PoE2 Waystones
            // Do NOT highlight in main mod list - highlighting is handled by Mods tab only

            // Non-map items use RareMod highlighting
            if (!item.Flag.Map && !item.Flag.Waystones &&
                _dm.Config.RareItemMods.FirstOrDefault(x => x.Id.IndexOf(idStat[1], StringComparison.Ordinal) > -1) is not null)
            {
                modLine.ModKind = Strings.ModKind.RareMod;
            }
        }
    }

    private static bool IsInfluenced(string filterId)
    {
        return filterId is Strings.Stat.Option.MapOccupConq
            or Strings.Stat.Option.MapOccupElder
            or Strings.Stat.Option.AreaInflu
            or Strings.Stat.AreaInfluOrigin;
    }

    private static bool IsLogbookRareMod(string id)
    {
        return id.Contain(Strings.Stat.Generic.LogbookBoss)
            || id.Contain(Strings.Stat.Generic.LogbookArea)
            || id.Contain(Strings.Stat.Generic.LogbookTwice);
    }

    private static bool IsChronicleRoom(string id) =>
        id.Contain(Strings.Stat.Temple.Room01) // Apex of Atzoatl
        || id.Contain(Strings.Stat.Temple.Room11) // Doryani's Institute
        || id.Contain(Strings.Stat.Temple.Room15) // Apex of Ascension
        || id.Contain(Strings.Stat.Temple.Room17); // Locus of Corruption

    private static bool IsTabletRoom(string id) =>
        id.Contain(Strings.Stat.Lake.Tablet01) // Paradise
        || id.Contain(Strings.Stat.Lake.Tablet02) // Kalandra
        || id.Contain(Strings.Stat.Lake.Tablet03) // the Sun
        || id.Contain(Strings.Stat.Lake.Tablet04); // Angling

    /// <summary>
    /// Applies selection logic to a mod, setting Selected and ItemFilter.Disabled.
    /// Called before adding mods to the collection to ensure UI shows correct initial state.
    /// </summary>
    private void ApplyModSelection(ModLineViewModel modLine, ItemData item)
    {
        // Skip mods not in filter database - they cannot be selected for searching
        if (modLine.Affix.Count == 0 || !modLine.AffixCanBeEnabled)
        {
            return;
        }

        var opt = _dm.Config.Options;
        var firstAffix = modLine.Affix[0];
        if (firstAffix is null) return;

        var affix = modLine.Affix[modLine.AffixIndex];
        var affixName = modLine.Affix[modLine.AffixIndex]?.Name;
        var filter = modLine.ItemFilter;

        string englishMod = modLine.Mod;
        if (item.Lang is not Lang.English)
        {
            var enEntry = _dm.FilterEn.Result.SelectMany(result => result.Entries)
                .FirstOrDefault(e => e.ID == firstAffix.ID);
            if (enEntry is not null)
            {
                englishMod = enEntry.Text;
            }
        }
        bool condLife = opt.AutoSelectLife && !item.IsPoe2
            && !item.Flag.Unique && TotalStats.IsTotalStat(englishMod, Stat.Life)
            && !englishMod.ToLowerInvariant().Contain(Strings.Words.ToStrength);
        bool condEs = opt.AutoSelectGlobalEs && !item.IsPoe2
            && !item.Flag.Unique && TotalStats.IsTotalStat(englishMod, Stat.Es) && !item.Flag.ArmourPiece;
        bool condRes = opt.AutoSelectRes && !item.IsPoe2
            && !item.Flag.Unique && TotalStats.IsTotalStat(englishMod, Stat.Resist);

        bool implicitRegular = affixName == Resources.Resources.General013_Implicit;
        bool implicitCorrupt = affixName == Resources.Resources.General017_CorruptImp;
        bool implicitEnch = affixName == Resources.Resources.General011_Enchant;
        bool implicitScourge = affixName == Resources.Resources.General099_Scourge;

        if (implicitScourge) // Temporary
        {
            modLine.Selected = false;
            modLine.ItemFilter.Disabled = true;
        }

        if (implicitRegular || implicitCorrupt || implicitEnch)
        {
            bool condImpAuto = opt.AutoCheckImplicits && implicitRegular;
            bool condCorruptAuto = opt.AutoCheckCorruptions && implicitCorrupt;
            bool condEnchAuto = opt.AutoCheckEnchants && implicitEnch;

            bool specialImp = false;
            if (affix is not null)
            {
                specialImp = Strings.Stat.lSpecialImplicits.Contains(affix.ID)
                    || ((item.Flag.Amulets || item.Flag.Rings)
                    && Strings.Stat.lMagnitudeImplicits.Contains(affix.ID));
            }

            if ((condImpAuto || condCorruptAuto || condEnchAuto)
                && !condLife && !condEs && !condRes || specialImp || IsInfluenced(filter.Id))
            {
                modLine.Selected = true;
                modLine.ItemFilter.Disabled = false;
            }
            if (filter.Id is Strings.Stat.Option.MapOccupConq)
            {
                item.IsConqMap = true;
            }
        }

        if (opt.AutoCheckUniques && item.Flag.Unique || opt.AutoCheckNonUniques && !item.Flag.Unique)
        {
            bool isLogbookRare = IsLogbookRareMod(filter.Id);
            bool isCrafted = filter.Id.Contain(Strings.Stat.Generic.Crafted);
            if (modLine.AffixIndex >= 0)
            {
                isCrafted = isCrafted || affixName == Resources.Resources.General012_Crafted
                    && !opt.AutoCheckCrafted;
            }
            if (isCrafted || item.Flag.Logbook && !isLogbookRare)
            {
                modLine.Selected = false;
                modLine.ItemFilter.Disabled = true;
            }
            else if (!item.Flag.Invitation && !item.Flag.Map && !item.Flag.Waystones
                && !isCrafted && !condLife && !condEs && !condRes)
            {
                bool isChronicleRare = item.Flag.Chronicle && IsChronicleRoom(firstAffix.ID);
                bool isTabletRare = item.Flag.MirroredTablet && IsTabletRoom(firstAffix.ID);
                bool unselectPoe2Mod = item.IsPoe2 && ShouldUnselectPoe2Mods(item, firstAffix.ID);

                if (!implicitRegular && !implicitCorrupt && !implicitEnch && !implicitScourge && !unselectPoe2Mod
                    && (!item.Flag.Chronicle && !item.Flag.Ultimatum && !item.Flag.MirroredTablet
                    || isChronicleRare || isTabletRare))
                {
                    modLine.Selected = true;
                    modLine.ItemFilter.Disabled = false;
                }
                // temp: Maligaro fix until GGG add filter for shock duration
                if (item.Flag.Unique && item.Flag.Belts && firstAffix.ID is Strings.Stat.StunOnYou)
                {
                    modLine.Selected = false;
                }
            }
        }

        UpdateDangerousAndRareMods(item, modLine, affix);

        if (modLine.Selected)
        {
            if (item.Flag.Unique)
            {
                modLine.AffixCanBeEnabled = false;
            }
            else
            {
                modLine.AffixEnable = true;
            }
        }
    }

    private bool ShouldUnselectPoe2Mods(ItemData item, string id)
    {
        var opt = _dm.Config.Options;
        var idSplit = id.Split('.');
        if (idSplit.Length < 2) return false;

        return (opt.AutoSelectArEsEva && item.Flag.ArmourPiece && Strings.StatPoe2.lDefenceMods.Contains(idSplit[1]))
            || (opt.AutoSelectDps && item.Flag.Weapon && Strings.StatPoe2.lWeaponMods.Contains(idSplit[1]));
    }

    private AsyncObservableCollection<ModLineViewModel> GetModsFromData(string[] data, ItemData item)
    {
        var lMods = new AsyncObservableCollection<ModLineViewModel>();
        var modDesc = new ModDescription();

        for (int j = 0; j < data.Length; j++)
        {
            if (data[j].Trim().Length is 0)
            {
                continue;
            }

            // Skip waystone/map property lines and descriptions that aren't actual mods
            if (IsNonModLine(data[j], item))
            {
                continue;
            }

            var affix = new AffixFlag(data[j]);
            if (item.UpdateOption(affix.ParsedData, lMods.Count < NB_MAX_MODS))
            {
                continue;
            }

            bool impLogbook = item.Flag.Logbook && affix.Implicit;
            var desc = new ModDescription(affix.ParsedData, impLogbook);
            if (desc.IsParsed)
            {
                modDesc = desc;
                continue;
            }

            var nextMod = (j + 1 < data.Length) && data[j + 1].Length > 0 ?
                RegexUtil.DecimalPattern().Replace(data[j + 1], "#") : string.Empty;
            var modifier = new ItemModifier(_dm, item, affix.ParsedData, modDesc.Name, nextMod);
            var modFilter = new ModFilter(_dm, modifier, item, affix);

            ModLineViewModel mod;
            if (!modFilter.IsFetched)
            {
                // Mod not in trade API database - create a display-only entry
                mod = new ModLineViewModel(_dm, item, affix.ParsedData, affix, modDesc);
            }
            else
            {
                mod = new ModLineViewModel(_dm, item, modFilter, affix, modDesc, _showMinMax);

                // Only process stats for mods found in the filter database
                if (!item.Flag.Unique && !item.Flag.Jewel)
                {
                    item.Stats.Fill(_dm.FilterEn, modFilter, item, mod.Current);
                }

                UpdateModValue(item, mod);

                item.UpdateTotalIncPhys(modFilter, mod.ItemFilter.Min);
            }

            lMods.Add(mod);
        }
        return MergeSamePrefixMods(lMods);
    }

    private void UpdateModValue(ItemData item, ModLineViewModel mod)
    {
        if (item.Flag.Unique && item.Flag.Belts && mod.CurrentSlide is not ModFilter.EMPTYFIELD
            && _dm.Words.FirstOrDefault(x => x.NameEn is Strings.Unique.StringOfServitude).Name == item.Name)
        {
            var tripledVal = mod.CurrentSlide * 3;
            mod.Current = mod.Min = tripledVal.ToString();
            mod.CurrentSlide = tripledVal;
        }
    }

    private static AsyncObservableCollection<ModLineViewModel> MergeSamePrefixMods(AsyncObservableCollection<ModLineViewModel> listMod)
    {
        if (listMod.Count <= 1)
        {
            return listMod;
        }

        // Single grouping operation - group once and reuse
        var groupedDuplicates = listMod
            .Where(g => g.TierKind is Strings.TierKind.Prefix)
            .GroupBy(t => t.ItemFilter.Id)
            .Where(g => g.Count() > 1)
            .ToDictionary(g => g.Key, g => g.ToList());

        // Early exit if no duplicates (no need for separate Any() check)
        if (groupedDuplicates.Count == 0)
        {
            return listMod;
        }

        var duplicatesIdList = groupedDuplicates.Keys;
        bool aborted = false;
        var mergedDupList = groupedDuplicates.Select(kvp =>
            {
                var modList = kvp.Value;
                var mod = modList[0];
                mod.Tier = string.Join("+", modList.Select(i => i.Tier).Distinct());
                var abort = mod.Max.Length > 0 || mod.Mod.Count(i => i is '#') is not 1;
                if (abort)
                {
                    aborted = true;
                }
                if (mod.CurrentSlide > 0 && !abort)
                {
                    mod.CurrentSlide = modList.Sum(i => i.Current.ToDoubleDefault());
                    mod.Current = mod.CurrentSlide.ToString();
                    mod.SlideValue = mod.CurrentSlide;
                    mod.Min = mod.Current;
                    if (mod.TierMin.IsNotEmpty() && mod.TierMax.IsNotEmpty() && mod.TierTip.Count > 1)
                    {
                        mod.TierMin = modList.Sum(i => i.TierMin);
                        mod.TierMax = modList.Sum(i => i.TierMax);
                        var range = Math.Truncate(mod.TierMin) + "-" + Math.Truncate(mod.TierMax);
                        mod.TierTip[0].Text = range;
                        mod.ModBis = mod.ModBisTooltip = mod.Mod.ReplaceFirst("#", "(" + range + ")");
                    }
                    else
                    {
                        mod.ModBis = mod.ModBisTooltip = mod.Mod.ReplaceFirst("#", mod.Min);
                    }
                }
                return mod;
            }).ToList();
        
        if (!aborted && mergedDupList.Count > 0 && mergedDupList.Count == groupedDuplicates.Count)
        {
            return new AsyncObservableCollection<ModLineViewModel>
                (mergedDupList.Concat(listMod.Where(i => !duplicatesIdList.Contains(i.ItemFilter.Id))));
        }

        return listMod;
    }

    /// <summary>
    /// Checks if a line is a description or usage instruction that shouldn't be displayed as a mod.
    /// Note: Property lines like "Magic Monsters: X" are handled by UpdateOption() and don't need to be skipped here.
    /// </summary>
    private static bool IsNonModLine(string line, ItemData item)
    {
        var trimmed = line.Trim();

        // Skip usage instructions for any item type (flasks, gems, jewels, etc.)
        if (trimmed.StartsWith("Right click to", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Place into", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("This is a Support Gem", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Combine this with", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        // Skip attribution lines (flavor text author, e.g., "- Lavianga, Advisor to Kaom")
        if (trimmed.StartsWith("- ") && trimmed.Length > 2 && !char.IsDigit(trimmed[2]))
        {
            return true;
        }

        // Skip requirements section (Requirements:, Str:, Dex:, Int:, Level:)
        if (trimmed.StartsWith("Requirements:", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Str:", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Dex:", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Int:", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Level:", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        // Skip bare weapon type line for weapons (e.g., "One Handed Mace", "Claw", "Wand")
        // Note: Item Class uses "One Hand Maces" but clipboard type line shows "One Handed Mace"
        if (item.Flag.Weapon)
        {
            // Weapon type lines as they appear in clipboard (singular, "Handed" form)
            var weaponTypeLines = new[] {
                // PoE1 weapon types
                "Sceptre", "Wand", "Bow", "Staff", "Dagger", "Claw",
                "One Handed Mace", "Two Handed Mace",
                "One Handed Sword", "Two Handed Sword",
                "One Handed Axe", "Two Handed Axe",
                "Thrusting One Handed Sword",
                "Rune Dagger", "Fishing Rod",
                // PoE2 weapon types
                "Crossbow", "Trap", "Flail", "Spear",
                "Quarterstaff", "QuarterStaff"
            };

            if (weaponTypeLines.Any(w => trimmed.Equals(w, StringComparison.OrdinalIgnoreCase)))
                return true;

            // Skip "Weapon Range:" line - base weapon property, not searchable via trade API
            if (trimmed.StartsWith("Weapon Range:", StringComparison.OrdinalIgnoreCase))
                return true;
        }

        // NOTE: Influence markers (Shaper Item, etc.) are NOT filtered here.
        // They're handled by UpdateOption() which detects them via the Option dictionary
        // and returns true (skip mod parsing). Filtering here would prevent detection.

        // Logbook-specific checks - filter location and faction names (not searchable via trade API)
        if (item.Flag.Logbook)
        {
            // PoE2 expedition logbook locations
            var logbookLocations = new[] {
                "Abandoned Excavation",
                "Barren Atoll",
                "Craggy Peninsula",
                "Lush Isle",
                "Frigid Bluffs"
            };

            // PoE2 expedition logbook factions
            var logbookFactions = new[] {
                "Knights of the Sun",
                "Druids of the Broken Circle",
                "Order of the Chalice",
                "Black Scythe Mercenaries"
            };

            if (logbookLocations.Any(loc => trimmed.Equals(loc, StringComparison.OrdinalIgnoreCase)) ||
                logbookFactions.Any(fac => trimmed.Equals(fac, StringComparison.OrdinalIgnoreCase)))
            {
                return true;
            }
        }

        // Waystone/map-specific checks
        if (!item.Flag.Waystones && !item.Flag.Map)
        {
            return false;
        }

        // Skip "Revives Available" for waystones - this is a fixed property based on mod count, not searchable
        if (item.Flag.Waystones && trimmed.StartsWith("Revives Available:", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        // Skip item description text for both waystones and maps
        if (trimmed.StartsWith("Can be used in a Map Device", StringComparison.OrdinalIgnoreCase) ||
            trimmed.StartsWith("Waystones can only be used once", StringComparison.OrdinalIgnoreCase))
        {
            return true;
        }

        return false;
    }

    /// <summary>
    /// Checks if a section is flavor text or usage instructions that shouldn't be parsed as mods.
    /// Optimized single-pass implementation with early exit.
    /// </summary>
    private static bool IsFlavorOrUsageSection(string[] data)
    {
        bool hasNumbers = false;
        bool hasModIndicator = false;
        bool hasInfluenceMarker = false;
        bool isFirstNonEmpty = true;

        foreach (var line in data)
        {
            var trimmed = line.AsSpan().Trim();
            if (trimmed.Length == 0)
                continue;

            // First non-empty line checks
            if (isFirstNonEmpty)
            {
                isFirstNonEmpty = false;

                // Flavor text starts with a quote
                if (trimmed[0] == '"')
                    return true;

                // Attribution line (e.g., "- Lavianga, Advisor to Kaom")
                if (trimmed.Length > 2 && trimmed[0] == '-' && trimmed[1] == ' ' && !char.IsDigit(trimmed[2]))
                    return true;

                // Usage instructions for various item types
                if (trimmed.StartsWith("Right click to", StringComparison.OrdinalIgnoreCase) ||
                    trimmed.StartsWith("Place into", StringComparison.OrdinalIgnoreCase) ||
                    trimmed.StartsWith("This is a Support Gem", StringComparison.OrdinalIgnoreCase) ||
                    trimmed.StartsWith("Combine this with", StringComparison.OrdinalIgnoreCase))
                    return true;
            }

            // Check for numbers (scan chars only if we haven't found one yet)
            if (!hasNumbers)
            {
                foreach (var c in trimmed)
                {
                    if (char.IsDigit(c))
                    {
                        hasNumbers = true;
                        break;
                    }
                }
            }

            // Check for mod indicators - early exit if found (definitely not flavor)
            if (!hasModIndicator)
            {
                if (line.Contains("(enchant)", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("(implicit)", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("(crafted)", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("(fractured)", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("(scourge)", StringComparison.OrdinalIgnoreCase))
                {
                    hasModIndicator = true;
                }
            }

            // Check for influence markers
            if (!hasInfluenceMarker)
            {
                if (line.Contains(Resources.Resources.General041_Shaper, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General042_Elder, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General043_Crusader, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General044_Redeemer, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General045_Hunter, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General046_Warlord, StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("Searing Exarch Item", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains("Eater of Worlds Item", StringComparison.OrdinalIgnoreCase) ||
                    line.Contains(Resources.Resources.General047_Synthesis, StringComparison.OrdinalIgnoreCase))
                {
                    hasInfluenceMarker = true;
                }
            }

            // Early exit: if we found numbers OR mod indicators, this is NOT flavor text
            if (hasNumbers || hasModIndicator)
                return false;
        }

        // Empty section is flavor
        if (isFirstNonEmpty)
            return true;

        // No numbers and no mod indicators and no influence markers = flavor text
        return !hasInfluenceMarker;
    }
}
