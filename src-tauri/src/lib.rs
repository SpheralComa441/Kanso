mod accounts;
mod art;
mod big_picture;
mod console;
mod emulators;
mod guide;
mod playtime;
mod plugins;
mod browser_signin;
mod gamepass;
mod signin_window;
mod dlss;
mod news;
mod updater;
mod weather;

use kanso_core::deals::is_allowed_store_url;
use kanso_core::store_app::installed_app_address;
use kanso_core::theme::{
    delete_user_theme, export_theme_file, import_theme_file, list_user_themes, save_user_theme,
};
use kanso_core::{
    collect_backup_snapshot, current_language, export_backup_snapshot, export_collections_file,
    format_game_share_card, format_library_export, import_backup_file, import_collections_file,
    is_absent_cover_due, is_allowed_profile_env_key, is_auto_backup_due, is_metadata_sync_due,
    is_unc_path_str, list_auto_backups, now_timestamp_ms, resolve_auto_backup_dir,
    run_auto_backup_from_snapshot, sanitize_collections, sanitize_launch_uri, scan_library,
    set_language, split_launch_args, write_library_export, AppConfig, AutoBackupEntry,
    BackupImportReport, BackupSummary, Deal, DealPageCache, DealQuery, DealStore, DealsClient, DealsPage, DetectedGame,
    ExportLibraryOptions, GameManualUpdate, GamePlatform, GameStatus, Lang, LaunchProfile,
    LibraryDb, LibraryStore, MetadataClient, ScanReport, SgdbGameMatch, Theme, T,
};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

pub(crate) const GAME_UPDATED_EVENT: &str = "library:game-updated";
/// Several games changed at once (payload: the games as stored).
pub(crate) const GAMES_UPDATED_EVENT: &str = "library:games-updated";
/// Games left the library (entries a store's list was wrongly read into): their ids.
pub(crate) const GAMES_REMOVED_EVENT: &str = "library:games-removed";
/// Pause between two searches of the Steam store while matching a library to its pages.
const STORE_SEARCH_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);

/// Shared handle to the library database; commands lock it only around reads and writes,
/// never across network requests.
pub(crate) type SharedDb = Arc<Mutex<LibraryDb>>;


pub(crate) struct AppState {
    pub(crate) db: SharedDb,
    /// Problems found while opening the library at startup, reported with the first scan.
    startup_warnings: Mutex<Vec<String>>,
    /// The pages of deals read in the last half hour, for the Home page and the Store page.
    deals_cache: Arc<DealPageCache>,
    /// The last answer about the weather for the Home page.
    weather_cache: weather::WeatherCache,
    /// What is known about DLSS while Kanso runs: NVIDIA's newest version, the games that carry it.
    pub(crate) dlss_cache: dlss::DlssCache,
    /// The last news read from the feeds, and for which sources.
    pub(crate) news_cache: news::NewsCache,
    /// Games Kanso currently sees running, kept by the play time tracker.
    pub(crate) running_games: Arc<Mutex<Vec<String>>>,
    /// Shared active play-time session tracker, flushed cleanly when Kanso exits.
    pub(crate) playtime_tracker: playtime::SharedTracker,
    pub(crate) plugins: Arc<plugins::PluginHost>,
    /// The background pass that completes the library is under way: one at a time.
    completing_library: Arc<std::sync::atomic::AtomicBool>,
    /// It was asked for again while under way (someone just signed in to a store): once done,
    /// it starts over.
    complete_library_again: Arc<std::sync::atomic::AtomicBool>,
    /// Monotonically bumped on every language switch and metadata sync start so an older
    /// in-flight sync never writes previous-language metadata over a newer one.
    sync_generation: Arc<std::sync::atomic::AtomicU64>,
    /// The emulators the last scan found.
    pub(crate) emulators: emulators::SharedEmulators,
    /// Emulated games started from Kanso, for the play time tracker.
    pub(crate) emulated_sessions: emulators::EmulatedSessions,
    /// Whether Kanso is in Big Picture, and which game started from it is followed.
    pub(crate) big_picture: big_picture::SharedBigPicture,
    /// The Guide button of the controllers, listened to in Big Picture when the user wants it.
    pub(crate) guide: guide::Guide,
    /// The wide pictures and the logos Big Picture shows, and the ones being looked for.
    pub(crate) art: art::ArtDesk,
    /// Cached release check and in-flight state for in-app updates.
    pub(crate) updater_cache: Arc<updater::UpdaterCache>,
    /// Serializes manual and background automatic snapshot file writes without holding `db`.
    pub(crate) auto_backup_lock: Arc<Mutex<()>>,
    /// Serializes `config.json` read-modify-write sequences (always acquired before `db`).
    pub(crate) config_lock: Arc<Mutex<()>>,
    /// Bumped when `auto_backup` settings change so the background worker wakes immediately.
    auto_backup_wake: Arc<(Mutex<u64>, std::sync::Condvar)>,
}

/// Language used when none is configured yet (the UI picks one from the OS on first run).
pub(crate) const FALLBACK_LANGUAGE: Lang = Lang::En;

pub(crate) fn lock_db(db: &SharedDb) -> MutexGuard<'_, LibraryDb> {
    db.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn resolve_app_data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map_err(|e| format!("{}: {e}", T::AppDataUnavailable.s()))
}

pub(crate) fn resolve_config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(resolve_app_data_dir(app)?.join("config.json"))
}

/// The saved settings, or the defaults when they cannot be read.
pub(crate) fn load_config(app: &AppHandle) -> AppConfig {
    resolve_config_path(app)
        .ok()
        .and_then(|path| AppConfig::load_from_file(&path).ok())
        .unwrap_or_default()
}

fn resolve_covers_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(resolve_app_data_dir(app)?.join("covers"))
}

fn resolve_themes_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(resolve_app_data_dir(app)?.join("themes"))
}

fn resolve_backups_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(resolve_app_data_dir(app)?.join("backups"))
}

pub(crate) fn game_not_found(game_id: &str) -> String {
    format!("{}: {game_id}", T::GameNotFound.s())
}

/// Loads the one game a command works on as a single-entry store, so the merge rules in
/// [`LibraryStore`] apply to exactly what is in the database right now.
fn load_single_game_store(db: &LibraryDb, game_id: &str) -> Result<LibraryStore, String> {
    let game = db
        .get_game(game_id)?
        .ok_or_else(|| game_not_found(game_id))?;
    Ok(LibraryStore { games: vec![game] })
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Result<AppConfig, String> {
    let config_path = resolve_config_path(&app)?;
    AppConfig::load_from_file(&config_path)
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let config_path = resolve_config_path(&app)?;
    let (before, saved, orphaned_ids, folders_or_exes_changed) = {
        let _cfg_guard = state.config_lock.lock().unwrap_or_else(|p| p.into_inner());
        let before = load_config(&app);
        let saved = config.save_to_file(&config_path)?;
        let folders_or_exes_changed = saved.custom_folders != before.custom_folders
            || saved.custom_executables != before.custom_executables;
        let orphaned_ids = if folders_or_exes_changed {
            let db = lock_db(&state.db);
            let existing_games = db.load_games()?;
            let ids = kanso_core::standalone_ids_orphaned_by_config_change(
                &existing_games,
                &before.custom_folders,
                &before.custom_executables,
                &saved.custom_folders,
                &saved.custom_executables,
            );
            if !ids.is_empty() {
                db.delete_games(&ids)?;
            }
            ids
        } else {
            Vec::new()
        };
        (before, saved, orphaned_ids, folders_or_exes_changed)
    };
    if folders_or_exes_changed {
        dlss::invalidate_games(&state.dlss_cache);
    }
    if !orphaned_ids.is_empty() {
        let _ = app.emit(GAMES_REMOVED_EVENT, &orphaned_ids);
    }
    let before_bnet_gp = before.has_game_pass && !before.is_scanner_disabled("Battle.net");
    let saved_bnet_gp = saved.has_game_pass && !saved.is_scanner_disabled("Battle.net");
    let listed_catalog = before.game_pass_catalog;
    let before_lang = before.lang().unwrap_or(FALLBACK_LANGUAGE);
    let saved_lang = saved.lang().unwrap_or(FALLBACK_LANGUAGE);
    apply_language(&app, saved_lang);
    if saved_lang != before_lang {
        let translated = {
            let mut db = lock_db(&state.db);
            // Bump under the DB lock so no older in-flight sync can commit previous-language
            // metadata after this point, and immediately normalize known Steam genres.
            state
                .sync_generation
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            kanso_core::owned::translate_cached_genres(&mut db, saved_lang)
        };
        if !translated.is_empty() {
            let _ = app.emit(GAMES_UPDATED_EVENT, &translated);
        }
    }
    if saved_bnet_gp != before_bnet_gp {
        accounts::apply_game_pass(&app, &state.db, saved_bnet_gp);
    }
    if saved.game_pass_catalog != listed_catalog {
        gamepass::apply_setting(&app, &state.db, &state.config_lock, saved.game_pass_catalog);
    }
    if saved.emulators != before.emulators {
        if let Ok(mut known) = state.emulators.lock() {
            *known = None;
        }
    }
    guide::apply_setting(&app, saved.big_picture.guide_button);
    if saved.auto_backup != before.auto_backup {
        let (lock, cvar) = &*state.auto_backup_wake;
        if let Ok(mut seq) = lock.lock() {
            *seq = seq.wrapping_add(1);
            cvar.notify_all();
        }
    }
    // A plugin may have been switched on, or its settings changed
    state.plugins.wake_background_fill();
    if saved.plugins != before.plugins {
        // One that brings a library: its games join, change or leave with it
        plugins::sync_libraries_in_background(&app, &state);
    }
    Ok(saved)
}

/// Makes `lang` the language of backend messages and of the tray menu.
fn apply_language(app: &AppHandle, lang: Lang) {
    if lang == current_language() && app.tray_by_id(TRAY_ICON_ID).is_some() {
        return;
    }
    set_language(lang);
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY_ICON_ID), build_tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

#[tauri::command]
async fn scan_games(
    app: AppHandle,
    state: State<'_, AppState>,
    // The user asked for this scan: emulators are searched for on the disks as well
    thorough: Option<bool>,
) -> Result<ScanReport, String> {
    let config_path = resolve_config_path(&app)?;
    let config = AppConfig::load_from_file(&config_path)?;
    let db = Arc::clone(&state.db);
    let startup_warnings: Vec<String> = state
        .startup_warnings
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default();

    let emulators = Arc::clone(&state.emulators);
    let dlss_cache = Arc::clone(&state.dlss_cache);
    let emulators_file = emulators::remembered_file(&app);
    let steam_account_marker = resolve_app_data_dir(&app)
        .ok()
        .map(|dir| dir.join("steam_account"));
    let app_handle = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let (raw_report, found_emulators) =
            scan_library(&config, emulators_file.as_deref(), thorough.unwrap_or(false));
        if let Ok(mut known) = emulators.lock() {
            *known = Some(found_emulators);
        }
        dlss::invalidate_games(&dlss_cache);

        let steam_root = if config.is_scanner_disabled("steam") {
            None
        } else {
            kanso_core::scanner::steam::detect_steam_root()
        };
        let current_steam_account = steam_root
            .as_deref()
            .and_then(kanso_core::scanner::steam::steam_account_config_dir)
            .and_then(|cfg| {
                cfg.parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            });
        let prev_steam_account = steam_account_marker
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let same_steam_account = match (&prev_steam_account, &current_steam_account) {
            (Some(prev), Some(curr)) => prev == curr,
            _ => true,
        };
        let steam_ownership = steam_root
            .as_deref()
            .and_then(kanso_core::scanner::steam_licenses::read_steam_ownership);

        let (merged, removed_steam_ids) = {
            let mut db = lock_db(&db);
            let mut store = LibraryStore::load(&db)?;
            let before = store.games.clone();
            let (mut merged, renames) = store.merge_with_scan_tracking_renames(raw_report);
            db.replace_all_games_with_renames(&store.games, &renames)?;

            let mut db_changed = false;
            let mut removed_ids = Vec::new();
            if let Some(ownership) = steam_ownership.as_ref() {
                let (updated, removed) =
                    kanso_core::owned::reconcile_steam_ownership_in_db(&mut db, ownership);
                db_changed |= !updated.is_empty() || !removed.is_empty();
                removed_ids = removed;
            }
            if !kanso_core::owned::translate_cached_genres(
                &mut db,
                config.lang().unwrap_or(FALLBACK_LANGUAGE),
            )
            .is_empty()
            {
                db_changed = true;
            }
            if db_changed {
                merged.games = LibraryStore::load(&db)?.games;
            }

            // What Steam's own counters gained since the last scan becomes play history (only
            // when the active local Steam account is unchanged from the prior scan).
            if same_steam_account {
                let played = kanso_core::playtime::steam_sessions_between(
                    &before,
                    &merged.games,
                    now_timestamp_ms(),
                );
                for session in &played {
                    let _ = db.insert_play_session(session);
                }
            }

            merged.warnings.splice(0..0, startup_warnings);
            (merged, removed_ids)
        };
        if let (Some(marker), Some(curr)) = (&steam_account_marker, &current_steam_account) {
            if prev_steam_account.as_deref() != Some(curr.as_str()) {
                if let Some(parent) = marker.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(marker, curr);
            }
        }
        if !removed_steam_ids.is_empty() {
            let _ = app_handle.emit(GAMES_REMOVED_EVENT, &removed_steam_ids);
        }
        Ok(merged)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::ScanFailed.s()))?
}

/// Fills in missing covers, descriptions, genres and official names.
///
/// Games that are still incomplete after an attempt are retried at most once a day; pass
/// `retry_now` when the user explicitly asked (manual scan, new API key).
#[tauri::command]
async fn sync_library_metadata(
    app: AppHandle,
    state: State<'_, AppState>,
    retry_now: bool,
) -> Result<ScanReport, String> {
    let config_path = resolve_config_path(&app)?;
    let covers_dir = resolve_covers_dir(&app)?;
    let config = AppConfig::load_from_file(&config_path)?;
    let db = Arc::clone(&state.db);
    let sync_generation = Arc::clone(&state.sync_generation);
    let app_handle = app.clone();
    let plugin_host = Arc::clone(&state.plugins);

    tauri::async_runtime::spawn_blocking(move || {
        use std::sync::atomic::Ordering;

        let has_api_key = config.has_api_key();
        let lang = config.lang().unwrap_or(FALLBACK_LANGUAGE);
        let now = now_timestamp_ms();

        // Claim the latest generation under the DB lock so any earlier pass stops before
        // writing again, and immediately heal any cached foreign Steam genres.
        let (my_gen, normalized) = {
            let mut db = lock_db(&db);
            let generation = sync_generation.fetch_add(1, Ordering::SeqCst) + 1;
            let normalized = kanso_core::owned::translate_cached_genres(&mut db, lang);
            (generation, normalized)
        };
        let is_stale = || sync_generation.load(Ordering::SeqCst) != my_gen;
        if !normalized.is_empty() && !is_stale() {
            let _ = app_handle.emit(GAMES_UPDATED_EVENT, &normalized);
        }

        let client = MetadataClient::new().with_language(lang);
        let api_key = has_api_key.then_some(config.steamgriddb_api_key.as_str());

        // The games the plugins' libraries bring join first, so that what follows looks for
        // their covers and details as for any other game. A plugin that fails is a line for
        // the user and takes nothing away
        let plugin_warnings = if is_stale() {
            Vec::new()
        } else {
            plugins::sync_libraries(&app_handle, &db, &plugin_host, &config, retry_now)
        };

        if !is_stale() {
            // Reconcile Steam family / owned licences and bring in uninstalled games up front
            // (fifty apps per request), before the slower per-game cover pass below, so
            // switching Steam families or acquiring a game updates the UI immediately.
            if !config.is_scanner_disabled("steam") {
                if let Some(steam_root) = kanso_core::scanner::steam::detect_steam_root() {
                    let play_stats = kanso_core::scanner::steam::read_steam_play_stats(&steam_root);
                    let ownership =
                        kanso_core::scanner::steam_licenses::read_steam_ownership(&steam_root);
                    if let Some(ow) = ownership.as_ref() {
                        let (updated_ow, removed_ow) =
                            kanso_core::owned::reconcile_steam_ownership(&db, ow);
                        if !removed_ow.is_empty() && !is_stale() {
                            let _ = app_handle.emit(GAMES_REMOVED_EVENT, &removed_ow);
                        }
                        if !updated_ow.is_empty() && !is_stale() {
                            let _ = app_handle.emit(GAMES_UPDATED_EVENT, &updated_ow);
                        }
                    }
                    let owned_apps = ownership
                        .as_ref()
                        .filter(|ow| ow.can_prune_unlicensed())
                        .map(|ow| ow.owned_apps().clone())
                        .unwrap_or_else(|| {
                            kanso_core::scanner::steam_packages::read_owned_steam_apps(&steam_root)
                        });
                    kanso_core::owned::sync_steam_library_with_ownership(
                        &db,
                        &client,
                        kanso_core::owned::SteamLibrarySnapshot {
                            play_stats: &play_stats,
                            owned_apps: &owned_apps,
                            ownership: ownership.as_ref(),
                        },
                        now,
                        &is_stale,
                        |batch| {
                            if !is_stale() {
                                let _ = app_handle.emit(GAMES_UPDATED_EVENT, batch);
                            }
                        },
                    );
                }
            }
            // The clients of Epic, GOG Galaxy and Ubisoft Connect name the account's games in
            // their own local records: those join too, with no sign-in and no request
            let client_owned = kanso_core::owned::merge_owned_games(
                &db,
                kanso_core::scanner::read_owned_games_from_clients_for(&config),
                now,
            );
            if !client_owned.is_empty() && !is_stale() {
                let _ = app_handle.emit(GAMES_UPDATED_EVENT, &client_owned);
            }
            // With Game Pass, as the user says in the settings: the games it makes installable
            // on Battle.net, from the list Kanso ships with
            if config.has_game_pass && !config.is_scanner_disabled("Battle.net") {
                let gp_owned = kanso_core::owned::merge_owned_games(
                    &db,
                    kanso_core::battlenet_account::game_pass_games(),
                    now,
                );
                if !gp_owned.is_empty() && !is_stale() {
                    let _ = app_handle.emit(GAMES_UPDATED_EVENT, &gp_owned);
                }
            }
            // Genres, tags and descriptions for uninstalled games come fifty per request
            let absent_changed =
                kanso_core::owned::sync_absent_game_details_cancellable(&db, &client, now, &is_stale);
            if !absent_changed.is_empty() && !is_stale() {
                let _ = app_handle.emit(GAMES_UPDATED_EVENT, &absent_changed);
            }
        }

        // Installed games that only need a language refresh go fifty per request through
        // `IStoreBrowseService`, avoiding per-app `appdetails` rate limits.
        let batch_translated = kanso_core::owned::sync_installed_game_translations(
            &db,
            &client,
            has_api_key,
            now,
            retry_now,
            &is_stale,
        );
        if !batch_translated.is_empty() && !is_stale() {
            let _ = app_handle.emit(GAMES_UPDATED_EVENT, &batch_translated);
        }

        let candidates: Vec<DetectedGame> = if is_stale() {
            Vec::new()
        } else {
            lock_db(&db)
                .load_games()?
                .into_iter()
                .filter(|game| is_metadata_sync_due(game, has_api_key, lang, now, retry_now))
                .collect()
        };

        for mut game in candidates {
            if is_stale() {
                break;
            }
            let game_id = game.id.clone();
            let base_updated_at = game.updated_at;
            let outcome = client.enrich_game_automatically(&mut game, api_key, &covers_dir);

            // Write back against the game's current row: favorites, visibility and manual
            // overrides changed while the requests were in flight are kept
            let committed = {
                let db = lock_db(&db);
                if is_stale() {
                    break;
                }
                let Ok(mut current) = load_single_game_store(&db, &game_id) else {
                    continue;
                };
                let committed =
                    current.commit_enriched_game_from(game, base_updated_at, outcome.auto_hidden);
                if let Some(updated) = &committed {
                    let _ = db.upsert_game(updated);
                }
                committed
            };

            if let Some(updated) = committed.filter(|_| outcome.changed && !is_stale()) {
                let _ = app_handle.emit(GAME_UPDATED_EVENT, updated);
            }
        }

        let final_store = LibraryStore::load(&lock_db(&db))?;
        if !is_stale() {
            // The library is settled: plugins that label the game cards can catch up quietly
            plugin_host.wake_background_fill();
        }
        let mut report = final_store.to_report();
        report.warnings = plugin_warnings;
        Ok(report)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::SyncFailed.s()))?
}

/// Looks up whatever a single game still lacks (description, genres, tags, a local copy of
/// its cover), whatever its state. Games that are not on disk are left out of the automatic
/// sync and are completed through this when their sheet is opened.
#[tauri::command]
async fn complete_game_details(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<DetectedGame, String> {
    let config_path = resolve_config_path(&app)?;
    let covers_dir = resolve_covers_dir(&app)?;
    let config = AppConfig::load_from_file(&config_path)?;
    let db = Arc::clone(&state.db);
    let sync_generation = Arc::clone(&state.sync_generation);
    let app_handle = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        use std::sync::atomic::Ordering;

        let my_gen = sync_generation.load(Ordering::SeqCst);
        let mut game = lock_db(&db)
            .get_game(&game_id)?
            .ok_or_else(|| game_not_found(&game_id))?;
        let base_updated_at = game.updated_at;
        let client =
            MetadataClient::new().with_language(config.lang().unwrap_or(FALLBACK_LANGUAGE));
        let api_key = config
            .has_api_key()
            .then_some(config.steamgriddb_api_key.as_str());
        let outcome = client.enrich_game_automatically(&mut game, api_key, &covers_dir);

        let (stored, committed_fresh) = {
            let db = lock_db(&db);
            let mut current = load_single_game_store(&db, &game_id)?;
            if sync_generation.load(Ordering::SeqCst) != my_gen {
                // Language or metadata sync changed while in flight: never write stale data
                (current.games.remove(0), false)
            } else {
                match current.commit_enriched_game_from(game, base_updated_at, outcome.auto_hidden)
                {
                    Some(updated) => {
                        db.upsert_game(&updated)?;
                        (updated, true)
                    }
                    // The user edited the game by hand meanwhile: their version stands
                    None => (current.games.remove(0), false),
                }
            }
        };
        if committed_fresh && outcome.changed && sync_generation.load(Ordering::SeqCst) == my_gen {
            let _ = app_handle.emit(GAME_UPDATED_EVENT, stored.clone());
        }
        Ok(stored)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::SyncFailed.s()))?
}

/// Covers looked for in one pass for games that are not on disk and came without one.
const ABSENT_COVERS_PER_PASS: usize = 60;

/// Looks for a cover for the games that are not installed and have none at all: their store
/// listed them without art. SteamGridDB is asked when a key is set, then Steam, for the page
/// carrying exactly the game's title. A game nobody has art for is asked about again after a
/// day. Each cover found reaches the interface as it is stored.
fn find_covers_for_absent_games(
    app: &AppHandle,
    db: &SharedDb,
    client: &MetadataClient,
    config: &AppConfig,
    covers_dir: &Path,
    is_cancelled: &impl Fn() -> bool,
) {
    let now = now_timestamp_ms();
    let api_key = config.has_api_key().then_some(config.steamgriddb_api_key.as_str());
    let due: Vec<DetectedGame> = lock_db(db)
        .load_games()
        .unwrap_or_default()
        .into_iter()
        .filter(|game| is_absent_cover_due(game, now, false))
        .take(ABSENT_COVERS_PER_PASS)
        .collect();

    for mut game in due {
        if is_cancelled() {
            break;
        }
        let found = client.find_missing_cover(&mut game, api_key, covers_dir);
        // Written against the game as it is now: only the cover and the note that it was
        // looked for; whatever else changed meanwhile stays
        let db = lock_db(db);
        let Ok(Some(mut current)) = db.get_game(&game.id) else {
            continue;
        };
        current.metadata_attempted_at = game.metadata_attempted_at;
        let stored = found && current.cover_path.is_none();
        if stored {
            current.cover_path = game.cover_path;
            current.steamgriddb_id = current.steamgriddb_id.or(game.steamgriddb_id);
            current.updated_at = game.updated_at;
        }
        if db.upsert_game(&current).is_ok() && stored {
            let _ = app.emit(GAME_UPDATED_EVENT, current);
        }
    }
}

/// The slow part of completing the library, apart from the sync so that it never holds it up:
/// 1. the games of the store accounts the user signed in to join the library (one question to
///    the store's catalog per item not seen before);
/// 2. the games of other stores that are not installed are matched to their Steam store page,
///    a few at a time, and given the genres, tags and description found there.
///
/// A library of a few hundred games takes some minutes the first time. What is completed
/// reaches the interface in batches through [`GAMES_UPDATED_EVENT`]. Each part stops quietly
/// while its store cannot be reached; what is left is picked up by the next call.
#[tauri::command]
async fn complete_library(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RunningGuard(Arc<AtomicBool>);
    impl Drop for RunningGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    let covers_dir = resolve_covers_dir(&app)?;
    let running = Arc::clone(&state.completing_library);
    let again = Arc::clone(&state.complete_library_again);
    if running.swap(true, Ordering::SeqCst) {
        again.store(true, Ordering::SeqCst);
        return Ok(());
    }
    let db = Arc::clone(&state.db);
    let config_lock = Arc::clone(&state.config_lock);
    let sync_generation = Arc::clone(&state.sync_generation);

    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = Some(RunningGuard(Arc::clone(&running)));
        let mut sync_accounts_this_pass = true;
        loop {
            // Read at each pass: a pass asked for while another runs follows a change of settings
            let my_gen = sync_generation.load(Ordering::SeqCst);
            let is_stale = || sync_generation.load(Ordering::SeqCst) != my_gen;
            let config = load_config(&app);
            if sync_accounts_this_pass {
                accounts::sync_store_accounts(&app, &db, &|added| {
                    let _ = app.emit(GAMES_UPDATED_EVENT, added);
                });
                // The Game Pass catalog, where the user asked for it: public, read once a day
                if !is_stale() && config.game_pass_catalog {
                    gamepass::sync_catalog(
                        &app,
                        &db,
                        &config_lock,
                        config.lang().unwrap_or(FALLBACK_LANGUAGE),
                    );
                }
            }

            let client =
                MetadataClient::new().with_language(config.lang().unwrap_or(FALLBACK_LANGUAGE));
            // Before the long matching below: the games a store listed without any cover
            // (Battle.net gives none) are few, and are what the eye falls on first
            find_covers_for_absent_games(&app, &db, &client, &config, &covers_dir, &is_stale);
            let mut restarted_for_change = false;
            loop {
                if is_stale() {
                    restarted_for_change = true;
                    break;
                }
                let step = kanso_core::owned::match_absent_games_step_cancellable(
                    &db,
                    &client,
                    STORE_SEARCH_PAUSE,
                    now_timestamp_ms(),
                    is_stale,
                );
                if !step.changed.is_empty() && !is_stale() {
                    let _ = app.emit(GAMES_UPDATED_EVENT, &step.changed);
                }
                if is_stale() {
                    restarted_for_change = true;
                    break;
                }
                if step.unreachable || step.remaining == 0 {
                    break;
                }
                std::thread::sleep(STORE_SEARCH_PAUSE);
            }

            let explicit_again = again.swap(false, Ordering::SeqCst);
            if restarted_for_change || explicit_again {
                sync_accounts_this_pass = explicit_again;
                continue;
            }
            drop(guard.take());
            if again.swap(false, Ordering::SeqCst) && !running.swap(true, Ordering::SeqCst) {
                guard = Some(RunningGuard(Arc::clone(&running)));
                sync_accounts_this_pass = true;
                continue;
            }
            break;
        }
    })
    .await
    .map_err(|e| format!("{}: {e}", T::SyncFailed.s()))
}

#[tauri::command]
async fn search_steamgriddb_games(
    app: AppHandle,
    query: String,
) -> Result<Vec<SgdbGameMatch>, String> {
    let config_path = resolve_config_path(&app)?;
    let config = AppConfig::load_from_file(&config_path)?;
    if !config.has_api_key() {
        return Err(T::SgdbKeyMissing.s().to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let client = MetadataClient::new();
        client.search_steamgriddb(&config.steamgriddb_api_key, &query)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

#[tauri::command]
async fn apply_steamgriddb_match(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    sgdb_game_id: u64,
    matched_name: String,
) -> Result<DetectedGame, String> {
    let config_path = resolve_config_path(&app)?;
    let covers_dir = resolve_covers_dir(&app)?;
    let config = AppConfig::load_from_file(&config_path)?;

    if !config.has_api_key() {
        return Err(T::SgdbKeyMissing.s().to_string());
    }

    let db = Arc::clone(&state.db);
    let app_handle = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let mut game = lock_db(&db)
            .get_game(&game_id)?
            .ok_or_else(|| game_not_found(&game_id))?;

        let client =
            MetadataClient::new().with_language(config.lang().unwrap_or(FALLBACK_LANGUAGE));
        client.apply_manual_sgdb_selection(
            &mut game,
            &config.steamgriddb_api_key,
            sgdb_game_id,
            &matched_name,
            &covers_dir,
        )?;

        let game = {
            let db = lock_db(&db);
            let mut current = load_single_game_store(&db, &game_id)?;
            // The user's own choice, not a sync's write-back: no stored timestamp holds it back
            let committed = current
                .commit_enriched_game_from(game, u64::MAX, false)
                .ok_or_else(|| game_not_found(&game_id))?;
            db.upsert_game(&committed)?;
            committed
        };

        let _ = app_handle.emit(GAME_UPDATED_EVENT, game.clone());
        Ok(game)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// Applies `change` to the stored game `game_id`, saves it and notifies the UI.
fn update_stored_game(
    app: &AppHandle,
    state: &State<'_, AppState>,
    game_id: &str,
    change: impl FnOnce(&mut LibraryStore) -> Result<DetectedGame, String>,
) -> Result<DetectedGame, String> {
    let updated = {
        let db = lock_db(&state.db);
        let mut current = load_single_game_store(&db, game_id)?;
        let updated = change(&mut current)?;
        db.upsert_game(&updated)?;
        updated
    };
    let _ = app.emit(GAME_UPDATED_EVENT, updated.clone());
    Ok(updated)
}

#[tauri::command]
fn update_game_details(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: GameManualUpdate,
) -> Result<DetectedGame, String> {
    let game_id = payload.id.clone();
    update_stored_game(&app, &state, &game_id, |store| {
        store.apply_manual_update_in_lang(payload, current_language())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddCustomExecutableResult {
    game: DetectedGame,
    config: AppConfig,
    already_present: bool,
}

#[tauri::command]
fn add_custom_executable(
    app: AppHandle,
    state: State<'_, AppState>,
    exe_path: String,
    title: Option<String>,
) -> Result<AddCustomExecutableResult, String> {
    use kanso_core::scanner::standalone::{
        build_standalone_game_from_exe, is_exe_path, normalize_path_key, standalone_game_id,
    };

    let trimmed = exe_path.trim().to_string();
    if trimmed.chars().count() > 520
        || trimmed.chars().any(char::is_control)
        || !kanso_core::is_absolute_local_path(&trimmed)
    {
        return Err(T::NotAnExecutable.s().to_string());
    }
    let path = PathBuf::from(&trimmed);
    if !path.exists() {
        return Err(format!("{}: {}", T::CustomExeMissing.s(), path.display()));
    }
    if !path.is_file() || !is_exe_path(&path) {
        return Err(format!("{}: {}", T::NotAnExecutable.s(), path.display()));
    }

    let config_path = resolve_config_path(&app)?;
    let exe_key = normalize_path_key(&trimmed);
    let game_id = standalone_game_id(&trimmed);

    let _cfg_guard = state.config_lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut next_config = AppConfig::load_from_file(&config_path)?;
    let existing = {
        let db = lock_db(&state.db);
        if let Some(by_id) = db.get_game(&game_id)? {
            Some(by_id)
        } else {
            db.load_games()?.into_iter().find(|g| {
                g.executable_path
                    .as_deref()
                    .is_some_and(|exe| normalize_path_key(exe) == exe_key)
            })
        }
    };

    if let Some(mut found) = existing {
        if found.platform == GamePlatform::Standalone {
            let was_absent_or_hidden = !found.is_installed || found.is_hidden;
            let mut config_changed = false;
            let in_config = next_config
                .custom_executables
                .iter()
                .any(|e| normalize_path_key(e) == exe_key);
            if !in_config {
                next_config.custom_executables.push(trimmed.clone());
                config_changed = true;
            }
            if next_config
                .disabled_scanners
                .iter()
                .any(|s| s.eq_ignore_ascii_case("customExecutables"))
            {
                next_config
                    .disabled_scanners
                    .retain(|s| !s.eq_ignore_ascii_case("customExecutables"));
                config_changed = true;
            }
            let saved_config = if config_changed {
                let saved = next_config.save_to_file(&config_path)?;
                if !saved
                    .custom_executables
                    .iter()
                    .any(|e| normalize_path_key(e) == exe_key)
                {
                    return Err(T::OperationFailed.s().to_string());
                }
                saved
            } else {
                next_config
            };
            if was_absent_or_hidden {
                let fresh = build_standalone_game_from_exe(&path, title.as_deref());
                found.is_installed = true;
                found.is_hidden = false;
                found.executable_path = Some(trimmed);
                found.version = fresh.version;
                if found.install_dir.trim().is_empty() || !Path::new(&found.install_dir).is_dir() {
                    found.install_dir = fresh.install_dir;
                }
                if title.as_deref().is_some_and(|t| !t.trim().is_empty()) {
                    found.title = fresh.title;
                    found.clean_title = fresh.clean_title;
                    found.custom_override = true;
                    found.title_provisional = false;
                }
                found.updated_at = now_timestamp_ms();
                lock_db(&state.db).upsert_game(&found)?;
                drop(_cfg_guard);
                dlss::invalidate_games(&state.dlss_cache);
                let _ = app.emit(GAME_UPDATED_EVENT, found.clone());
                return Ok(AddCustomExecutableResult {
                    game: found,
                    config: saved_config,
                    already_present: false,
                });
            }
            return Ok(AddCustomExecutableResult {
                game: found,
                config: saved_config,
                already_present: true,
            });
        }
        return Ok(AddCustomExecutableResult {
            game: found,
            config: next_config,
            already_present: true,
        });
    }

    let in_config = next_config
        .custom_executables
        .iter()
        .any(|e| normalize_path_key(e) == exe_key);
    if !in_config {
        next_config.custom_executables.push(trimmed);
    }
    next_config
        .disabled_scanners
        .retain(|s| !s.eq_ignore_ascii_case("customExecutables"));
    let saved_config = next_config.save_to_file(&config_path)?;
    if !saved_config
        .custom_executables
        .iter()
        .any(|e| normalize_path_key(e) == exe_key)
    {
        return Err(T::OperationFailed.s().to_string());
    }

    let mut game = build_standalone_game_from_exe(&path, title.as_deref());
    game.updated_at = now_timestamp_ms();
    lock_db(&state.db).upsert_game(&game)?;
    drop(_cfg_guard);
    dlss::invalidate_games(&state.dlss_cache);
    let _ = app.emit(GAME_UPDATED_EVENT, game.clone());

    Ok(AddCustomExecutableResult {
        game,
        config: saved_config,
        already_present: false,
    })
}

#[tauri::command]
fn remove_custom_executable(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
) -> Result<AppConfig, String> {
    use kanso_core::scanner::standalone::{normalize_path_key, standalone_game_id};

    let _cfg_guard = state.config_lock.lock().unwrap_or_else(|p| p.into_inner());
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    if game.platform != GamePlatform::Standalone {
        return Err(T::OperationFailed.s().to_string());
    }

    let exe_key = game.executable_path.as_deref().map(normalize_path_key);
    let config_path = resolve_config_path(&app)?;
    let mut next_config = AppConfig::load_from_file(&config_path)?;
    next_config.custom_executables.retain(|entry| {
        if standalone_game_id(entry) == game_id {
            return false;
        }
        if let Some(ref target_key) = exe_key {
            if normalize_path_key(entry) == *target_key {
                return false;
            }
        }
        true
    });
    let saved_config = next_config.save_to_file(&config_path)?;

    {
        let db = lock_db(&state.db);
        db.delete_games(&[game_id.clone()])?;
    }
    drop(_cfg_guard);
    dlss::invalidate_games(&state.dlss_cache);
    let _ = app.emit(GAMES_REMOVED_EVENT, vec![game_id]);
    Ok(saved_config)
}

#[tauri::command]
async fn set_game_local_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    image_path: String,
) -> Result<DetectedGame, String> {
    let covers_dir = resolve_covers_dir(&app)?;
    let db = Arc::clone(&state.db);
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut temp_store = {
            let db_guard = lock_db(&db);
            load_single_game_store(&db_guard, &game_id)?
        };
        let prepared = temp_store.set_local_cover_file(&game_id, Path::new(&image_path), &covers_dir)?;
        let updated = {
            let db_guard = lock_db(&db);
            let mut latest = load_single_game_store(&db_guard, &game_id)?;
            if let Some(slot) = latest.get_game_mut(&game_id) {
                slot.cover_path = prepared.cover_path;
                slot.custom_override = true;
                slot.metadata_synced = true;
                slot.updated_at = prepared.updated_at;
            }
            let final_game = latest.games.into_iter().next().ok_or_else(|| game_not_found(&game_id))?;
            db_guard.upsert_game(&final_game)?;
            final_game
        };
        let _ = app_handle.emit(GAME_UPDATED_EVENT, updated.clone());
        Ok(updated)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

#[tauri::command]
fn set_game_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    is_favorite: bool,
) -> Result<DetectedGame, String> {
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_favorite(&game_id, is_favorite)
    })
}

#[tauri::command]
fn set_game_hidden(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    is_hidden: bool,
) -> Result<DetectedGame, String> {
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_hidden(&game_id, is_hidden)
    })
}

/// Sets where the user stands with a game (`backlog`, `playing`, `finished`, `abandoned`), or
/// clears it with `null`.
#[tauri::command]
fn set_game_status(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    status: Option<String>,
) -> Result<DetectedGame, String> {
    let status = match status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(
            GameStatus::parse(raw).ok_or_else(|| format!("{}: {raw}", T::OperationFailed.s()))?,
        ),
        None => None,
    };
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_status(&game_id, status)
    })
}

/// Sets the genres the user gives a game besides the ones its store lists.
#[tauri::command]
fn set_game_genres(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    genres: Vec<String>,
) -> Result<DetectedGame, String> {
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_custom_genres_in_lang(&game_id, &genres, current_language())
    })
}

/// Sets or clears personal notes written on a game's sheet without freezing automatic sync.
#[tauri::command]
fn set_game_notes(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    notes: Option<String>,
) -> Result<DetectedGame, String> {
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_notes(&game_id, notes.as_deref())
    })
}

/// Sets or clears the default saved launch profile for a game without altering custom sync flags.
#[tauri::command]
fn set_active_launch_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    profile_id: Option<String>,
) -> Result<DetectedGame, String> {
    update_stored_game(&app, &state, &game_id, |store| {
        store.set_active_launch_profile(&game_id, profile_id.as_deref())
    })
}

/// Launches a game by library id (optionally with a specific launch profile). The launch target
/// is always read from the local store, never taken from the webview.
#[tauri::command]
fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    profile_id: Option<String>,
) -> Result<(), String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    if !game.is_installed {
        return Err(format!("{}: {}", T::GameNotInstalled.s(), game.title));
    }

    let selected_profile: Option<&LaunchProfile> = match profile_id.as_deref() {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                let found = game
                    .launch_profiles
                    .iter()
                    .find(|p| p.id.eq_ignore_ascii_case(trimmed));
                if found.is_none() {
                    return Err(format!("{}: {trimmed}", T::OperationFailed.s()));
                }
                found
            }
        }
        None => game
            .active_launch_profile
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .and_then(|pid| {
                game.launch_profiles
                    .iter()
                    .find(|p| p.id.eq_ignore_ascii_case(pid))
            }),
    };

    let emulator = if game.platform == GamePlatform::Emulator {
        Some(emulators::launch_emulated_game(&app, &state, &game, selected_profile)?)
    } else {
        if game.platform == GamePlatform::Plugin {
            // The address came from a plugin: opened only while its plugin still vouches for it
            plugins::check_library_game(&state.plugins, &load_config(&app), &game)?;
        }
        launch_game_inner(&app, &game, selected_profile)?;
        None
    };

    // Play history is a nicety: failing to record it must not turn a good launch into an error
    let _ = update_stored_game(&app, &state, &game_id, |store| {
        store.record_launch(&game_id, now_timestamp_ms())
    });

    // In Big Picture the window stays where it is, behind the game, and comes back after it
    if state.big_picture.is_on() {
        big_picture::follow_game(&app, &state, &game_id, emulator);
        return Ok(());
    }

    let hide_to_tray = resolve_config_path(&app)
        .ok()
        .and_then(|p| AppConfig::load_from_file(&p).ok())
        .is_some_and(|c| c.minimize_to_tray_on_launch);
    if hide_to_tray {
        hide_main_window_to_tray(&app);
    }
    Ok(())
}

/// Asks the game's own client (Steam, Epic, GOG Galaxy, Ubisoft Connect) to install a game
/// that is in the library but not on disk. The address is built from what is stored for the
/// game, never taken from the webview.
#[tauri::command]
fn install_game(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    let uri = game
        .install_uri()
        .ok_or_else(|| T::NoInstallTarget.s().to_string())?;
    if game.platform == GamePlatform::Plugin {
        // The address came from a plugin: opened only while its plugin still vouches for it
        plugins::check_library_game(&state.plugins, &load_config(&app), &game)?;
    }
    app.opener()
        .open_url(&uri, None::<&str>)
        .map_err(|e| format!("{} \"{}\": {e}", T::LaunchFailed.s(), game.title))
}

/// Asks the game's own client to uninstall it, or, for a client that has no such request, to
/// show the game so that it can be uninstalled there. Kanso deletes nothing itself, and the
/// address is built from what the library stores for the game.
#[tauri::command]
fn uninstall_game(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    let uri = game
        .uninstall_uri()
        .ok_or_else(|| T::NoUninstallTarget.s().to_string())?;
    app.opener()
        .open_url(&uri, None::<&str>)
        .map_err(|e| format!("{} \"{}\": {e}", T::LaunchFailed.s(), game.title))
}

pub(crate) const TRAY_ICON_ID: &str = "kanso-tray";
const TRAY_MENU_SHOW_ID: &str = "tray-show";
const TRAY_MENU_QUIT_ID: &str = "tray-quit";

pub(crate) fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

/// Hides the main window, leaving Kanso reachable from its system tray icon. Falls back to a
/// plain minimize when the tray icon could not be created, so the window is never lost.
fn hide_main_window_to_tray(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if app.tray_by_id(TRAY_ICON_ID).is_some() {
        let _ = win.hide();
    } else {
        let _ = win.minimize();
    }
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let show_item = MenuItem::with_id(app, TRAY_MENU_SHOW_ID, T::TrayOpen.s(), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, TRAY_MENU_QUIT_ID, T::TrayQuit.s(), true, None::<&str>)?;
    Menu::with_items(app, &[&show_item, &quit_item])
}

/// Creates the system tray icon: left click (or the first menu entry) restores the window,
/// the second entry quits.
fn setup_system_tray(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_tray_menu(app)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ICON_ID)
        .tooltip("Kanso")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            TRAY_MENU_SHOW_ID => show_main_window(app),
            TRAY_MENU_QUIT_ID => {
                accounts::cancel_store_sign_in_browser();
                signin_window::close_all(app);
                playtime::flush_sessions(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

/// The language of the interface and the stores the user left out of the Store page, as saved.
fn deals_settings(app: &AppHandle) -> (Lang, Vec<String>) {
    let config = resolve_config_path(app).ok().and_then(|p| AppConfig::load_from_file(&p).ok());
    let lang = config.as_ref().and_then(|c| c.lang()).unwrap_or(FALLBACK_LANGUAGE);
    (lang, config.map(|c| c.store.hidden_stores).unwrap_or_default())
}

/// A page of a store's current discounts, from 1: Steam and GOG a page at a time, for what the
/// user searched, in the order asked; Epic (its free games) and the other shops (through
/// CheapShark) whole, as their only page. Pages are reused for half an hour unless
/// `force_refresh`, which also reads the store's later pages afresh; `country` (ISO code)
/// selects the regional prices. A store the user left out of the Store page is not asked:
/// its page is empty.
#[tauri::command]
async fn fetch_deals_page(
    app: AppHandle,
    state: State<'_, AppState>,
    store: DealStore,
    page: u32,
    query: DealQuery,
    country: String,
    force_refresh: bool,
) -> Result<DealsPage, String> {
    let (lang, hidden) = deals_settings(&app);
    let shown = |store: DealStore| !hidden.iter().any(|name| name == store.name());
    if !shown(store) {
        return Ok(DealsPage {
            store,
            page: page.max(1),
            deals: Vec::new(),
            has_more: false,
            total: Some(0),
            fetched_at: now_timestamp_ms(),
        });
    }
    let ask_steam = shown(DealStore::Steam);
    let cache = Arc::clone(&state.deals_cache);
    tauri::async_runtime::spawn_blocking(move || {
        DealsClient::new()
            .asking_steam(ask_steam)
            .fetch_page_cached(&cache, store, page, &query, lang, &country, force_refresh)
            .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// What some liked Steam games are on offer at now, for the ones not among the pages read:
/// the games no longer discounted are not in the answer. Nothing is asked when the user left
/// Steam out.
#[tauri::command]
async fn fetch_steam_deals(app: AppHandle, appids: Vec<String>, country: String) -> Result<Vec<Deal>, String> {
    let (lang, hidden) = deals_settings(&app);
    if hidden.iter().any(|name| name == DealStore::Steam.name()) {
        return Ok(Vec::new());
    }
    let appids: Vec<u64> = appids.iter().filter_map(|id| id.trim().parse().ok()).collect();
    tauri::async_runtime::spawn_blocking(move || {
        DealsClient::new()
            .fetch_steam_deals(&appids, lang, &country)
            .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// Opens a deal's store page in the store's own app when it is installed, else in the default
/// browser. Only `https` pages on the stores' own domains are accepted: the URLs originate from
/// remote JSON.
#[tauri::command]
fn open_store_page(app: AppHandle, url: String) -> Result<(), String> {
    if !is_allowed_store_url(&url) {
        return Err(format!("{}: {url}", T::UrlNotAllowed.s()));
    }
    if let Some(address) = installed_app_address(&url) {
        if app.opener().open_url(&address, None::<&str>).is_ok() {
            return Ok(());
        }
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UserThemes {
    themes: Vec<Theme>,
    /// One entry per file in the themes folder that is not a valid theme.
    warnings: Vec<String>,
}

#[tauri::command]
fn list_themes(app: AppHandle) -> Result<UserThemes, String> {
    let (themes, warnings) = list_user_themes(&resolve_themes_dir(&app)?);
    Ok(UserThemes { themes, warnings })
}

#[tauri::command]
fn import_theme(app: AppHandle, path: String) -> Result<Theme, String> {
    import_theme_file(&resolve_themes_dir(&app)?, Path::new(&path))
}

/// Saves a theme made in the editor; with `replace_id` it overwrites that installed theme.
#[tauri::command]
fn save_theme(app: AppHandle, theme: Theme, replace_id: Option<String>) -> Result<Theme, String> {
    save_user_theme(&resolve_themes_dir(&app)?, &theme, replace_id.as_deref())
}

#[tauri::command]
fn delete_theme(app: AppHandle, id: String) -> Result<(), String> {
    delete_user_theme(&resolve_themes_dir(&app)?, &id)
}

#[tauri::command]
fn export_theme(theme: Theme, path: String) -> Result<(), String> {
    export_theme_file(&theme, Path::new(&path))
}

/// Exports a portable, secret-free `.kanso-backup.json` snapshot of settings, smart collections,
/// library curations, play sessions and installed user themes.
#[tauri::command]
async fn export_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupSummary, String> {
    let config = load_config(&app);
    let themes_dir = resolve_themes_dir(&app)?;
    let app_version = app.package_info().version.to_string();
    let secret_keys = state.plugins.secret_setting_keys();
    let db = Arc::clone(&state.db);
    tauri::async_runtime::spawn_blocking(move || {
        let snapshot = {
            let db_guard = lock_db(&db);
            collect_backup_snapshot(&db_guard)?
        };
        export_backup_snapshot(
            Path::new(&path),
            &app_version,
            &config,
            &snapshot,
            &themes_dir,
            &secret_keys,
        )
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// Imports a `.kanso-backup.json` snapshot, preserving local API keys and custom folders while
/// restoring themes, smart collections, library curations and deduplicated play sessions.
#[tauri::command]
async fn import_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupImportReport, String> {
    let config_path = resolve_config_path(&app)?;
    let themes_dir = resolve_themes_dir(&app)?;
    let active_lang = current_language();
    let db = Arc::clone(&state.db);
    let config_lock = Arc::clone(&state.config_lock);
    let sync_generation = Arc::clone(&state.sync_generation);
    let app_handle = app.clone();
    let (before, import_report) = tauri::async_runtime::spawn_blocking(move || {
        let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
        let before = AppConfig::load_from_file(&config_path).unwrap_or_default();
        let mut db_guard = lock_db(&db);
        sync_generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let report = import_backup_file(
            Path::new(&path),
            &config_path,
            &mut db_guard,
            &themes_dir,
            active_lang,
        )?;
        Ok::<(AppConfig, BackupImportReport), String>((before, report))
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))??;

    let saved_lang = import_report.config.lang().unwrap_or(FALLBACK_LANGUAGE);
    apply_language(&app_handle, saved_lang);
    dlss::invalidate_games(&state.dlss_cache);
    if import_report.config.emulators != before.emulators {
        if let Ok(mut known) = state.emulators.lock() {
            *known = None;
        }
    }
    let before_bnet_gp = before.has_game_pass && !before.is_scanner_disabled("Battle.net");
    let imported_bnet_gp =
        import_report.config.has_game_pass && !import_report.config.is_scanner_disabled("Battle.net");
    if imported_bnet_gp != before_bnet_gp {
        accounts::apply_game_pass(&app_handle, &state.db, imported_bnet_gp);
    }
    if import_report.config.game_pass_catalog != before.game_pass_catalog {
        gamepass::apply_setting(
            &app_handle,
            &state.db,
            &state.config_lock,
            import_report.config.game_pass_catalog,
        );
    }
    if import_report.config.auto_backup != before.auto_backup {
        let (mutex, cvar) = &*state.auto_backup_wake;
        if let Ok(mut seq) = mutex.lock() {
            *seq = seq.wrapping_add(1);
            cvar.notify_all();
        }
    }
    state.plugins.wake_background_fill();
    if import_report.config.plugins != before.plugins {
        plugins::sync_libraries_in_background(&app_handle, &state);
    }
    let all_games = lock_db(&state.db).load_games().unwrap_or_default();
    if !all_games.is_empty() {
        let _ = app_handle.emit(GAMES_UPDATED_EVENT, &all_games);
    }
    Ok(import_report)
}

#[tauri::command]
fn export_collections(
    app: AppHandle,
    path: String,
    collections: Option<Vec<kanso_core::CustomCollection>>,
) -> Result<usize, String> {
    let list = collections
        .map(sanitize_collections)
        .unwrap_or_else(|| load_config(&app).collections);
    export_collections_file(&list, Path::new(&path))
}

#[tauri::command]
fn import_collections(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<AppConfig, String> {
    let config_path = resolve_config_path(&app)?;
    let imported = import_collections_file(Path::new(&path))?;
    let _cfg_guard = state.config_lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut config = AppConfig::load_from_file(&config_path)?;
    let mut combined = config.collections;
    let mut existing_ids: std::collections::HashSet<String> =
        combined.iter().map(|c| c.id.clone()).collect();
    for mut col in imported {
        if !col.id.is_empty() && existing_ids.contains(&col.id) {
            col.id.clear();
        }
        if !col.id.is_empty() {
            existing_ids.insert(col.id.clone());
        }
        combined.push(col);
    }
    config.collections = sanitize_collections(combined);
    config.save_to_file(&config_path)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryExportPreview {
    content: String,
    count: usize,
}

fn select_games_for_export(
    db: &LibraryDb,
    game_ids: Option<Vec<String>>,
) -> Result<Vec<DetectedGame>, String> {
    let all = db.load_games()?;
    match game_ids {
        Some(ids) => {
            let by_id: std::collections::HashMap<String, DetectedGame> = all
                .into_iter()
                .map(|game| (game.id.clone(), game))
                .collect();
            Ok(ids
                .into_iter()
                .filter_map(|id| by_id.get(&id).cloned())
                .collect())
        }
        None => Ok(all),
    }
}

#[tauri::command]
fn preview_library_export(
    state: State<'_, AppState>,
    options: ExportLibraryOptions,
    game_ids: Option<Vec<String>>,
) -> Result<LibraryExportPreview, String> {
    let games = {
        let db_guard = lock_db(&state.db);
        select_games_for_export(&db_guard, game_ids)?
    };
    let (content, count) = format_library_export(&games, &options, current_language());
    Ok(LibraryExportPreview { content, count })
}

#[tauri::command]
async fn export_library(
    state: State<'_, AppState>,
    path: String,
    options: ExportLibraryOptions,
    game_ids: Option<Vec<String>>,
) -> Result<usize, String> {
    let db = Arc::clone(&state.db);
    let lang = current_language();
    tauri::async_runtime::spawn_blocking(move || {
        let games = {
            let db_guard = lock_db(&db);
            select_games_for_export(&db_guard, game_ids)?
        };
        write_library_export(Path::new(&path), &games, &options, lang)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

#[tauri::command]
fn format_game_card(
    state: State<'_, AppState>,
    game_id: String,
    include_notes: Option<bool>,
) -> Result<String, String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    Ok(format_game_share_card(
        &game,
        include_notes.unwrap_or(false),
        current_language(),
    ))
}

#[tauri::command]
fn list_auto_backup_snapshots(app: AppHandle) -> Result<Vec<AutoBackupEntry>, String> {
    let config = load_config(&app);
    let default_dir = resolve_backups_dir(&app)?;
    let dir = resolve_auto_backup_dir(&default_dir, &config.auto_backup);
    Ok(list_auto_backups(&dir))
}

#[tauri::command]
async fn run_auto_backup_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<AutoBackupEntry>, String> {
    let config = load_config(&app);
    let default_dir = resolve_backups_dir(&app)?;
    let themes_dir = resolve_themes_dir(&app)?;
    let app_version = app.package_info().version.to_string();
    let secret_keys = state.plugins.secret_setting_keys();
    let db = Arc::clone(&state.db);
    let backup_lock = Arc::clone(&state.auto_backup_lock);
    tauri::async_runtime::spawn_blocking(move || {
        let snapshot = {
            let db_guard = lock_db(&db);
            collect_backup_snapshot(&db_guard)?
        };
        let _backup_guard = backup_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        run_auto_backup_from_snapshot(
            &default_dir,
            &app_version,
            &config,
            &snapshot,
            &themes_dir,
            &secret_keys,
            true,
            now_timestamp_ms(),
        )
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

#[tauri::command]
fn open_auto_backup_folder(app: AppHandle) -> Result<(), String> {
    let config = load_config(&app);
    let default_dir = resolve_backups_dir(&app)?;
    let dir = resolve_auto_backup_dir(&default_dir, &config.auto_backup);
    fs::create_dir_all(&dir)
        .map_err(|e| format!("{} {}: {e}", T::CannotCreateFolder.s(), dir.display()))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// Opens the themes folder in the file manager, so theme files can simply be dropped in.
#[tauri::command]
fn open_themes_folder(app: AppHandle) -> Result<(), String> {
    let dir = resolve_themes_dir(&app)?;
    fs::create_dir_all(&dir)
        .map_err(|e| format!("{} {}: {e}", T::CannotCreateFolder.s(), dir.display()))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// Opens the folder a game is in, in the file manager: the folder of its executable (or of
/// its game file), else its install folder. Which folder is read from the library, never
/// taken from the webview, and nothing in it is touched.
#[tauri::command]
fn open_game_folder(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    let beside_executable = game
        .executable_path
        .as_deref()
        // A RetroArch game can be a file inside an archive: "archive.zip#game.sfc"
        .map(|path| {
            if game.platform == GamePlatform::Emulator && !Path::new(path).exists() {
                path.rsplit_once('#').map_or(path, |(archive, _)| archive)
            } else {
                path
            }
        })
        .and_then(|path| Path::new(path).parent())
        .filter(|dir| dir.is_dir());
    let dir = beside_executable
        .or_else(|| Some(Path::new(&game.install_dir)).filter(|dir| !game.install_dir.trim().is_empty() && dir.is_dir()))
        .ok_or_else(|| T::FolderNotFound.s().to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

fn parse_riot_product_and_patchline(app_id: Option<&str>) -> Option<(&str, &str)> {
    let raw = app_id?.trim();
    let (product, patchline) = raw.split_once(':')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    if valid(product) && valid(patchline) {
        Some((product, patchline))
    } else {
        None
    }
}

fn launch_game_inner(
    app: &AppHandle,
    game: &DetectedGame,
    profile: Option<&LaunchProfile>,
) -> Result<(), String> {
    let profile_exe = profile
        .and_then(|p| p.executable_path.as_deref())
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let profile_working_dir = profile
        .and_then(|p| p.working_dir.as_deref())
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let profile_env = profile.map(|p| &p.env).filter(|m| !m.is_empty());
    let launch_args = profile
        .and_then(|p| p.args.as_deref())
        .or(game.launch_args.as_deref())
        .map(split_launch_args)
        .unwrap_or_default();

    if let Some(p_exe) = profile_exe {
        if is_unc_path_str(p_exe) || !Path::new(p_exe).is_file() {
            return Err(format!("{}: {p_exe}", T::ExeNotFound.s()));
        }
        return spawn_executable(p_exe, &launch_args, profile_env, profile_working_dir);
    }

    if game.platform == GamePlatform::Riot && !game.custom_launch {
        if let Some((product, patchline)) =
            parse_riot_product_and_patchline(game.platform_app_id.as_deref())
        {
            if let Some(riot_exe) = kanso_core::scanner::hoyo_riot::find_riot_client_exe() {
                let mut riot_args = vec![
                    format!("--launch-product={product}"),
                    format!("--launch-patchline={patchline}"),
                ];
                riot_args.extend(launch_args.iter().cloned());
                let riot_exe_str = riot_exe.to_string_lossy();
                return spawn_executable(
                    &riot_exe_str,
                    &riot_args,
                    profile_env,
                    profile_working_dir,
                );
            }
        }
    }

    let exe = game
        .executable_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let has_profile_overrides = profile.is_some_and(|p| {
        !p.env.is_empty()
            || profile_working_dir.is_some()
            || p.args.as_deref().is_some_and(|a| !a.trim().is_empty())
    });

    // Honor a custom `.exe` chosen by the user, active launch profile overrides, custom launch
    // arguments when an executable is known, and direct-executable stores (`Xbox`, `BattleNet`,
    // `Amazon`, `Rockstar`, `HoYoPlay`).
    let prefer_exe = has_profile_overrides
        || game.custom_launch
        || !launch_args.is_empty()
        || matches!(
            game.platform,
            GamePlatform::Xbox
                | GamePlatform::BattleNet
                | GamePlatform::Amazon
                | GamePlatform::Rockstar
                | GamePlatform::HoYoPlay
        );
    if prefer_exe {
        if let Some(exe_path) = exe {
            if !is_unc_path_str(exe_path) && Path::new(exe_path).is_file() {
                return spawn_executable(exe_path, &launch_args, profile_env, profile_working_dir);
            }
            if game.custom_launch || has_profile_overrides {
                return Err(format!("{}: {exe_path}", T::ExeNotFound.s()));
            }
        } else if game.custom_launch || has_profile_overrides {
            return Err(format!("{}: {}", T::ExeNotFound.s(), game.title));
        }
    }

    // Prefer protocol URI when available (Steam `steam://rungameid/{appid}`, Epic launcher URI)
    if let Some(raw_uri) = game.launch_uri.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        let Some(safe_uri) = sanitize_launch_uri(&game.platform, Some(raw_uri)) else {
            if let Some(exe_path) = exe {
                if !is_unc_path_str(exe_path) && Path::new(exe_path).is_file() {
                    return spawn_executable(
                        exe_path,
                        &launch_args,
                        profile_env,
                        profile_working_dir,
                    );
                }
            }
            return Err(format!("{} \"{}\".", T::NoLaunchTarget.s(), game.title));
        };
        match app.opener().open_url(&safe_uri, None::<&str>) {
            Ok(()) => return Ok(()),
            Err(uri_err) => {
                if let Some(exe_path) = exe {
                    if !is_unc_path_str(exe_path) && Path::new(exe_path).is_file() {
                        return spawn_executable(
                            exe_path,
                            &launch_args,
                            profile_env,
                            profile_working_dir,
                        );
                    }
                }
                return Err(format!(
                    "{} \"{}\": {uri_err}",
                    T::LaunchFailed.s(),
                    game.title
                ));
            }
        }
    }

    if let Some(exe_path) = exe {
        return spawn_executable(exe_path, &launch_args, profile_env, profile_working_dir);
    }

    Err(format!("{} \"{}\".", T::NoLaunchTarget.s(), game.title))
}

fn spawn_executable(
    exe_path: &str,
    args: &[String],
    env: Option<&std::collections::BTreeMap<String, String>>,
    working_dir: Option<&str>,
) -> Result<(), String> {
    if is_unc_path_str(exe_path) {
        return Err(format!("{}: {exe_path}", T::ExeNotFound.s()));
    }
    let path = Path::new(exe_path);
    if !path.is_file() {
        return Err(format!("{}: {}", T::ExeNotFound.s(), path.display()));
    }

    let mut cmd = Command::new(path);
    if !args.is_empty() {
        cmd.args(args);
    }
    if let Some(vars) = env {
        for (k, v) in vars {
            if is_allowed_profile_env_key(k) {
                cmd.env(k.trim(), v);
            }
        }
    }
    if let Some(raw_dir) = working_dir.map(str::trim).filter(|d| !d.is_empty()) {
        let dir_path = Path::new(raw_dir);
        if is_unc_path_str(raw_dir) || !dir_path.is_dir() {
            return Err(format!("{} \"{raw_dir}\"", T::LaunchFailed.s()));
        }
        cmd.current_dir(dir_path);
    } else if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            cmd.current_dir(parent);
        }
    }

    match cmd.spawn() {
        Ok(_) => Ok(()),
        // A program that requires administrator rights fails here with error 740
        // (`ERROR_ELEVATION_REQUIRED`): only the Windows shell can ask the user for them. The
        // shell gets a full path only (it would look a relative one up its own way), and it
        // cannot hand a profile's environment to the program: a launch that sets one keeps
        // the error.
        #[cfg(target_os = "windows")]
        Err(e)
            if e.raw_os_error() == Some(740)
                && path.is_absolute()
                && cmd.get_envs().next().is_none() =>
        {
            kanso_core::models::shell_open_executable(path, args, cmd.get_current_dir()).map_err(
                |code| format!("{} {}: {e} (code {code})", T::LaunchFailed.s(), path.display()),
            )
        }
        Err(e) => Err(format!("{} {}: {e}", T::LaunchFailed.s(), path.display())),
    }
}

/// Removes the SQLite mirror older versions kept through `tauri-plugin-sql`. It was never read
/// back; the library now lives in `library.db`.
fn remove_legacy_sql_mirror(app: &AppHandle) {
    let Ok(config_dir) = app.path().app_config_dir() else {
        return;
    };
    for name in ["kanso.db", "kanso.db-wal", "kanso.db-shm"] {
        let _ = fs::remove_file(config_dir.join(name));
    }
}

/// Opens the library and prepares everything the commands rely on.
fn setup_app(app: &AppHandle) -> Result<(), String> {
    let data_dir = resolve_app_data_dir(app)?;

    // Language first: everything below may produce user-facing messages
    let config = AppConfig::load_from_file(&data_dir.join("config.json")).unwrap_or_default();
    set_language(config.lang().unwrap_or(FALLBACK_LANGUAGE));

    let (db, startup_warnings) = LibraryDb::open_or_recover(&data_dir);
    let db: SharedDb = Arc::new(Mutex::new(db));
    let running_games = Arc::new(Mutex::new(Vec::new()));
    let playtime_tracker = playtime::new_shared_tracker();
    let emulated_sessions: emulators::EmulatedSessions = Arc::default();
    let plugin_host = Arc::new(plugins::PluginHost::new(
        &app.package_info().version.to_string(),
        data_dir.join("plugins"),
    ));
    let big_picture = big_picture::SharedBigPicture::default();
    let auto_backup_lock = Arc::new(Mutex::new(()));
    let auto_backup_wake = Arc::new((Mutex::new(0u64), std::sync::Condvar::new()));
    app.manage(AppState {
        db: Arc::clone(&db),
        startup_warnings: Mutex::new(startup_warnings),
        deals_cache: Arc::default(),
        weather_cache: Arc::default(),
        dlss_cache: Arc::default(),
        news_cache: Arc::default(),
        running_games: Arc::clone(&running_games),
        playtime_tracker: Arc::clone(&playtime_tracker),
        plugins: Arc::clone(&plugin_host),
        completing_library: Arc::default(),
        complete_library_again: Arc::default(),
        sync_generation: Arc::default(),
        emulators: Arc::default(),
        emulated_sessions: Arc::clone(&emulated_sessions),
        big_picture: Arc::clone(&big_picture),
        guide: guide::Guide::default(),
        art: Arc::default(),
        updater_cache: Arc::default(),
        auto_backup_lock: Arc::clone(&auto_backup_lock),
        config_lock: Arc::new(Mutex::new(())),
        auto_backup_wake: Arc::clone(&auto_backup_wake),
    });
    remove_legacy_sql_mirror(app);
    updater::cleanup_on_startup(app);
    accounts::remove_unused_window_profiles(app);
    #[cfg(debug_assertions)]
    accounts::run_self_test_if_asked(app, &db);
    playtime::spawn_tracker(
        app.clone(),
        Arc::clone(&db),
        running_games,
        emulated_sessions,
        playtime_tracker,
    );
    let backup_db = Arc::clone(&db);
    let backup_plugins = Arc::clone(&plugin_host);
    plugins::spawn_background_fill(app.clone(), db, plugin_host);
    spawn_auto_backup_worker(
        app.clone(),
        backup_db,
        backup_plugins,
        auto_backup_lock,
        auto_backup_wake,
    );

    // The webview may load local files from the folders of the covers and of Big Picture's
    // pictures only. A folder must exist before it is allowed, so the scope also learns its
    // canonical form.
    let allow = |pictures_dir: &Path| -> Result<(), String> {
        fs::create_dir_all(pictures_dir)
            .map_err(|e| format!("{} {}: {e}", T::CannotCreateFolder.s(), pictures_dir.display()))?;
        app.asset_protocol_scope()
            .allow_directory(pictures_dir, false)
            .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
    };
    allow(&data_dir.join("covers"))?;
    // Big Picture does without its pictures, and most of the time nobody is in it
    if let Err(err) = art::resolve_art_dir(app).and_then(|dir| allow(&dir)) {
        eprintln!("Kanso: {err}");
    }

    // The tray is a convenience: failing to create it must not prevent startup
    if let Err(err) = setup_system_tray(app) {
        eprintln!("Kanso: could not create the system tray icon: {err}");
    }
    guide::apply_setting(app, config.big_picture.guide_button);
    big_picture::start_if_asked(app, &big_picture, config.big_picture.start_in);
    Ok(())
}

fn wait_for_backup_wake(
    wake: &(Mutex<u64>, std::sync::Condvar),
    seen_seq: &mut u64,
    duration: std::time::Duration,
) {
    let (mutex, cvar) = wake;
    let Ok(guard) = mutex.lock() else {
        std::thread::sleep(duration);
        return;
    };
    let target_seq = *seen_seq;
    let (guard, _) = cvar
        .wait_timeout_while(guard, duration, |seq| *seq == target_seq)
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *seen_seq = *guard;
}

fn spawn_auto_backup_worker(
    app: AppHandle,
    db: SharedDb,
    plugins: Arc<plugins::PluginHost>,
    backup_lock: Arc<Mutex<()>>,
    wake: Arc<(Mutex<u64>, std::sync::Condvar)>,
) {
    let spawned = std::thread::Builder::new()
        .name("kanso-auto-backup".to_string())
        .spawn(move || {
            let mut seen_seq = 0u64;
            wait_for_backup_wake(&wake, &mut seen_seq, std::time::Duration::from_secs(90));
            loop {
                let config = load_config(&app);
                if config.auto_backup.enabled {
                    if let (Ok(default_dir), Ok(themes_dir)) =
                        (resolve_backups_dir(&app), resolve_themes_dir(&app))
                    {
                        let now_ms = now_timestamp_ms();
                        if is_auto_backup_due(&default_dir, &config, false, now_ms).is_some() {
                            let app_version = app.package_info().version.to_string();
                            let secret_keys = plugins.secret_setting_keys();
                            let snapshot_res = {
                                let db_guard = lock_db(&db);
                                collect_backup_snapshot(&db_guard)
                            };
                            match snapshot_res {
                                Ok(snapshot) => {
                                    let _backup_guard = backup_lock
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                                    if let Err(err) = run_auto_backup_from_snapshot(
                                        &default_dir,
                                        &app_version,
                                        &config,
                                        &snapshot,
                                        &themes_dir,
                                        &secret_keys,
                                        false,
                                        now_ms,
                                    ) {
                                        eprintln!("Kanso: automatic backup failed: {err}");
                                    }
                                }
                                Err(err) => {
                                    eprintln!("Kanso: automatic backup snapshot failed: {err}");
                                }
                            }
                        }
                    }
                }
                wait_for_backup_wake(&wake, &mut seen_seq, std::time::Duration::from_secs(1800));
            }
        });
    if let Err(err) = spawned {
        eprintln!("Kanso: automatic backup worker failed to start: {err}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin: a second launch (e.g. from the Start menu while Kanso sits
        // in the tray) just brings the running window back instead of starting a new process.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            big_picture::on_second_launch(app, &args);
        }))
        .setup(|app| setup_app(app.handle()).map_err(Into::into))
        // A sign-in window left open (or one renewing a session unseen) must not keep Kanso
        // running once its own window is gone
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                playtime::flush_sessions(window.app_handle());
                accounts::cancel_store_sign_in_browser();
                signin_window::close_all(window.app_handle());
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            scan_games,
            emulators::list_emulators,
            emulators::identify_emulator,
            emulators::launch_emulator,
            sync_library_metadata,
            complete_game_details,
            complete_library,
            search_steamgriddb_games,
            apply_steamgriddb_match,
            update_game_details,
            add_custom_executable,
            remove_custom_executable,
            set_game_local_cover,
            set_game_favorite,
            set_game_hidden,
            launch_game,
            install_game,
            uninstall_game,
            big_picture::is_big_picture,
            big_picture::set_big_picture,
            big_picture::power_actions,
            big_picture::run_power_action,
            console::pc_status,
            console::set_pc_volume,
            console::is_game_open,
            console::return_to_game,
            console::close_game,
            art::big_picture_art,
            weather::home_weather,
            weather::search_weather_places,
            weather::open_weather_source,
            fetch_deals_page,
            fetch_steam_deals,
            open_store_page,
            list_themes,
            import_theme,
            save_theme,
            delete_theme,
            export_theme,
            export_backup,
            import_backup,
            export_collections,
            import_collections,
            preview_library_export,
            export_library,
            format_game_card,
            list_auto_backup_snapshots,
            run_auto_backup_now,
            open_auto_backup_folder,
            open_themes_folder,
            set_game_status,
            set_game_genres,
            set_game_notes,
            set_active_launch_profile,
            open_game_folder,
            dlss::game_dlss,
            dlss::dlss_status,
            dlss::dlss_download,
            dlss::dlss_update,
            dlss::dlss_restore,
            dlss::open_dlss_source,
            news::news_sources,
            news::fetch_news,
            news::open_news_link,
            playtime::get_game_achievements,
            playtime::get_play_sessions,
            playtime::get_running_games,
            plugins::list_plugins,
            plugins::inspect_plugin,
            plugins::install_plugin,
            plugins::remove_plugin,
            plugins::open_plugins_folder,
            plugins::plugin_game_data,
            plugins::plugin_home_data,
            plugins::plugin_badges,
            plugins::run_plugin_command,
            plugins::open_plugin_link,
            plugins::get_plugin_batch_status,
            plugins::start_plugin_batch_fill,
            accounts::list_store_accounts,
            accounts::open_store_sign_in,
            accounts::store_sign_in,
            accounts::store_sign_in_window,
            accounts::store_sign_in_browser,
            accounts::cancel_store_sign_in_browser,
            accounts::store_sign_out,
            updater::check_for_update,
            updater::install_app_update,
            updater::cancel_app_update,
            updater::open_release_page
        ])
        .run(tauri::generate_context!())
        .expect("Kanso failed to start");
}
