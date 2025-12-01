using System.Diagnostics;

namespace Agora.Json;

/// <summary>
/// Class containing strings related to PoE 1 or 2.
/// </summary>
internal sealed class GameStrings
{
    private static bool _isPoe2;

    /// <summary>
    /// The game version read from the executable.
    /// </summary>
    internal string GameExeVersion { get; private set; } = "unknown";

    internal string BaseItemTypes { get; } = "baseitemtypes";
    internal string Mods { get; } = "mods";
    internal string MonsterVarieties { get; } = "monstervarieties";
    internal string Words { get; } = "words";
    internal string Gems { get; } = "gemeffects";

    internal string[] PathGgpk { get; private set; }

    /// <summary>
    /// Contains collections : DatNames as Keys and JsonNames as Values.
    /// </summary>
    internal Dictionary<string, string> Names { get; private set; }

    internal GameStrings(bool isPoe2 = false)
    {
        _isPoe2 = isPoe2;
        if (_isPoe2)
        {
            Names = new()
            { 
                { BaseItemTypes, "BasesTwo.json"},
                { Mods, "ModsTwo.json"},
                { Words, "WordsTwo.json"} 
            };
            PathGgpk = GetPoe2Path();
            return;
        }

        Names = new()
            {
                { BaseItemTypes, "Bases.json"},
                { Mods, "Mods.json"},
                { MonsterVarieties, "Monsters.json"},
                { Words, "Words.json"},
                { Gems, "Gems.json"}
            };
        PathGgpk = GetPoePath();
    }

    private static string[] GetPoePath()
    {
        return [
            "C:\\Path of Exile\\Content.ggpk",
            "C:\\Jeux\\Path of Exile\\Content.ggpk",
            "C:\\Program Files\\Path of Exile\\Content.ggpk",
            "C:\\Program Files (x86)\\Path of Exile\\Content.ggpk",
            "C:\\Games\\Path of Exile\\Content.ggpk",
            "D:\\Jeux\\POE-Chinese\\Content.ggpk",
            "D:\\Path of Exile\\Content.ggpk",
            "D:\\Jeux\\Path of Exile\\Content.ggpk",
            "D:\\Games\\Path of Exile\\Content.ggpk"
        ];
    }

    private static string[] GetPoe2Path()
    {
        return [
            "C:\\Path of Exile 2\\Content.ggpk",
            "C:\\Jeux\\Path of Exile 2\\Content.ggpk",
            "C:\\Program Files\\Path of Exile 2\\Content.ggpk",
            "C:\\Program Files (x86)\\Path of Exile 2\\Content.ggpk",
            "C:\\Games\\Path of Exile 2\\Content.ggpk",
            "D:\\Path of Exile 2\\Content.ggpk",
            "D:\\Jeux\\Path of Exile 2\\Content.ggpk",
            "D:\\Games\\Path of Exile 2\\Content.ggpk"
        ];
    }

    /// <summary>
    /// Return json name.
    /// </summary>
    /// <returns></returns>
    public string GetDefinition()
    {
        return "DatDefinitions" + (_isPoe2 ? "2" : string.Empty) + ".json";
    }

    /// <summary>
    /// Return game version.
    /// </summary>
    /// <returns></returns>
    public string GetVersion()
    {
        return _isPoe2 ? "2" : "1";
    }

    /// <summary>
    /// Return DAT file extension.
    /// Both PoE1 and PoE2 now use .datc64 format (as of PoE1 3.25+).
    /// </summary>
    /// <returns></returns>
    public string GetDatExtension()
    {
        // Both PoE1 and PoE2 use .datc64 in modern versions
        return ".datc64";
    }

    /// <summary>
    /// Reads the game executable version from the installation directory.
    /// </summary>
    /// <param name="ggpkPath">Path to Content.ggpk file or Bundles2/_.index.bin for Steam</param>
    internal void ReadGameExeVersion(string ggpkPath)
    {
        try
        {
            string? gameDir;

            if (ggpkPath.EndsWith("_.index.bin", StringComparison.OrdinalIgnoreCase))
            {
                // Steam/Epic: ggpkPath is "C:\...\Bundles2\_.index.bin"
                // Need to go up two directories to get game root
                var bundlesDir = Path.GetDirectoryName(ggpkPath);
                gameDir = bundlesDir is not null ? Path.GetDirectoryName(bundlesDir) : null;
            }
            else
            {
                // Standalone: ggpkPath is "C:\...\Content.ggpk"
                gameDir = Path.GetDirectoryName(ggpkPath);
            }

            if (string.IsNullOrEmpty(gameDir))
            {
                return;
            }

            // Check multiple possible executable names
            // Both PoE1 and PoE2 use the same Steam exe names, differentiated only by install directory
            string[] poe1Exes = ["PathOfExile.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"];
            string[] poe2Exes = ["PathOfExile2.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"];

            var exeNames = _isPoe2 ? poe2Exes : poe1Exes;

            foreach (var exeName in exeNames)
            {
                var exePath = Path.Combine(gameDir, exeName);
                if (File.Exists(exePath))
                {
                    var versionInfo = FileVersionInfo.GetVersionInfo(exePath);
                    // Try FileVersion first, then ProductVersion as fallback
                    // Steam/Epic builds don't have embedded version info
                    var version = versionInfo.FileVersion ?? versionInfo.ProductVersion;
                    if (!string.IsNullOrWhiteSpace(version))
                    {
                        GameExeVersion = version;
                        return;
                    }
                    // Check if it's a Steam build (exe found but no version)
                    if (exeName.Contains("Steam", StringComparison.OrdinalIgnoreCase))
                    {
                        GameExeVersion = "Steam build";
                        return;
                    }
                    GameExeVersion = "Build (no version)";
                    return;
                }
            }
        }
        catch (Exception)
        {
            // Keep default "unknown" value on error
        }
    }
}
