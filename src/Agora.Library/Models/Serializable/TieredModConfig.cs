using System.Runtime.Serialization;
using System.Text.Json.Serialization;
using Agora.Library.Models.Enums;

namespace Agora.Library.Models.Serializable;

[DataContract]
public sealed class TieredModConfig
{
    [DataMember(Name = "id")]
    [JsonPropertyName("id")]
    public string Id { get; set; } = null;

    [DataMember(Name = "text")]
    [JsonPropertyName("text")]
    public string Text { get; set; } = null;

    [DataMember(Name = "tier")]
    [JsonPropertyName("tier")]
    public ModHighlightTier Tier { get; set; } = ModHighlightTier.None;
}
