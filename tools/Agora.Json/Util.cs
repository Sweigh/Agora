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
        /// Stats lookup table: row index → stat text description (e.g., "+{0} to maximum Life").
        /// Built from Stats.datc64 before processing Mods.
        /// </summary>
        internal static List<string> StatsTextByRow { get; set; } = new();

        /// <summary>
        /// Tags lookup table: row index → tag name (e.g., "ring", "default", "body_armour").
        /// Built from Tags.datc64 before processing Mods for spawn weight resolution.
        /// </summary>
        internal static List<string> TagNameByRow { get; set; } = new();

        /// <summary>
        /// Number of stats loaded in the lookup table.
        /// </summary>
        internal static int StatsLookupCount => StatsTextByRow.Count;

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
                List<(string Id, int Level, int[] StatMin, int[] StatMax, string?[] StatTexts, HashSet<string>? AvailableOn, int GenerationType)> statTierEntries = new();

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

                        // Only collect tier data for mods with non-zero spawn weights (skip legacy/unobtainable)
                        if (HasNonZeroSpawnWeight(csv))
                        {
                            // Compute item class availability from spawn weights
                            HashSet<string>? availableOn = null;
                            if (TagNameByRow.Count > 0)
                            {
                                var spawnWeights = GetSpawnWeightTags(csv);
                                if (spawnWeights.Count > 0)
                                {
                                    availableOn = EvaluateItemClassAvailability(spawnWeights);
                                }

                            }

                            CollectTierEntry(csv, d.Id, csv.GetField(9)?.Trim(), tierRawEntries, statTierEntries, availableOn);
                        }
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

                // Generate stat-keyed tier data for stash item analysis
                if (isMods && statTierEntries.Count > 0)
                {
                    var statTierData = BuildStatTierData(statTierEntries);
                    string statTierFileName = game.Names[game.Mods].Replace("Mods", "StatTiers");
                    string statTierPath = jsonPath + statTierFileName;
                    using (StreamWriter writer = new(statTierPath, false, Encoding.UTF8))
                    {
                        writer.Write(Json.Serialize<StatTierData>(statTierData));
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
        /// Loads the Stats table from CSV data to build a row index → stat text lookup.
        /// Must be called before processing Mods so that StatsKey foreign keys can be resolved.
        /// </summary>
        internal static void LoadStatsLookup(string csvData)
        {
            StatsTextByRow.Clear();
            var config = new CsvConfiguration(CultureInfo.InvariantCulture) { HasHeaderRecord = true };
            var reader = new StringReader(csvData);
            var csv = new CsvReader(reader, config);

            string[]? header = null;
            while (csv.Read())
            {
                if (header is null)
                {
                    csv.ReadHeader();
                    header = csv.HeaderRecord;
                    continue;
                }

                string? text = null;
                try { text = csv.GetField("Text"); } catch { }

                StatsTextByRow.Add(text ?? string.Empty);
            }
        }

        /// <summary>
        /// Parse Stats.datc64 raw binary data to extract string fields for each row.
        /// Uses raw binary parsing to avoid DatDefinitions schema dependency.
        /// datc64 format: [4-byte row count] [rows...] [8-byte 0xBB separator] [variable data]
        /// Populates StatsTextByRow with the Id field (offset 0) for foreign key resolution.
        /// Note: The Stats table's Text column is mostly empty in PoE1 (stat descriptions
        /// are in separate files), so we use Id as the lookup key instead.
        /// </summary>
        internal static void ParseStatsTableRaw(byte[] data, bool isPoe2, bool silent)
        {
            if (data.Length < 12)
            {
                if (!silent) Console.WriteLine("Warning: Stats data too small");
                return;
            }

            uint rowCount = BitConverter.ToUInt32(data, 0);
            if (rowCount == 0 || rowCount > 100000)
            {
                if (!silent) Console.WriteLine($"Warning: Stats row count looks invalid: {rowCount}");
                return;
            }

            // Find the 0xBBBBBBBBBBBBBBBB separator to determine record size
            int sepOffset = -1;
            for (int i = 4; i <= data.Length - 8; i++)
            {
                bool match = true;
                for (int j = 0; j < 8; j++)
                {
                    if (data[i + j] != 0xBB) { match = false; break; }
                }
                if (match) { sepOffset = i; break; }
            }

            if (sepOffset < 0)
            {
                if (!silent) Console.WriteLine("Warning: Stats data separator not found");
                return;
            }

            int fixedDataSize = sepOffset - 4;
            int recordSize = (int)(fixedDataSize / rowCount);
            // Variable data starts at the separator position (string offsets are relative to it)
            int varDataStart = sepOffset;

            if (!silent) Console.WriteLine($"Stats table: {rowCount} rows, record size {recordSize} bytes");

            // Read the Id field at offset 0 (first 8-byte string pointer in each record)
            const int textFieldOffset = 0; // Id field is at the start of the record

            if (recordSize < textFieldOffset + 8)
            {
                if (!silent) Console.WriteLine($"Warning: Stats record too small ({recordSize}) for Id at offset {textFieldOffset}");
                return;
            }

            StatsTextByRow.Clear();
            int successCount = 0;

            for (uint row = 0; row < rowCount; row++)
            {
                int rowStart = 4 + (int)row * recordSize;
                long textOffset = BitConverter.ToInt64(data, rowStart + textFieldOffset);

                string text = string.Empty;
                if (textOffset >= 0)
                {
                    long absPos = varDataStart + textOffset;
                    if (absPos >= varDataStart && absPos < data.Length - 1)
                    {
                        // Read null-terminated UTF-16LE string
                        var sb = new StringBuilder();
                        for (long p = absPos; p < data.Length - 1; p += 2)
                        {
                            char c = (char)(data[p] | (data[p + 1] << 8));
                            if (c == '\0') break;
                            sb.Append(c);
                        }
                        text = sb.ToString();
                        if (text.Length > 0) successCount++;
                    }
                }
                StatsTextByRow.Add(text);
            }

            if (!silent) Console.WriteLine($"Stats lookup loaded: {StatsTextByRow.Count} entries ({successCount} with text)");
        }

        /// <summary>
        /// Parses Tags.datc64 raw binary data to build a tag name lookup table.
        /// Same binary format as Stats: [4-byte row count] [rows...] [8-byte 0xBB separator] [variable data].
        /// Populates TagNameByRow with the Id field (offset 0) for spawn weight foreign key resolution.
        /// </summary>
        internal static void ParseTagsTableRaw(byte[] data, bool isPoe2, bool silent)
        {
            if (data.Length < 12)
            {
                if (!silent) Console.WriteLine("Warning: Tags data too small");
                return;
            }

            uint rowCount = BitConverter.ToUInt32(data, 0);
            if (rowCount == 0 || rowCount > 100000)
            {
                if (!silent) Console.WriteLine($"Warning: Tags row count looks invalid: {rowCount}");
                return;
            }

            // Find the 0xBBBBBBBBBBBBBBBB separator to determine record size
            int sepOffset = -1;
            for (int i = 4; i <= data.Length - 8; i++)
            {
                bool match = true;
                for (int j = 0; j < 8; j++)
                {
                    if (data[i + j] != 0xBB) { match = false; break; }
                }
                if (match) { sepOffset = i; break; }
            }

            if (sepOffset < 0)
            {
                if (!silent) Console.WriteLine("Warning: Tags data separator not found");
                return;
            }

            int fixedDataSize = sepOffset - 4;
            int recordSize = (int)(fixedDataSize / rowCount);
            int varDataStart = sepOffset;

            if (!silent) Console.WriteLine($"Tags table: {rowCount} rows, record size {recordSize} bytes");

            const int textFieldOffset = 0; // Id field is at the start of the record

            if (recordSize < textFieldOffset + 8)
            {
                if (!silent) Console.WriteLine($"Warning: Tags record too small ({recordSize}) for Id at offset {textFieldOffset}");
                return;
            }

            TagNameByRow.Clear();
            int successCount = 0;

            for (uint row = 0; row < rowCount; row++)
            {
                int rowStart = 4 + (int)row * recordSize;
                long textOffset = BitConverter.ToInt64(data, rowStart + textFieldOffset);

                string text = string.Empty;
                if (textOffset >= 0)
                {
                    long absPos = varDataStart + textOffset;
                    if (absPos >= varDataStart && absPos < data.Length - 1)
                    {
                        var sb = new StringBuilder();
                        for (long p = absPos; p < data.Length - 1; p += 2)
                        {
                            char c = (char)(data[p] | (data[p + 1] << 8));
                            if (c == '\0') break;
                            sb.Append(c);
                        }
                        text = sb.ToString();
                        if (text.Length > 0) successCount++;
                    }
                }
                TagNameByRow.Add(text);
            }

            if (!silent) Console.WriteLine($"Tags lookup loaded: {TagNameByRow.Count} entries ({successCount} with text)");
        }

        /// <summary>
        /// Normalizes a stat text template from the Stats table for use as a lookup key.
        /// Replaces {0}, {1}, etc. with # to match the format used by FiltersTwo.json.
        /// </summary>
        private static string NormalizeStatText(string text)
        {
            // Replace {0}, {1}, {2}, etc. with #
            return Regex.Replace(text, @"\{\d+\}", "#");
        }

        /// <summary>
        /// Resolves a StatsKey foreignrow CSV value to a stat text pattern.
        /// Foreign keys are exported as row indices by LibDat2.
        /// </summary>
        private static string? ResolveStatText(CsvReader csv, string columnName)
        {
            try
            {
                string? val = csv.GetField(columnName);
                if (string.IsNullOrEmpty(val)) return null;

                int rowIndex = -1;

                // Try parsing as plain row index first
                if (int.TryParse(val, out rowIndex))
                {
                    // Plain integer format
                }
                // Try parsing foreign key format: "<row_index, secondary_value>"
                else if (val.StartsWith('<') && val.Contains(','))
                {
                    var inner = val.TrimStart('<').Split(',')[0].Trim();
                    if (!int.TryParse(inner, out rowIndex))
                        rowIndex = -1;
                }

                if (rowIndex >= 0 && rowIndex < StatsTextByRow.Count)
                {
                    string text = StatsTextByRow[rowIndex];
                    return string.IsNullOrEmpty(text) ? null : NormalizeStatText(text);
                }
            }
            catch { }
            return null;
        }

        /// <summary>
        /// Reads stat min/max fields from the current CSV row and adds a tier entry.
        /// Also captures StatsKey references for stat-text-based tier lookup.
        /// Uses header-based access so column indices don't need to match between PoE1/PoE2.
        /// </summary>
        private static void CollectTierEntry(
            CsvReader csv,
            string? modId,
            string? modName,
            List<(string Id, string Name, int Level, int[] StatMin, int[] StatMax)> tierEntries,
            List<(string Id, int Level, int[] StatMin, int[] StatMax, string?[] StatTexts, HashSet<string>? AvailableOn, int GenerationType)>? statTierEntries = null,
            HashSet<string>? availableOn = null)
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

                // Also collect stat text patterns for stat-keyed tier data
                if (statTierEntries != null && StatsTextByRow.Count > 0)
                {
                    string?[] statTexts = new string?[statCount];
                    // StatsKey columns: StatsKey1 through StatsKey6 (but StatsKey5/6 may be at different positions)
                    string[] keyColumns = { "StatsKey1", "StatsKey2", "StatsKey3", "StatsKey4", "StatsKey5", "StatsKey6" };
                    for (int s = 0; s < statCount && s < keyColumns.Length; s++)
                    {
                        statTexts[s] = ResolveStatText(csv, keyColumns[s]);
                    }

                    // Only add if at least one stat text was resolved
                    if (statTexts.Any(t => t != null))
                    {
                        statTierEntries.Add((
                            modId,
                            level,
                            statMin[..statCount],
                            statMax[..statCount],
                            statTexts,
                            availableOn,
                            // mods.dat GenerationType (ModGenerationType, 1-based): 1 = prefix, 2 = suffix
                            GetIntField(csv, "GenerationType")
                        ));
                    }
                }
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
        /// Checks if the current mod row has any non-zero spawn weight value.
        /// Mods with all spawn weights = 0 (or empty/missing) are legacy/unobtainable.
        /// LibDat2 array format: "[0U, 1000U, 500U]" (u32) or "[0, 1000, 500]" (i32).
        /// </summary>
        private static bool HasNonZeroSpawnWeight(CsvReader csv)
        {
            try
            {
                string? val = csv.GetField("SpawnWeight_Values");
                if (string.IsNullOrEmpty(val) || val == "[]" || val == "{null}")
                    return false;

                // Strip brackets and split by comma
                string inner = val.TrimStart('[').TrimEnd(']');
                if (string.IsNullOrWhiteSpace(inner))
                    return false;

                foreach (var part in inner.Split(','))
                {
                    // Strip whitespace and type suffixes (U, L, UL)
                    string trimmed = part.Trim().TrimEnd('U', 'L', 'u', 'l');
                    if (long.TryParse(trimmed, out long weight) && weight > 0)
                        return true;
                }
            }
            catch
            {
                // If SpawnWeight_Values header not found or parse error,
                // assume mod is valid (don't filter what we can't check)
                return true;
            }
            return false;
        }

        /// <summary>
        /// Maps each item class to all PoE tags that represent it.
        /// An item class matches if ANY of its tags appear in spawn weights with weight > 0.
        /// PoE uses both generic and attribute-specific tags for armour (str_armour, dex_armour, etc.)
        /// </summary>
        private static readonly Dictionary<string, string[]> ItemClassTagSets = new()
        {
            // Accessories
            ["ring"] = new[] { "ring" },
            ["amulet"] = new[] { "amulet" },
            ["belt"] = new[] { "belt" },
            // Armour — includes attribute-specific sub-tags and generic "armour" tag
            ["body_armour"] = new[] { "body_armour", "str_armour", "dex_armour", "int_armour",
                "str_dex_armour", "str_int_armour", "dex_int_armour", "str_dex_int_armour", "armour" },
            ["helmet"] = new[] { "helmet", "armour" },
            ["gloves"] = new[] { "gloves", "armour" },
            ["boots"] = new[] { "boots", "armour" },
            ["shield"] = new[] { "shield", "str_shield", "dex_shield", "str_dex_shield",
                "str_int_shield", "dex_int_shield", "armour" },
            ["quiver"] = new[] { "quiver" },
            // Weapons — each includes generic "weapon" and handedness tags
            ["bow"] = new[] { "bow", "weapon", "two_hand_weapon", "ranged" },
            ["claw"] = new[] { "claw", "weapon", "one_hand_weapon" },
            ["dagger"] = new[] { "dagger", "weapon", "one_hand_weapon" },
            ["sword"] = new[] { "sword", "rapier", "weapon", "one_hand_weapon", "two_hand_weapon" },
            ["axe"] = new[] { "axe", "weapon", "one_hand_weapon", "two_hand_weapon" },
            ["mace"] = new[] { "mace", "weapon", "one_hand_weapon", "two_hand_weapon" },
            ["staff"] = new[] { "staff", "weapon", "two_hand_weapon", "attack_staff" },
            ["wand"] = new[] { "wand", "weapon", "one_hand_weapon", "ranged" },
            ["sceptre"] = new[] { "sceptre", "weapon", "one_hand_weapon" },
            // Jewels
            ["jewel"] = new[] { "jewel" },
            // PoE2 item types
            ["focus"] = new[] { "focus" },
            ["charm"] = new[] { "charm" },
            ["tincture"] = new[] { "tincture" },
            ["crossbow"] = new[] { "crossbow", "weapon", "ranged" },
        };

        /// <summary>
        /// Reads SpawnWeight_TagsKeys and SpawnWeight_Values from the current CSV row.
        /// Returns ordered list of (tag_name, weight) pairs.
        /// SpawnWeight_TagsKeys format: "[&lt;row_idx, 0&gt;, &lt;row_idx, 0&gt;, ...]"
        /// SpawnWeight_Values format: "[1000U, 0U, 500U]" or "[1000, 0, 500]"
        /// </summary>
        private static List<(string tag, long weight)> GetSpawnWeightTags(CsvReader csv)
        {
            var result = new List<(string tag, long weight)>();
            if (TagNameByRow.Count == 0) return result;

            try
            {
                string? tagsVal = csv.GetField("SpawnWeight_TagsKeys");
                string? weightsVal = csv.GetField("SpawnWeight_Values");

                if (string.IsNullOrEmpty(tagsVal) || string.IsNullOrEmpty(weightsVal))
                    return result;
                if (tagsVal == "[]" || tagsVal == "{null}" || weightsVal == "[]" || weightsVal == "{null}")
                    return result;

                // Parse tag foreign keys: "[<row_idx, 0>, <row_idx, 0>, ...]"
                var tagIndices = new List<int>();
                string tagsInner = tagsVal.TrimStart('[').TrimEnd(']');
                if (!string.IsNullOrWhiteSpace(tagsInner))
                {
                    // Split by ">, <" pattern to get individual foreign key entries
                    var entries = tagsInner.Split(new[] { ">," }, StringSplitOptions.RemoveEmptyEntries);
                    foreach (var entry in entries)
                    {
                        string cleaned = entry.Trim().TrimStart('<').TrimEnd('>').Trim();
                        // Take the first number (row index) before the comma
                        string indexStr = cleaned.Split(',')[0].Trim();
                        if (int.TryParse(indexStr, out int idx))
                        {
                            tagIndices.Add(idx);
                        }
                    }
                }

                // Parse weight values: "[1000U, 0U, 500U]" or "[1000, 0, 500]"
                var weights = new List<long>();
                string weightsInner = weightsVal.TrimStart('[').TrimEnd(']');
                if (!string.IsNullOrWhiteSpace(weightsInner))
                {
                    foreach (var part in weightsInner.Split(','))
                    {
                        string trimmed = part.Trim().TrimEnd('U', 'L', 'u', 'l');
                        if (long.TryParse(trimmed, out long w))
                        {
                            weights.Add(w);
                        }
                    }
                }

                // Pair them up (must have same count)
                int count = Math.Min(tagIndices.Count, weights.Count);
                for (int i = 0; i < count; i++)
                {
                    int tagIdx = tagIndices[i];
                    string tagName = (tagIdx >= 0 && tagIdx < TagNameByRow.Count) ? TagNameByRow[tagIdx] : "";
                    result.Add((tagName, weights[i]));
                }

            }
            catch
            {
                // Return whatever we have so far
            }

            return result;
        }

        /// <summary>
        /// For a set of spawn weight (tag, weight) pairs, determines which item classes
        /// this mod tier can appear on. Uses PoE's spawn weight evaluation:
        /// each item class is tested against its set of possible tags plus "default".
        /// The mod's spawn weights are iterated in order — last matching tag's weight wins.
        /// If final weight > 0, the item class is included in the result set.
        /// </summary>
        private static HashSet<string> EvaluateItemClassAvailability(
            List<(string tag, long weight)> spawnWeights)
        {
            var result = new HashSet<string>();

            foreach (var (itemClass, classTags) in ItemClassTagSets)
            {
                // Item's effective tags: all class-specific tags plus "default"
                var specificTags = new HashSet<string>(classTags, StringComparer.OrdinalIgnoreCase);

                // Evaluate spawn weights: specific tag match takes priority over "default".
                // If a specific class tag matches, use that weight. Otherwise fall back to "default" weight.
                long? specificWeight = null;
                long? defaultWeight = null;

                foreach (var (tag, weight) in spawnWeights)
                {
                    if (string.Equals(tag, "default", StringComparison.OrdinalIgnoreCase))
                    {
                        defaultWeight = weight;
                    }
                    else if (specificTags.Contains(tag))
                    {
                        // Use the last specific match (same as PoE: more specific tag overrides)
                        specificWeight = weight;
                    }
                }

                // Specific match takes priority; fall back to default if no specific match
                long finalWeight = specificWeight ?? defaultWeight ?? 0;

                if (finalWeight > 0)
                {
                    result.Add(itemClass);
                }
            }

            return result;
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

        /// <summary>
        /// Groups mod entries by stat text pattern and builds tier ranges for each stat.
        /// This enables tier detection from stash API items which only have mod text (no affix names).
        /// Key: normalized stat text pattern (e.g., "+# to maximum Life")
        /// Value: array of mod families with their tier ranges at the corresponding stat position.
        /// </summary>
        private static StatTierData BuildStatTierData(
            List<(string Id, int Level, int[] StatMin, int[] StatMax, string?[] StatTexts, HashSet<string>? AvailableOn, int GenerationType)> entries)
        {
            // Group by mod ID prefix (same grouping as BuildModTierData)
            var groups = entries
                .GroupBy(e => TrailingDigitsRegex.Replace(e.Id, string.Empty))
                .ToList();

            // stat_text_pattern → list of (mod_group, stat_position, tiers)
            var statTiers = new Dictionary<string, List<StatTierFamily>>(StringComparer.OrdinalIgnoreCase);

            foreach (var group in groups)
            {
                var sortedEntries = group
                    .OrderByDescending(e => e.Level)
                    .ToList();

                if (sortedEntries.Count == 0)
                    continue;

                string modGroup = group.Key;

                // For each stat position, collect the stat text and build tier entries
                int maxStats = sortedEntries.Max(e => e.StatTexts.Length);
                for (int statPos = 0; statPos < maxStats; statPos++)
                {
                    // Find the stat text for this position (use the first non-null entry)
                    string? statText = null;
                    foreach (var entry in sortedEntries)
                    {
                        if (statPos < entry.StatTexts.Length && entry.StatTexts[statPos] != null)
                        {
                            statText = entry.StatTexts[statPos];
                            break;
                        }
                    }

                    if (string.IsNullOrEmpty(statText))
                        continue;

                    // Build tier entries for this stat position, including available_on data
                    int tierIdx = 0;
                    var tierEntryList = new List<StatTierEntry>();
                    foreach (var e in sortedEntries)
                    {
                        if (statPos >= e.StatMin.Length)
                            continue;

                        tierIdx++;
                        var tierEntry = new StatTierEntry
                        {
                            Tier = tierIdx,
                            Level = e.Level,
                            Min = e.StatMin[statPos],
                            Max = e.StatMax[statPos],
                            AvailableOn = e.AvailableOn?.Count > 0 ? e.AvailableOn.OrderBy(t => t).ToArray() : Array.Empty<string>()
                        };
                        tierEntryList.Add(tierEntry);
                    }

                    if (tierEntryList.Count == 0)
                        continue;

                    // The family's side when every tier agrees (a prefix or suffix ladder);
                    // null for other generation types or a mixed group
                    var generations = sortedEntries.Where(e => statPos < e.StatMin.Length).Select(e => e.GenerationType).Distinct().ToList();
                    string? affix = generations.Count == 1
                        ? generations[0] switch { 1 => "prefix", 2 => "suffix", _ => null }
                        : null;

                    var family = new StatTierFamily
                    {
                        ModGroup = modGroup,
                        StatPosition = statPos,
                        Affix = affix,
                        Tiers = tierEntryList.ToArray()
                    };

                    if (!statTiers.TryGetValue(statText, out var familyList))
                    {
                        familyList = new List<StatTierFamily>();
                        statTiers[statText] = familyList;
                    }
                    familyList.Add(family);
                }
            }

            // Convert lists to arrays for serialization
            var result = new Dictionary<string, StatTierFamily[]>(StringComparer.OrdinalIgnoreCase);
            foreach (var kvp in statTiers)
            {
                result[kvp.Key] = kvp.Value.ToArray();
            }

            return new StatTierData
            {
                GameVersion = GameExeVersion,
                GeneratedAt = GeneratedAt,
                StatTiers = result
            };
        }
    }
}
