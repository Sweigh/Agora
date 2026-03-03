using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class ModTierGroup
{
    [DataMember(Name = "absolute_stat_min")]
    [JsonPropertyName("absolute_stat_min")]
    public int[] AbsoluteStatMin { get; set; } = null;

    [DataMember(Name = "absolute_stat_max")]
    [JsonPropertyName("absolute_stat_max")]
    public int[] AbsoluteStatMax { get; set; } = null;

    [DataMember(Name = "tiers")]
    [JsonPropertyName("tiers")]
    public ModTierEntry[] Tiers { get; set; } = null;
}
