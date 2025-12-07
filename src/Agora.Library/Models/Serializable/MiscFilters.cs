using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class MiscFilters
{
    [DataMember(Name = "quality")]
    [JsonPropertyName("quality")]
    public MinMax Quality { get; set; } = new MinMax();

    [DataMember(Name = "ilvl")]
    [JsonPropertyName("ilvl")]
    public MinMax Ilvl { get; set; } = new MinMax();

    [DataMember(Name = "gem_level")]
    [JsonPropertyName("gem_level")]
    public MinMax Gem_level { get; set; } = new MinMax();

    [DataMember(Name = "memory_level")]
    [JsonPropertyName("memory_level")]
    public MinMax MemoryStrand { get; set; } = new MinMax();

    [DataMember(Name = "stored_experience")]
    [JsonPropertyName("stored_experience")]
    public MinMax StoredExp { get; set; } = new MinMax();

    [DataMember(Name = "gem_alternate_quality", EmitDefaultValue = false)]
    [JsonPropertyName("gem_alternate_quality")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Gem_alternate { get; set; }

    [DataMember(Name = "corrupted", EmitDefaultValue = false)]
    [JsonPropertyName("corrupted")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Corrupted { get; set; }

    [DataMember(Name = "synthesised_item", EmitDefaultValue = false)]
    [JsonPropertyName("synthesised_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Synthesis { get; set; }

    [DataMember(Name = "split", EmitDefaultValue = false)]
    [JsonPropertyName("split")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Split { get; set; }

    [DataMember(Name = "mirrored", EmitDefaultValue = false)]
    [JsonPropertyName("mirrored")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Mirrored { get; set; }

    [DataMember(Name = "searing_item", EmitDefaultValue = false)]
    [JsonPropertyName("searing_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt SearingItem { get; set; }

    [DataMember(Name = "tangled_item", EmitDefaultValue = false)]
    [JsonPropertyName("tangled_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt TangledItem { get; set; }

    // === Additional Misc Filters ===

    // MinMax types - nullable to avoid sending empty objects for invalid filters
    [DataMember(Name = "gem_experience", EmitDefaultValue = false)]
    [JsonPropertyName("gem_experience")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public MinMax GemExperience { get; set; }

    [DataMember(Name = "talisman_tier", EmitDefaultValue = false)]
    [JsonPropertyName("talisman_tier")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public MinMax TalismanTier { get; set; }

    [DataMember(Name = "scourge_tier", EmitDefaultValue = false)]
    [JsonPropertyName("scourge_tier")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public MinMax ScourgeTier { get; set; }

    // OptionTxt types
    [DataMember(Name = "transfigured", EmitDefaultValue = false)]
    [JsonPropertyName("transfigured")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Transfigured { get; set; }

    [DataMember(Name = "gem_soulcore", EmitDefaultValue = false)]
    [JsonPropertyName("gem_soulcore")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Vaal { get; set; }

    [DataMember(Name = "fractured_item", EmitDefaultValue = false)]
    [JsonPropertyName("fractured_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt FracturedItem { get; set; }

    [DataMember(Name = "identified", EmitDefaultValue = false)]
    [JsonPropertyName("identified")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Identified { get; set; }

    [DataMember(Name = "crafted", EmitDefaultValue = false)]
    [JsonPropertyName("crafted")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Crafted { get; set; }

    [DataMember(Name = "veiled", EmitDefaultValue = false)]
    [JsonPropertyName("veiled")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt VeiledItem { get; set; }

    [DataMember(Name = "foreseeing", EmitDefaultValue = false)]
    [JsonPropertyName("foreseeing")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Foreseeing { get; set; }

    [DataMember(Name = "alternate_art", EmitDefaultValue = false)]
    [JsonPropertyName("alternate_art")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt AlternateArt { get; set; }

    [DataMember(Name = "foil", EmitDefaultValue = false)]
    [JsonPropertyName("foil")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Foil { get; set; }

    [DataMember(Name = "corpse_type", EmitDefaultValue = false)]
    [JsonPropertyName("corpse_type")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt CorpseType { get; set; }

    [DataMember(Name = "crucible_item", EmitDefaultValue = false)]
    [JsonPropertyName("crucible_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt CrucibleItem { get; set; }

    [DataMember(Name = "foulborn_item", EmitDefaultValue = false)]
    [JsonPropertyName("foulborn_item")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Foulborn { get; set; }
}
