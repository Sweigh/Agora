using System.Collections.Generic;
using System;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;
using Agora.Library.Services;
using Agora.Library.Shared;
using System.Linq;
using System.Text.RegularExpressions;
using Agora.Library.Models.Parser;

namespace Agora.Library.Models.Serializable;

public sealed class JsonDataTwo
{
    [JsonPropertyName("query")]
    public QueryTwo Query { get; set; } = new();

    [DataMember(Name = "sort")]
    [JsonPropertyName("sort")]
    public Sort Sort { get; set; } = new();

    internal JsonDataTwo(DataManagerService dm, AgoraItem AgoraItem, ItemData item, bool useSaleType, string market)
    {
        OptionTxt optTrue = new("true"), optFalse = new("false");

        //Sort
        Sort.Price = "asc";

        //Query
        Query.Status = new(market);
        if (AgoraItem.ByType || item.Name.Length is 0 ||
            ! item.Flag.Unique && !item.Flag.FoilVariant)
        {
            if ((!AgoraItem.ByType && !item.Flag.Jewel) || item.Flag.Waystones)
            {
                Query.Type = item.Type;
            }
        }
        else
        {
            Query.Name = item.Name;
            Query.Type = item.Type;
        }

        //Trade
        Query.Filters.Trade.Disabled = dm.Config.Options.SearchBeforeDay is 0;
        if (dm.Config.Options.SearchBeforeDay is not 0)
        {
            Query.Filters.Trade.Filters.Indexed = new(BeforeDayToString(dm.Config.Options.SearchBeforeDay));
        }
        if (useSaleType)
        {
            Query.Filters.Trade.Filters.SaleType = new("priced");
        }
        if (AgoraItem.PriceMin > 0 && AgoraItem.PriceMin.IsNotEmpty())
        {
            Query.Filters.Trade.Filters.Price.Min = AgoraItem.PriceMin;
        }
        if (AgoraItem.ExaltOnly && !AgoraItem.ChaosOnly)
        {
            Query.Filters.Trade.Disabled = false;
            Query.Filters.Trade.Filters.Price.Option = "exalted";
        }
        if (AgoraItem.ChaosOnly && !AgoraItem.ExaltOnly)
        {
            Query.Filters.Trade.Disabled = false;
            Query.Filters.Trade.Filters.Price.Option = "chaos";
        }

        //TODO: Query.Filters.Trade.Filters.Collapse

        // Equipment
        if (AgoraItem.ChkArmour || AgoraItem.ChkEnergy || AgoraItem.ChkEvasion
            || AgoraItem.ChkDpsTotal || AgoraItem.ChkDpsPhys || AgoraItem.ChkDpsElem
            || AgoraItem.ChkRuneSockets)
        {
            Query.Filters.Equipment = new()
            {
                Disabled = false
            };

            if (AgoraItem.ChkArmour)
            {
                if (AgoraItem.ArmourMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.Armour.Min = AgoraItem.ArmourMin;
                if (AgoraItem.ArmourMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.Armour.Max = AgoraItem.ArmourMax;
            }
            if (AgoraItem.ChkEnergy)
            {
                if (AgoraItem.EnergyMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.EnergyShield.Min = AgoraItem.EnergyMin;
                if (AgoraItem.EnergyMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.EnergyShield.Max = AgoraItem.EnergyMax;
            }
            if (AgoraItem.ChkEvasion)
            {
                if (AgoraItem.EvasionMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.Evasion.Min = AgoraItem.EvasionMin;
                if (AgoraItem.EvasionMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.Evasion.Max = AgoraItem.EvasionMax;
            }
            if (AgoraItem.ChkDpsTotal)
            {
                if (AgoraItem.DpsTotalMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.DamagePerSecond.Min = AgoraItem.DpsTotalMin;
                if (AgoraItem.DpsTotalMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.DamagePerSecond.Max = AgoraItem.DpsTotalMax;
            }
            if (AgoraItem.ChkDpsPhys)
            {
                if (AgoraItem.DpsPhysMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.PhysicalDps.Min = AgoraItem.DpsPhysMin;
                if (AgoraItem.DpsPhysMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.PhysicalDps.Max = AgoraItem.DpsPhysMax;
            }
            if (AgoraItem.ChkDpsElem)
            {
                if (AgoraItem.DpsElemMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.ElementalDps.Min = AgoraItem.DpsElemMin;
                if (AgoraItem.DpsElemMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.ElementalDps.Max = AgoraItem.DpsElemMax;
            }
            if (AgoraItem.ChkRuneSockets)
            {
                if (AgoraItem.RuneSocketsMin.IsNotEmpty())
                    Query.Filters.Equipment.Filters.RuneSockets.Min = AgoraItem.RuneSocketsMin;
                if (AgoraItem.RuneSocketsMax.IsNotEmpty())
                    Query.Filters.Equipment.Filters.RuneSockets.Max = AgoraItem.RuneSocketsMax;
            }

            //TODO
            /*
            Query.Filters.Equipment.Filters.Damage
            Query.Filters.Equipment.Filters.EmptyRuneSockets
            Query.Filters.Equipment.Filters.CriticalChance
            Query.Filters.Equipment.Filters.AttacksPerSecond
            Query.Filters.Equipment.Filters.Block
            Query.Filters.Equipment.Filters.Spirit
            */
        }

        // Requirement
        if (AgoraItem.ChkReqLevel)
        {
            Query.Filters.Requirement = new()
            {
                Disabled = false
            };

            if (AgoraItem.ReqLevelMin.IsNotEmpty())
                Query.Filters.Requirement.Filters.Level.Min = AgoraItem.ReqLevelMin;
            if (AgoraItem.ReqLevelMax.IsNotEmpty())
                Query.Filters.Requirement.Filters.Level.Max = AgoraItem.ReqLevelMax;
        }
        /*
        if () //TODO
        {
            Query.Filters.Requirement.Filters.Strength
            Query.Filters.Requirement.Filters.Dexterity
            Query.Filters.Requirement.Filters.Intelligence

            Query.Filters.Requirement.Disabled = false;
        }
        */

        //Waystones
        if (AgoraItem.ChkLv && item.Flag.Waystones)
        {
            Query.Filters.Map = new()
            {
                Disabled = false
            };
            
            if (AgoraItem.LvMin.IsNotEmpty())
                Query.Filters.Map.Filters.Tier.Min = AgoraItem.LvMin;
            if (AgoraItem.LvMax.IsNotEmpty())
                Query.Filters.Map.Filters.Tier.Max = AgoraItem.LvMax;

            //TODO: Query.Filters.Map.Filters.Bonus
        }

        //Misc
        var checkLvl = AgoraItem.ChkLv && (item.Flag.Gems || item.Flag.Logbook);
        var checkCorrupted = AgoraItem.Corrupted is not Strings.any;

        if (checkLvl || checkCorrupted)
        {
            if (item.Flag.Gems)
            {
                if (AgoraItem.LvMin.IsNotEmpty())
                    Query.Filters.Misc.Filters.GemLevel.Min = AgoraItem.LvMin;
                if (AgoraItem.LvMax.IsNotEmpty())
                    Query.Filters.Misc.Filters.GemLevel.Max = AgoraItem.LvMax;
            }
            if (item.Flag.Logbook)
            {
                if (AgoraItem.LvMin.IsNotEmpty())
                    Query.Filters.Misc.Filters.AreaLevel.Min = AgoraItem.LvMin;
                if (AgoraItem.LvMax.IsNotEmpty())
                    Query.Filters.Misc.Filters.AreaLevel.Max = AgoraItem.LvMax;
            }

            if (AgoraItem.Corrupted is "true")
                Query.Filters.Misc.Filters.Corrupted = optTrue;
            if (AgoraItem.Corrupted is "false")
                Query.Filters.Misc.Filters.Corrupted = optFalse;

            //TODO
            /*
            Query.Filters.Misc.Filters.UnidentifiedTier
            Query.Filters.Misc.Filters.GemSockets
            Query.Filters.Misc.Filters.BaryaSacredWater
            Query.Filters.Misc.Filters.StackSize
            Query.Filters.Misc.Filters.Identified
            Query.Filters.Misc.Filters.Mirrored
            */

            Query.Filters.Misc.Disabled = false;
        }

        //Type
        Query.Filters.Type.Disabled = false;

        // Only include rarity filter if RaritySelected is true
        if (AgoraItem.RaritySelected)
        {
            string rarityEn = GetEnglishRarity(AgoraItem.Rarity);
            if (rarityEn.Length > 0)
            {
                rarityEn = rarityEn is "Any N-U" ? "nonunique"
                    : rarityEn is "Foil Unique" ? "uniquefoil"
                    : rarityEn.ToLowerInvariant();
                if (rarityEn is not Strings.any)
                {
                    Query.Filters.Type.Filters.Rarity = new(rarityEn);
                }
            }
        }
        // Only include category filter if ItemTypeSelected is true
        if (AgoraItem.ItemTypeSelected)
        {
            var category = item.Flag.GetItemCategoryApi();
            if (category.Length > 0)
            {
                Query.Filters.Type.Filters.Category = new(category);
            }
            // Add specific base type name (e.g., "Knightly Mitts") to the query
            if (!string.IsNullOrEmpty(item.TypeEn))
            {
                Query.Type = item.TypeEn;
            }
        }
        if (AgoraItem.ChkQuality)
        {
            if (AgoraItem.QualityMin.IsNotEmpty())
                Query.Filters.Type.Filters.Quality.Min = AgoraItem.QualityMin;
            if (AgoraItem.QualityMax.IsNotEmpty())
                Query.Filters.Type.Filters.Quality.Max = AgoraItem.QualityMax;
        }
        var useIlvl = item.Flag.Weapon || item.Flag.ArmourPiece || item.Flag.Amulets 
            || item.Flag.Belts || item.Flag.Rings || item.Flag.Quivers || item.Flag.UncutGem;
        if (AgoraItem.ChkLv && useIlvl)
        {
            if (AgoraItem.LvMin.IsNotEmpty())
                Query.Filters.Type.Filters.ItemLevel.Min = AgoraItem.LvMin;
            if (AgoraItem.LvMax.IsNotEmpty())
                Query.Filters.Type.Filters.ItemLevel.Max = AgoraItem.LvMax;
        }

        //Stats
        Query.Stats = GetStats(dm.Filter, AgoraItem, item.Flag.Weapon);
    }

    private static Stats[] GetStats(FilterData filterData, AgoraItem AgoraItem, bool isWeapon)
    {
        Stats[] stats = Array.Empty<Stats>();
        bool errorsFilters = false;
        if (AgoraItem.ItemFilters.Count > 0)
        {
            var validFilters = new List<StatsFilters>();
            for (int i = 0; i < AgoraItem.ItemFilters.Count; i++)
            {
                string input = AgoraItem.ItemFilters[i].Text;
                string id = AgoraItem.ItemFilters[i].Id;
                string type = AgoraItem.ItemFilters[i].Id.Split('.')[0];
                
                // Handle desecrated mods - they may have multiple "desecrated." prefixes
                bool isDesecrated = false;
                string lookupId = id;
                if (type == "desecrated" && id.StartsWith("desecrated."))
                {
                    isDesecrated = true;
                    lookupId = id.Substring("desecrated.".Length); // Remove the first "desecrated." prefix
                    
                    // Keep removing "desecrated." prefixes if there are multiple
                    while (lookupId.StartsWith("desecrated."))
                    {
                        lookupId = lookupId.Substring("desecrated.".Length);
                    }
                    
                    var parts = lookupId.Split('.');
                    if (parts.Length > 1)
                    {
                        type = parts[0]; // Get the actual type (e.g., "explicit")
                        // Remove the type prefix to get just the stat ID for lookup
                        lookupId = string.Join(".", parts.Skip(1));
                    }
                    else if (parts.Length > 0)
                    {
                        type = parts[0];
                    }
                }
                
                if (input.Trim().Length > 0)
                {
                    // For desecrated mods, we use the actual type (e.g., "explicit") for filter lookup
                    // but we still know it's desecrated for other purposes
                    string type_name = GetAffixType(type);

                    if (type_name.Length is 0)
                    {
                        continue; // will create a bad request as intended (to detect new type) and not crash the app 
                    }

                    FilterResultEntrie filter = null;

                    var filterResult = filterData.Result.FirstOrDefault(x => x.Label == type_name);
                    type_name = type_name.ToLowerInvariant();
                    input = Regex.Escape(input).Replace("\\+\\#", "[+]?\\#");

                    System.Globalization.CultureInfo cultureEn = new(Strings.Culture[0]);
                    System.Resources.ResourceManager rm = new(typeof(Resources.Resources));

                    // TO TEST WITH POE2
                    // For weapons, the pseudo_adds_ [a-z] + _ damage option is given on attack
                    string pseudo = rm.GetString("General014_Pseudo", cultureEn);
                    if (type_name == pseudo && isWeapon && RegexUtil.AddsDamagePattern().IsMatch(id))
                    {
                        id += "_to_attacks";
                    }
                    
                    // Use the lookupId (without desecrated prefix) for finding the filter
                    // For desecrated mods, construct the full ID by prefixing lookupId with type (e.g., "explicit.stat_xyz")
                    var compareId = isDesecrated ? (type + "." + lookupId) : id;
                    filter ??= filterResult?.Entries?.FirstOrDefault(x => x.ID == compareId && x.Type == type);

                    if (filter is not null && filter.ID is not null && filter.ID.Trim().Length > 0)
                    {
                        var statsFilter = new StatsFilters 
                        { 
                            Value = new MinMax(),
                            Disabled = AgoraItem.ItemFilters[i].Disabled,
                            Id = filter.ID  // Always use the filter ID (base stat) even for desecrated mods
                        };

                        if (AgoraItem.ItemFilters[i].Option is not 0
                            && AgoraItem.ItemFilters[i].Option.IsNotEmpty())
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
                    else if (isDesecrated)
                    {
                        // For desecrated mods that aren't in filter data, use the base stat ID
                        // The API doesn't recognize "desecrated." prefixed IDs
                        var baseStatId = lookupId; // This is already the stat ID without desecrated prefix
                        if (!string.IsNullOrEmpty(type) && type != "desecrated")
                        {
                            baseStatId = type + "." + lookupId; // Reconstruct as type.stat_id (e.g., explicit.stat_123)
                        }
                        
                        var statsFilter = new StatsFilters 
                        { 
                            Value = new MinMax(),
                            Disabled = AgoraItem.ItemFilters[i].Disabled,
                            Id = baseStatId // Use the base stat ID without desecrated prefix
                        };

                        if (AgoraItem.ItemFilters[i].Option is not 0
                            && AgoraItem.ItemFilters[i].Option.IsNotEmpty())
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
                        // Still mark as error for UI feedback, but include in search
                        errorsFilters = true;
                        AgoraItem.ItemFilters[i].IsNull = true;
                    }
                    else
                    {
                        errorsFilters = true;
                        AgoraItem.ItemFilters[i].IsNull = true;
                    }
                }
            }
            
            // Create the stats array only with valid filters
            if (validFilters.Count > 0)
            {
                stats = new Stats[1];
                stats[0] = new()
                {
                    Type = "and",
                    Filters = validFilters.ToArray()
                };
                
                // Disabled: UpdateWithCountAttribute converts single attribute mods (Str/Dex/Int)
                // to a "count" type that searches for ANY attribute, which is not the desired behavior.
                // Users can manually select "Pseudo" in the affix dropdown to search for total stat values.
                // if (GetEnglishRarity(AgoraItem.Rarity) is not "Unique")
                // {
                //     stats = UpdateWithCountAttribute(stats);
                // }
            }
        }

        if (errorsFilters)
        {
            int errorCount = 0;
            List<string> errorDetails = new();
            for (int i = 0; i < AgoraItem.ItemFilters.Count; i++)
            {
                if (AgoraItem.ItemFilters[i].IsNull)
                {
                    errorCount++;
                    string errorInfo = $"Line {i + 1}: {AgoraItem.ItemFilters[i].Text} (ID: {AgoraItem.ItemFilters[i].Id})";
                    errorDetails.Add(errorInfo);
                }
            }
            throw new Exception(string.Format("{0} Mod error(s) detected:\r\n\r\n{1}\r\n", errorCount, string.Join("\r\n", errorDetails)));
        }

        return stats;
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
        System.Globalization.CultureInfo cultureEn = new(Strings.Culture[0]);
        System.Resources.ResourceManager rm = new(typeof(Resources.Resources));

        return rarityLang == Resources.Resources.General005_Any ? rm.GetString("General005_Any", cultureEn) :
            rarityLang == Resources.Resources.General110_FoilUnique ? rm.GetString("General110_FoilUnique", cultureEn) :
            rarityLang == Resources.Resources.General006_Unique ? rm.GetString("General006_Unique", cultureEn) :
            rarityLang == Resources.Resources.General007_Rare ? rm.GetString("General007_Rare", cultureEn) :
            rarityLang == Resources.Resources.General008_Magic ? rm.GetString("General008_Magic", cultureEn) :
            rarityLang == Resources.Resources.General009_Normal ? rm.GetString("General009_Normal", cultureEn) :
            rarityLang == Resources.Resources.General010_AnyNU ? rm.GetString("General010_AnyNU", cultureEn) : string.Empty;
    }

    private static string GetAffixType(string inputType)
    {
        return inputType is "explicit" ? Resources.Resources.General015_Explicit :
            inputType is "implicit" ? Resources.Resources.General013_Implicit :
            inputType is "enchant" ? Resources.Resources.General011_Enchant :
            inputType is "rune" ? Resources.Resources.General145_Rune : // change to General132_Rune when translated by GGG.
            inputType is "sanctum" ? Resources.Resources.General111_Sanctum :
            inputType is "desecrated" ? Resources.Resources.General158_Desecrated :
            inputType is "fractured" ? Resources.Resources.General016_Fractured :
            inputType is "skill" ? Resources.Resources.General144_Skill : string.Empty;
    }

    // DOESNT WORK WITH API : BAD REQUEST
    // Can not use "weight" type search without being logged.
    private static Stats[] UpdateWithWeightResistance(Stats[] stats)
    {
        var resStat = stats[0].Filters
                .Where(x => x.Id is Strings.StatPoe2.FireResistance
                or Strings.StatPoe2.ColdResistance
                or Strings.StatPoe2.LightningResistance);
        if (!resStat.Any())
        {
            return stats;
        }

        double total = 0;
        foreach (var res in resStat)
        {
            if (res.Value.Min is not null)
            {
                total += (double)res.Value.Min;
            }
        }
        if (total is 0)
        {
            return stats;
        }

        var previous = stats[0];
        stats = new Stats[2];
        stats[0] = previous;

        var stat = new Stats()
        {
            Type = "weight2",
            Value = new() { Min = total },
            Filters = 
            [
                new() { Id = Strings.StatPoe2.FireResistance, Value = null },
                new() { Id = Strings.StatPoe2.ColdResistance, Value = null },
                new() { Id = Strings.StatPoe2.LightningResistance, Value = null }
            ]
        };
        //stat.Filters[0].Value.Weight = 1;
        //stat.Filters[1].Value.Weight = 1;
        //stat.Filters[2].Value.Weight = 1;

        stats[1] = stat;
        return stats;
    }

    private static Stats[] UpdateWithCountAttribute(Stats[] stats)
    {
        var attributes = stats[0].Filters
                .Where(x => x is not null && 
                (x.Id is Strings.StatPoe2.Strength
                or Strings.StatPoe2.Dexterity
                or Strings.StatPoe2.Intelligence));
        if (!attributes.Any() || attributes.Count() > 1)
        {
            return stats;
        }

        double total = 0;
        foreach (var at in attributes)
        {
            if (at.Value.Min is not null)
            {
                total += (double)at.Value.Min;
                at.Disabled = true;
            }
        }
        if (total is 0)
        {
            return stats;
        }

        var previous = stats[0];
        stats = new Stats[2];
        stats[0] = previous;

        var stat = new Stats()
        {
            Type = "count",
            Value = new() { Min = 1 },
            Filters =
            [
                new() { Id = Strings.StatPoe2.Strength },
                new() { Id = Strings.StatPoe2.Dexterity },
                new() { Id = Strings.StatPoe2.Intelligence }
            ]
        };
        stat.Filters[0].Value.Min = total;
        stat.Filters[1].Value.Min = total;
        stat.Filters[2].Value.Min = total;

        stats[1] = stat;
        return stats;
    }
}
