using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

public sealed class TradeFiltersTwo
{
    [JsonPropertyName("price")]
    public MinMax Price { get; set; } = new MinMax();

    [JsonPropertyName("indexed")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Indexed { get; set; }

    [JsonPropertyName("collapse")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt Collapse { get; set; }

    [JsonPropertyName("sale_type")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public OptionTxt SaleType { get; set; }

    [JsonPropertyName("account")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public AccountInput Account { get; set; }
}
