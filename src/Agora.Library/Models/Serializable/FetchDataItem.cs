using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

public sealed class FetchDataItem
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("realm")]
    public string Realm { get; set; } = string.Empty;

    [JsonPropertyName("verified")]
    public bool Verified { get; set; }

    [JsonPropertyName("w")]
    public int Width { get; set; }

    [JsonPropertyName("h")]
    public int Height { get; set; }

    [JsonPropertyName("icon")]
    public string Icon { get; set; } = string.Empty;

    [JsonPropertyName("league")]
    public string League { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("typeLine")]
    public string TypeLine { get; set; } = string.Empty;

    [JsonPropertyName("baseType")]
    public string BaseType { get; set; } = string.Empty;

    [JsonPropertyName("rarity")]
    public string Rarity { get; set; } = string.Empty;

    [JsonPropertyName("identified")]
    public bool Identified { get; set; }

    [JsonPropertyName("note")]
    public string Note { get; set; } = string.Empty;

    [JsonPropertyName("corrupted")]
    public bool Corrupted { get; set; }

    [JsonPropertyName("properties")]
    public ItemProperty[] Properties { get; set; }

    [JsonPropertyName("requirements")]
    public ItemProperty[] Requirements { get; set; }

    [JsonPropertyName("implicitMods")]
    public string[] ImplicitMods { get; set; }

    [JsonPropertyName("explicitMods")]
    public string[] ExplicitMods { get; set; }

    [JsonPropertyName("utilityMods")]
    public string[] UtilityMods { get; set; }

    [JsonPropertyName("sockets")]
    public ItemSocket[] Sockets { get; set; }

    [JsonPropertyName("frameType")]
    public int FrameType { get; set; }

    [JsonPropertyName("ilvl")]
    public int ItemLevel { get; set; }

    /// <summary>
    /// Logbook-specific mods containing faction and location information.
    /// Each entry represents a location in the logbook with its faction and mods.
    /// </summary>
    [JsonPropertyName("logbookMods")]
    public LogbookMod[]? LogbookMods { get; set; }
}