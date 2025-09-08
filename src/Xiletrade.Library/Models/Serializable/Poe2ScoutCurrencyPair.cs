using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Xiletrade.Library.Models.Serializable;

[DataContract]
public sealed class Poe2ScoutCurrencyPair
{
    [DataMember(Name = "currencyItemId1")]
    [JsonPropertyName("currencyItemId1")]
    public string CurrencyItemId1 { get; set; }

    [DataMember(Name = "currencyItemId2")]
    [JsonPropertyName("currencyItemId2")]
    public string CurrencyItemId2 { get; set; }

    [DataMember(Name = "exchangeRate")]
    [JsonPropertyName("exchangeRate")]
    public decimal ExchangeRate { get; set; }

    [DataMember(Name = "volume")]
    [JsonPropertyName("volume")]
    public decimal Volume { get; set; }

    [DataMember(Name = "lastUpdated")]
    [JsonPropertyName("lastUpdated")]
    public long LastUpdated { get; set; }
}