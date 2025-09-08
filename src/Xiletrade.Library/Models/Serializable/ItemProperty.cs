using System.Text.Json.Serialization;

namespace Xiletrade.Library.Models.Serializable;

public sealed class ItemProperty
{
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("values")]
    public object[][] Values { get; set; }

    [JsonPropertyName("displayMode")]
    public int DisplayMode { get; set; }

    [JsonPropertyName("type")]
    public int Type { get; set; }
}