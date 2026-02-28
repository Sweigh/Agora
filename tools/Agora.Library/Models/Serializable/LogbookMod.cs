using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

/// <summary>
/// Represents a logbook mod entry from the trade API.
/// Each logbook has multiple locations, each with a faction and mods.
/// </summary>
public sealed class LogbookMod
{
    /// <summary>
    /// The faction name (e.g., "Black Scythe Mercenaries", "Knights of the Sun")
    /// </summary>
    [JsonPropertyName("faction")]
    public LogbookFaction? Faction { get; set; }

    /// <summary>
    /// The location/area name (e.g., "Frigid Bluffs", "Barren Atoll")
    /// </summary>
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    /// <summary>
    /// The mods for this location
    /// </summary>
    [JsonPropertyName("mods")]
    public string[]? Mods { get; set; }
}

/// <summary>
/// Represents the faction information in a logbook mod
/// </summary>
public sealed class LogbookFaction
{
    /// <summary>
    /// The faction ID
    /// </summary>
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    /// <summary>
    /// The faction name (e.g., "Black Scythe Mercenaries")
    /// </summary>
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;
}
