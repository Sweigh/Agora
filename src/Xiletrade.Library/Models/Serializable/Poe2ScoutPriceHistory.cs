using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Xiletrade.Library.Models.Serializable;

[DataContract]
public sealed class Poe2ScoutPriceHistory
{
    [DataMember(Name = "itemId")]
    [JsonPropertyName("itemId")]
    public string ItemId { get; set; }

    [DataMember(Name = "league")]
    [JsonPropertyName("league")]
    public string League { get; set; }

    [DataMember(Name = "history")]
    [JsonPropertyName("history")]
    public Poe2ScoutPriceLogEntry[] History { get; set; }
}

[DataContract]
public sealed class Poe2ScoutPriceLogEntry
{
    [DataMember(Name = "epoch")]
    [JsonPropertyName("epoch")]
    public long Epoch { get; set; }

    [DataMember(Name = "price")]
    [JsonPropertyName("price")]
    public decimal Price { get; set; }

    [DataMember(Name = "volume")]
    [JsonPropertyName("volume")]
    public decimal Volume { get; set; }

    [DataMember(Name = "currency")]
    [JsonPropertyName("currency")]
    public string Currency { get; set; }
}