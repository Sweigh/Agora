using System.Text;
using System.Text.RegularExpressions;
using CsvHelper.Configuration;
using System.Globalization;
using CsvHelper;
using Agora.Library.Models.Serializable;

namespace Agora.Json
{
    internal static class Util
    {
        internal static BaseData? BasesOrigin { get; set; }
        internal static BaseData? BasesEn { get; set; }
        internal static BaseData? ModsEn { get; set; }
        internal static BaseData? MonstersEn { get; set; }
        internal static GemData? GemsEn { get; set; }

        /// <summary>
        /// Regex to strip trailing digits from mod IDs for tier grouping.
        /// E.g., "Strength8" → "Strength", "IncreasedLife1" → "IncreasedLife"
        /// </summary>
        private static readonly Regex TrailingDigitsRegex = new(@"\d+$", RegexOptions.Compiled);

        /// <summary>
        /// Game executable version to embed in generated JSON files.
        /// </summary>
        internal static string GameExeVersion { get; set; } = "unknown";

        /// <summary>
        /// Timestamp when the JSON files were generated.
        /// </summary>
        internal static string GeneratedAt { get; set; } = DateTime.UtcNow.ToString("o");

        // not used atm, progam run once.
        internal static void ReInitEnglishData() 
        {
            BasesEn = null;
            ModsEn = null;
            MonstersEn = null;
            GemsEn = null;
        }

        // Method that create what Agora needs: smallest possible json files. Refactor needed.
        internal static string? CreateJson(GameStrings game, string csvRawData, string datName, string jsonPath, string lang)
        {
            try
            {
                var config = new CsvConfiguration(CultureInfo.InvariantCulture)
                {
                    HasHeaderRecord = true
                };
                
                var reader = new StringReader(csvRawData);
                var csv = new CsvReader(reader, config);

                bool isBases = datName == game.BaseItemTypes;
                bool isMods = datName == game.Mods;
                bool isMonsters = datName == game.MonsterVarieties;
                bool isWords = datName == game.Words;
                bool isGems = datName == game.Gems;

                KeyValuePair<int, string>[]? arrayIndex = (isBases ? Strings.BasesIndex
                            : isMods ? Strings.ModsIndex
                            : isMonsters ? Strings.MonstersIndex
                            : isWords ? Strings.WordsIndex
                            : isGems ? Strings.GemsIndex: null) ?? throw new Exception("Header not found for DAT : " + datName);
                
                List<BaseResultData> listResultData = new();
                List<WordResultData> listWordResultData = new();
                List<GemResultData> listGemResultData = new();
                List<(string Id, string Name, int Level, int[] StatMin, int[] StatMax)> tierRawEntries = new();
                List<(string Id, int Domain, int Level, int[] StatMin, int[] StatMax)> eldritchEntries = new();

                // PARSING CSV TO JSON
                string[]? header = null;
                while (csv.Read())
                {
                    if(header is null)
                    {
                        csv.ReadHeader();
                        header = csv.HeaderRecord;
                        foreach (var idx in arrayIndex)
                        {
                            if (header?[idx.Key] != idx.Value)
                            {
                                throw new Exception($"Index not found in the header : {header?[idx.Key]} does not equal {idx.Value}");
                            }
                        }
                        continue;
                    }

                    if (isBases)
                    {
                        BaseResultData d = new()
                        {
                            Id = csv.GetField(0)?.Replace(Strings.Parser.MetaItem.Key, Strings.Parser.MetaItem.Value),
                            Name = csv.GetField(4)?.Replace(Strings.Parser.HexSpaceSring.Key, Strings.Parser.HexSpaceSring.Value) // 0xa0 => 0x20;
                                .Replace(Strings.Parser.DoNotUse, string.Empty)
                                .Replace(Strings.Parser.UnUsed, string.Empty)
                                .Replace(Strings.Parser.DoNotUseKorean, string.Empty).Trim(), 
                            InheritsFrom = csv.GetField(5)?.Replace(Strings.Parser.MetaItem.Key, Strings.Parser.MetaItem.Value)
                        };
                        if (lang is "russian" && d.Name?.Length > 0)
                        {
                            var value = Strings.BasesNotTranslatedRussian.FirstOrDefault(x => x.Key == d.Name).Value;
                            if (value?.Length > 0)
                            {
                                d.Name = value;
                            }
                        }
                        if (lang is "portuguese" && d.Name?.Length > 0)
                        {
                            var value = Strings.BasesNotTranslatedPortuguese.FirstOrDefault(x => x.Key == d.Name).Value;
                            if (value?.Length > 0)
                            {
                                d.Name = value;
                            }
                        }
                        if (BasesEn is not null)
                        {
                            var resultDat = BasesEn.Result?[0].Data?.FirstOrDefault(x => x.Id == d.Id);
                            if (resultDat is null)
                            {
                                continue;
                            }
                            d.NameEn = resultDat.Name?.Replace(Strings.Parser.DoNotUse, string.Empty)
                                .Replace(Strings.Parser.UnUsed, string.Empty)
                                .Replace(Strings.Parser.DoNotUseKorean, string.Empty).Trim();
                        }
                        else
                        {
                            d.NameEn = d.Name;
                        }

                        bool continueLoop = false;

                        if (d.Name!.Contains(Strings.Parser.NameBaseUnwanted, StringComparison.Ordinal))
                        {
                            continueLoop = true;
                        }
                        if (d.InheritsFrom == Strings.Parser.StackableCurrency && 
                            !d.Id!.Contains(Strings.Parser.IncursionVial, StringComparison.Ordinal))
                        {
                            continue;
                        }
                        foreach (var str in Strings.Parser.InheritsBaseUnwanted)
                        {
                            if (d.InheritsFrom == str)
                            {
                                continueLoop = true;
                                break;
                            }
                        }
                        if (continueLoop) continue;

                        if (listResultData.FirstOrDefault(x => x.Name == d.Name) == null) listResultData.Add(d);
                    }
                    if (isMods)
                    {
                        // Collect eldritch mods before skipping empty-name entries.
                        // Eldritch implicit IDs contain "EldritchImplicit" (e.g., "IncreasedAttackSpeedEldritchImplicitPinnaclePresence1").
                        string? modId = csv.GetField(0);
                        if (modId != null && modId.Contains("EldritchImplicit", StringComparison.Ordinal))
                        {
                            int domain = GetIntField(csv, "Domain");
                            int level = GetIntField(csv, "Level");
                            int[] statMin = new int[6];
                            int[] statMax = new int[6];
                            for (int s = 1; s <= 6; s++)
                            {
                                statMin[s - 1] = GetIntField(csv, $"Stat{s}Min");
                                statMax[s - 1] = GetIntField(csv, $"Stat{s}Max");
                            }
                            int statCount = 6;
                            while (statCount > 0 && statMin[statCount - 1] == 0 && statMax[statCount - 1] == 0)
                                statCount--;
                            if (statCount > 0)
                            {
                                eldritchEntries.Add((modId, domain, level, statMin[..statCount], statMax[..statCount]));
                            }
                            continue; // Don't process as regular mod
                        }

                        if (csv.GetField(9)?.Length == 0)
                        {
                            continue;
                        }

                        BaseResultData d = new()
                        {
                            Id = csv.GetField(0),
                            InheritsFrom = Strings.Parser.ModsInherits,
                            Name = ParseMultipleName(csv.GetField(9))
                        };
                        
                        bool checkId = false;
                        foreach (var id in Strings.Parser.IdModsUnwanted)
                        {
                            if (d.Id?.IndexOf(id, StringComparison.Ordinal) == 0)
                            {
                                checkId = true;
                                break;
                            }
                        }
                        if (checkId)
                        {
                            continue;
                        }

                        if (ModsEn is not null)
                        {
                            var resultDat = ModsEn.Result?[0].Data?.FirstOrDefault(x => x.Id == d.Id);
                            if (resultDat is null)
                            {
                                continue;
                            }
                            d.NameEn = resultDat.Name;
                        }
                        else
                        {
                            d.NameEn = d.Name;
                        }

                        if (listResultData.FirstOrDefault(x => x.Name == d.Name) == null) listResultData.Add(d);

                        // Collect tier range data from stat columns
                        CollectTierEntry(csv, d.Id, csv.GetField(9)?.Trim(), tierRawEntries);
                    }
                    if (isMonsters)
                    {
                        BaseResultData d = new()
                        {
                            Id = csv.GetField(0)?.Replace(Strings.Parser.MetaMonster.Key, Strings.Parser.MetaMonster.Value),
                            Name = csv.GetField(32),
                            InheritsFrom = csv.GetField(8)?.Replace(Strings.Parser.MetaMonster.Key, Strings.Parser.MetaMonster.Value)
                        };

                        if (MonstersEn is not null)
                        {
                            var resultDat = MonstersEn.Result?[0].Data?.FirstOrDefault(x => x.Id == d.Id);
                            if (resultDat is null)
                            {
                                continue;
                            }
                            d.NameEn = resultDat.Name;
                        }
                        else
                        {
                            d.NameEn = d.Name;
                        }
                        if (listResultData.FirstOrDefault(x => x.Name == d.Name) == null) listResultData.Add(d);
                    }
                    if (isWords)
                    {
                        WordResultData d = new()
                        {
                            NameEn = csv.GetField(1)?.Trim(),
                            Name = ParseMultipleName(csv.GetField(5))
                        };

                        if (listWordResultData.FirstOrDefault(x => x.Name == d.Name) == null) listWordResultData.Add(d);
                    }
                    if (isGems)
                    {
                        GemResultData d = new()
                        {
                            Id = csv.GetField(0)?.Trim(),
                            Name = csv.GetField(1)?.Trim(),
                            Type = string.Empty,
                            Disc = string.Empty
                        };

                        if (d.Id is null || d.Name!.Length == 0 || d.Name!.Contains(Strings.Parser.NameBaseUnwanted, StringComparison.Ordinal))
                        {
                            continue;
                        }

                        if (GemsEn is not null)
                        {
                            var resultDat = GemsEn.Result?[0].Data?.FirstOrDefault(x => x.Id == d.Id);
                            if (resultDat is null)
                            {
                                continue;
                            }
                            d.NameEn = resultDat.Name;
                            d.TypeEn = resultDat.Type;
                        }
                        else
                        {
                            d.NameEn = d.Name;
                            d.TypeEn = d.Type;  
                        }

                        string delimiter = "Alt";
                        d.Disc = d.Id[d.Id.LastIndexOf(delimiter)..].ToLowerInvariant().Insert(delimiter.Length, "_");
                        var shortId = d.Id[..(d.Id.LastIndexOf(delimiter))];
                        if (shortId?.Length > 0)
                        {
                            var resultDat = BasesOrigin?.Result?[0].Data?.FirstOrDefault(x => x.Id.EndsWith(shortId));
                            d.Type = resultDat?.Name;
                        }
                        if (d.Type is null)
                        {
                            var sb = new StringBuilder(d.Id);
                            sb.Replace("AltX", string.Empty).Replace("AltY", string.Empty);
                            var indexes = sb.ToString().Select((chr, index) => (chr, index))
                                .Where(tuple => Char.IsUpper(tuple.chr))
                                .Select(tuple => tuple.index);
                            int cpt = 0;
                            foreach (var idx in indexes)
                            {
                                if (idx is 0)
                                {
                                    continue;
                                }
                                sb.Insert(idx + cpt, " ");
                                cpt++;
                            }
                            d.Type = sb.ToString();
                        }
                        if (listGemResultData.FirstOrDefault(x => x.Name == d.Name) == null) listGemResultData.Add(d);
                    }
                }
                // END OF PARSING

                // Generate tier range data file alongside ModsTwo.json
                ModTierData tierData = null;
                EldritchTierData eldritchData = null;

                if (isMods && tierRawEntries.Count > 0)
                {
                    tierData = BuildModTierData(tierRawEntries);
                    string tierFileName = game.Names[game.Mods].Replace("Mods", "ModTiers");
                    string tierPath = jsonPath + tierFileName;
                    using (StreamWriter writer = new(tierPath, false, Encoding.UTF8))
                    {
                        writer.Write(Json.Serialize<ModTierData>(tierData));
                    }
                }

                // Generate eldritch tier data file
                if (isMods && eldritchEntries.Count > 0)
                {
                    eldritchData = BuildEldritchTierData(eldritchEntries);
                    string eldritchFileName = game.Names[game.Mods].Replace("Mods", "EldritchTiers");
                    string eldritchPath = jsonPath + eldritchFileName;
                    using (StreamWriter writer = new(eldritchPath, false, Encoding.UTF8))
                    {
                        writer.Write(Json.Serialize<EldritchTierData>(eldritchData));
                    }
                }

                // Validate tier data and write validation report
                if (isMods && (tierData != null || eldritchData != null))
                {
                    var validationReport = TierValidation.Validate(
                        tierData, eldritchData, GameExeVersion, GeneratedAt);

                    string reportFileName = game.Names[game.Mods].Replace("Mods", "ModTierValidation");
                    string reportPath = jsonPath + reportFileName;
                    using (StreamWriter writer = new(reportPath, false, Encoding.UTF8))
                    {
                        writer.Write(Json.Serialize<TierValidationReport>(validationReport));
                    }

                    TierValidation.PrintSummary(validationReport);
                }

                if (listWordResultData.Count > 0)
                {
                    return WriteJson(game, datName, jsonPath, listWordResultData);
                }
                if (listGemResultData.Count > 0)
                {
                    return WriteJson(game, datName, jsonPath, listGemResultData);
                }
                return WriteJson(game, datName, jsonPath, listResultData);
            }
            catch (Exception)
            {
                throw;
                //string mess = e.Message;
            }
        }

        internal static string? ParseMultipleName(string? str) // Grammatical Rules
        {
            if (str!.StartsWith(Strings.Parser.NameRules[0].Key, StringComparison.Ordinal))
            {
                StringBuilder sb = new(str);
                foreach (var kvp in Strings.Parser.NameRules)
                {
                    sb.Replace(kvp.Key, kvp.Value);
                }
                var tmpList = sb.ToString().Split('/', StringSplitOptions.TrimEntries).Distinct();
                return String.Join('/', tmpList);
            }
            return str.Trim();
        }

        internal static string? WriteJson(GameStrings game, string datName, string jsonPath, List<BaseResultData> listResultData)
        {
            string? outputJson = null;

            if (listResultData.Count == 0)
            {
                return null;
            }

            if (datName == game.BaseItemTypes)
            {
                BaseData bases = new()
                {
                    GameVersion = GameExeVersion,
                    GeneratedAt = GeneratedAt,
                    Result = new BaseResult[1]
                };
                bases.Result[0] = new();
                bases.Result[0].Data = listResultData.ToArray();

                BasesOrigin = bases;
                if (BasesEn is null)
                {
                    BasesEn = bases;
                }

                outputJson = jsonPath + game.Names[game.BaseItemTypes];

                using (StreamWriter writer = new(outputJson, false, Encoding.UTF8))
                {
                    writer.Write(Json.Serialize<BaseData>(bases));
                }
            }
            if (datName == game.Mods)
            {
                BaseData mods = new()
                {
                    GameVersion = GameExeVersion,
                    GeneratedAt = GeneratedAt,
                    Result = new BaseResult[1]
                };
                mods.Result[0] = new();
                mods.Result[0].Data = listResultData.ToArray();

                if (ModsEn is null)
                {
                    ModsEn = mods;
                }

                outputJson = jsonPath + game.Names[game.Mods];
                using (StreamWriter writer = new(outputJson, false, Encoding.UTF8))
                {
                    writer.Write(Json.Serialize<BaseData>(mods));
                }
            }
            if (datName == game.MonsterVarieties)
            {
                BaseData monsters = new()
                {
                    GameVersion = GameExeVersion,
                    GeneratedAt = GeneratedAt,
                    Result = new BaseResult[1]
                };
                monsters.Result[0] = new();
                monsters.Result[0].Data = listResultData.ToArray();

                if (MonstersEn is null)
                {
                    MonstersEn = monsters;
                }

                // handle Black Mórrigan duplicates
                var cnt = monsters.Result[0].Data.Where(x => x.Id is "LeagueAzmeri/GullGoliath_").Count()
                    + monsters.Result[0].Data.Where(x => x.Id is "LeagueAzmeri/GullGoliathBestiary_").Count();
                if (cnt is 2)
                {
                    monsters.Result[0].Data = [.. monsters.Result[0].Data.Where(x => x.Id is not "LeagueAzmeri/GullGoliath_")];
                }

                outputJson = jsonPath + game.Names[game.MonsterVarieties];
                using (StreamWriter writer = new(outputJson, false, Encoding.UTF8))
                {
                    writer.Write(Json.Serialize<BaseData>(monsters));
                }
            }
            return outputJson;
        }

        internal static string? WriteJson(GameStrings game, string datName, string jsonPath, List<WordResultData> listWordResultData)
        {
            string? outputJson = null;

            if (datName == game.Words && listWordResultData.Count > 0)
            {
                WordData words = new()
                {
                    GameVersion = GameExeVersion,
                    GeneratedAt = GeneratedAt,
                    Result = new WordResult[1]
                };
                words.Result[0] = new();
                words.Result[0].Data = listWordResultData.ToArray();

                outputJson = jsonPath + game.Names[game.Words];
                using (StreamWriter writer = new(outputJson, false, Encoding.UTF8))
                {
                    writer.Write(Json.Serialize<WordData>(words));
                }
            }
            return outputJson;
        }

        internal static string? WriteJson(GameStrings game, string datName, string jsonPath, List<GemResultData> listGemResultData)
        {
            string? outputJson = null;

            if (datName == game.Gems && listGemResultData.Count > 0)
            {
                GemData gems = new()
                {
                    GameVersion = GameExeVersion,
                    GeneratedAt = GeneratedAt,
                    Result = new GemResult[1]
                };
                gems.Result[0] = new();
                gems.Result[0].Data = listGemResultData.ToArray();

                if (GemsEn is null)
                {
                    GemsEn = gems;
                }

                outputJson = jsonPath + game.Names[game.Gems];
                using (StreamWriter writer = new(outputJson, false, Encoding.UTF8))
                {
                    writer.Write(Json.Serialize<GemData>(gems));
                }
            }
            return outputJson;
        }

        /// <summary>
        /// Reads stat min/max fields from the current CSV row and adds a tier entry.
        /// Uses header-based access so column indices don't need to match between PoE1/PoE2.
        /// </summary>
        private static void CollectTierEntry(
            CsvReader csv,
            string? modId,
            string? modName,
            List<(string Id, string Name, int Level, int[] StatMin, int[] StatMax)> tierEntries)
        {
            if (string.IsNullOrEmpty(modId) || string.IsNullOrEmpty(modName))
                return;

            int level = GetIntField(csv, "Level");

            int[] statMin = new int[6];
            int[] statMax = new int[6];

            for (int s = 1; s <= 6; s++)
            {
                statMin[s - 1] = GetIntField(csv, $"Stat{s}Min");
                statMax[s - 1] = GetIntField(csv, $"Stat{s}Max");
            }

            // Trim trailing zero-value stats
            int statCount = 6;
            while (statCount > 0 && statMin[statCount - 1] == 0 && statMax[statCount - 1] == 0)
                statCount--;

            if (statCount > 0)
            {
                tierEntries.Add((
                    modId,
                    modName,
                    level,
                    statMin[..statCount],
                    statMax[..statCount]
                ));
            }
        }

        /// <summary>
        /// Safely reads an integer field by header name from the CSV reader.
        /// Returns 0 if the field is missing or not a valid integer.
        /// </summary>
        private static int GetIntField(CsvReader csv, string headerName)
        {
            try
            {
                string? val = csv.GetField(headerName);
                if (val is not null && int.TryParse(val, out int result))
                    return result;
            }
            catch
            {
                // Header not found or other CSV error - return default
            }
            return 0;
        }

        /// <summary>
        /// Groups raw mod entries by ID prefix (tiers of the same mod share the same prefix),
        /// computes absolute ranges, and builds a name-keyed lookup dictionary.
        /// </summary>
        private static ModTierData BuildModTierData(
            List<(string Id, string Name, int Level, int[] StatMin, int[] StatMax)> entries)
        {
            // Group by mod ID prefix (strip trailing digits)
            // E.g., "Strength1", "Strength2" → group "Strength"
            var groups = entries
                .GroupBy(e => TrailingDigitsRegex.Replace(e.Id, string.Empty))
                .ToList();

            Dictionary<string, ModTierGroup> modTiers = new(StringComparer.OrdinalIgnoreCase);

            foreach (var group in groups)
            {
                var sortedEntries = group
                    .OrderByDescending(e => e.Level)
                    .ToList();

                if (sortedEntries.Count == 0)
                    continue;

                // Build tier entries with tier numbers (T1 = highest level)
                var tierEntries = sortedEntries
                    .Select((e, idx) => new ModTierEntry
                    {
                        Tier = idx + 1,
                        Name = e.Name,
                        Level = e.Level,
                        StatMin = e.StatMin,
                        StatMax = e.StatMax
                    })
                    .ToArray();

                // Compute absolute min/max across all tiers
                int statCount = tierEntries.Max(t => t.StatMin.Length);
                int[] absMin = new int[statCount];
                int[] absMax = new int[statCount];

                for (int i = 0; i < statCount; i++)
                {
                    var minsAtPos = tierEntries.Where(t => t.StatMin.Length > i).Select(t => t.StatMin[i]);
                    var maxsAtPos = tierEntries.Where(t => t.StatMax.Length > i).Select(t => t.StatMax[i]);
                    absMin[i] = minsAtPos.Any() ? minsAtPos.Min() : 0;
                    absMax[i] = maxsAtPos.Any() ? maxsAtPos.Max() : 0;
                }

                var tierGroup = new ModTierGroup
                {
                    AbsoluteStatMin = absMin,
                    AbsoluteStatMax = absMax,
                    Tiers = tierEntries
                };

                // Map each mod name (lowercase) to this group
                foreach (var tier in tierEntries)
                {
                    if (string.IsNullOrEmpty(tier.Name))
                        continue;

                    string key = tier.Name.ToLowerInvariant();
                    if (!modTiers.ContainsKey(key))
                    {
                        modTiers[key] = tierGroup;
                    }
                }
            }

            return new ModTierData
            {
                GameVersion = GameExeVersion,
                GeneratedAt = GeneratedAt,
                ModTiers = modTiers
            };
        }

        /// <summary>
        /// Groups eldritch mod entries by ID prefix (strip trailing digits),
        /// assigns tier names (Lesser→Perfect) by level order, and builds a lookup dictionary.
        /// </summary>
        private static EldritchTierData BuildEldritchTierData(
            List<(string Id, int Domain, int Level, int[] StatMin, int[] StatMax)> entries)
        {
            string[] tierNames = { "Lesser", "Greater", "Grand", "Exceptional", "Exquisite", "Perfect" };

            // Group by ID prefix (strip trailing digits)
            var groups = entries
                .GroupBy(e => TrailingDigitsRegex.Replace(e.Id, string.Empty))
                .ToList();

            Dictionary<string, EldritchModGroup> result = new();

            foreach (var group in groups)
            {
                // Sort by level ascending: lowest level = Lesser tier
                var sorted = group.OrderBy(e => e.Level).ToList();

                if (sorted.Count == 0) continue;

                var tiers = sorted.Select((e, idx) => new EldritchTierEntry
                {
                    Name = idx < tierNames.Length ? tierNames[idx] : $"Tier{idx + 1}",
                    Level = e.Level,
                    StatMin = e.StatMin,
                    StatMax = e.StatMax
                }).ToArray();

                result[group.Key] = new EldritchModGroup
                {
                    Domain = sorted[0].Domain,
                    Tiers = tiers
                };
            }

            return new EldritchTierData
            {
                GameVersion = GameExeVersion,
                GeneratedAt = GeneratedAt,
                Groups = result
            };
        }
    }
}
