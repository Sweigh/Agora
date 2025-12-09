using System;
using System.Linq;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.MerchantHistory;

/// <summary>
/// Represents a single trade transaction from merchant history
/// </summary>
public sealed class TradeTransaction
{
    /// <summary>
    /// Unique identifier for this transaction
    /// </summary>
    public string Id { get; set; }

    /// <summary>
    /// Timestamp when the trade occurred
    /// </summary>
    public DateTime Timestamp { get; set; }

    /// <summary>
    /// League where the trade occurred
    /// </summary>
    public string League { get; set; }

    /// <summary>
    /// Game version (1 = PoE1, 2 = PoE2)
    /// </summary>
    public int GameVersion { get; set; }

    /// <summary>
    /// Action type: "sold" or "bought"
    /// </summary>
    public string Action { get; set; }

    /// <summary>
    /// Name of the item traded
    /// </summary>
    public string ItemName { get; set; }

    /// <summary>
    /// Base type of the item (e.g., "Heavy Belt", "Divine Orb")
    /// </summary>
    public string ItemType { get; set; }

    /// <summary>
    /// Full item description/text for display
    /// </summary>
    public string ItemDescription { get; set; }

    /// <summary>
    /// Quantity of items in this transaction
    /// </summary>
    public int Quantity { get; set; } = 1;

    /// <summary>
    /// Price amount
    /// </summary>
    public decimal PriceAmount { get; set; }

    /// <summary>
    /// Currency type (e.g., "divine", "chaos", "exalted")
    /// </summary>
    public string PriceCurrency { get; set; }

    /// <summary>
    /// Name of the other party in the trade
    /// </summary>
    public string CounterpartyName { get; set; }

    /// <summary>
    /// Raw JSON from the API (for debugging and future-proofing)
    /// </summary>
    public string RawJson { get; set; }

    /// <summary>
    /// When this record was synced from the API
    /// </summary>
    public DateTime SyncedAt { get; set; }

    // Full item data - only available for recent trades (~24-48 hours)
    // Older trades will have null/empty values as GGG purges detailed item info

    /// <summary>
    /// Item level
    /// </summary>
    public int ItemLevel { get; set; }

    /// <summary>
    /// Rarity string (e.g., "Rare", "Unique", "Magic")
    /// </summary>
    public string Rarity { get; set; }

    /// <summary>
    /// Frame type for rendering (0=Normal, 1=Magic, 2=Rare, 3=Unique, etc.)
    /// </summary>
    public int FrameType { get; set; }

    /// <summary>
    /// Whether the item is corrupted
    /// </summary>
    public bool Corrupted { get; set; }

    /// <summary>
    /// URL to the item icon
    /// </summary>
    public string IconUrl { get; set; }

    /// <summary>
    /// JSON array of explicit mod strings (e.g., ["+10 to Maximum Life", "20% increased Damage"])
    /// </summary>
    public string ExplicitMods { get; set; }

    /// <summary>
    /// JSON array of implicit mod strings
    /// </summary>
    public string ImplicitMods { get; set; }

    /// <summary>
    /// JSON array of crafted mod strings
    /// </summary>
    public string CraftedMods { get; set; }

    /// <summary>
    /// JSON object containing detailed mod information with tiers, affix names, and magnitudes
    /// </summary>
    public string ModDetails { get; set; }

    /// <summary>
    /// Base64 encoded clipboard text from extended data
    /// </summary>
    public string ClipboardText { get; set; }

    // Part 3: Comprehensive data capture for analytics

    /// <summary>
    /// JSON array of item properties (armor, damage, attack speed, etc.)
    /// </summary>
    public string ItemProperties { get; set; }

    /// <summary>
    /// JSON array of item requirements (level, str, dex, int)
    /// </summary>
    public string ItemRequirements { get; set; }

    /// <summary>
    /// JSON array of socket data (color, group/links)
    /// </summary>
    public string ItemSockets { get; set; }

    /// <summary>
    /// JSON array of enchant mod strings
    /// </summary>
    public string EnchantMods { get; set; }

    /// <summary>
    /// JSON array of fractured mod strings
    /// </summary>
    public string FracturedMods { get; set; }

    /// <summary>
    /// Whether item is identified
    /// </summary>
    public bool Identified { get; set; } = true;

    /// <summary>
    /// Whether item is verified (from trade API)
    /// </summary>
    public bool Verified { get; set; }

    /// <summary>
    /// Inventory width (1-2)
    /// </summary>
    public int ItemWidth { get; set; } = 1;

    /// <summary>
    /// Inventory height (1-4)
    /// </summary>
    public int ItemHeight { get; set; } = 1;

    /// <summary>
    /// Stash note/price tag (e.g., "~b/o 10 chaos")
    /// </summary>
    public string ItemNote { get; set; }

    /// <summary>
    /// Trading realm (e.g., "pc", "xbox", "playstation")
    /// </summary>
    public string CounterpartyRealm { get; set; }

    /// <summary>
    /// Last character name of the counterparty
    /// </summary>
    public string CounterpartyLastCharacter { get; set; }

    /// <summary>
    /// JSON object containing mod hashes for trade API matching
    /// </summary>
    public string ModHashes { get; set; }

    /// <summary>
    /// Computed property: whether full item data is available
    /// </summary>
    [JsonIgnore]
    public bool HasFullItemData =>
        !string.IsNullOrEmpty(ExplicitMods) ||
        !string.IsNullOrEmpty(ImplicitMods) ||
        !string.IsNullOrEmpty(ItemProperties) ||
        !string.IsNullOrEmpty(ItemSockets) ||
        ItemLevel > 0;

    /// <summary>
    /// Number of sockets (parsed from ItemSockets)
    /// </summary>
    [JsonIgnore]
    public int SocketCount => ParseSocketCount();

    /// <summary>
    /// Maximum link count (parsed from ItemSockets)
    /// </summary>
    [JsonIgnore]
    public int MaxLinkCount => ParseMaxLinks();

    private int ParseSocketCount()
    {
        if (string.IsNullOrEmpty(ItemSockets)) return 0;
        try
        {
            var sockets = System.Text.Json.JsonSerializer.Deserialize<TradeHistorySocket[]>(ItemSockets);
            return sockets?.Length ?? 0;
        }
        catch { return 0; }
    }

    private int ParseMaxLinks()
    {
        if (string.IsNullOrEmpty(ItemSockets)) return 0;
        try
        {
            var sockets = System.Text.Json.JsonSerializer.Deserialize<TradeHistorySocket[]>(ItemSockets);
            if (sockets == null || sockets.Length == 0) return 0;
            return sockets.GroupBy(s => s.Group).Max(g => g.Count());
        }
        catch { return 0; }
    }

    /// <summary>
    /// Computed property: was this a sale (we received currency)
    /// </summary>
    [JsonIgnore]
    public bool IsSale => Action?.Equals("sold", StringComparison.OrdinalIgnoreCase) ?? false;

    /// <summary>
    /// Computed property: was this a purchase (we spent currency)
    /// </summary>
    [JsonIgnore]
    public bool IsPurchase => Action?.Equals("bought", StringComparison.OrdinalIgnoreCase) ?? false;

    /// <summary>
    /// Display-friendly price string (e.g., "50 chaos", "2.5 divine")
    /// </summary>
    [JsonIgnore]
    public string PriceDisplay
    {
        get
        {
            if (PriceAmount == 0 || string.IsNullOrEmpty(PriceCurrency))
                return "N/A";

            // Format nicely - trim trailing zeros for decimals
            var amount = PriceAmount == Math.Floor(PriceAmount)
                ? ((int)PriceAmount).ToString()
                : PriceAmount.ToString("0.##");

            return $"{amount} {PriceCurrency}";
        }
    }

    /// <summary>
    /// Display-friendly item name (falls back to type if name is empty)
    /// </summary>
    [JsonIgnore]
    public string DisplayName => !string.IsNullOrEmpty(ItemName) ? ItemName : ItemType ?? "Unknown Item";
}
