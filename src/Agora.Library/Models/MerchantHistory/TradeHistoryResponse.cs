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

            // Full item data (only available for recent trades ~24-48 hours)
            transaction.ItemLevel = Item.ItemLevel;
            transaction.Rarity = Item.Rarity;
            transaction.FrameType = Item.FrameType;
            transaction.Corrupted = Item.Corrupted;
            transaction.IconUrl = Item.Icon;

            // Serialize mod arrays to JSON for storage
            if (Item.ExplicitMods != null && Item.ExplicitMods.Length > 0)
                transaction.ExplicitMods = System.Text.Json.JsonSerializer.Serialize(Item.ExplicitMods);

            if (Item.ImplicitMods != null && Item.ImplicitMods.Length > 0)
                transaction.ImplicitMods = System.Text.Json.JsonSerializer.Serialize(Item.ImplicitMods);

            if (Item.CraftedMods != null && Item.CraftedMods.Length > 0)
                transaction.CraftedMods = System.Text.Json.JsonSerializer.Serialize(Item.CraftedMods);

            // Serialize extended mod details (tiers, affix names, magnitudes)
            if (Item.Extended?.Mods != null)
                transaction.ModDetails = System.Text.Json.JsonSerializer.Serialize(Item.Extended.Mods);

            // Store clipboard text for full item recreation
            if (!string.IsNullOrEmpty(Item.Extended?.Text))
                transaction.ClipboardText = Item.Extended.Text;

            // Comprehensive data capture (v3)
            // Serialize item properties (armor, damage, attack speed, etc.)
            if (Item.Properties != null && Item.Properties.Length > 0)
                transaction.ItemProperties = System.Text.Json.JsonSerializer.Serialize(Item.Properties);

            // Serialize item requirements (level, str, dex, int)
            if (Item.Requirements != null && Item.Requirements.Length > 0)
                transaction.ItemRequirements = System.Text.Json.JsonSerializer.Serialize(Item.Requirements);

            // Serialize socket information
            if (Item.Sockets != null && Item.Sockets.Length > 0)
                transaction.ItemSockets = System.Text.Json.JsonSerializer.Serialize(Item.Sockets);

            // Additional mod types
            if (Item.EnchantMods != null && Item.EnchantMods.Length > 0)
                transaction.EnchantMods = System.Text.Json.JsonSerializer.Serialize(Item.EnchantMods);

            if (Item.FracturedMods != null && Item.FracturedMods.Length > 0)
                transaction.FracturedMods = System.Text.Json.JsonSerializer.Serialize(Item.FracturedMods);

            // Item state flags
            transaction.Identified = Item.Identified;
            transaction.Verified = Item.Verified;
            transaction.ItemWidth = Item.Width > 0 ? Item.Width : 1;
            transaction.ItemHeight = Item.Height > 0 ? Item.Height : 1;
            transaction.ItemNote = Item.Note;

            // Mod hashes for trade API matching
            if (Item.Extended?.Hashes != null)
                transaction.ModHashes = System.Text.Json.JsonSerializer.Serialize(Item.Extended.Hashes);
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
            transaction.CounterpartyRealm = counterparty.Realm;
            transaction.CounterpartyLastCharacter = counterparty.LastCharacterName;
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
/// Item information in a trade entry.
/// Full item data is only available for recent trades (~24-48 hours).
/// Older trades will have minimal data as GGG purges detailed item info.
/// </summary>
public sealed class TradeHistoryItem
{
    // Basic item info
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

    // Item level and rarity
    [JsonPropertyName("ilvl")]
    public int ItemLevel { get; set; }

    [JsonPropertyName("rarity")]
    public string Rarity { get; set; }

    [JsonPropertyName("frameType")]
    public int FrameType { get; set; }

    // Item state flags
    [JsonPropertyName("identified")]
    public bool Identified { get; set; }

    [JsonPropertyName("verified")]
    public bool Verified { get; set; }

    [JsonPropertyName("corrupted")]
    public bool Corrupted { get; set; }

    // Inventory dimensions
    [JsonPropertyName("w")]
    public int Width { get; set; }

    [JsonPropertyName("h")]
    public int Height { get; set; }

    // Price note (e.g., "~b/o 10 chaos")
    [JsonPropertyName("note")]
    public string Note { get; set; }

    [JsonPropertyName("league")]
    public string League { get; set; }

    // Item properties (armor, damage, attack speed, etc.)
    [JsonPropertyName("properties")]
    public TradeHistoryProperty[] Properties { get; set; }

    // Item requirements (level, str, dex, int)
    [JsonPropertyName("requirements")]
    public TradeHistoryProperty[] Requirements { get; set; }

    // Socket information
    [JsonPropertyName("sockets")]
    public TradeHistorySocket[] Sockets { get; set; }

    // Mods - simple string arrays
    [JsonPropertyName("explicitMods")]
    public string[] ExplicitMods { get; set; }

    [JsonPropertyName("implicitMods")]
    public string[] ImplicitMods { get; set; }

    [JsonPropertyName("craftedMods")]
    public string[] CraftedMods { get; set; }

    [JsonPropertyName("enchantMods")]
    public string[] EnchantMods { get; set; }

    [JsonPropertyName("fracturedMods")]
    public string[] FracturedMods { get; set; }

    // Extended data with mod tiers and details
    [JsonPropertyName("extended")]
    public TradeHistoryItemExtended Extended { get; set; }
}

/// <summary>
/// Extended item data containing detailed mod information with tiers
/// </summary>
public sealed class TradeHistoryItemExtended
{
    /// <summary>
    /// Detailed mod data with tiers and affix names
    /// </summary>
    [JsonPropertyName("mods")]
    public TradeHistoryModData Mods { get; set; }

    /// <summary>
    /// Mod hashes for trade API matching
    /// </summary>
    [JsonPropertyName("hashes")]
    public TradeHistoryModHashes Hashes { get; set; }

    /// <summary>
    /// Base64 encoded clipboard text
    /// </summary>
    [JsonPropertyName("text")]
    public string Text { get; set; }
}

/// <summary>
/// Container for explicit and implicit mod details
/// </summary>
public sealed class TradeHistoryModData
{
    [JsonPropertyName("explicit")]
    public TradeHistoryModDetail[] Explicit { get; set; }

    [JsonPropertyName("implicit")]
    public TradeHistoryModDetail[] Implicit { get; set; }

    [JsonPropertyName("crafted")]
    public TradeHistoryModDetail[] Crafted { get; set; }

    [JsonPropertyName("enchant")]
    public TradeHistoryModDetail[] Enchant { get; set; }

    [JsonPropertyName("fractured")]
    public TradeHistoryModDetail[] Fractured { get; set; }
}

/// <summary>
/// Detailed mod information including tier and affix name
/// </summary>
public sealed class TradeHistoryModDetail
{
    /// <summary>
    /// Affix name (e.g., "Shimmering", "of the Jaguar")
    /// </summary>
    [JsonPropertyName("name")]
    public string Name { get; set; }

    /// <summary>
    /// Tier indicator (e.g., "P1" for prefix tier 1, "S1" for suffix tier 1)
    /// </summary>
    [JsonPropertyName("tier")]
    public string Tier { get; set; }

    /// <summary>
    /// Required level for the mod
    /// </summary>
    [JsonPropertyName("level")]
    public int Level { get; set; }

    /// <summary>
    /// Value magnitudes for the mod
    /// </summary>
    [JsonPropertyName("magnitudes")]
    public TradeHistoryModMagnitude[] Magnitudes { get; set; }
}

/// <summary>
/// Mod value magnitude information
/// </summary>
public sealed class TradeHistoryModMagnitude
{
    /// <summary>
    /// Hash identifier for the mod line
    /// </summary>
    [JsonPropertyName("hash")]
    public string Hash { get; set; }

    /// <summary>
    /// Minimum value (as string to handle decimals)
    /// </summary>
    [JsonPropertyName("min")]
    public string Min { get; set; }

    /// <summary>
    /// Maximum value (as string to handle decimals)
    /// </summary>
    [JsonPropertyName("max")]
    public string Max { get; set; }
}

/// <summary>
/// Container for mod hash arrays
/// </summary>
public sealed class TradeHistoryModHashes
{
    [JsonPropertyName("explicit")]
    public object[][] Explicit { get; set; }

    [JsonPropertyName("implicit")]
    public object[][] Implicit { get; set; }

    [JsonPropertyName("crafted")]
    public object[][] Crafted { get; set; }

    [JsonPropertyName("enchant")]
    public object[][] Enchant { get; set; }

    [JsonPropertyName("fractured")]
    public object[][] Fractured { get; set; }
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

/// <summary>
/// Property line (e.g., "Physical Damage: 50-80", "Level: 70")
/// </summary>
public sealed class TradeHistoryProperty
{
    [JsonPropertyName("name")]
    public string Name { get; set; }

    /// <summary>
    /// Values array - each element is [value, displayMode]
    /// </summary>
    [JsonPropertyName("values")]
    public object[][] Values { get; set; }

    [JsonPropertyName("displayMode")]
    public int DisplayMode { get; set; }

    /// <summary>
    /// Property type identifier
    /// </summary>
    [JsonPropertyName("type")]
    public int Type { get; set; }
}

/// <summary>
/// Socket information with color and group (link)
/// </summary>
public sealed class TradeHistorySocket
{
    /// <summary>
    /// Group index - sockets in same group are linked
    /// </summary>
    [JsonPropertyName("group")]
    public int Group { get; set; }

    /// <summary>
    /// Attribute: "S"=Str(R), "D"=Dex(G), "I"=Int(B), "G"=White, "A"=Abyss, "DV"=Delve
    /// </summary>
    [JsonPropertyName("attr")]
    public string Attr { get; set; }

    /// <summary>
    /// Socket color: "R", "G", "B", "W", "A", "DV"
    /// </summary>
    [JsonPropertyName("sColour")]
    public string SColour { get; set; }
}
