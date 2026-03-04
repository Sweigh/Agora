using System.Collections.Generic;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class TierValidationReport
{
    [DataMember(Name = "generated_at")]
    [JsonPropertyName("generated_at")]
    public string GeneratedAt { get; set; } = null;

    [DataMember(Name = "game_version")]
    [JsonPropertyName("game_version")]
    public string GameVersion { get; set; } = null;

    [DataMember(Name = "total_groups")]
    [JsonPropertyName("total_groups")]
    public int TotalGroups { get; set; }

    [DataMember(Name = "total_tier_entries")]
    [JsonPropertyName("total_tier_entries")]
    public int TotalTierEntries { get; set; }

    [DataMember(Name = "single_tier_groups")]
    [JsonPropertyName("single_tier_groups")]
    public int SingleTierGroups { get; set; }

    [DataMember(Name = "error_count")]
    [JsonPropertyName("error_count")]
    public int ErrorCount { get; set; }

    [DataMember(Name = "warning_count")]
    [JsonPropertyName("warning_count")]
    public int WarningCount { get; set; }

    [DataMember(Name = "info_count")]
    [JsonPropertyName("info_count")]
    public int InfoCount { get; set; }

    [DataMember(Name = "findings")]
    [JsonPropertyName("findings")]
    public List<ValidationFinding> Findings { get; set; } = new();
}
