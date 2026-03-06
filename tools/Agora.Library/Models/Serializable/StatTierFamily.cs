using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class StatTierFamily
{
    [DataMember(Name = "mod_group")]
    [JsonPropertyName("mod_group")]
    public string ModGroup { get; set; } = null;

    [DataMember(Name = "stat_position")]
    [JsonPropertyName("stat_position")]
    public int StatPosition { get; set; }

    [DataMember(Name = "tiers")]
    [JsonPropertyName("tiers")]
    public StatTierEntry[] Tiers { get; set; } = null;
}
