using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class StatTierEntry
{
    [DataMember(Name = "tier")]
    [JsonPropertyName("tier")]
    public int Tier { get; set; }

    [DataMember(Name = "level")]
    [JsonPropertyName("level")]
    public int Level { get; set; }

    [DataMember(Name = "min")]
    [JsonPropertyName("min")]
    public int Min { get; set; }

    [DataMember(Name = "max")]
    [JsonPropertyName("max")]
    public int Max { get; set; }

    [DataMember(Name = "available_on")]
    [JsonPropertyName("available_on")]
    public string[]? AvailableOn { get; set; }
}
