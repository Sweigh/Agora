using System.Collections.Generic;
using System;
using System.Linq;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using Agora.Library.Services;
using Agora.Library.Shared;
using Agora.Library.Models.Parser;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class JsonData
{
    [DataMember(Name = "query")]
    [JsonPropertyName("query")]
    public Query Query { get; set; } = new();

    [DataMember(Name = "sort")]
    [JsonPropertyName("sort")]
    public Sort Sort { get; set; } = new();

    internal JsonData(DataManagerService dm, AgoraItem AgoraItem, ItemData item, bool useSaleType, string market)
    {
        OptionTxt optTrue = new("true"), optFalse = new("false");

        Query.Stats = [];

        if (AgoraItem.ChkArmour || AgoraItem.ChkEnergy || AgoraItem.ChkEvasion || AgoraItem.ChkWard || AgoraItem.ChkBlock)
        {
            if (AgoraItem.ArmourMin.IsNotEmpty())
                Query.Filters.Armour.Filters.Armour.Min = AgoraItem.ArmourMin;
            if (AgoraItem.ArmourMax.IsNotEmpty())
                Query.Filters.Armour.Filters.Armour.Max = AgoraItem.ArmourMax;
            if (AgoraItem.EnergyMin.IsNotEmpty())
                Query.Filters.Armour.Filters.Energy.Min = AgoraItem.EnergyMin;
            if (AgoraItem.EnergyMax.IsNotEmpty())
                Query.Filters.Armour.Filters.Energy.Max = AgoraItem.EnergyMax;
            if (AgoraItem.EvasionMin.IsNotEmpty())
                Query.Filters.Armour.Filters.Evasion.Min = AgoraItem.EvasionMin;
            if (AgoraItem.EvasionMax.IsNotEmpty())
                Query.Filters.Armour.Filters.Evasion.Max = AgoraItem.EvasionMax;
            if (AgoraItem.WardMin.IsNotEmpty())
                Query.Filters.Armour.Filters.Ward.Min = AgoraItem.WardMin;
            if (AgoraItem.WardMax.IsNotEmpty())
                Query.Filters.Armour.Filters.Ward.Max = AgoraItem.WardMax;
            if (AgoraItem.BlockMin.IsNotEmpty())
                Query.Filters.Armour.Filters.Block.Min = AgoraItem.BlockMin;
            if (AgoraItem.BlockMax.IsNotEmpty())
                Query.Filters.Armour.Filters.Block.Max = AgoraItem.BlockMax;

            Query.Filters.Armour.Disabled = false;
        }
        else
        {
            Query.Filters.Armour.Disabled = true;
        }

        if (AgoraItem.ChkDpsTotal || AgoraItem.ChkDpsPhys || AgoraItem.ChkDpsElem || AgoraItem.ChkCrit)
        {
            if (AgoraItem.ChkDpsTotal)
            {
                if (AgoraItem.DpsTotalMin.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Damage.Min = AgoraItem.DpsTotalMin;
                if (AgoraItem.DpsTotalMax.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Damage.Max = AgoraItem.DpsTotalMax;
            }
            if (AgoraItem.ChkDpsPhys)
            {
                if (AgoraItem.DpsPhysMin.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Pdps.Min = AgoraItem.DpsPhysMin;
                if (AgoraItem.DpsPhysMax.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Pdps.Max = AgoraItem.DpsPhysMax;
            }
            if (AgoraItem.ChkDpsElem)
            {
                if (AgoraItem.DpsElemMin.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Edps.Min = AgoraItem.DpsElemMin;
                if (AgoraItem.DpsElemMax.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Edps.Max = AgoraItem.DpsElemMax;
            }
            if (AgoraItem.ChkCrit)
            {
                if (AgoraItem.CritMin.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Crit.Min = AgoraItem.CritMin;
                if (AgoraItem.CritMax.IsNotEmpty())
                    Query.Filters.Weapon.Filters.Crit.Max = AgoraItem.CritMax;
            }

            Query.Filters.Weapon.Disabled = false;
        }
        else
        {
            Query.Filters.Weapon.Disabled = true;
        }

        if (AgoraItem.ChkResolve || AgoraItem.ChkMaxResolve || AgoraItem.ChkInspiration || AgoraItem.ChkAureus)
        {
            if (AgoraItem.ChkResolve)
            {
                if (AgoraItem.ResolveMin.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Resolve.Min = AgoraItem.ResolveMin;
                if (AgoraItem.ResolveMax.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Resolve.Max = AgoraItem.ResolveMax;
            }

            if (AgoraItem.ChkMaxResolve)
            {
                if (AgoraItem.MaxResolveMin.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.MaxResolve.Min = AgoraItem.MaxResolveMin;
                if (AgoraItem.MaxResolveMax.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.MaxResolve.Max = AgoraItem.MaxResolveMax;
            }

            if (AgoraItem.ChkInspiration)
            {
                if (AgoraItem.InspirationMin.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Inspiration.Min = AgoraItem.InspirationMin;
                if (AgoraItem.InspirationMax.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Inspiration.Max = AgoraItem.InspirationMax;
            }

            if (AgoraItem.ChkAureus)
            {
                if (AgoraItem.AureusMin.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Aureus.Min = AgoraItem.AureusMin;
                if (AgoraItem.AureusMax.IsNotEmpty())
                    Query.Filters.Sanctum.Filters.Aureus.Max = AgoraItem.AureusMax;
            }

            Query.Filters.Sanctum.Disabled = false;
        }
        else
        {
            Query.Filters.Sanctum.Disabled = true;
        }

        Query.Status = new(market);
        Sort.Price = "asc";

        Query.Filters.Trade.Disabled = dm.Config.Options.SearchBeforeDay is 0;

        if (dm.Config.Options.SearchBeforeDay is not 0)
        {
            Query.Filters.Trade.Filters.Indexed = new(BeforeDayToString(dm.Config.Options.SearchBeforeDay));
        }
        if (useSaleType)
        {
            Query.Filters.Trade.Filters.SaleType = new("priced");
        }
        /*
        Query.Filters.Trade.Filters.Price.Min = 99999;
        Query.Filters.Trade.Filters.Price.Max = 99999;
        */
        if (AgoraItem.PriceMin > 0 && AgoraItem.PriceMin.IsNotEmpty())
        {
            Query.Filters.Trade.Filters.Price.Min = AgoraItem.PriceMin;
        }

        if (AgoraItem.ChkSocket || AgoraItem.ChkLink)
        {
            Query.Filters.Socket.Disabled = false;

            if (AgoraItem.ChkSocket)
            {
                if (AgoraItem.SocketMin.IsNotEmpty())
                    Query.Filters.Socket.Filters.Sockets.Min = AgoraItem.SocketMin;
                if (AgoraItem.SocketMax.IsNotEmpty())
                    Query.Filters.Socket.Filters.Sockets.Max = AgoraItem.SocketMax;
            }
            if (AgoraItem.ChkLink)
            {
                if (AgoraItem.LinkMin.IsNotEmpty())
                    Query.Filters.Socket.Filters.Links.Min = AgoraItem.LinkMin;
                if (AgoraItem.LinkMax.IsNotEmpty())
                    Query.Filters.Socket.Filters.Links.Max = AgoraItem.LinkMax;
            }

            if (AgoraItem.SocketColors)
            {
                Query.Filters.Socket.Filters.Sockets.Red = AgoraItem.SocketRed;
                Query.Filters.Socket.Filters.Sockets.Blue = AgoraItem.SocketBlue;
                Query.Filters.Socket.Filters.Sockets.Green = AgoraItem.SocketGreen;
                Query.Filters.Socket.Filters.Sockets.White = AgoraItem.SocketWhite;
            }
        }

        if (AgoraItem.ChkQuality)
        {
            if (AgoraItem.QualityMin.IsNotEmpty())
                Query.Filters.Misc.Filters.Quality.Min = AgoraItem.QualityMin;
            if (AgoraItem.QualityMax.IsNotEmpty())
                Query.Filters.Misc.Filters.Quality.Max = AgoraItem.QualityMax;
        }

        if (AgoraItem.ChkMemoryStrand)
        {
            if (AgoraItem.MemoryStrandMin.IsNotEmpty())
                Query.Filters.Misc.Filters.MemoryStrand.Min = AgoraItem.MemoryStrandMin;
            if (AgoraItem.MemoryStrandMax.IsNotEmpty())
                Query.Filters.Misc.Filters.MemoryStrand.Max = AgoraItem.MemoryStrandMax;
        }

        if (AgoraItem.FacetorExpMin.IsNotEmpty())
            Query.Filters.Misc.Filters.StoredExp.Min = AgoraItem.FacetorExpMin;
        if (AgoraItem.FacetorExpMax.IsNotEmpty())
            Query.Filters.Misc.Filters.StoredExp.Max = AgoraItem.FacetorExpMax;

        if (!(!AgoraItem.ChkLv || item.Flag.Gems || item.Flag.Map 
            || item.Flag.MiscMapItems || item.Flag.SanctumResearch || item.Flag.Logbook))
        {
            if (!item.Flag.SanctumResearch)
            {
                if (AgoraItem.LvMin.IsNotEmpty())
                    Query.Filters.Misc.Filters.Ilvl.Min = AgoraItem.LvMin;
                if (AgoraItem.LvMax.IsNotEmpty())
                    Query.Filters.Misc.Filters.Ilvl.Max = AgoraItem.LvMax;
            }
        }

        if (AgoraItem.ChkLv && item.Flag.Gems)
        {
            if (AgoraItem.LvMin.IsNotEmpty())
                Query.Filters.Misc.Filters.Gem_level.Min = AgoraItem.LvMin;
            if (AgoraItem.LvMax.IsNotEmpty())
                Query.Filters.Misc.Filters.Gem_level.Max = AgoraItem.LvMax;
        }

        bool influenced = AgoraItem.InfShaper || AgoraItem.InfElder || AgoraItem.InfCrusader
            || AgoraItem.InfRedeemer || AgoraItem.InfHunter || AgoraItem.InfWarlord
            || AgoraItem.InfSearingExarch || AgoraItem.InfEaterOfWorlds;

        /*
        Query.Filters.Misc.Filters.Synthesis.Option = Strings.any;
        Query.Filters.Misc.Filters.Split.Option = Strings.any;
        Query.Filters.Misc.Filters.Mirrored.Option = Strings.any;
        */
        //Query.Filters.Misc.Filters.Synthesis.Option = Inherit != Strings.Inherit.Maps && itemOptions.SynthesisBlight ? "true" : Strings.any;

        //Query.Filters.Misc.Filters.Corrupted.Option = itemOptions.Corrupt == 1 ? "true" : (itemOptions.Corrupt == 2 ? "false" : "any");

        if (AgoraItem.Corrupted is "true")
        {
            Query.Filters.Misc.Filters.Corrupted = optTrue;
        }
        else if (AgoraItem.Corrupted is "false")
        {
            Query.Filters.Misc.Filters.Corrupted = optFalse;
        }

        if (AgoraItem.InfSearingExarch)
        {
            Query.Filters.Misc.Filters.SearingItem = optTrue;
        }
        if (AgoraItem.InfEaterOfWorlds)
        {
            Query.Filters.Misc.Filters.TangledItem = optTrue;
        }

        // Additional misc filter options
        if (AgoraItem.Fractured)
        {
            Query.Filters.Misc.Filters.FracturedItem = optTrue;
        }
        if (AgoraItem.Veiled)
        {
            Query.Filters.Misc.Filters.VeiledItem = optTrue;
        }
        if (AgoraItem.Crafted)
        {
            Query.Filters.Misc.Filters.Crafted = optTrue;
        }
        if (AgoraItem.Identified)
        {
            Query.Filters.Misc.Filters.Identified = optTrue;
        }
        if (AgoraItem.Crucible)
        {
            Query.Filters.Misc.Filters.CrucibleItem = optTrue;
        }
        if (AgoraItem.Foulborn)
        {
            Query.Filters.Misc.Filters.Foulborn = optTrue;
        }
        if (AgoraItem.Foreseeing)
        {
            Query.Filters.Misc.Filters.Foreseeing = optTrue;
        }
        if (AgoraItem.Scourged)
        {
            // For scourge tier, set the tier filter if values provided
            if (AgoraItem.ChkScourgeTier)
            {
                if (AgoraItem.ScourgeTierMin.IsNotEmpty())
                    Query.Filters.Misc.Filters.ScourgeTier.Min = AgoraItem.ScourgeTierMin;
                if (AgoraItem.ScourgeTierMax.IsNotEmpty())
                    Query.Filters.Misc.Filters.ScourgeTier.Max = AgoraItem.ScourgeTierMax;
            }
        }
        if (AgoraItem.FoilVariant)
        {
            Query.Filters.Misc.Filters.Foil = optTrue;
        }
        if (AgoraItem.AlternateArt)
        {
            Query.Filters.Misc.Filters.AlternateArt = optTrue;
        }
        if (AgoraItem.Transfigured)
        {
            Query.Filters.Misc.Filters.Transfigured = optTrue;
        }
        if (AgoraItem.VaalGem)
        {
            Query.Filters.Misc.Filters.Vaal = optTrue;
        }
        // Talisman tier
        if (AgoraItem.ChkTalismanTier)
        {
            if (AgoraItem.TalismanTierMin.IsNotEmpty())
                Query.Filters.Misc.Filters.TalismanTier.Min = AgoraItem.TalismanTierMin;
            if (AgoraItem.TalismanTierMax.IsNotEmpty())
                Query.Filters.Misc.Filters.TalismanTier.Max = AgoraItem.TalismanTierMax;
        }
        // Gem experience
        if (AgoraItem.ChkGemExperience)
        {
            if (AgoraItem.GemExperienceMin.IsNotEmpty())
                Query.Filters.Misc.Filters.GemExperience.Min = AgoraItem.GemExperienceMin;
            if (AgoraItem.GemExperienceMax.IsNotEmpty())
                Query.Filters.Misc.Filters.GemExperience.Max = AgoraItem.GemExperienceMax;
        }

        Query.Filters.Misc.Disabled = !(
            AgoraItem.FacetorExpMin.IsNotEmpty() || AgoraItem.FacetorExpMax.IsNotEmpty()
            || AgoraItem.ChkQuality || AgoraItem.ChkMemoryStrand || !item.Flag.Map && influenced
            || AgoraItem.Corrupted is not Strings.any || !item.Flag.Map
            && AgoraItem.ChkLv || !item.Flag.Map
            && (AgoraItem.SynthesisBlight || AgoraItem.BlightRavaged)
            // Additional misc filter options
            || AgoraItem.Fractured || AgoraItem.Veiled || AgoraItem.Crafted || AgoraItem.Identified
            || AgoraItem.Crucible || AgoraItem.Foulborn || AgoraItem.Foreseeing || AgoraItem.Scourged
            || AgoraItem.FoilVariant || AgoraItem.AlternateArt || AgoraItem.Transfigured || AgoraItem.VaalGem
            || AgoraItem.ChkScourgeTier || AgoraItem.ChkTalismanTier || AgoraItem.ChkGemExperience
        );

        Query.Filters.Map.Disabled = !(
            (item.Flag.Map || item.Flag.MiscMapItems || item.Flag.SanctumResearch || item.Flag.Logbook) 
            && (AgoraItem.ChkLv || AgoraItem.SynthesisBlight
            || AgoraItem.BlightRavaged ||  influenced)
        );

        if (AgoraItem.ChkLv && item.Flag.Map)
        {
            if (AgoraItem.LvMin.IsNotEmpty())
                Query.Filters.Map.Filters.Tier.Min = AgoraItem.LvMin;
            if (AgoraItem.LvMax.IsNotEmpty())
                Query.Filters.Map.Filters.Tier.Max = AgoraItem.LvMax;
        }

        if (AgoraItem.ChkLv && (item.Flag.MiscMapItems || item.Flag.SanctumResearch || item.Flag.Logbook))
        {
            if (AgoraItem.LvMin.IsNotEmpty())
                Query.Filters.Map.Filters.Area.Min = AgoraItem.LvMin;
            if (AgoraItem.LvMax.IsNotEmpty())
                Query.Filters.Map.Filters.Area.Max = AgoraItem.LvMax;
        }

        if (item.Flag.Map)
        {
            if (AgoraItem.InfShaper)
            {
                Query.Filters.Map.Filters.Shaper = optTrue;
            }
            if (AgoraItem.SynthesisBlight)
            {
                Query.Filters.Map.Filters.Blight = optTrue;
            }
            if (AgoraItem.InfElder)
            {
                Query.Filters.Map.Filters.Elder = optTrue;
            }
            if (AgoraItem.BlightRavaged)
            {
                Query.Filters.Map.Filters.BlightRavaged = optTrue;
            }

            if (AgoraItem.ChkMapIiq)
            {
                if (AgoraItem.MapItemQuantityMin.IsNotEmpty())
                    Query.Filters.Map.Filters.Iiq.Min = AgoraItem.MapItemQuantityMin;
                if (AgoraItem.MapItemQuantityMax.IsNotEmpty())
                    Query.Filters.Map.Filters.Iiq.Max = AgoraItem.MapItemQuantityMax;
            }
            if (AgoraItem.ChkMapIir)
            {
                if (AgoraItem.MapItemRarityMin.IsNotEmpty())
                    Query.Filters.Map.Filters.Iir.Min = AgoraItem.MapItemRarityMin;
                if (AgoraItem.MapItemRarityMax.IsNotEmpty())
                    Query.Filters.Map.Filters.Iir.Max = AgoraItem.MapItemRarityMax;
            }
            if (AgoraItem.ChkMapPack)
            {
                if (AgoraItem.MapPackSizeMin.IsNotEmpty())
                    Query.Filters.Map.Filters.PackSize.Min = AgoraItem.MapPackSizeMin;
                if (AgoraItem.MapPackSizeMax.IsNotEmpty())
                    Query.Filters.Map.Filters.PackSize.Max = AgoraItem.MapPackSizeMax;
            }
        }

        Query.Filters.Ultimatum.Disabled = true;
        if (AgoraItem.RewardType is not null && AgoraItem.Reward is not null)
        {
            if (AgoraItem.RewardType is Strings.Reward.DoubleCurrency or Strings.Reward.DoubleDivCards or Strings.Reward.MirrorRare or Strings.Reward.ExchangeUnique) // ultimatum
            {
                Query.Filters.Ultimatum.Disabled = false;
                Query.Filters.Ultimatum.Filters.Reward = new(AgoraItem.RewardType);
                if (AgoraItem.RewardType is Strings.Reward.DoubleCurrency or Strings.Reward.DoubleDivCards)
                {
                    Query.Filters.Ultimatum.Filters.Input = new(AgoraItem.Reward);
                }
                if (AgoraItem.RewardType is Strings.Reward.ExchangeUnique)
                {
                    Query.Filters.Ultimatum.Filters.Output = new(AgoraItem.Reward);
                }
            }
            if (AgoraItem.RewardType is Strings.Reward.FoilUnique) // valdo box
            {
                Query.Filters.Map.Filters.MapReward = new(AgoraItem.Reward);
            }
        }

        if (AgoraItem.ChkReqLevel)
        {
            Query.Filters.Requirement.Disabled = false;

            if (AgoraItem.ReqLevelMin.IsNotEmpty())
                Query.Filters.Requirement.Filters.Level.Min = AgoraItem.ReqLevelMin;
            if (AgoraItem.ReqLevelMax.IsNotEmpty())
                Query.Filters.Requirement.Filters.Level.Max = AgoraItem.ReqLevelMax;
        }

        // Skip mod filters for maps - their mods exist in filter data but aren't valid for trade API
        // Maps are typically traded by tier, not by specific mods
        if (AgoraItem.ItemFilters.Count > 0 && !item.Flag.Map)
        {
            bool isTimeLessJewel = false;
            if (item.Flag.Unique && item.Flag.Jewel)
            {
                var listFilters = AgoraItem.ItemFilters.Where(x => x.Id.StartWith(Strings.Stat.TimelessJewel));
                if (listFilters.Any())
                {
                    isTimeLessJewel = true;
                    var value = listFilters.First().Min;
                    AgoraItem.ItemFilters.Clear();

                    var filters = dm.Filter.Result.SelectMany(result => result.Entries)
                        .Where(filter => filter.ID.StartWith(Strings.Stat.TimelessJewel));
                    foreach (var filter in filters)
                    {
                        var itemFilter = new ItemFilter(dm.Filter, filter.ID, value, value);
                        AgoraItem.ItemFilters.Add(itemFilter);
                    }
                }
            }

            // Use List to collect only valid filters (same pattern as JsonDataTwo)
            var validFilters = new List<StatsFilters>();
            var highValueBase = false;

            for (int i = 0; i < AgoraItem.ItemFilters.Count; i++)
            {
                if ((item.Flag.Rings || item.Flag.Amulets)
                    && Strings.Stat.lMagnitudeImplicits.Contains(AgoraItem.ItemFilters[i].Id))
                {
                    highValueBase = true;
                }

                string input = AgoraItem.ItemFilters[i].Text;
                string id = AgoraItem.ItemFilters[i].Id;
                string type = AgoraItem.ItemFilters[i].Id.Split('.')[0];
                if (input.Trim().Length > 0)
                {
                    string type_name = GetAffixType(type);

                    if (type_name.Length is 0)
                    {
                        // Skip mods with unknown affix types (e.g., map-specific mods)
                        // This prevents 400 Bad Request errors for mods not in the trade API
                        continue;
                    }

                    FilterResultEntrie filter = null;

                    var filterResult = dm.Filter.Result.FirstOrDefault(x => x.Label == type_name);
                    type_name = type_name.ToLowerInvariant();
                    input = Regex.Escape(input).Replace("\\+\\#", "[+]?\\#");

                    System.Globalization.CultureInfo cultureEn = new(Strings.Culture[0]);
                    System.Resources.ResourceManager rm = new(typeof(Resources.Resources));

                    // For weapons, the pseudo_adds_ [a-z] + _ damage option is given on attack
                    string pseudo = rm.GetString("General014_Pseudo", cultureEn);

                    //bool isShako = DataManager.Words.FirstOrDefault(x => x.NameEn is "Forbidden Shako").Name == Modifier.CurrentItem.Name;
                    //if (type_name == pseudo && Inherit is Strings.Inherit.Weapons && Regex.IsMatch(id, @"^pseudo.pseudo_adds_[a-z]+_damage$"))
                    if (type_name == pseudo && item.Flag.Weapon && RegexUtil.AddsDamagePattern().IsMatch(id))
                    {
                        id += "_to_attacks";
                    }/*
                            else if (type_name != pseudo && (Inherit is Strings.Inherit.Weapons or Strings.Inherit.Armours) && !isShako)
                            {
                                // Is the equipment only option (specific)
                                Regex rgx = new("^" + input + "$", RegexOptions.IgnoreCase);
                                filter = filterResult.Entries.FirstOrDefault(x => rgx.IsMatch(x.Text) && x.Type == type);
                            }*/

                    filter ??= filterResult.Entries.FirstOrDefault(x => x.ID == id && x.Type == type); // && x.Part == null

                    // Only create StatsFilters object if filter is valid (prevents null entries in array)
                    if (filter is not null && filter.ID is not null && filter.ID.Trim().Length > 0)
                    {
                        var statsFilter = new StatsFilters
                        {
                            Value = new MinMax(),
                            Disabled = AgoraItem.ItemFilters[i].Disabled == true,
                            Id = filter.ID
                        };

                        if (AgoraItem.ItemFilters[i].Option != 0 && AgoraItem.ItemFilters[i].Option.IsNotEmpty())
                        {
                            statsFilter.Value.Option = AgoraItem.ItemFilters[i].Option.ToString();
                        }
                        else
                        {
                            if (AgoraItem.ItemFilters[i].Min.IsNotEmpty())
                                statsFilter.Value.Min = AgoraItem.ItemFilters[i].Min;
                            if (AgoraItem.ItemFilters[i].Max.IsNotEmpty())
                                statsFilter.Value.Max = AgoraItem.ItemFilters[i].Max;
                        }

                        validFilters.Add(statsFilter);
                    }
                    // Silently skip mods that can't be found in the filter database
                    // This handles map mods that have stat IDs not valid for trade search
                }
            }

            // Create Stats array only with valid filters
            Query.Stats = new Stats[1];
            Query.Stats[0] = new()
            {
                Type = "and",
                Filters = validFilters.ToArray()
            };
            if (isTimeLessJewel)
            {
                Query.Stats[0].Type = "count";
                Query.Stats[0].Value = new()
                {
                    Min = 1
                };
            }

            if (highValueBase)
            {
                if (!item.Flag.Mirrored)
                {
                    Query.Filters.Misc.Disabled = false;
                    Query.Filters.Misc.Filters.Mirrored = optFalse;
                }
                if (!item.Flag.Split)
                {
                    Query.Filters.Misc.Disabled = false;
                    Query.Filters.Misc.Filters.Split = optFalse;
                }
            }
        }

        var category = item.Flag.GetItemCategoryApi();
        if (category.Length > 0)
        {
            Query.Filters.Type.Filters.Category = new(category);
        }

        var rarityEn = GetEnglishRarity(AgoraItem.Rarity);
        if (rarityEn.Length > 0 && rarityEn is not Strings.any)
        {
            Query.Filters.Type.Filters.Rarity = new(rarityEn);
        }

        if (AgoraItem.ByType || item.Name.Length is 0 ||
            !item.Flag.Unique && !item.Flag.FoilVariant)
        {
            if (!AgoraItem.ByType && !item.Flag.Jewel)
            {
                Query.Type = item.Flag.Transfigured ? new GemTransfigured(item.Type, item.Inherits) : item.Type ;
            }
        }
        else
        {
            // Strip "Foulborn " prefix from item name - API expects base name (e.g., "Maligaro's Restraint" not "Foulborn Maligaro's Restraint")
            var itemName = item.Name;
            if (item.Flag.Foulborn && itemName.StartsWith(Resources.Resources.General163_Foulborn + " ", StringComparison.Ordinal))
            {
                itemName = itemName.Substring(Resources.Resources.General163_Foulborn.Length + 1);
            }
            Query.Name = itemName;
            Query.Type = item.Type;
        }
        /*
        if (Inherit is Strings.Inherit.Gems && Inherit2.Length > 0 && Inherit2.Contains("alt"))
        {
            Query.Disc = new(Inherit2);
        }*/
        if (AgoraItem.ChaosDivOnly)
        {
            Query.Filters.Trade.Disabled = false;
            Query.Filters.Trade.Filters.Price.Option = new("chaos_divine");
        }
    }

    private static string BeforeDayToString(int day)
    {
        if (day < 3) return "1day";
        if (day < 7) return "3days";
        if (day < 14) return "1week";
        return "2weeks";
    }

    private static string GetEnglishRarity(string rarityLang)
    {
        var cultureEn = new System.Globalization.CultureInfo(Strings.Culture[0]);
        var rm = new System.Resources.ResourceManager(typeof(Resources.Resources));

        var returnVal = rarityLang == Resources.Resources.General005_Any ? rm.GetString("General005_Any", cultureEn) :
            rarityLang == Resources.Resources.General110_FoilUnique ? rm.GetString("General110_FoilUnique", cultureEn) :
            rarityLang == Resources.Resources.General006_Unique ? rm.GetString("General006_Unique", cultureEn) :
            rarityLang == Resources.Resources.General007_Rare ? rm.GetString("General007_Rare", cultureEn) :
            rarityLang == Resources.Resources.General008_Magic ? rm.GetString("General008_Magic", cultureEn) :
            rarityLang == Resources.Resources.General009_Normal ? rm.GetString("General009_Normal", cultureEn) :
            rarityLang == Resources.Resources.General010_AnyNU ? rm.GetString("General010_AnyNU", cultureEn) : string.Empty;
        if (returnVal.Length > 0)
        {
            returnVal = returnVal is "Any N-U" ? "nonunique"
                : returnVal is "Unique (Foil)" ? "uniquefoil"
                : returnVal.ToLowerInvariant();
        }
        return returnVal;
    }

    private static string GetAffixType(string inputType)
    {
        return inputType is "pseudo" ? Resources.Resources.General014_Pseudo :
            inputType is "explicit" ? Resources.Resources.General015_Explicit :
            inputType is "fractured" ? Resources.Resources.General016_Fractured :
            inputType is "crafted" ? Resources.Resources.General012_Crafted :
            inputType is "implicit" ? Resources.Resources.General013_Implicit :
            inputType is "enchant" ? Resources.Resources.General011_Enchant :
            inputType is "monster" ? Resources.Resources.General018_Monster :
            inputType is "veiled" ? Resources.Resources.General019_Veiled :
            inputType is "delve" ? Resources.Resources.General020_Delve :
            inputType is "ultimatum" ? Resources.Resources.General069_Ultimatum :
            inputType is "scourge" ? Resources.Resources.General099_Scourge :
            inputType is "crucible" ? Resources.Resources.General112_Crucible :
            inputType is "necropolis" ? Resources.Resources.General131_Necropolis :
            inputType is "sanctum" ? Resources.Resources.General111_Sanctum : string.Empty;
    }
}
