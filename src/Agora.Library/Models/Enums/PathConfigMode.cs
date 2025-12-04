namespace Agora.Library.Models.Enums;

/// <summary>
/// Modes for the path configuration dialog.
/// </summary>
public enum PathConfigMode
{
    /// <summary>First run - no paths configured.</summary>
    FirstRun,

    /// <summary>Configured paths are invalid (deleted/moved).</summary>
    InvalidPath,

    /// <summary>Game detected running but no path configured for it.</summary>
    GameDetected
}
