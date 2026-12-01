using Agora.Json;
using LibBundledGGPK3;
using LibDat2;
using System.Diagnostics;
using System.Reflection;
using System.Text;

// Parse command line arguments
bool cliMode = args.Length > 0;
bool isPoe2 = false;
string inputGgpk = string.Empty;
string outputDir = string.Empty;
bool exportCsv = false;
bool exportDat = false;
bool silent = false;
bool isSteamClient = false; // True if using Steam/Epic Bundles2 folder
// LibDat2 table definitions to use instead of the bundled DatDefinitions*.json.
// Agora generates this from the community schema (poe-tool-dev/dat-schema)
// after game patches change the .datc64 layouts.
string? definitionsPath = null;
// Tables the app can't work without: a failure here exits with code 2.
var requiredFailed = new List<string>();

if (cliMode)
{
    // CLI mode - parse arguments
    isPoe2 = HasArg(args, "--poe2");
    inputGgpk = GetArgValue(args, "--ggpk") ?? string.Empty;
    outputDir = GetArgValue(args, "--output") ?? string.Empty;
    silent = HasArg(args, "--silent");
    definitionsPath = GetArgValue(args, "--definitions");

    if (definitionsPath is not null && !File.Exists(definitionsPath))
    {
        Console.Error.WriteLine($"Error: definitions file not found: {definitionsPath}");
        Environment.Exit(1);
    }

    if (string.IsNullOrEmpty(inputGgpk))
    {
        Console.Error.WriteLine("Error: --ggpk argument is required in CLI mode");
        Environment.Exit(1);
    }

    if (!File.Exists(inputGgpk))
    {
        Console.Error.WriteLine($"Error: GGPK/Index file not found: {inputGgpk}");
        Environment.Exit(1);
    }

    // Detect if Steam/Epic client (_.index.bin) vs standalone (Content.ggpk)
    isSteamClient = inputGgpk.EndsWith("_.index.bin", StringComparison.OrdinalIgnoreCase);

    if (string.IsNullOrEmpty(outputDir))
    {
        outputDir = Path.GetFullPath("Data\\");
    }
}

static bool HasArg(string[] args, string name)
{
    return args.Any(a => a.Equals(name, StringComparison.OrdinalIgnoreCase));
}

static string? GetArgValue(string[] args, string name)
{
    for (int i = 0; i < args.Length - 1; i++)
    {
        if (args[i].Equals(name, StringComparison.OrdinalIgnoreCase))
        {
            return args[i + 1];
        }
    }
    return null;
}

try
{
    Assembly a = typeof(Program).Assembly;

    if (!silent)
    {
        Console.WriteLine($"Launching Agora JSON generator v{a.GetName().Version?.ToString()} ..");
        Console.WriteLine();
        try
        {
#pragma warning disable IL2026
            var refAssemblies = a.GetReferencedAssemblies();
#pragma warning restore IL2026
            if (refAssemblies is not null)
            {
                Console.WriteLine("[Dependencies]");
                foreach (AssemblyName an in refAssemblies)
                {
                    if (an.Name is "LibBundledGGPK3" or "CsvHelper" or "Utf8Json")
                    {
                        Console.WriteLine($"Nuget : {an.Name} v{an.Version}");
                    }
                    if (an.Name is "LibDat2")
                    {
                        Console.WriteLine($"Lib   : {an.Name} v{an.Version}");
                    }
                }
                Console.WriteLine();
            }
        }
        catch(Exception)
        {
        }
    }

    // Interactive mode - prompt for settings
    if (!cliMode)
    {
        Console.WriteLine("This program will create small JSON files consumed by Agora.");
        Console.WriteLine();
        Console.Write("Do you want to export POE 2 files ? ");

        if (Console.ReadLine()!.ToLower() is "yes" or "y")
        {
            isPoe2 = true;
        }
    }

    GameStrings game = new(isPoe2);

    if (definitionsPath is not null)
    {
        DatContainer.ReloadDefinitions(definitionsPath);
    }

    // In CLI mode, inputGgpk is already set from args
    if (!cliMode)
    {
        // First check for standalone Content.ggpk
        foreach (var path in game.PathGgpk) // look if we can find without asking.
        {
            if (File.Exists(path))
            {
                inputGgpk = path;
                isSteamClient = false;
                break;
            }
        }

        // If not found, check for Steam Bundles2 folder
        if (inputGgpk.Length is 0)
        {
            foreach (var path in game.PathGgpk)
            {
                // Convert Content.ggpk path to Bundles2/_.index.bin
                var dir = Path.GetDirectoryName(path);
                if (dir is not null)
                {
                    var indexPath = Path.Combine(dir, "Bundles2", "_.index.bin");
                    if (File.Exists(indexPath))
                    {
                        inputGgpk = indexPath;
                        isSteamClient = true;
                        break;
                    }
                }
            }
        }

        if (inputGgpk.Length is 0)
        {
            Console.Write("Please specify a path for 'Content.ggpk' or 'Bundles2/_.index.bin' : ");
            string path = Console.ReadLine()!;
            if (!File.Exists(path))
            {
                Console.WriteLine();
                Console.WriteLine(path + " not found . . . ending program.");
                Console.ReadLine();
                Environment.Exit(0);
            }
            inputGgpk = path;
            isSteamClient = path.EndsWith("_.index.bin", StringComparison.OrdinalIgnoreCase);
        }

        outputDir = Path.GetFullPath("Data\\");
    }

    if (!Directory.Exists(outputDir))
    {
        Directory.CreateDirectory(outputDir);
    }

    // Read game executable version
    game.ReadGameExeVersion(inputGgpk);

    // Set version info for JSON generation
    Util.GameExeVersion = game.GameExeVersion;
    Util.GeneratedAt = DateTime.UtcNow.ToString("o");

    string dataDirectory = "Data\\";

    if (!silent)
    {
        Console.WriteLine();
        Console.WriteLine("[Settings]");
        Console.WriteLine("POE version       : " + game.GetVersion());
        Console.WriteLine("Game exe version  : " + game.GameExeVersion);
        Console.WriteLine("GGPK path         : " + inputGgpk);
        Console.WriteLine("DAT Schemas used  : " + Path.GetFullPath(definitionsPath ?? game.GetDefinition()));
        Console.WriteLine("DAT64 targets     : " + string.Join(" + ", game.Names.Keys));
        Console.WriteLine("Output directory  : " + outputDir);
        Console.WriteLine("Output JSON files : " + string.Join(" + ", game.Names.Values));
        Console.WriteLine();
    }

    // Interactive mode - prompt for export options
    if (!cliMode)
    {
        Console.Write("Do you want to export CSV files aswell ? ");
        if (Console.ReadLine()!.ToLower() is "yes" or "y")
        {
            exportCsv = true;
        }
        Console.Write("Do you want to export DAT files aswell ? ");
        if (Console.ReadLine()!.ToLower() is "yes" or "y")
        {
            exportDat = true;
        }
    }

    Stopwatch watch = new();
    watch.Start();
    int files = 0;

    if (!silent)
    {
        Console.WriteLine();
        Console.WriteLine(isSteamClient ? "Reading Steam bundle index . . ." : "Reading ggpk file . . .");
    }

    BundledGGPK? ggpk = null;
    LibBundle3.Index? index = null;

    var failed = await Task.Run(() => {
        if (isSteamClient)
        {
            // Steam/Epic: Use Index directly with _.index.bin
            index = new LibBundle3.Index(inputGgpk, false);
        }
        else
        {
            // Standalone: Use BundledGGPK with Content.ggpk
            ggpk = new(inputGgpk, false);
            index = ggpk.Index;
        }
        return index.ParsePaths();
    });

    if (index is null)
    {
        Console.WriteLine($"Errors {failed} : Index is null !");
        Console.WriteLine("Ending program . . .");
        return;
    }
    
    List<LibBundle3.Records.FileRecord> lFiles = new();
    foreach (var bundle in index.Bundles.ToArray())
    {
        foreach (var file in bundle.Files)
        {
            if (file.Path is null)
            {
                // Path not decodable: skip just this entry. (This used to `break`,
                // which dropped every later file of the bundle - 18k files in PoE2.)
                continue;
            }
            if (file.Path.StartsWith("data/"))
            {
                lFiles.Add(file);
            }
        }
    }

    // Exact-path lookup. PoE2 keeps its tables under data/balance/ (and
    // data/balance/<language>/); PoE1 under data/ (and data/<language>/).
    var filesByPath = new Dictionary<string, LibBundle3.Records.FileRecord>(StringComparer.OrdinalIgnoreCase);
    foreach (var f in lFiles)
    {
        filesByPath.TryAdd(f.Path, f);
    }
    LibBundle3.Records.FileRecord? FindDat(string relativePath) =>
        filesByPath.TryGetValue("data/balance/" + relativePath, out var r) ? r
        : filesByPath.TryGetValue("data/" + relativePath, out r) ? r
        : null;

    bool tencentGgpk = lFiles.Any(x => x.Path.StartsWith("data/" + Strings.TencentLang[1].Key));
    var langs = tencentGgpk ? Strings.TencentLang : Strings.GlobalLang;

    // English-only: filter to just English
    var englishLang = langs.First(l => l.Key == "english");

    // Pre-process Stats.datc64 to build stat text lookup table for tier data generation.
    // This must happen before Mods processing so StatsKey foreign keys can be resolved.
    // Uses raw binary parsing to avoid DatDefinitions schema dependency issues.
    {
        string statsDat = "stats" + game.GetDatExtension();
        var statsFileRecord = FindDat(statsDat);
        if (statsFileRecord != null)
        {
            FileLib statsFile = new(statsFileRecord, statsDat);
            if (statsFile is LibBundle3.Nodes.IFileNode sfn)
            {
                try
                {
                    var statsData = sfn.Record.Read().ToArray();
                    Util.ParseStatsTableRaw(statsData, isPoe2, silent);
                }
                catch (Exception e)
                {
                    if (!silent) Console.WriteLine($"Warning: Failed to load Stats table: {e.Message}");
                }
            }
        }
        else
        {
            if (!silent) Console.WriteLine("Warning: Stats.datc64 not found - stat tier data will not be generated");
        }
    }

    // Pre-process Tags.datc64 to build tag name lookup for spawn weight resolution.
    // This must happen before Mods processing so SpawnWeight_TagsKeys foreign keys can be resolved.
    {
        string tagsDat = "tags" + game.GetDatExtension();
        var tagsFileRecord = FindDat(tagsDat);
        if (tagsFileRecord != null)
        {
            FileLib tagsFile = new(tagsFileRecord, tagsDat);
            if (tagsFile is LibBundle3.Nodes.IFileNode tfn)
            {
                try
                {
                    var tagsData = tfn.Record.Read().ToArray();
                    Util.ParseTagsTableRaw(tagsData, isPoe2, silent);
                }
                catch (Exception e)
                {
                    if (!silent) Console.WriteLine($"Warning: Failed to load Tags table: {e.Message}");
                }
            }
        }
        else
        {
            if (!silent) Console.WriteLine("Warning: Tags.datc64 not found - spawn weight item class data will not be available");
        }
    }

    if (!silent) Console.WriteLine("Exporting files . . .");
    foreach (var lang in new[] { englishLang })
    {
        if (!silent)
        {
            Console.WriteLine();
            Console.WriteLine("Language selected : " + lang.Key);
        }
        foreach (var datName in game.Names.Keys)
        {
            string dat = datName + game.GetDatExtension();
            string langDir = lang.Key is "english" ? string.Empty : lang.Key + "/";
            string datDir = "data/" + langDir + dat;

            var fileRecord = FindDat(langDir + dat);
            if (fileRecord is null)
            {
                if (datName == game.BaseItemTypes || datName == game.Mods) requiredFailed.Add(datName);
                if (!silent)
                {
                    Console.WriteLine("Not found in GGPK: " + datDir + " (also tried data/balance/)");
                    Console.WriteLine("Skipping file . . .");
                    Console.WriteLine();
                }
                continue;
            }
            FileLib file = new(fileRecord, dat);

            // Output directly to outputDir (flat structure, no Lang subfolder)
            string jsonPath = outputDir.EndsWith(Path.DirectorySeparatorChar)
                ? outputDir
                : outputDir + Path.DirectorySeparatorChar;
            if (!Directory.Exists(jsonPath))
            {
                Directory.CreateDirectory(jsonPath);
            }

            if (exportDat)
            {
                string datPath = outputDir + "dat64\\";
                if (!Directory.Exists(datPath))
                {
                    Directory.CreateDirectory(datPath);
                }
                datPath += lang.Value + "\\";
                if (!Directory.Exists(datPath))
                {
                    Directory.CreateDirectory(datPath);
                }

                var filePath = datPath + dat;

                LibBundle3.Index.Extract(file, datPath);
                if (!silent) Console.WriteLine("DAT64 created : " + filePath.Replace(outputDir, string.Empty));

                files++;
            }

            if (file is LibBundle3.Nodes.IFileNode fn)
            {
                var data = fn.Record.Read().ToArray();
                DatContainer dc;

                try // to handle DatDefinitions errors
                {
                    dc = new DatContainer(fileData: data, fileName: dat, poe2: isPoe2);
                }
                catch (Exception e)
                {
                    Console.WriteLine($"[{e.Source} error] {e.Message}");
                    if (datName == game.BaseItemTypes || datName == game.Mods) requiredFailed.Add(datName);
                    continue;
                }

                
                StringBuilder sbCsv = new(dc.ToCsv());
                if (datName == game.Mods) // bugfixes
                {
                    if (lang.Key is "Japanese")
                    {
                        sbCsv.Replace("\r\n?????", "?????");
                    }
                    if (lang.Key is "Spanish")
                    {
                        sbCsv.Replace("da�o de fuego de Golpe infernal 1\r\n", "da�o de fuego de Golpe infernal 1");
                    }
                }
                sbCsv.Replace("\r", string.Empty);

                if (exportCsv)
                {
                    string csvPath = outputDir + "csv\\";
                    if (!Directory.Exists(csvPath))
                    {
                        Directory.CreateDirectory(csvPath);
                    }
                    csvPath += lang.Value + "\\";
                    if (!Directory.Exists(csvPath))
                    {
                        Directory.CreateDirectory(csvPath);
                    }

                    var csvFilePath = csvPath + datName + ".csv";
                    File.WriteAllText(csvFilePath, sbCsv.ToString());
                    if (!silent) Console.WriteLine("CSV created   : " + dataDirectory + csvFilePath.Replace(outputDir, string.Empty));
                    files++;
                }

                var jsonFilePath = Util.CreateJson(game, sbCsv.ToString(), datName, jsonPath, lang.Key);
                if (jsonFilePath?.Length > 0)
                {
                    if (!silent) Console.WriteLine("JSON created  : " + dataDirectory + jsonFilePath.Replace(outputDir, string.Empty));
                    files++;
                }
                else if (datName == game.BaseItemTypes || datName == game.Mods)
                {
                    requiredFailed.Add(datName);
                }
            }
            GC.Collect();
        }
    }
    ggpk?.Dispose();
    index?.Dispose();
    watch.Stop();
    var ts = watch.Elapsed;

    if (!silent)
    {
        Console.WriteLine();
        Console.WriteLine("Export Done !");
        Console.WriteLine("Total files created : " + files);
        Console.WriteLine($"Execution time : {ts.Minutes}m {ts.Seconds}s");
    }

    // Exit code for CLI mode: 2 = a table the app needs could not be read
    // (game patch changed the .dat layout -> definitions out of date).
    // Agora treats this as a failed update instead of keeping stale data.
    if (requiredFailed.Count > 0)
    {
        Console.Error.WriteLine("Error: could not read required tables: " + string.Join(", ", requiredFailed));
    }
    if (cliMode)
    {
        Environment.Exit(requiredFailed.Count > 0 ? 2 : 0);
    }
}
catch(Exception e)
{
    Console.WriteLine();
    Console.WriteLine("Error encountered !");
    Console.WriteLine();
    Console.Error.WriteLine(e);

    // Exit with error code for CLI mode
    if (cliMode)
    {
        Environment.Exit(1);
    }
}
finally
{
    // Only wait for key press in interactive mode
    if (!cliMode)
    {
        Console.WriteLine("Press a key to exit Agora JSON generator . . .");
        Console.ReadKey();
    }
}




