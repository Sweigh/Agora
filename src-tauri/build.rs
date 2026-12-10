/// Every #[tauri::command] registered in generate_handler! must be listed here.
/// Defining an app manifest makes Tauri enforce the ACL for app commands, so a
/// command missing from this list (or from permissions/app-commands.toml) will be
/// rejected at runtime with "Command X not allowed by ACL".
///
/// Security: without an app manifest Tauri does NOT check app commands at all,
/// which let remote content in the embedded trade webview (pathofexile.com)
/// invoke any command. Capabilities only grant these to local app origins.
const COMMANDS: &[&str] = &[
    "show_without_focus",
    "hide_window",
    "get_click_through_state",
    "take_window_reveal",
    "take_pending_guide",
    "get_guide_state",
    "set_guide_progress",
    "get_example_item",
    "start_window_resize",
    "search_trade",
    "supersede_trade_searches",
    "fetch_results",
    "check_mod_searchability",
    "check_mod_value_kinds",
    "search_filters",
    "resolve_temple_rooms",
    "search_bases",
    "show_trade_webview",
    "hide_trade_webview",
    "resize_trade_webview",
    "check_trade_auth",
    "navigate_trade_login",
    "initiate_purchase",
    "get_leagues",
    "get_selected_league",
    "set_selected_league",
    "get_mod_tier",
    "set_mod_tier",
    "get_area_mods",
    "get_tablet_mods",
    "set_tablet_mod_marked",
    "get_trade_filter_defs",
    "record_area_mod_lines",
    "search_items",
    "build_trade_query",
    "search_trade_query",
    "resort_last_search",
    "list_saved_searches",
    "save_search",
    "delete_saved_search",
    "rename_saved_search_group",
    "get_saved_search_group_order",
    "set_saved_search_group_order",
    "decode_trade_url",
    "update_live_search",
    "list_alert_sounds",
    "import_alert_sound",
    "read_alert_sound",
    "delete_alert_sound",
    "get_window_pinned",
    "set_window_pinned",
    "get_cloudflare_check_state",
    "toast_clicked",
    "map_check_show",
    "map_check_set_tier",
    "map_check_set_tablet_mark",
    "map_check_open_full",
    "start_live_search",
    "stop_live_search",
    "restart_live_search",
    "remove_live_search",
    "list_live_searches",
    "refresh_listings",
    "get_stat_texts",
    "get_hotkeys",
    "set_hotkey",
    "apply_hotkeys",
    "suspend_hotkeys",
    "get_ui_transparency",
    "set_ui_transparency",
    "get_ui_solid_on_hover",
    "set_ui_solid_on_hover",
    "get_ui_solid_on_show",
    "set_ui_solid_on_show",
    "watch_outside_clicks",
    "get_text_scale",
    "get_support_info",
    "open_issue_page",
    "open_logs_folder",
    "send_report",
    "set_text_scale",
    "get_auto_close_on_blur",
    "set_auto_close_on_blur",
    "get_descriptive_affix_labels",
    "set_descriptive_affix_labels",
    "get_theme",
    "set_theme",
    "save_window_position",
    "save_window_size",
    "get_poe1_install_path",
    "set_poe1_install_path",
    "get_poe2_install_path",
    "set_poe2_install_path",
    "get_search_defaults",
    "set_search_defaults",
    "get_currency_favorites",
    "toggle_currency_favorite",
    "validate_install_path",
    "detect_install_path",
    "detect_active_game",
    "get_last_game_is_poe2",
    "set_last_game_is_poe2",
    "get_currency_history_timeframe",
    "set_currency_history_timeframe",
    "fetch_currency_pricing",
    "lookup_unique_price",
    "prefetch_unique_prices",
    "get_item_descriptions",
    "get_market_data",
    "get_autostart",
    "save_csv_export",
    "set_autostart",
    "save_market_data",
    "fetch_stash_tab_stacks",
    "fetch_currency_history",
    "convert_currency",
    "load_hourly_price_history",
    "load_price_history_items",
    "show_desktop_toast",
    "fetch_stash_tabs",
    "fetch_stash_tab_items",
    "get_stash_cached_items",
    "clear_stash_cache",
    "load_stash_cache",
    "save_stash_preferences",
    "get_stash_preferences",
    "set_poe_session",
    "get_poe_session",
    "clear_poe_session",
    "get_poe_session_status",
    "scan_poe2_listings",
    "cancel_poe2_listings_scan",
    "get_cached_poe2_listings",
    "get_poe2_scan_progress",
    "check_for_update",
    "get_update_status",
    "get_release_history",
    "get_game_data_status",
    "update_game_data_now",
    "get_new_leagues",
    "dismiss_new_leagues",
    "install_update",
    "open_download_page",
    "fetch_poe2_sold_history",
    "get_cached_poe2_sold_history",
];

fn main() {
    // `cargo test` on Windows: tauri-build links its app manifest (Common Controls
    // v6 dependency) into bin targets only, so the lib unit-test executable fails
    // at launch with STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139). Instead we disable
    // tauri-build's manifest and embed the SAME manifest (windows-app-manifest.xml,
    // copied from tauri-build's default) into every target via linker args.
    // Per tauri-build docs for WindowsAttributes::new_without_app_manifest.
    let mut attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        let manifest = std::env::current_dir()
            .expect("cwd")
            .join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        // Treat linker warnings as errors so a manifest problem can't slip through
        println!("cargo:rustc-link-arg=/WX");
    }

    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
