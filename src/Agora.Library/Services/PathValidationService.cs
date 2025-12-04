using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace Agora.Library.Services;

/// <summary>
/// Service for validating and auto-detecting Path of Exile installation paths.
/// </summary>
public sealed class PathValidationService
{
    /// <summary>
    /// Known executable names for PoE1 (standalone and Steam versions).
    /// </summary>
    private static readonly string[] Poe1Executables =
    {
        "PathOfExile.exe",
        "PathOfExileD3D11.exe",
        "PathOfExile_x64.exe",
        "PathOfExileSteam.exe"
    };

    /// <summary>
    /// Known executable names for PoE2 (standalone and Steam versions).
    /// Note: PoE2 uses the same executable names as PoE1, differentiated by install directory.
    /// </summary>
    private static readonly string[] Poe2Executables =
    {
        "PathOfExile.exe",
        "PathOfExileSteam.exe",
        "PathOfExile_x64.exe",
        "PathOfExile_x64Steam.exe",
        "PathOfExileD3D11.exe"
    };

    /// <summary>
    /// Common Steam library locations to check for auto-detection.
    /// </summary>
    private static readonly string[] SteamLibraryPaths =
    {
        @"C:\Program Files (x86)\Steam\steamapps\common",
        @"C:\Program Files\Steam\steamapps\common",
        @"D:\Steam\steamapps\common",
        @"D:\SteamLibrary\steamapps\common",
        @"E:\Steam\steamapps\common",
        @"E:\SteamLibrary\steamapps\common",
        @"F:\Steam\steamapps\common",
        @"F:\SteamLibrary\steamapps\common"
    };

    /// <summary>
    /// Common standalone installation locations to check for auto-detection.
    /// </summary>
    private static readonly string[] StandalonePaths =
    {
        @"C:\Path of Exile",
        @"D:\Path of Exile",
        @"C:\Games\Path of Exile",
        @"D:\Games\Path of Exile",
        @"C:\Path of Exile 2",
        @"D:\Path of Exile 2",
        @"C:\Games\Path of Exile 2",
        @"D:\Games\Path of Exile 2"
    };

    /// <summary>
    /// Validates a PoE1 installation path.
    /// </summary>
    /// <param name="path">The path to validate.</param>
    /// <returns>Validation result with status and details.</returns>
    public PathValidationResult ValidatePoe1Path(string path)
    {
        return ValidatePath(path, Poe1Executables, "Path of Exile");
    }

    /// <summary>
    /// Validates a PoE2 installation path.
    /// </summary>
    /// <param name="path">The path to validate.</param>
    /// <returns>Validation result with status and details.</returns>
    public PathValidationResult ValidatePoe2Path(string path)
    {
        return ValidatePath(path, Poe2Executables, "Path of Exile 2");
    }

    /// <summary>
    /// Attempts to auto-detect the PoE1 installation path.
    /// </summary>
    /// <returns>The detected path, or null if not found.</returns>
    public string AutoDetectPoe1Path()
    {
        // Check Steam locations first (most common)
        foreach (var steamPath in SteamLibraryPaths)
        {
            var poe1Path = Path.Combine(steamPath, "Path of Exile");
            if (ValidatePath(poe1Path, Poe1Executables, "Path of Exile").IsValid)
            {
                return poe1Path;
            }
        }

        // Check standalone locations
        foreach (var standalonePath in StandalonePaths)
        {
            if (standalonePath.Contains("Path of Exile 2", StringComparison.OrdinalIgnoreCase))
                continue; // Skip PoE2 paths

            if (ValidatePath(standalonePath, Poe1Executables, "Path of Exile").IsValid)
            {
                return standalonePath;
            }
        }

        return null;
    }

    /// <summary>
    /// Attempts to auto-detect the PoE2 installation path.
    /// </summary>
    /// <returns>The detected path, or null if not found.</returns>
    public string AutoDetectPoe2Path()
    {
        // Check Steam locations first (most common)
        foreach (var steamPath in SteamLibraryPaths)
        {
            var poe2Path = Path.Combine(steamPath, "Path of Exile 2");
            if (ValidatePath(poe2Path, Poe2Executables, "Path of Exile 2").IsValid)
            {
                return poe2Path;
            }
        }

        // Check standalone locations
        foreach (var standalonePath in StandalonePaths)
        {
            if (!standalonePath.Contains("Path of Exile 2", StringComparison.OrdinalIgnoreCase))
                continue; // Skip PoE1 paths

            if (ValidatePath(standalonePath, Poe2Executables, "Path of Exile 2").IsValid)
            {
                return standalonePath;
            }
        }

        return null;
    }

    /// <summary>
    /// Gets the startup path status for both games.
    /// Used to determine if the path configuration dialog should be shown.
    /// </summary>
    /// <param name="poe1Path">The configured PoE1 path.</param>
    /// <param name="poe2Path">The configured PoE2 path.</param>
    /// <returns>Status indicating what action is needed.</returns>
    public StartupPathStatus GetStartupPathStatus(string poe1Path, string poe2Path)
    {
        var poe1Result = ValidatePoe1Path(poe1Path);
        var poe2Result = ValidatePoe2Path(poe2Path);

        bool hasAnyPath = !string.IsNullOrWhiteSpace(poe1Path) || !string.IsNullOrWhiteSpace(poe2Path);
        bool hasAnyValidPath = poe1Result.IsValid || poe2Result.IsValid;
        bool hasInvalidPaths = (hasAnyPath && !hasAnyValidPath) ||
                               (!string.IsNullOrWhiteSpace(poe1Path) && !poe1Result.IsValid) ||
                               (!string.IsNullOrWhiteSpace(poe2Path) && !poe2Result.IsValid);

        // Require configuration if:
        // 1. No paths configured at all (first run)
        // 2. All configured paths are invalid (paths moved/deleted)
        bool requiresConfiguration = !hasAnyValidPath;

        return new StartupPathStatus
        {
            HasAnyPath = hasAnyPath,
            HasAnyValidPath = hasAnyValidPath,
            HasInvalidPaths = hasInvalidPaths,
            RequiresConfiguration = requiresConfiguration,
            Poe1Result = poe1Result,
            Poe2Result = poe2Result
        };
    }

    /// <summary>
    /// Validates a path against a list of known executables.
    /// </summary>
    private PathValidationResult ValidatePath(string path, string[] executables, string gameName)
    {
        // Check if path is empty
        if (string.IsNullOrWhiteSpace(path))
        {
            return new PathValidationResult
            {
                IsValid = false,
                Path = path ?? "",
                ExecutableFound = null,
                ErrorType = PathValidationError.Empty,
                ErrorMessage = "No path configured"
            };
        }

        // Check if directory exists
        if (!Directory.Exists(path))
        {
            return new PathValidationResult
            {
                IsValid = false,
                Path = path,
                ExecutableFound = null,
                ErrorType = PathValidationError.DirectoryNotFound,
                ErrorMessage = $"Directory does not exist: {path}"
            };
        }

        // Check for any known executable
        foreach (var exe in executables)
        {
            var exePath = Path.Combine(path, exe);
            if (File.Exists(exePath))
            {
                return new PathValidationResult
                {
                    IsValid = true,
                    Path = path,
                    ExecutableFound = exe,
                    ErrorType = PathValidationError.None,
                    ErrorMessage = null
                };
            }
        }

        // Directory exists but no executable found
        return new PathValidationResult
        {
            IsValid = false,
            Path = path,
            ExecutableFound = null,
            ErrorType = PathValidationError.ExecutableNotFound,
            ErrorMessage = $"No {gameName} executable found in directory"
        };
    }
}

/// <summary>
/// Result of validating a game installation path.
/// </summary>
public sealed class PathValidationResult
{
    /// <summary>
    /// Whether the path is valid (directory exists and contains a known executable).
    /// </summary>
    public bool IsValid { get; init; }

    /// <summary>
    /// The validated path.
    /// </summary>
    public string Path { get; init; }

    /// <summary>
    /// The name of the executable found (if valid).
    /// </summary>
    public string ExecutableFound { get; init; }

    /// <summary>
    /// The type of validation error (if invalid).
    /// </summary>
    public PathValidationError ErrorType { get; init; }

    /// <summary>
    /// Human-readable error message (if invalid).
    /// </summary>
    public string ErrorMessage { get; init; }
}

/// <summary>
/// Types of path validation errors.
/// </summary>
public enum PathValidationError
{
    /// <summary>No error - path is valid.</summary>
    None,

    /// <summary>Path is empty or null.</summary>
    Empty,

    /// <summary>Directory does not exist.</summary>
    DirectoryNotFound,

    /// <summary>Directory exists but no game executable found.</summary>
    ExecutableNotFound
}

/// <summary>
/// Status of game paths at application startup.
/// </summary>
public sealed class StartupPathStatus
{
    /// <summary>
    /// Whether any path is configured (non-empty).
    /// </summary>
    public bool HasAnyPath { get; init; }

    /// <summary>
    /// Whether at least one configured path is valid.
    /// </summary>
    public bool HasAnyValidPath { get; init; }

    /// <summary>
    /// Whether any configured path is invalid (configured but doesn't exist or missing exe).
    /// </summary>
    public bool HasInvalidPaths { get; init; }

    /// <summary>
    /// Whether the path configuration dialog should be shown.
    /// True if no valid paths are configured.
    /// </summary>
    public bool RequiresConfiguration { get; init; }

    /// <summary>
    /// Validation result for PoE1 path.
    /// </summary>
    public PathValidationResult Poe1Result { get; init; }

    /// <summary>
    /// Validation result for PoE2 path.
    /// </summary>
    public PathValidationResult Poe2Result { get; init; }
}
