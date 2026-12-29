/// How Kanso names itself to the services it asks for something: its own name and the
/// version being run, which comes from the build and so is never out of date.
pub const USER_AGENT: &str = concat!("KansoLauncher/", env!("CARGO_PKG_VERSION"));

pub mod accounts;
pub mod achievements;
#[cfg(target_os = "macos")]
mod apple_event;
pub mod art;
pub mod authenticode;
pub mod backup;
pub mod battery;
pub mod battlenet_account;
pub mod cleaner;
pub mod config;
pub mod db;
pub mod deals;
pub mod dlss;
pub mod emulators;
pub mod ea_account;
pub mod epic_account;
pub mod export;
pub mod gamepass;
pub mod gog_account;
pub mod guide_button;
pub mod i18n;
pub mod launch;
#[cfg(target_os = "macos")]
pub mod mac_app;
pub mod mac_bundle;
#[cfg(target_os = "macos")]
pub mod mac_update;
pub mod metadata;
pub mod models;
pub mod network;
pub mod news;
pub mod open_game;
pub mod owned;
pub mod pe_version;
pub mod platform;
pub mod playtime;
pub mod plugins;
pub mod power;
pub mod scanner;
pub mod secrets;
pub mod signin;
pub mod store;
pub mod store_app;
#[cfg(test)]
mod test_http;
pub mod theme;
pub mod ubisoft_account;
pub mod updater;
pub mod xbox_account;
pub mod vdf;
pub mod volume;
pub mod weather;

pub use achievements::{Achievement, GameAchievements};
pub use backup::{
    collect_backup_snapshot, export_backup_file, export_backup_snapshot, import_backup_file,
    is_auto_backup_due, list_auto_backups, resolve_auto_backup_dir, run_auto_backup,
    run_auto_backup_from_snapshot, AutoBackupEntry, BackupImportReport, BackupSnapshotData,
    BackupSummary,
};
pub use cleaner::{clean_game_title, is_placeholder_title};
pub use config::{
    export_collections_file, import_collections_file, sanitize_collections, AppConfig,
    AutoBackupConfig, CustomCollection, ExportDefaultsConfig, PluginState, SCANNABLE_PLATFORMS,
};
pub use db::LibraryDb;
pub use deals::{Deal, DealPageCache, DealQuery, DealSort, DealStore, DealsClient, DealsPage, FetchError};
pub use export::{
    format_game_share_card, format_library_export, write_library_export, ExportFormat,
    ExportLibraryOptions, DEFAULT_EXPORT_COLUMNS, EXPORT_COLUMNS,
};
pub use i18n::{current_language, set_language, Lang, T};
pub use metadata::{
    is_absent_cover_due, is_metadata_sync_due, needs_metadata, EnrichOutcome, MetadataClient, SgdbResolution,
    SteamAppSummary, SteamStoreLookup, SteamStoreMetadata, METADATA_RETRY_INTERVAL_MS,
};
pub use models::{
    is_absolute_local_path, is_allowed_profile_env_key, is_native_local_path, is_unc_path_str, now_timestamp_ms,
    sanitize_launch_profiles, sanitize_launch_uri, split_launch_args, DetectedGame,
    GameManualUpdate, GamePlatform, GameStatus, LaunchProfile, PlaySession, ScanReport,
    SgdbGameMatch, SourceScanOutput, MAX_LAUNCH_PROFILES,
};
pub use platform::{Os, PlatformFeatures};
pub use scanner::{find_emulators, scan_all_installed_games, scan_library};
pub use store::{standalone_ids_orphaned_by_config_change, LibraryStore};
pub use theme::Theme;
