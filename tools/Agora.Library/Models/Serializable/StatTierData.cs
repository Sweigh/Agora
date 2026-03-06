using System.Collections.Generic;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class StatTierData
{
    [DataMember(Name = "game_version")]
    [JsonPropertyName("game_version")]
    public string GameVersion { get; set; } = null;

    [DataMember(Name = "generated_at")]
    [JsonPropertyName("generated_at")]
    public string GeneratedAt { get; set; } = null;

    [DataMember(Name = "stat_tiers")]
    [JsonPropertyName("stat_tiers")]
    public Dictionary<string, StatTierFamily[]> StatTiers { get; set; } = null;
}
