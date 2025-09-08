using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Xiletrade.Library.Models.Serializable;

// This is now just a wrapper for compatibility
[DataContract]
public sealed class Poe2ScoutCurrencySnapshot
{
    [DataMember(Name = "epoch")]
    [JsonPropertyName("epoch")]
    public long Epoch { get; set; }

    [DataMember(Name = "volume")]
    [JsonPropertyName("volume")]
    public decimal Volume { get; set; }

    [DataMember(Name = "marketCap")]
    [JsonPropertyName("marketCap")]
    public decimal MarketCap { get; set; }

    [DataMember(Name = "currencyItems")]
    [JsonPropertyName("currencyItems")]
    public Poe2ScoutCurrencyItem[] CurrencyItems { get; set; }
}

// New model for paginated response from /items/currency/{category}
[DataContract]
public sealed class Poe2ScoutPaginatedResponse
{
    [DataMember(Name = "currentPage")]
    [JsonPropertyName("currentPage")]
    public int CurrentPage { get; set; }

    [DataMember(Name = "pages")]
    [JsonPropertyName("pages")]
    public int Pages { get; set; }

    [DataMember(Name = "total")]
    [JsonPropertyName("total")]
    public int Total { get; set; }

    [DataMember(Name = "items")]
    [JsonPropertyName("items")]
    public Poe2ScoutCurrencyItemExtended[] Items { get; set; }
}

[DataContract]
public sealed class Poe2ScoutCurrencyItemExtended
{
    [DataMember(Name = "id")]
    [JsonPropertyName("id")]
    public int Id { get; set; }

    [DataMember(Name = "itemId")]
    [JsonPropertyName("itemId")]
    public int ItemId { get; set; }

    [DataMember(Name = "currencyCategoryId")]
    [JsonPropertyName("currencyCategoryId")]
    public int CurrencyCategoryId { get; set; }

    [DataMember(Name = "apiId")]
    [JsonPropertyName("apiId")]
    public string ApiId { get; set; }

    [DataMember(Name = "text")]
    [JsonPropertyName("text")]
    public string Text { get; set; }

    [DataMember(Name = "categoryApiId")]
    [JsonPropertyName("categoryApiId")]
    public string CategoryApiId { get; set; }

    [DataMember(Name = "iconUrl")]
    [JsonPropertyName("iconUrl")]
    public string IconUrl { get; set; }

    [DataMember(Name = "itemMetadata")]
    [JsonPropertyName("itemMetadata")]
    public Poe2ScoutItemMetadata ItemMetadata { get; set; }

    [DataMember(Name = "priceLogs")]
    [JsonPropertyName("priceLogs")]
    public Poe2ScoutPriceLog[] PriceLogs { get; set; }

    [DataMember(Name = "currentPrice")]
    [JsonPropertyName("currentPrice")]
    public decimal? CurrentPrice { get; set; }
}

[DataContract]
public sealed class Poe2ScoutItemMetadata
{
    [DataMember(Name = "name")]
    [JsonPropertyName("name")]
    public string Name { get; set; }

    [DataMember(Name = "base_type")]
    [JsonPropertyName("base_type")]
    public string BaseType { get; set; }

    [DataMember(Name = "icon")]
    [JsonPropertyName("icon")]
    public string Icon { get; set; }

    [DataMember(Name = "stack_size")]
    [JsonPropertyName("stack_size")]
    public int? StackSize { get; set; }

    [DataMember(Name = "max_stack_size")]
    [JsonPropertyName("max_stack_size")]
    public int? MaxStackSize { get; set; }

    [DataMember(Name = "description")]
    [JsonPropertyName("description")]
    public string Description { get; set; }

    [DataMember(Name = "effect")]
    [JsonPropertyName("effect")]
    public string[] Effect { get; set; }
}

[DataContract]
public sealed class Poe2ScoutPriceLog
{
    [DataMember(Name = "price")]
    [JsonPropertyName("price")]
    public decimal Price { get; set; }

    [DataMember(Name = "time")]
    [JsonPropertyName("time")]
    public string Time { get; set; }

    [DataMember(Name = "quantity")]
    [JsonPropertyName("quantity")]
    public int Quantity { get; set; }
}

[DataContract]
public sealed class Poe2ScoutCurrencyItem
{
    [DataMember(Name = "id")]
    [JsonPropertyName("id")]
    public string Id { get; set; }

    [DataMember(Name = "name")]
    [JsonPropertyName("name")]
    public string Name { get; set; }

    [DataMember(Name = "icon")]
    [JsonPropertyName("icon")]
    public string Icon { get; set; }

    [DataMember(Name = "chaosEquivalent")]
    [JsonPropertyName("chaosEquivalent")]
    public decimal? ChaosEquivalent { get; set; }

    [DataMember(Name = "exaltedEquivalent")]
    [JsonPropertyName("exaltedEquivalent")]
    public decimal? ExaltedEquivalent { get; set; }

    [DataMember(Name = "divineEquivalent")]
    [JsonPropertyName("divineEquivalent")]
    public decimal? DivineEquivalent { get; set; }

    [DataMember(Name = "priceInChaos")]
    [JsonPropertyName("priceInChaos")]
    public decimal? PriceInChaos { get; set; }

    [DataMember(Name = "priceInExalted")]
    [JsonPropertyName("priceInExalted")]
    public decimal? PriceInExalted { get; set; }

    [DataMember(Name = "volume24h")]
    [JsonPropertyName("volume24h")]
    public decimal? Volume24h { get; set; }

    [DataMember(Name = "change24h")]
    [JsonPropertyName("change24h")]
    public decimal? Change24h { get; set; }
    
    // Custom property for tracking category
    [DataMember(Name = "category")]
    [JsonPropertyName("category")]
    public string Category { get; set; }
}