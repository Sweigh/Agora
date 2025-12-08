using System;
using System.Runtime.Serialization;
using System.Text.Json.Serialization;

namespace Agora.Library.Models.Serializable;

[DataContract(Name = "options")]
public sealed class ConfigOption
{
    [DataMember(Name = "league")]
    [JsonPropertyName("league")]
    public string League { get; set; } = null;

    [DataMember(Name = "language")]
    [JsonPropertyName("language")]
    public int Language { get; set; } = 0;

    [DataMember(Name = "gateway")]
    [JsonPropertyName("gateway")]
    public int Gateway { get; set; } = 0;

    /// <summary>
    /// Specify poe version used
    /// </summary>
    /// <remarks>
    /// poe1=0, poe2=1 
    /// </remarks>
    [DataMember(Name = "gameversion")]
    [JsonPropertyName("gameversion")]
    public int GameVersion { get; set; } = 0;

    [DataMember(Name = "scale")]
    [JsonPropertyName("scale")]
    public double Scale { get; set; } = 1.0;

    [DataMember(Name = "search_fetch_detail")]
    [JsonPropertyName("search_fetch_detail")]
    public int SearchFetchDetail { get; set; } = 20;

    [DataMember(Name = "search_fetch_bulk")]
    [JsonPropertyName("search_fetch_bulk")]
    public int SearchFetchBulk { get; set; } = 20;

    [DataMember(Name = "timeout_api_trade")]
    [JsonPropertyName("timeout_api_trade")]
    public int TimeoutTradeApi { get; set; } = 10; // GGG apis trade and fetch

    [DataMember(Name = "search_before_day")]
    [JsonPropertyName("search_before_day")]
    public int SearchBeforeDay { get; set; } = 0;

    [DataMember(Name = "default_market_index")]
    [JsonPropertyName("default_market_index")]
    public int DefaultMarketIndex { get; set; } = 0;

    [DataMember(Name = "search_by_type")]
    [JsonPropertyName("search_by_type")]
    public bool SearchByType { get; set; } = false;

    [DataMember(Name = "auto_check_non_uniques")]
    [JsonPropertyName("auto_check_non_uniques")]
    public bool AutoCheckNonUniques { get; set; } = false;

    [DataMember(Name = "auto_check_uniques")]
    [JsonPropertyName("auto_check_uniques")]
    public bool AutoCheckUniques { get; set; } = false;

    [DataMember(Name = "auto_check_crafted")]
    [JsonPropertyName("auto_check_crafted")]
    public bool AutoCheckCrafted { get; set; } = false;

    [DataMember(Name = "auto_check_corruptions")]
    [JsonPropertyName("auto_check_corruptions")]
    public bool AutoCheckCorruptions { get; set; } = false;

    [DataMember(Name = "auto_check_implicits")]
    [JsonPropertyName("auto_check_implicits")]
    public bool AutoCheckImplicits { get; set; } = false;

    [DataMember(Name = "auto_check_enchants")]
    [JsonPropertyName("auto_check_enchants")]
    public bool AutoCheckEnchants { get; set; } = false;

    [DataMember(Name = "auto_select_pseudo")]
    [JsonPropertyName("auto_select_pseudo")]
    public bool AutoSelectPseudo { get; set; } = false;

    [DataMember(Name = "auto_select_corrupt")]
    [JsonPropertyName("auto_select_corrupt")]
    public bool AutoSelectCorrupt { get; set; } = false;

    [DataMember(Name = "auto_select_life")]
    [JsonPropertyName("auto_select_life")]
    public bool AutoSelectLife { get; set; } = false;

    [DataMember(Name = "auto_select_global_es")]
    [JsonPropertyName("auto_select_global_es")]
    public bool AutoSelectGlobalEs { get; set; } = false;

    [DataMember(Name = "auto_select_resists")]
    [JsonPropertyName("auto_select_resists")]
    public bool AutoSelectRes { get; set; } = false;

    [DataMember(Name = "auto_select_areseva")]
    [JsonPropertyName("auto_select_areseva")]
    public bool AutoSelectArEsEva { get; set; } = false;

    [DataMember(Name = "auto_select_dps")]
    [JsonPropertyName("auto_select_dps")]
    public bool AutoSelectDps { get; set; } = false;

    [DataMember(Name = "auto_select_mintiervalue")]
    [JsonPropertyName("auto_select_mintiervalue")]
    public bool AutoSelectMinTierValue { get; set; } = false;

    [DataMember(Name = "auto_select_minpercentevalue")]
    [JsonPropertyName("auto_select_minpercentvalue")]
    public bool AutoSelectMinPercentValue { get; set; } = false;

    [DataMember(Name = "ctrl_wheel")]
    [JsonPropertyName("ctrl_wheel")]
    public bool CtrlWheel { get; set; } = false;

    [DataMember(Name = "check_updates")]
    [JsonPropertyName("check_updates")]
    public bool CheckUpdates { get; set; } = false;

    [DataMember(Name = "check_filters")]
    [JsonPropertyName("check_filters")]
    public bool CheckFilters { get; set; } = false;

    [DataMember(Name = "disable_startup_message")]
    [JsonPropertyName("disable_startup_message")]
    public bool DisableStartupMessage { get; set; } = false;

    [DataMember(Name = "hide_same_occurs")]
    [JsonPropertyName("hide_same_occurs")]
    public bool HideSameOccurs { get; set; } = false;

    [DataMember(Name = "devmod")]
    [JsonPropertyName("devmod")]
    public bool DevMode { get; set; } = false;

    [DataMember(Name = "autopaste")]
    [JsonPropertyName("autopaste")]
    public bool Autopaste { get; set; } = false;

    [DataMember(Name = "autoclose")]
    [JsonPropertyName("autoclose")]
    public bool Autoclose { get; set; } = false;

    [DataMember(Name = "opacity")]
    [JsonPropertyName("opacity")]
    public double Opacity { get; set; } = 100;

    [DataMember(Name = "ninja_map_generation")]
    [JsonPropertyName("ninja_map_generation")]
    public string NinjaMapGeneration { get; set; } = null;

    [DataMember(Name = "rate_limit_enabled")]
    [JsonPropertyName("rate_limit_enabled")]
    public bool RateLimitEnabled { get; set; } = true;

    [DataMember(Name = "rate_limit_max_requests")]
    [JsonPropertyName("rate_limit_max_requests")]
    public int RateLimitMaxRequests { get; set; } = 4; // Very conservative for PoE2

    [DataMember(Name = "rate_limit_window_seconds")]
    [JsonPropertyName("rate_limit_window_seconds")]
    public int RateLimitWindowSeconds { get; set; } = 10;

    [DataMember(Name = "rate_limit_retry_delay_ms")]
    [JsonPropertyName("rate_limit_retry_delay_ms")]
    public int RateLimitRetryDelayMs { get; set; } = 1000;

    [DataMember(Name = "rate_limit_max_retries")]
    [JsonPropertyName("rate_limit_max_retries")]
    public int RateLimitMaxRetries { get; set; } = 3;

    [DataMember(Name = "rate_limit_backoff_multiplier")]
    [JsonPropertyName("rate_limit_backoff_multiplier")]
    public double RateLimitBackoffMultiplier { get; set; } = 2.0;

    [DataMember(Name = "rate_limit_batch_fetch")]
    [JsonPropertyName("rate_limit_batch_fetch")]
    public bool RateLimitBatchFetch { get; set; } = true;

    [DataMember(Name = "enable_ninja_pricing")]
    [JsonPropertyName("enable_ninja_pricing")]
    public bool EnableNinjaPricing { get; set; } = true;

    [DataMember(Name = "ninja_pricing_refresh_interval")]
    [JsonPropertyName("ninja_pricing_refresh_interval")]
    public int NinjaPricingRefreshInterval { get; set; } = 5;

    [DataMember(Name = "ninja_pricing_cache_duration")]
    [JsonPropertyName("ninja_pricing_cache_duration")]
    public int NinjaPricingCacheDuration { get; set; } = 5;

    /// <summary>
    /// Path to PoE1 installation directory (e.g., "C:\Path of Exile")
    /// </summary>
    [DataMember(Name = "poe1_install_path")]
    [JsonPropertyName("poe1_install_path")]
    public string Poe1InstallPath { get; set; } = "";

    /// <summary>
    /// Path to PoE2 installation directory (e.g., "C:\Path of Exile 2")
    /// </summary>
    [DataMember(Name = "poe2_install_path")]
    [JsonPropertyName("poe2_install_path")]
    public string Poe2InstallPath { get; set; } = "";

    /// <summary>
    /// Saved main window X position (null = use default)
    /// </summary>
    [DataMember(Name = "window_left")]
    [JsonPropertyName("window_left")]
    public double? WindowLeft { get; set; }

    /// <summary>
    /// Saved main window Y position (null = use default)
    /// </summary>
    [DataMember(Name = "window_top")]
    [JsonPropertyName("window_top")]
    public double? WindowTop { get; set; }

    /// <summary>
    /// Default main window width in pixels
    /// </summary>
    [DataMember(Name = "window_width")]
    [JsonPropertyName("window_width")]
    public double WindowWidth { get; set; } = 500;

    /// <summary>
    /// Default main window height in pixels
    /// </summary>
    [DataMember(Name = "window_height")]
    [JsonPropertyName("window_height")]
    public double WindowHeight { get; set; } = 700;

    /// <summary>
    /// Window height for map check mode (CTRL+X) in pixels
    /// </summary>
    [DataMember(Name = "map_check_window_height")]
    [JsonPropertyName("map_check_window_height")]
    public double MapCheckWindowHeight { get; set; } = 350;

    /// <summary>
    /// OAuth client ID for GGG API (from pathofexile.com/developer)
    /// </summary>
    [DataMember(Name = "oauth_client_id")]
    [JsonPropertyName("oauth_client_id")]
    public string OAuthClientId { get; set; } = "";

    /// <summary>
    /// Stored OAuth access token
    /// </summary>
    [DataMember(Name = "oauth_access_token")]
    [JsonPropertyName("oauth_access_token")]
    public string OAuthAccessToken { get; set; } = "";

    /// <summary>
    /// Stored OAuth refresh token
    /// </summary>
    [DataMember(Name = "oauth_refresh_token")]
    [JsonPropertyName("oauth_refresh_token")]
    public string OAuthRefreshToken { get; set; } = "";

    /// <summary>
    /// OAuth token expiry time
    /// </summary>
    [DataMember(Name = "oauth_token_expiry")]
    [JsonPropertyName("oauth_token_expiry")]
    public DateTime OAuthTokenExpiry { get; set; } = DateTime.MinValue;

    // ==================== Merchant History Settings ====================

    /// <summary>
    /// POESESSID cookie for GGG API authentication (session-based)
    /// </summary>
    [DataMember(Name = "poe_session_cookie")]
    [JsonPropertyName("poe_session_cookie")]
    public string PoeSessionCookie { get; set; } = "";

    /// <summary>
    /// Account name associated with the current session
    /// </summary>
    [DataMember(Name = "poe_session_account_name")]
    [JsonPropertyName("poe_session_account_name")]
    public string PoeSessionAccountName { get; set; } = "";

    /// <summary>
    /// Interval in minutes for background merchant history sync (0 = disabled)
    /// </summary>
    [DataMember(Name = "merchant_history_sync_interval_minutes")]
    [JsonPropertyName("merchant_history_sync_interval_minutes")]
    public int MerchantHistorySyncIntervalMinutes { get; set; } = 15;

    /// <summary>
    /// Last successful merchant history sync timestamp
    /// </summary>
    [DataMember(Name = "merchant_history_last_sync")]
    [JsonPropertyName("merchant_history_last_sync")]
    public DateTime MerchantHistoryLastSync { get; set; } = DateTime.MinValue;
}
