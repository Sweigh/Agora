using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class EldritchModGroup
{
    [DataMember(Name = "domain")]
    [JsonPropertyName("domain")]
    public int Domain { get; set; }

    [DataMember(Name = "tiers")]
    [JsonPropertyName("tiers")]
    public EldritchTierEntry[] Tiers { get; set; } = null;
}
