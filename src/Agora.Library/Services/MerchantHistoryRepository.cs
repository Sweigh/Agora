using System;
using System.Collections.Generic;
using System.IO;
using System.Threading.Tasks;
using Microsoft.Data.Sqlite;
using Microsoft.Extensions.DependencyInjection;
using Agora.Library.Models.MerchantHistory;
using Agora.Library.Shared;

namespace Agora.Library.Services;

/// <summary>
/// Repository for storing and querying merchant trade history using SQLite.
/// Database is stored in %APPDATA%\Agora\MerchantHistory.db
/// </summary>
public sealed class MerchantHistoryRepository : IDisposable
{
    private readonly IServiceProvider _serviceProvider;
    private readonly string _databasePath;
    private SqliteConnection _connection;
    private readonly object _dbLock = new object();

    public MerchantHistoryRepository(IServiceProvider serviceProvider)
    {
        _serviceProvider = serviceProvider;

        // Database in AppData alongside Config.json
        var appDataPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "Agora");
        Directory.CreateDirectory(appDataPath);
        _databasePath = Path.Combine(appDataPath, "MerchantHistory.db");

        InitializeDatabase();
    }

    /// <summary>
    /// Initializes the database and creates tables if they don't exist
    /// </summary>
    private void InitializeDatabase()
    {
        try
        {
            _connection = new SqliteConnection($"Data Source={_databasePath}");
            _connection.Open();

            using var cmd = _connection.CreateCommand();
            cmd.CommandText = @"
                CREATE TABLE IF NOT EXISTS transactions (
                    id TEXT PRIMARY KEY,
                    timestamp INTEGER NOT NULL,
                    league TEXT NOT NULL,
                    game_version INTEGER NOT NULL,
                    action TEXT,
                    item_name TEXT,
                    item_type TEXT,
                    item_description TEXT,
                    quantity INTEGER DEFAULT 1,
                    price_amount REAL,
                    price_currency TEXT,
                    counterparty TEXT,
                    raw_json TEXT,
                    synced_at INTEGER NOT NULL,
                    -- Full item data (v2) - only available for recent trades
                    item_level INTEGER DEFAULT 0,
                    rarity TEXT,
                    frame_type INTEGER DEFAULT 0,
                    corrupted INTEGER DEFAULT 0,
                    icon_url TEXT,
                    explicit_mods TEXT,
                    implicit_mods TEXT,
                    crafted_mods TEXT,
                    mod_details TEXT,
                    clipboard_text TEXT
                );

                CREATE INDEX IF NOT EXISTS idx_timestamp ON transactions(timestamp);
                CREATE INDEX IF NOT EXISTS idx_league ON transactions(league);
                CREATE INDEX IF NOT EXISTS idx_game_version ON transactions(game_version);
                CREATE INDEX IF NOT EXISTS idx_currency ON transactions(price_currency);
                CREATE INDEX IF NOT EXISTS idx_action ON transactions(action);
            ";
            cmd.ExecuteNonQuery();

            // Run schema migration for existing databases
            MigrateSchema();

            DebugLogger.WriteLine($"[MerchantHistoryRepo] Database initialized at: {_databasePath}");
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] Database initialization failed", ex);
        }
    }

    /// <summary>
    /// Migrates schema for existing databases by adding new columns if they don't exist
    /// </summary>
    private void MigrateSchema()
    {
        var newColumns = new[]
        {
            // v2 columns (Part 2)
            ("item_level", "INTEGER DEFAULT 0"),
            ("rarity", "TEXT"),
            ("frame_type", "INTEGER DEFAULT 0"),
            ("corrupted", "INTEGER DEFAULT 0"),
            ("icon_url", "TEXT"),
            ("explicit_mods", "TEXT"),
            ("implicit_mods", "TEXT"),
            ("crafted_mods", "TEXT"),
            ("mod_details", "TEXT"),
            ("clipboard_text", "TEXT"),
            // v3 columns (Part 3 - comprehensive data capture)
            ("item_properties", "TEXT"),
            ("item_requirements", "TEXT"),
            ("item_sockets", "TEXT"),
            ("enchant_mods", "TEXT"),
            ("fractured_mods", "TEXT"),
            ("identified", "INTEGER DEFAULT 1"),
            ("verified", "INTEGER DEFAULT 0"),
            ("item_width", "INTEGER DEFAULT 1"),
            ("item_height", "INTEGER DEFAULT 1"),
            ("item_note", "TEXT"),
            ("counterparty_realm", "TEXT"),
            ("counterparty_last_character", "TEXT"),
            ("mod_hashes", "TEXT")
        };

        foreach (var (columnName, columnDef) in newColumns)
        {
            try
            {
                using var cmd = _connection.CreateCommand();
                cmd.CommandText = $"ALTER TABLE transactions ADD COLUMN {columnName} {columnDef}";
                cmd.ExecuteNonQuery();
                DebugLogger.WriteLine($"[MerchantHistoryRepo] Added column: {columnName}");
            }
            catch (SqliteException ex) when (ex.Message.Contains("duplicate column name"))
            {
                // Column already exists - this is expected for existing databases
            }
            catch (Exception ex)
            {
                DebugLogger.WriteException($"[MerchantHistoryRepo] Failed to add column {columnName}", ex);
            }
        }
    }

    /// <summary>
    /// Upserts a list of transactions (insert or update if exists)
    /// </summary>
    public async Task<int> UpsertTransactionsAsync(IEnumerable<TradeTransaction> transactions)
    {
        var count = 0;

        try
        {
            lock (_dbLock)
            {
                using var transaction = _connection.BeginTransaction();
                using var cmd = _connection.CreateCommand();
                cmd.Transaction = transaction;

                cmd.CommandText = @"
                    INSERT OR REPLACE INTO transactions
                    (id, timestamp, league, game_version, action, item_name, item_type,
                     item_description, quantity, price_amount, price_currency, counterparty,
                     raw_json, synced_at,
                     item_level, rarity, frame_type, corrupted, icon_url,
                     explicit_mods, implicit_mods, crafted_mods, mod_details, clipboard_text,
                     item_properties, item_requirements, item_sockets,
                     enchant_mods, fractured_mods,
                     identified, verified, item_width, item_height, item_note,
                     counterparty_realm, counterparty_last_character, mod_hashes)
                    VALUES
                    (@id, @timestamp, @league, @game_version, @action, @item_name, @item_type,
                     @item_description, @quantity, @price_amount, @price_currency, @counterparty,
                     @raw_json, @synced_at,
                     @item_level, @rarity, @frame_type, @corrupted, @icon_url,
                     @explicit_mods, @implicit_mods, @crafted_mods, @mod_details, @clipboard_text,
                     @item_properties, @item_requirements, @item_sockets,
                     @enchant_mods, @fractured_mods,
                     @identified, @verified, @item_width, @item_height, @item_note,
                     @counterparty_realm, @counterparty_last_character, @mod_hashes)
                ";

                var pId = cmd.Parameters.Add("@id", SqliteType.Text);
                var pTimestamp = cmd.Parameters.Add("@timestamp", SqliteType.Integer);
                var pLeague = cmd.Parameters.Add("@league", SqliteType.Text);
                var pGameVersion = cmd.Parameters.Add("@game_version", SqliteType.Integer);
                var pAction = cmd.Parameters.Add("@action", SqliteType.Text);
                var pItemName = cmd.Parameters.Add("@item_name", SqliteType.Text);
                var pItemType = cmd.Parameters.Add("@item_type", SqliteType.Text);
                var pItemDesc = cmd.Parameters.Add("@item_description", SqliteType.Text);
                var pQuantity = cmd.Parameters.Add("@quantity", SqliteType.Integer);
                var pPriceAmount = cmd.Parameters.Add("@price_amount", SqliteType.Real);
                var pPriceCurrency = cmd.Parameters.Add("@price_currency", SqliteType.Text);
                var pCounterparty = cmd.Parameters.Add("@counterparty", SqliteType.Text);
                var pRawJson = cmd.Parameters.Add("@raw_json", SqliteType.Text);
                var pSyncedAt = cmd.Parameters.Add("@synced_at", SqliteType.Integer);
                // New full item data parameters (v2)
                var pItemLevel = cmd.Parameters.Add("@item_level", SqliteType.Integer);
                var pRarity = cmd.Parameters.Add("@rarity", SqliteType.Text);
                var pFrameType = cmd.Parameters.Add("@frame_type", SqliteType.Integer);
                var pCorrupted = cmd.Parameters.Add("@corrupted", SqliteType.Integer);
                var pIconUrl = cmd.Parameters.Add("@icon_url", SqliteType.Text);
                var pExplicitMods = cmd.Parameters.Add("@explicit_mods", SqliteType.Text);
                var pImplicitMods = cmd.Parameters.Add("@implicit_mods", SqliteType.Text);
                var pCraftedMods = cmd.Parameters.Add("@crafted_mods", SqliteType.Text);
                var pModDetails = cmd.Parameters.Add("@mod_details", SqliteType.Text);
                var pClipboardText = cmd.Parameters.Add("@clipboard_text", SqliteType.Text);
                // Comprehensive data capture parameters (v3)
                var pItemProperties = cmd.Parameters.Add("@item_properties", SqliteType.Text);
                var pItemRequirements = cmd.Parameters.Add("@item_requirements", SqliteType.Text);
                var pItemSockets = cmd.Parameters.Add("@item_sockets", SqliteType.Text);
                var pEnchantMods = cmd.Parameters.Add("@enchant_mods", SqliteType.Text);
                var pFracturedMods = cmd.Parameters.Add("@fractured_mods", SqliteType.Text);
                var pIdentified = cmd.Parameters.Add("@identified", SqliteType.Integer);
                var pVerified = cmd.Parameters.Add("@verified", SqliteType.Integer);
                var pItemWidth = cmd.Parameters.Add("@item_width", SqliteType.Integer);
                var pItemHeight = cmd.Parameters.Add("@item_height", SqliteType.Integer);
                var pItemNote = cmd.Parameters.Add("@item_note", SqliteType.Text);
                var pCounterpartyRealm = cmd.Parameters.Add("@counterparty_realm", SqliteType.Text);
                var pCounterpartyLastChar = cmd.Parameters.Add("@counterparty_last_character", SqliteType.Text);
                var pModHashes = cmd.Parameters.Add("@mod_hashes", SqliteType.Text);

                foreach (var t in transactions)
                {
                    pId.Value = t.Id ?? Guid.NewGuid().ToString();
                    pTimestamp.Value = new DateTimeOffset(t.Timestamp).ToUnixTimeSeconds();
                    pLeague.Value = t.League ?? "";
                    pGameVersion.Value = t.GameVersion;
                    pAction.Value = t.Action ?? "";
                    pItemName.Value = t.ItemName ?? "";
                    pItemType.Value = t.ItemType ?? "";
                    pItemDesc.Value = t.ItemDescription ?? "";
                    pQuantity.Value = t.Quantity;
                    pPriceAmount.Value = (double)t.PriceAmount;
                    pPriceCurrency.Value = t.PriceCurrency ?? "";
                    pCounterparty.Value = t.CounterpartyName ?? "";
                    pRawJson.Value = t.RawJson ?? "";
                    pSyncedAt.Value = new DateTimeOffset(t.SyncedAt).ToUnixTimeSeconds();
                    // New full item data values
                    pItemLevel.Value = t.ItemLevel;
                    pRarity.Value = (object)t.Rarity ?? DBNull.Value;
                    pFrameType.Value = t.FrameType;
                    pCorrupted.Value = t.Corrupted ? 1 : 0;
                    pIconUrl.Value = (object)t.IconUrl ?? DBNull.Value;
                    pExplicitMods.Value = (object)t.ExplicitMods ?? DBNull.Value;
                    pImplicitMods.Value = (object)t.ImplicitMods ?? DBNull.Value;
                    pCraftedMods.Value = (object)t.CraftedMods ?? DBNull.Value;
                    pModDetails.Value = (object)t.ModDetails ?? DBNull.Value;
                    pClipboardText.Value = (object)t.ClipboardText ?? DBNull.Value;
                    // Comprehensive data capture values (v3)
                    pItemProperties.Value = (object)t.ItemProperties ?? DBNull.Value;
                    pItemRequirements.Value = (object)t.ItemRequirements ?? DBNull.Value;
                    pItemSockets.Value = (object)t.ItemSockets ?? DBNull.Value;
                    pEnchantMods.Value = (object)t.EnchantMods ?? DBNull.Value;
                    pFracturedMods.Value = (object)t.FracturedMods ?? DBNull.Value;
                    pIdentified.Value = t.Identified ? 1 : 0;
                    pVerified.Value = t.Verified ? 1 : 0;
                    pItemWidth.Value = t.ItemWidth;
                    pItemHeight.Value = t.ItemHeight;
                    pItemNote.Value = (object)t.ItemNote ?? DBNull.Value;
                    pCounterpartyRealm.Value = (object)t.CounterpartyRealm ?? DBNull.Value;
                    pCounterpartyLastChar.Value = (object)t.CounterpartyLastCharacter ?? DBNull.Value;
                    pModHashes.Value = (object)t.ModHashes ?? DBNull.Value;

                    cmd.ExecuteNonQuery();
                    count++;
                }

                transaction.Commit();
            }

            DebugLogger.WriteLine($"[MerchantHistoryRepo] Upserted {count} transactions");
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] Upsert failed", ex);
        }

        return count;
    }

    /// <summary>
    /// Queries transactions with optional filters
    /// </summary>
    public async Task<List<TradeTransaction>> QueryAsync(MerchantHistoryFilter filter = null)
    {
        var results = new List<TradeTransaction>();
        filter ??= new MerchantHistoryFilter();

        try
        {
            lock (_dbLock)
            {
                using var cmd = _connection.CreateCommand();
                var whereClauses = new List<string>();
                var parameters = new List<SqliteParameter>();

                // Build WHERE clause
                if (!string.IsNullOrEmpty(filter.League))
                {
                    whereClauses.Add("league = @league");
                    parameters.Add(new SqliteParameter("@league", filter.League));
                }

                if (filter.GameVersion.HasValue)
                {
                    whereClauses.Add("game_version = @game_version");
                    parameters.Add(new SqliteParameter("@game_version", filter.GameVersion.Value));
                }

                if (!string.IsNullOrEmpty(filter.Action))
                {
                    whereClauses.Add("action = @action");
                    parameters.Add(new SqliteParameter("@action", filter.Action));
                }

                if (!string.IsNullOrEmpty(filter.Currency))
                {
                    whereClauses.Add("price_currency = @currency");
                    parameters.Add(new SqliteParameter("@currency", filter.Currency));
                }

                if (!string.IsNullOrEmpty(filter.SearchText))
                {
                    whereClauses.Add("(item_name LIKE @search OR item_type LIKE @search)");
                    parameters.Add(new SqliteParameter("@search", $"%{filter.SearchText}%"));
                }

                if (filter.FromDate.HasValue)
                {
                    whereClauses.Add("timestamp >= @from_date");
                    parameters.Add(new SqliteParameter("@from_date",
                        new DateTimeOffset(filter.FromDate.Value).ToUnixTimeSeconds()));
                }

                if (filter.ToDate.HasValue)
                {
                    whereClauses.Add("timestamp <= @to_date");
                    parameters.Add(new SqliteParameter("@to_date",
                        new DateTimeOffset(filter.ToDate.Value).ToUnixTimeSeconds()));
                }

                // Build query
                var whereClause = whereClauses.Count > 0
                    ? "WHERE " + string.Join(" AND ", whereClauses)
                    : "";

                var orderBy = filter.SortDescending ? "DESC" : "ASC";
                var limit = filter.Limit > 0 ? $"LIMIT {filter.Limit}" : "";
                var offset = filter.Offset > 0 ? $"OFFSET {filter.Offset}" : "";

                cmd.CommandText = $@"
                    SELECT id, timestamp, league, game_version, action, item_name, item_type,
                           item_description, quantity, price_amount, price_currency, counterparty,
                           raw_json, synced_at,
                           item_level, rarity, frame_type, corrupted, icon_url,
                           explicit_mods, implicit_mods, crafted_mods, mod_details, clipboard_text,
                           item_properties, item_requirements, item_sockets,
                           enchant_mods, fractured_mods,
                           identified, verified, item_width, item_height, item_note,
                           counterparty_realm, counterparty_last_character, mod_hashes
                    FROM transactions
                    {whereClause}
                    ORDER BY timestamp {orderBy}
                    {limit} {offset}
                ";

                foreach (var p in parameters)
                {
                    cmd.Parameters.Add(p);
                }

                using var reader = cmd.ExecuteReader();
                while (reader.Read())
                {
                    results.Add(ReadTransaction(reader));
                }
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] Query failed", ex);
        }

        return results;
    }

    /// <summary>
    /// Gets summary statistics for a league
    /// </summary>
    public async Task<MerchantHistorySummary> GetSummaryAsync(string league = null, int? gameVersion = null)
    {
        var summary = new MerchantHistorySummary();

        try
        {
            lock (_dbLock)
            {
                var whereClauses = new List<string>();
                var parameters = new List<SqliteParameter>();

                if (!string.IsNullOrEmpty(league))
                {
                    whereClauses.Add("league = @league");
                    parameters.Add(new SqliteParameter("@league", league));
                }

                if (gameVersion.HasValue)
                {
                    whereClauses.Add("game_version = @game_version");
                    parameters.Add(new SqliteParameter("@game_version", gameVersion.Value));
                }

                var whereClause = whereClauses.Count > 0
                    ? "WHERE " + string.Join(" AND ", whereClauses)
                    : "";

                // Total count
                using (var cmd = _connection.CreateCommand())
                {
                    cmd.CommandText = $"SELECT COUNT(*) FROM transactions {whereClause}";
                    foreach (var p in parameters) cmd.Parameters.Add(p);
                    summary.TotalTransactions = Convert.ToInt32(cmd.ExecuteScalar());
                }

                // Sales count
                using (var cmd = _connection.CreateCommand())
                {
                    cmd.CommandText = $"SELECT COUNT(*) FROM transactions {whereClause} {(whereClauses.Count > 0 ? "AND" : "WHERE")} action = 'sold'";
                    foreach (var p in parameters) cmd.Parameters.Add(new SqliteParameter(p.ParameterName, p.Value));
                    summary.SalesCount = Convert.ToInt32(cmd.ExecuteScalar());
                }

                // Purchases count
                using (var cmd = _connection.CreateCommand())
                {
                    cmd.CommandText = $"SELECT COUNT(*) FROM transactions {whereClause} {(whereClauses.Count > 0 ? "AND" : "WHERE")} action = 'bought'";
                    foreach (var p in parameters) cmd.Parameters.Add(new SqliteParameter(p.ParameterName, p.Value));
                    summary.PurchasesCount = Convert.ToInt32(cmd.ExecuteScalar());
                }

                // Earnings by currency (sales only)
                using (var cmd = _connection.CreateCommand())
                {
                    cmd.CommandText = $@"
                        SELECT price_currency, SUM(price_amount * quantity) as total
                        FROM transactions
                        {whereClause} {(whereClauses.Count > 0 ? "AND" : "WHERE")} action = 'sold'
                        GROUP BY price_currency
                        ORDER BY total DESC
                    ";
                    foreach (var p in parameters) cmd.Parameters.Add(new SqliteParameter(p.ParameterName, p.Value));

                    using var reader = cmd.ExecuteReader();
                    while (reader.Read())
                    {
                        var currency = reader.GetString(0);
                        var total = reader.GetDecimal(1);
                        if (!string.IsNullOrEmpty(currency))
                        {
                            summary.EarningsByCurrency[currency] = total;
                        }
                    }
                }
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] GetSummary failed", ex);
        }

        return summary;
    }

    /// <summary>
    /// Gets distinct currencies used in transactions
    /// </summary>
    public async Task<List<string>> GetCurrenciesAsync(int? gameVersion = null)
    {
        var currencies = new List<string>();

        try
        {
            lock (_dbLock)
            {
                using var cmd = _connection.CreateCommand();

                var whereClause = "WHERE price_currency IS NOT NULL AND price_currency != ''";
                if (gameVersion.HasValue)
                {
                    whereClause += " AND game_version = @game_version";
                    cmd.Parameters.AddWithValue("@game_version", gameVersion.Value);
                }

                cmd.CommandText = $@"
                    SELECT DISTINCT price_currency
                    FROM transactions
                    {whereClause}
                    ORDER BY price_currency
                ";

                using var reader = cmd.ExecuteReader();
                while (reader.Read())
                {
                    currencies.Add(reader.GetString(0));
                }
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] GetCurrencies failed", ex);
        }

        return currencies;
    }

    /// <summary>
    /// Deletes all transactions for a league
    /// </summary>
    public async Task<int> DeleteByLeagueAsync(string league)
    {
        try
        {
            lock (_dbLock)
            {
                using var cmd = _connection.CreateCommand();
                cmd.CommandText = "DELETE FROM transactions WHERE league = @league";
                cmd.Parameters.AddWithValue("@league", league);
                var count = cmd.ExecuteNonQuery();
                DebugLogger.WriteLine($"[MerchantHistoryRepo] Deleted {count} transactions for league: {league}");
                return count;
            }
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] Delete failed", ex);
            return 0;
        }
    }

    private TradeTransaction ReadTransaction(SqliteDataReader reader)
    {
        return new TradeTransaction
        {
            Id = reader.GetString(0),
            Timestamp = DateTimeOffset.FromUnixTimeSeconds(reader.GetInt64(1)).UtcDateTime,
            League = reader.GetString(2),
            GameVersion = reader.GetInt32(3),
            Action = reader.IsDBNull(4) ? null : reader.GetString(4),
            ItemName = reader.IsDBNull(5) ? null : reader.GetString(5),
            ItemType = reader.IsDBNull(6) ? null : reader.GetString(6),
            ItemDescription = reader.IsDBNull(7) ? null : reader.GetString(7),
            Quantity = reader.IsDBNull(8) ? 1 : reader.GetInt32(8),
            PriceAmount = reader.IsDBNull(9) ? 0 : (decimal)reader.GetDouble(9),
            PriceCurrency = reader.IsDBNull(10) ? null : reader.GetString(10),
            CounterpartyName = reader.IsDBNull(11) ? null : reader.GetString(11),
            RawJson = reader.IsDBNull(12) ? null : reader.GetString(12),
            SyncedAt = DateTimeOffset.FromUnixTimeSeconds(reader.GetInt64(13)).UtcDateTime,
            // Full item data fields (v2)
            ItemLevel = reader.IsDBNull(14) ? 0 : reader.GetInt32(14),
            Rarity = reader.IsDBNull(15) ? null : reader.GetString(15),
            FrameType = reader.IsDBNull(16) ? 0 : reader.GetInt32(16),
            Corrupted = !reader.IsDBNull(17) && reader.GetInt32(17) != 0,
            IconUrl = reader.IsDBNull(18) ? null : reader.GetString(18),
            ExplicitMods = reader.IsDBNull(19) ? null : reader.GetString(19),
            ImplicitMods = reader.IsDBNull(20) ? null : reader.GetString(20),
            CraftedMods = reader.IsDBNull(21) ? null : reader.GetString(21),
            ModDetails = reader.IsDBNull(22) ? null : reader.GetString(22),
            ClipboardText = reader.IsDBNull(23) ? null : reader.GetString(23),
            // Comprehensive data capture fields (v3)
            ItemProperties = reader.IsDBNull(24) ? null : reader.GetString(24),
            ItemRequirements = reader.IsDBNull(25) ? null : reader.GetString(25),
            ItemSockets = reader.IsDBNull(26) ? null : reader.GetString(26),
            EnchantMods = reader.IsDBNull(27) ? null : reader.GetString(27),
            FracturedMods = reader.IsDBNull(28) ? null : reader.GetString(28),
            Identified = reader.IsDBNull(29) || reader.GetInt32(29) != 0,
            Verified = !reader.IsDBNull(30) && reader.GetInt32(30) != 0,
            ItemWidth = reader.IsDBNull(31) ? 1 : reader.GetInt32(31),
            ItemHeight = reader.IsDBNull(32) ? 1 : reader.GetInt32(32),
            ItemNote = reader.IsDBNull(33) ? null : reader.GetString(33),
            CounterpartyRealm = reader.IsDBNull(34) ? null : reader.GetString(34),
            CounterpartyLastCharacter = reader.IsDBNull(35) ? null : reader.GetString(35),
            ModHashes = reader.IsDBNull(36) ? null : reader.GetString(36)
        };
    }

    public void Dispose()
    {
        _connection?.Close();
        _connection?.Dispose();
    }
}

/// <summary>
/// Filter options for querying merchant history
/// </summary>
public sealed class MerchantHistoryFilter
{
    public string League { get; set; }
    public int? GameVersion { get; set; }
    public string Action { get; set; } // "sold" or "bought"
    public string Currency { get; set; }
    public string SearchText { get; set; }
    public DateTime? FromDate { get; set; }
    public DateTime? ToDate { get; set; }
    public bool SortDescending { get; set; } = true; // Newest first by default
    public int Limit { get; set; } = 100;
    public int Offset { get; set; } = 0;
}

/// <summary>
/// Summary statistics for merchant history
/// </summary>
public sealed class MerchantHistorySummary
{
    public int TotalTransactions { get; set; }
    public int SalesCount { get; set; }
    public int PurchasesCount { get; set; }
    public Dictionary<string, decimal> EarningsByCurrency { get; set; } = new();
}
