using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class ModTierEntry
{
    [DataMember(Name = "tier")]
    [JsonPropertyName("tier")]
    public int Tier { get; set; }

    [DataMember(Name = "name")]
    [JsonPropertyName("name")]
    public string Name { get; set; } = null;

    [DataMember(Name = "level")]
    [JsonPropertyName("level")]
    public int Level { get; set; }

    [DataMember(Name = "stat_min")]
    [JsonPropertyName("stat_min")]
    public int[] StatMin { get; set; } = null;

    [DataMember(Name = "stat_max")]
    [JsonPropertyName("stat_max")]
    public int[] StatMax { get; set; } = null;
}
