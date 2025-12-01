using System;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using Agora.Library.Models.Serializable;
using Agora.Library.Shared;
using Microsoft.Extensions.DependencyInjection;

namespace Agora.Library.Services;

/// <summary>
/// Service for managing data version tracking and updates.
/// Tracks local JSON data versions against installed game versions.
/// </summary>
public sealed class DataVersionService
{
    private readonly IServiceProvider _serviceProvider;

    public DataVersionService(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;
    }

    /// <summary>
    /// Gets the AppData path for storing generated data files.
    /// Returns %APPDATA%\Agora\Data\
    /// </summary>
    private static string GetAppDataPath()
    {
        var appData = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        return Path.Combine(appData, "Agora", "Data");
    }

    /// <summary>
    /// Gets the path to a data file, checking AppData first, then falling back to app directory.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="fileName">The file name to look for (e.g., "Bases.json")</param>
    /// <returns>The full path to the file, or null if not found in either location</returns>
    private static string GetDataFilePath(bool isPoe2, string fileName)
    {
        // Check AppData first (flat structure - no Lang subfolder)
        var appDataPath = Path.Combine(GetAppDataPath(), fileName);
        if (File.Exists(appDataPath))
        {
            return appDataPath;
        }

        // Fall back to app directory (bundled source files still use Lang\en-US)
        var appDir = AppDomain.CurrentDomain.BaseDirectory;
        string lang = Path.Combine("Lang", Strings.Culture[0]);
        var appPath = Path.Combine(appDir, "Data", lang, fileName);
        if (File.Exists(appPath))
        {
            return appPath;
        }

        return null;
    }

    /// <summary>
    /// Gets the version embedded in local JSON data files.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>The game version string from the JSON files, or "unknown" if not found</returns>
    public string GetLocalDataVersion(bool isPoe2)
    {
        try
        {
            // Try multiple files - Bases.json may fail for PoE1 due to schema issues
            string[] filesToTry = isPoe2
                ? ["BasesTwo.json", "ModsTwo.json", "WordsTwo.json"]
                : ["Bases.json", "Mods.json", "Words.json", "Monsters.json", "Gems.json"];

            foreach (var fileName in filesToTry)
            {
                string filePath = GetDataFilePath(isPoe2, fileName);
                if (filePath is null)
                {
                    continue;
                }

                var json = File.ReadAllText(filePath);
                var baseData = Json.Deserialize<BaseData>(json);

                if (baseData?.GameVersion is not null)
                {
                    return baseData.GameVersion;
                }
            }

            return "Not found";
        }
        catch (Exception)
        {
            return "Error reading";
        }
    }

    /// <summary>
    /// Gets the version from the installed game executable using saved config path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>The FileVersion from the game exe, or "Not configured" if path not set</returns>
    public string GetInstalledGameVersion(bool isPoe2)
    {
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        var installPath = isPoe2 ? dm.Config.Options.Poe2InstallPath : dm.Config.Options.Poe1InstallPath;
        return GetInstalledGameVersion(isPoe2, installPath);
    }

    /// <summary>
    /// Gets the version from the installed game executable using provided path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="installPath">The install path to check</param>
    /// <returns>The FileVersion from the game exe, or "Not configured" if path not set</returns>
    public string GetInstalledGameVersion(bool isPoe2, string installPath)
    {
        try
        {
            if (string.IsNullOrWhiteSpace(installPath))
            {
                return "Not configured";
            }

            // Check multiple possible executable names
            // Both PoE1 and PoE2 use the same Steam exe names, differentiated only by install directory
            string[] poe1Exes = ["PathOfExile.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"];
            string[] poe2Exes = ["PathOfExile2.exe", "PathOfExileSteam.exe", "PathOfExile_x64Steam.exe"];

            var exeNames = isPoe2 ? poe2Exes : poe1Exes;

            foreach (var exeName in exeNames)
            {
                var exePath = Path.Combine(installPath, exeName);
                if (File.Exists(exePath))
                {
                    var versionInfo = FileVersionInfo.GetVersionInfo(exePath);
                    // Try FileVersion first, then ProductVersion as fallback
                    // Steam/Epic builds don't have embedded version info
                    var version = versionInfo.FileVersion ?? versionInfo.ProductVersion;
                    if (!string.IsNullOrWhiteSpace(version))
                    {
                        return version;
                    }
                    // Check if it's a Steam build (exe found but no version)
                    if (exeName.Contains("Steam", StringComparison.OrdinalIgnoreCase))
                    {
                        return "Steam build (no version info)";
                    }
                    return "Build (no version info)";
                }
            }

            return "Exe not found";
        }
        catch (Exception)
        {
            return "Error reading";
        }
    }

    /// <summary>
    /// Gets the game data path for the specified game using saved config path.
    /// Returns either Content.ggpk (standalone) or Bundles2/_.index.bin (Steam/Epic).
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>The full path to Content.ggpk or _.index.bin, or null if not configured/found</returns>
    public string GetGgpkPath(bool isPoe2)
    {
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        var installPath = isPoe2 ? dm.Config.Options.Poe2InstallPath : dm.Config.Options.Poe1InstallPath;
        return GetGgpkPath(isPoe2, installPath);
    }

    /// <summary>
    /// Gets the game data path for the specified game using provided path.
    /// Returns either Content.ggpk (standalone) or Bundles2/_.index.bin (Steam/Epic).
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="installPath">The install path to check</param>
    /// <returns>The full path to Content.ggpk or _.index.bin, or null if not configured/found</returns>
    public string GetGgpkPath(bool isPoe2, string installPath)
    {
        if (string.IsNullOrWhiteSpace(installPath))
        {
            return null;
        }

        // Check for standalone client Content.ggpk first
        var ggpkPath = Path.Combine(installPath, "Content.ggpk");
        if (File.Exists(ggpkPath))
        {
            return ggpkPath;
        }

        // Check for Steam/Epic client Bundles2/_.index.bin
        var indexPath = Path.Combine(installPath, "Bundles2", "_.index.bin");
        if (File.Exists(indexPath))
        {
            return indexPath;
        }

        return null;
    }

    /// <summary>
    /// Runs the Agora.Json generator to update local data files using saved config path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>True if the update was successful, false otherwise</returns>
    public async Task<(bool Success, string Message)> UpdateDataAsync(bool isPoe2)
    {
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        var installPath = isPoe2 ? dm.Config.Options.Poe2InstallPath : dm.Config.Options.Poe1InstallPath;
        return await UpdateDataAsync(isPoe2, installPath);
    }

    /// <summary>
    /// Runs the Agora.Json generator to update local data files using provided path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="installPath">The install path to use</param>
    /// <returns>True if the update was successful, false otherwise</returns>
    public async Task<(bool Success, string Message)> UpdateDataAsync(bool isPoe2, string installPath)
    {
        try
        {
            var ggpkPath = GetGgpkPath(isPoe2, installPath);
            if (ggpkPath is null)
            {
                return (false, "Game data not found. Expected Content.ggpk (standalone) or Bundles2 folder (Steam/Epic).");
            }

            // Find Agora.Json.exe relative to the application
            var appDir = AppDomain.CurrentDomain.BaseDirectory;

            // First check tools subfolder (preferred location to avoid conflicts with WPF app)
            var generatorPath = Path.Combine(appDir, "tools", "Agora.Json.exe");

            if (!File.Exists(generatorPath))
            {
                // Fall back to app directory (legacy location)
                generatorPath = Path.Combine(appDir, "Agora.Json.exe");
            }

            if (!File.Exists(generatorPath))
            {
                // Try looking in parent or sibling directories
                var parentDir = Directory.GetParent(appDir)?.FullName;
                if (parentDir is not null)
                {
                    generatorPath = Path.Combine(parentDir, "Agora.Json", "Agora.Json.exe");
                }
            }

            if (!File.Exists(generatorPath))
            {
                return (false, "Agora.Json.exe not found. Please ensure it is in the tools subfolder.");
            }

            // Output directory for generated files - use AppData for persistence across updates
            var outputDir = GetAppDataPath();

            // Ensure the AppData directory exists
            Directory.CreateDirectory(outputDir);

            // Build command line arguments
            var args = isPoe2 ? "--poe2" : "";
            args += $" --ggpk \"{ggpkPath}\" --output \"{outputDir}\" --silent";

            var startInfo = new ProcessStartInfo
            {
                FileName = generatorPath,
                Arguments = args.Trim(),
                WorkingDirectory = Path.GetDirectoryName(generatorPath), // Required for DatDefinitions.json lookup
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true
            };

            using var process = Process.Start(startInfo);
            if (process is null)
            {
                return (false, "Failed to start Agora.Json generator.");
            }

            var output = await process.StandardOutput.ReadToEndAsync();
            var error = await process.StandardError.ReadToEndAsync();

            await process.WaitForExitAsync();

            if (process.ExitCode == 0)
            {
                return (true, "Data updated successfully.");
            }

            return (false, $"Generator failed with exit code {process.ExitCode}. {error}");
        }
        catch (Exception ex)
        {
            return (false, $"Error updating data: {ex.Message}");
        }
    }

    /// <summary>
    /// Checks if local data version matches installed game version using saved config path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>True if versions match, false otherwise</returns>
    public bool IsDataUpToDate(bool isPoe2)
    {
        var dm = _serviceProvider.GetRequiredService<DataManagerService>();
        var installPath = isPoe2 ? dm.Config.Options.Poe2InstallPath : dm.Config.Options.Poe1InstallPath;
        return IsDataUpToDate(isPoe2, installPath);
    }

    /// <summary>
    /// Checks if local data version matches installed game version using provided path.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <param name="installPath">The install path to check</param>
    /// <returns>True if versions match, false otherwise</returns>
    public bool IsDataUpToDate(bool isPoe2, string installPath)
    {
        var localVersion = GetLocalDataVersion(isPoe2);
        var installedVersion = GetInstalledGameVersion(isPoe2, installPath);

        // If either version has issues, consider it not up to date
        if (localVersion.StartsWith("Not") || localVersion.StartsWith("Error") ||
            installedVersion.StartsWith("Not") || installedVersion.StartsWith("Error") ||
            localVersion == "unknown" || installedVersion == "unknown")
        {
            return false;
        }

        // For Steam builds, we can't compare versions numerically
        // Always allow update since we have no way to determine if data is current
        if (installedVersion.Contains("Steam") || installedVersion.Contains("no version"))
        {
            return false; // Not up to date = Update button enabled
        }

        return string.Equals(localVersion, installedVersion, StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>
    /// Gets the generation timestamp from local JSON data files.
    /// Falls back to file modification time if generated_at field is not present.
    /// </summary>
    /// <param name="isPoe2">True for PoE2, false for PoE1</param>
    /// <returns>The generated_at timestamp from the JSON files, or file modification time</returns>
    public string GetDataGeneratedAt(bool isPoe2)
    {
        try
        {
            // Try multiple files - Bases.json may fail for PoE1 due to schema issues
            string[] filesToTry = isPoe2
                ? ["BasesTwo.json", "ModsTwo.json", "WordsTwo.json"]
                : ["Bases.json", "Mods.json", "Words.json", "Monsters.json", "Gems.json"];

            // First, try to find a file in AppData (user-generated)
            var appDataPath = GetAppDataPath();
            foreach (var fileName in filesToTry)
            {
                var filePath = Path.Combine(appDataPath, fileName);
                if (File.Exists(filePath))
                {
                    var json = File.ReadAllText(filePath);
                    var baseData = Json.Deserialize<BaseData>(json);

                    if (baseData?.GeneratedAt is not null)
                    {
                        if (DateTime.TryParse(baseData.GeneratedAt, out var dt))
                        {
                            return dt.ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss");
                        }
                        return baseData.GeneratedAt;
                    }

                    // Fall back to file modification time
                    var fileInfo = new FileInfo(filePath);
                    fileInfo.Refresh();
                    return fileInfo.LastWriteTime.ToString("yyyy-MM-dd HH:mm:ss");
                }
            }

            // Fall back to bundled files if no AppData files found
            foreach (var fileName in filesToTry)
            {
                var filePath = GetDataFilePath(isPoe2, fileName);
                if (filePath is not null)
                {
                    var json = File.ReadAllText(filePath);
                    var baseData = Json.Deserialize<BaseData>(json);

                    if (baseData?.GeneratedAt is not null)
                    {
                        if (DateTime.TryParse(baseData.GeneratedAt, out var dt))
                        {
                            return dt.ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss");
                        }
                        return baseData.GeneratedAt;
                    }

                    // Fall back to file modification time
                    var fileInfo = new FileInfo(filePath);
                    fileInfo.Refresh();
                    return fileInfo.LastWriteTime.ToString("yyyy-MM-dd HH:mm:ss");
                }
            }

            return "Not found";
        }
        catch (Exception)
        {
            return "Error reading";
        }
    }
}
