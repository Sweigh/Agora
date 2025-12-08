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
                    synced_at INTEGER NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_timestamp ON transactions(timestamp);
                CREATE INDEX IF NOT EXISTS idx_league ON transactions(league);
                CREATE INDEX IF NOT EXISTS idx_game_version ON transactions(game_version);
                CREATE INDEX IF NOT EXISTS idx_currency ON transactions(price_currency);
                CREATE INDEX IF NOT EXISTS idx_action ON transactions(action);
            ";
            cmd.ExecuteNonQuery();

            DebugLogger.WriteLine($"[MerchantHistoryRepo] Database initialized at: {_databasePath}");
        }
        catch (Exception ex)
        {
            DebugLogger.WriteException("[MerchantHistoryRepo] Database initialization failed", ex);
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
                     raw_json, synced_at)
                    VALUES
                    (@id, @timestamp, @league, @game_version, @action, @item_name, @item_type,
                     @item_description, @quantity, @price_amount, @price_currency, @counterparty,
                     @raw_json, @synced_at)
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
                           raw_json, synced_at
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
            SyncedAt = DateTimeOffset.FromUnixTimeSeconds(reader.GetInt64(13)).UtcDateTime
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
