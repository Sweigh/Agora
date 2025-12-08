using System;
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
