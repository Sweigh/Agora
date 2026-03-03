using System.Collections.Generic;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class EldritchTierData
{
    [DataMember(Name = "game_version")]
    [JsonPropertyName("game_version")]
    public string GameVersion { get; set; } = null;

    [DataMember(Name = "generated_at")]
    [JsonPropertyName("generated_at")]
    public string GeneratedAt { get; set; } = null;

    [DataMember(Name = "groups")]
    [JsonPropertyName("groups")]
    public Dictionary<string, EldritchModGroup> Groups { get; set; } = null;
}
