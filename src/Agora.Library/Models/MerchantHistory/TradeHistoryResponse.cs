using System;
using System.Collections.Generic;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.MerchantHistory;

/// <summary>
/// Response from GGG's trade history API.
/// Structure based on observed responses - may need adjustment.
/// </summary>
public sealed class TradeHistoryResponse
{
    /// <summary>
    /// List of trade entries - API uses "result" not "entries"
    /// </summary>
    [JsonPropertyName("result")]
    public List<TradeHistoryEntry> Entries { get; set; } = new();

    /// <summary>
    /// Total number of entries available
    /// </summary>
    [JsonPropertyName("total")]
    public int Total { get; set; }

    /// <summary>
    /// Next page token for pagination (if applicable)
    /// </summary>
    [JsonPropertyName("next_change_id")]
    public string NextChangeId { get; set; }
}

/// <summary>
/// Individual trade entry from the API response
/// </summary>
public sealed class TradeHistoryEntry
{
    /// <summary>
    /// Unique ID of this trade entry
    /// </summary>
    [JsonPropertyName("id")]
    public string Id { get; set; }

    /// <summary>
    /// Item ID - used as unique identifier when id is not present
    /// </summary>
    [JsonPropertyName("item_id")]
    public string ItemId { get; set; }

    /// <summary>
    /// Timestamp of the trade (may be Unix timestamp or ISO string)
    /// </summary>
    [JsonPropertyName("time")]
    public object Time { get; set; }

    /// <summary>
    /// Alternative timestamp field
    /// </summary>
    [JsonPropertyName("timestamp")]
    public object Timestamp { get; set; }

    /// <summary>
    /// The action/type of trade
    /// </summary>
    [JsonPropertyName("action")]
    public string Action { get; set; }

    /// <summary>
    /// Alternative field for trade type
    /// </summary>
    [JsonPropertyName("type")]
    public string Type { get; set; }

    /// <summary>
    /// The item that was traded (may be null - only item_id provided)
    /// </summary>
    [JsonPropertyName("item")]
    public TradeHistoryItem Item { get; set; }

    /// <summary>
    /// The price/listing information
    /// </summary>
    [JsonPropertyName("listing")]
    public TradeHistoryListing Listing { get; set; }

    /// <summary>
    /// Price information (alternative structure)
    /// </summary>
    [JsonPropertyName("price")]
    public TradeHistoryPrice Price { get; set; }

    /// <summary>
    /// The other party in the trade
    /// </summary>
    [JsonPropertyName("account")]
    public TradeHistoryAccount Account { get; set; }

    /// <summary>
    /// Alternative field for counterparty
    /// </summary>
    [JsonPropertyName("buyer")]
    public TradeHistoryAccount Buyer { get; set; }

    /// <summary>
    /// Alternative field for counterparty
    /// </summary>
    [JsonPropertyName("seller")]
    public TradeHistoryAccount Seller { get; set; }

    /// <summary>
    /// Convert API entry to our internal TradeTransaction model
    /// </summary>
    public TradeTransaction ToTransaction(string league, int gameVersion, string rawJson)
    {
        var transaction = new TradeTransaction
        {
            // Use Id, ItemId, or generate a new one
            Id = Id ?? ItemId ?? Guid.NewGuid().ToString(),
            League = league,
            GameVersion = gameVersion,
            RawJson = rawJson,
            SyncedAt = DateTime.UtcNow
        };

        // Parse timestamp
        transaction.Timestamp = ParseTimestamp(Time ?? Timestamp);

        // Parse action - default to "sold" for trade history (these are completed sales)
        transaction.Action = Action ?? Type ?? "sold";

        // Parse item info - note: item may be null, only item_id provided
        if (Item != null)
        {
            transaction.ItemName = Item.Name;
            transaction.ItemType = Item.TypeLine ?? Item.BaseType;
            transaction.ItemDescription = Item.Description;
            transaction.Quantity = Item.StackSize > 0 ? Item.StackSize : 1;
        }
        else
        {
            // Item details not provided, use placeholder
            transaction.ItemName = "Trade Item";
            transaction.ItemType = ItemId != null ? $"ID: {ItemId.Substring(0, Math.Min(8, ItemId.Length))}..." : "Unknown";
            transaction.Quantity = 1;
        }

        // Parse price - try multiple structures
        if (Listing?.Price != null)
        {
            transaction.PriceAmount = Listing.Price.Amount > 0 ? Listing.Price.Amount : Listing.Price.Value;
            transaction.PriceCurrency = Listing.Price.Currency ?? Listing.Price.Type;
        }
        else if (Price != null)
        {
            transaction.PriceAmount = Price.Amount > 0 ? Price.Amount : Price.Value;
            transaction.PriceCurrency = Price.Currency ?? Price.Type;
        }

        // Parse counterparty
        var counterparty = Account ?? Buyer ?? Seller;
        if (counterparty != null)
        {
            transaction.CounterpartyName = counterparty.Name;
        }

        return transaction;
    }

    private static DateTime ParseTimestamp(object timestamp)
    {
        if (timestamp == null)
            return DateTime.UtcNow;

        // Try as string (ISO 8601)
        if (timestamp is string str)
        {
            if (DateTime.TryParse(str, out var dt))
                return dt.ToUniversalTime();
        }

        // Try as number (Unix timestamp)
        if (timestamp is long unixLong)
            return DateTimeOffset.FromUnixTimeSeconds(unixLong).UtcDateTime;

        if (timestamp is int unixInt)
            return DateTimeOffset.FromUnixTimeSeconds(unixInt).UtcDateTime;

        if (timestamp is double unixDouble)
            return DateTimeOffset.FromUnixTimeSeconds((long)unixDouble).UtcDateTime;

        // Try parsing from JsonElement
        if (timestamp is System.Text.Json.JsonElement elem)
        {
            if (elem.ValueKind == System.Text.Json.JsonValueKind.String)
            {
                if (DateTime.TryParse(elem.GetString(), out var dt))
                    return dt.ToUniversalTime();
            }
            else if (elem.ValueKind == System.Text.Json.JsonValueKind.Number)
            {
                return DateTimeOffset.FromUnixTimeSeconds(elem.GetInt64()).UtcDateTime;
            }
        }

        return DateTime.UtcNow;
    }
}

/// <summary>
/// Item information in a trade entry
/// </summary>
public sealed class TradeHistoryItem
{
    [JsonPropertyName("name")]
    public string Name { get; set; }

    [JsonPropertyName("typeLine")]
    public string TypeLine { get; set; }

    [JsonPropertyName("baseType")]
    public string BaseType { get; set; }

    [JsonPropertyName("description")]
    public string Description { get; set; }

    [JsonPropertyName("stackSize")]
    public int StackSize { get; set; }

    [JsonPropertyName("icon")]
    public string Icon { get; set; }
}

/// <summary>
/// Listing information (contains price)
/// </summary>
public sealed class TradeHistoryListing
{
    [JsonPropertyName("price")]
    public TradeHistoryPrice Price { get; set; }

    [JsonPropertyName("account")]
    public TradeHistoryAccount Account { get; set; }
}

/// <summary>
/// Price information
/// </summary>
public sealed class TradeHistoryPrice
{
    [JsonPropertyName("amount")]
    public decimal Amount { get; set; }

    [JsonPropertyName("currency")]
    public string Currency { get; set; }

    /// <summary>
    /// Alternative field for amount
    /// </summary>
    [JsonPropertyName("value")]
    public decimal Value { get; set; }

    /// <summary>
    /// Alternative field for currency
    /// </summary>
    [JsonPropertyName("type")]
    public string Type { get; set; }
}

/// <summary>
/// Account/party information
/// </summary>
public sealed class TradeHistoryAccount
{
    [JsonPropertyName("name")]
    public string Name { get; set; }

    [JsonPropertyName("realm")]
    public string Realm { get; set; }

    [JsonPropertyName("lastCharacterName")]
    public string LastCharacterName { get; set; }
}
