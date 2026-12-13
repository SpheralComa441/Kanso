//! Plugins as the desktop app runs them: listing, installing, running on demand (for a game's
//! sheet, for the Home page, for a command), bringing their libraries of games up to date and
//! filling in the game-card labels in the background.

use crate::{
    game_not_found, load_config, lock_db, resolve_config_path, AppState, SharedDb, GAMES_REMOVED_EVENT,
    GAMES_UPDATED_EVENT,
};
use kanso_core::models::DetectedGame;
use kanso_core::plugins::library::{self, is_allowed_address, LibraryChange};
use kanso_core::plugins::output::{is_safe_link, Badge, PluginGameData, PluginView};
use kanso_core::plugins::registry::{self, load_plugins, Plugin};
use kanso_core::plugins::{
    describe, installed_state, is_enabled, shows_badge, BadgeEntry, GameDataAnswer, HomeDataAnswer,
    PluginEngine, PluginInfo,
};
use kanso_core::{current_language, now_timestamp_ms, AppConfig, T};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

/// Sent whenever a plugin produced a new label for a game card.
const BADGES_UPDATED_EVENT: &str = "plugins:badges-updated";
/// Sent while background or manual batch plugin filling advances through library games.
const BATCH_PROGRESS_EVENT: &str = "plugins:batch-progress";
/// How often the background fill looks again even if nothing changed (cached answers expire).
const FILL_RECHECK: Duration = Duration::from_secs(15 * 60);
/// Failures in a row after which a plugin is left alone until the next pass.
const FILL_MAX_FAILURES: u32 = 3;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginBatchStatus {
    pub(crate) running: bool,
    pub(crate) done: usize,
    pub(crate) total: usize,
    pub(crate) current_plugin_id: Option<String>,
    pub(crate) current_game_title: Option<String>,
}

/// The plugin engine plus what the app needs around it.
pub(crate) struct PluginHost {
    engine: PluginEngine,
    /// The user's plugins folder.
    dir: PathBuf,
    /// One lock per plugin: its runs never overlap, so its storage is never written twice at once.
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// Serializes library reconciliation passes so an older pass never removes a newly enabled plugin's games.
    library_sync: Mutex<()>,
    /// Bumped whenever the library or the settings changed; wakes the background fill.
    generation: Mutex<u64>,
    /// Set by manual "Update all now" trigger so background fill runs even if auto-fill is disabled.
    force_batch: Mutex<bool>,
    /// Live batch fill progress read by `get_plugin_batch_status` and emitted via `BATCH_PROGRESS_EVENT`.
    batch_status: Mutex<PluginBatchStatus>,
    wake: Condvar,
}

impl PluginHost {
    pub(crate) fn new(app_version: &str, dir: PathBuf) -> Self {
        Self {
            engine: PluginEngine::new(app_version),
            dir,
            locks: Mutex::new(HashMap::new()),
            library_sync: Mutex::new(()),
            generation: Mutex::new(0),
            force_batch: Mutex::new(false),
            batch_status: Mutex::new(PluginBatchStatus::default()),
            wake: Condvar::new(),
        }
    }

    pub(crate) fn wake_background_fill(&self) {
        *self.generation.lock().unwrap_or_else(|p| p.into_inner()) += 1;
        self.wake.notify_all();
    }

    pub(crate) fn trigger_manual_batch_fill(&self) {
        *self.force_batch.lock().unwrap_or_else(|p| p.into_inner()) = true;
        {
            let mut status = self.batch_status.lock().unwrap_or_else(|p| p.into_inner());
            if !status.running {
                status.running = true;
            }
        }
        self.wake_background_fill();
    }

    pub(crate) fn current_batch_status(&self) -> PluginBatchStatus {
        self.batch_status
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn set_batch_status(&self, app: &AppHandle, status: PluginBatchStatus) {
        *self.batch_status.lock().unwrap_or_else(|p| p.into_inner()) = status.clone();
        let _ = app.emit(BATCH_PROGRESS_EVENT, &status);
    }

    fn generation(&self) -> u64 {
        *self.generation.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Blocks until the generation differs from `seen` or `timeout` passes; returns the
    /// current generation.
    fn wait_for_change(&self, seen: u64, timeout: Duration) -> u64 {
        let guard = self.generation.lock().unwrap_or_else(|p| p.into_inner());
        let (guard, _) = self
            .wake
            .wait_timeout_while(guard, timeout, |generation| *generation == seen)
            .unwrap_or_else(|p| p.into_inner());
        *guard
    }

    fn lock_for(&self, plugin_id: &str) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(|p| p.into_inner());
        Arc::clone(locks.entry(plugin_id.to_string()).or_default())
    }

    fn find(&self, plugin_id: &str) -> Result<Plugin, String> {
        registry::find_plugin(&self.dir, plugin_id)
            .ok_or_else(|| format!("{}: {plugin_id}", T::PluginNotFound.s()))
    }

    /// The plugin, provided the user has it switched on.
    fn find_enabled(&self, plugin_id: &str, config: &AppConfig) -> Result<Plugin, String> {
        let plugin = self.find(plugin_id)?;
        if !is_enabled(&plugin, config) {
            return Err(format!("{}: {plugin_id}", T::PluginNotFound.s()));
        }
        Ok(plugin)
    }

    /// Pairs `(plugin_id, setting_key)` declared as `"secret"` across all known plugins so
    /// portable backup exports strip them cleanly.
    pub(crate) fn secret_setting_keys(&self) -> std::collections::BTreeSet<(String, String)> {
        let (plugins, _) = load_plugins(&self.dir);
        let mut keys = std::collections::BTreeSet::new();
        for plugin in plugins {
            for setting in &plugin.manifest.settings {
                if setting.kind.as_str() == "secret" {
                    keys.insert((plugin.manifest.id.clone(), setting.key.clone()));
                }
            }
        }
        keys
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginList {
    plugins: Vec<PluginInfo>,
    /// One entry per folder in the plugins folder that is not a valid plugin.
    warnings: Vec<String>,
}

#[tauri::command]
pub(crate) fn list_plugins(app: AppHandle, state: State<'_, AppState>) -> PluginList {
    let config = load_config(&app);
    let lang = current_language();
    let (plugins, warnings) = load_plugins(&state.plugins.dir);
    PluginList {
        plugins: plugins
            .iter()
            .map(|plugin| describe(plugin, &config, lang))
            .collect(),
        warnings,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginPreview {
    plugin: PluginInfo,
    /// Version this plugin would replace, if one with the same id is already available.
    replaces_version: Option<String>,
}

/// Reads a plugin from disk without installing it, so the user can see what it is and which
/// hosts it will contact before agreeing.
#[tauri::command]
pub(crate) fn inspect_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<PluginPreview, String> {
    let plugin = registry::read_plugin_folder(Path::new(&path))
        .map_err(|error| format!("{}: {error}", T::PluginInvalid.s()))?;
    let replaces_version =
        registry::find_plugin(&state.plugins.dir, &plugin.manifest.id).map(|p| p.manifest.version);
    Ok(PluginPreview {
        plugin: describe(&plugin, &load_config(&app), current_language()),
        replaces_version,
    })
}

fn cached_badge(db: &SharedDb, plugin_id: &str, game_id: &str) -> Option<Badge> {
    let entry = lock_db(db).get_plugin_cache(plugin_id, game_id).ok().flatten()?;
    if !entry.ok {
        return None;
    }
    serde_json::from_str::<PluginGameData>(&entry.data)
        .ok()
        .and_then(|d| d.badge)
}

/// Installs the plugin at `path` and switches it on. Returns the settings as saved.
#[tauri::command]
pub(crate) async fn install_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<AppConfig, String> {
    let host = Arc::clone(&state.plugins);
    let db = Arc::clone(&state.db);
    let config_lock = Arc::clone(&state.config_lock);
    let app_handle = app.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || -> Result<AppConfig, String> {
        let preview = registry::read_plugin_folder(Path::new(&path))
            .map_err(|error| format!("{}: {error}", T::PluginInvalid.s()))?;
        let target_id = preview.manifest.id;
        let _sync_guard = host.library_sync.lock().unwrap_or_else(|p| p.into_inner());
        let lock = host.lock_for(&target_id);
        let _running = lock.lock().unwrap_or_else(|p| p.into_inner());

        let plugin = registry::install_plugin(&host.dir, Path::new(&path))?;
        let id = plugin.manifest.id;
        let saved = {
            let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
            let config_path = resolve_config_path(&app_handle)?;
            let mut config = AppConfig::load_from_file(&config_path)?;
            let new_state = installed_state(config.plugins.get(&id));
            config.plugins.insert(id.clone(), new_state);
            config.save_to_file(&config_path)?
        };

        // Answers of the version it replaces are not this version's
        let _ = lock_db(&db).clear_plugin_data(&id, false);
        host.wake_background_fill();
        Ok(saved)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))??;
    // If it brings a library, its games join now rather than at the next scan
    sync_libraries_in_background(&app, &state);
    Ok(saved)
}

/// Removes a plugin the user installed; if an official bundled plugin has the same id, it
/// returns in its place without dropping user settings or library entries.
#[tauri::command]
pub(crate) async fn remove_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AppConfig, String> {
    let host = Arc::clone(&state.plugins);
    let db = Arc::clone(&state.db);
    let config_lock = Arc::clone(&state.config_lock);
    let app_handle = app.clone();
    let (saved, revealed_bundled) =
        tauri::async_runtime::spawn_blocking(move || -> Result<(AppConfig, bool), String> {
            let _sync = host.library_sync.lock().unwrap_or_else(|p| p.into_inner());
            let lock = host.lock_for(&id);
            let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
            registry::remove_plugin(&host.dir, &id)?;
            host.wake_background_fill();
            let _ = lock_db(&db).clear_plugin_data(&id, true);
            let revealed_bundled = registry::bundled_plugins()
                .iter()
                .any(|plugin| plugin.manifest.id == id);

            if revealed_bundled {
                let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
                let config_path = resolve_config_path(&app_handle)?;
                Ok((AppConfig::load_from_file(&config_path)?, true))
            } else {
                // The games its library brought go with it (those the user gave something stay, as
                // not installed)
                announce(&app_handle, &library::reconcile(&db, &id, &[], now_timestamp_ms()));
                let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
                let config_path = resolve_config_path(&app_handle)?;
                let mut config = AppConfig::load_from_file(&config_path)?;
                config.plugins.remove(&id);
                // Its part of Home goes with it: installed again later, it shows until hidden again
                config.home.forget_plugin(&id);
                let saved = config.save_to_file(&config_path)?;
                Ok((saved, false))
            }
        })
        .await
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))??;
    if revealed_bundled {
        sync_libraries_in_background(&app, &state);
    }
    let _ = app.emit(BADGES_UPDATED_EVENT, ());
    Ok(saved)
}

/// Opens the plugins folder in the file manager: a plugin's folder can simply be dropped in.
#[tauri::command]
pub(crate) fn open_plugins_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let dir = &state.plugins.dir;
    fs::create_dir_all(dir)
        .map_err(|e| format!("{} {}: {e}", T::CannotCreateFolder.s(), dir.display()))?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// What a plugin shows in a game's sheet: cached while fresh, asked again with `force`.
#[tauri::command]
pub(crate) async fn plugin_game_data(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    game_id: String,
    force: bool,
) -> Result<GameDataAnswer, String> {
    let config = load_config(&app);
    let host = Arc::clone(&state.plugins);
    let db = Arc::clone(&state.db);

    tauri::async_runtime::spawn_blocking(move || {
        let plugin = host.find_enabled(&plugin_id, &config)?;
        if !plugin.manifest.game_details {
            return Err(format!("{}: {plugin_id}", T::PluginNotFound.s()));
        }
        let game = lock_db(&db)
            .get_game(&game_id)?
            .ok_or_else(|| game_not_found(&game_id))?;

        let lock = host.lock_for(&plugin_id);
        let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
        let prev_badge = if plugin.manifest.badge {
            cached_badge(&db, &plugin_id, &game_id)
        } else {
            None
        };
        let answer = host.engine.game_data(
            &db,
            &plugin,
            &config,
            current_language(),
            &game,
            force,
            now_timestamp_ms(),
        );
        let next_badge = answer.data.as_ref().and_then(|data| data.badge.as_ref());
        if plugin.manifest.badge
            && answer.error.is_none()
            && (next_badge.is_some() || prev_badge.as_ref() != next_badge)
        {
            let _ = app.emit(BADGES_UPDATED_EVENT, ());
        }
        Ok(answer)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// What a plugin adds to the Home page: cached while fresh, asked again with `force`. The
/// interface asks one plugin at a time while Home is the page shown, so a slow one does not hold
/// the others back. A plugin that is switched off, adds nothing to Home, or whose part the
/// user left out in Settings is not run.
#[tauri::command]
pub(crate) async fn plugin_home_data(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    force: bool,
) -> Result<HomeDataAnswer, String> {
    let config = load_config(&app);
    let host = Arc::clone(&state.plugins);
    let db = Arc::clone(&state.db);

    tauri::async_runtime::spawn_blocking(move || {
        let plugin = host.find_enabled(&plugin_id, &config)?;
        if !plugin.manifest.home || config.home.hides_plugin(&plugin_id) {
            return Err(format!("{}: {plugin_id}", T::PluginNotFound.s()));
        }
        let games = lock_db(&db).load_games()?;

        let lock = host.lock_for(&plugin_id);
        let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
        Ok(host.engine.home_data(
            &db,
            &plugin,
            &config,
            current_language(),
            &games,
            force,
            now_timestamp_ms(),
        ))
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// Tells the interface what bringing a plugin's library up to date changed.
fn announce(app: &AppHandle, change: &LibraryChange) {
    if !change.removed.is_empty() {
        let _ = app.emit(GAMES_REMOVED_EVENT, &change.removed);
    }
    if !change.stored.is_empty() {
        let _ = app.emit(GAMES_UPDATED_EVENT, &change.stored);
    }
}

/// Brings the libraries of the plugins up to date: every plugin that is switched on and
/// brings one is asked for its games (from its cache while that is fresh, anew with `force`),
/// and they join the library; the games of a plugin that was switched off, removed, or no
/// longer brings a library leave it. A plugin that fails takes nothing away: the games it
/// listed before stay, and the failure is returned as a line for the user. What changes
/// reaches the interface as it is stored.
pub(crate) fn sync_libraries(
    app: &AppHandle,
    db: &SharedDb,
    host: &PluginHost,
    _config: &AppConfig,
    force: bool,
) -> Vec<String> {
    let _sync_guard = host.library_sync.lock().unwrap_or_else(|p| p.into_inner());
    let fresh_config = load_config(app);
    let config = &fresh_config;
    let lang = current_language();
    let (plugins, _) = load_plugins(&host.dir);
    let mut warnings = Vec::new();
    let mut bringing: Vec<&str> = Vec::new();

    for plugin in &plugins {
        if plugin.manifest.library.is_none() || !is_enabled(plugin, config) {
            continue;
        }
        let id = plugin.manifest.id.as_str();
        bringing.push(id);
        let lock = host.lock_for(id);
        let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
        let now = now_timestamp_ms();
        let answer = host.engine.library_data(db, plugin, config, lang, force, now);
        if let Some(error) = &answer.error {
            warnings.push(format!("{}: {error}", answer.library_name));
        }
        if let Some(data) = &answer.data {
            announce(app, &library::reconcile(db, id, &data.games, now));
        }
    }

    // What an earlier pass brought from a plugin that brings nothing now
    let orphaned = library::plugins_with_games(&lock_db(db).load_games().unwrap_or_default());
    for id in orphaned.iter().filter(|id| !bringing.contains(&id.as_str())) {
        announce(app, &library::reconcile(db, id, &[], now_timestamp_ms()));
    }
    warnings
}

/// [`sync_libraries`] on a thread of its own, for the moments the user changed something
/// about the plugins: their games follow at once instead of at the next scan.
pub(crate) fn sync_libraries_in_background(app: &AppHandle, state: &AppState) {
    let (app, db, host) = (app.clone(), Arc::clone(&state.db), Arc::clone(&state.plugins));
    let spawned = std::thread::Builder::new()
        .name("kanso-plugin-libraries".to_string())
        .spawn(move || {
            let config = load_config(&app);
            for warning in sync_libraries(&app, &db, &host, &config, false) {
                eprintln!("Kanso: {warning}");
            }
        });
    if let Err(err) = spawned {
        eprintln!("Kanso: the plugins' libraries will be read at the next scan: {err}");
    }
}

/// Whether the address of a game a plugin's library brought may be opened now. The address
/// was checked when the plugin gave it; since then the plugin may have been switched off or
/// removed, or its manifest changed: it is opened only if the plugin is there, is on, still
/// brings a library and still declares what the address needs.
pub(crate) fn check_library_game(
    host: &PluginHost,
    config: &AppConfig,
    game: &DetectedGame,
) -> Result<(), String> {
    let Some(address) = game.launch_uri.as_deref().filter(|uri| !uri.trim().is_empty()) else {
        // Nothing of the plugin's would be opened
        return Ok(());
    };
    let plugin_id = game.platform_app_id.as_deref().unwrap_or_default();
    let plugin = host.find_enabled(plugin_id, config)?;
    let allowed = plugin
        .manifest
        .library
        .as_ref()
        .is_some_and(|library| is_allowed_address(address, &library.opens));
    if allowed {
        Ok(())
    } else {
        Err(format!("{}: {address}", T::UrlNotAllowed.s()))
    }
}

/// The labels plugins have for the game cards, by game id.
#[tauri::command]
pub(crate) fn plugin_badges(
    app: AppHandle,
    state: State<'_, AppState>,
) -> BTreeMap<String, Vec<BadgeEntry>> {
    let config = load_config(&app);
    let (plugins, _) = load_plugins(&state.plugins.dir);
    state
        .plugins
        .engine
        .badges(&lock_db(&state.db), &plugins, &config, current_language())
}

/// Runs a command of the Plugins menu and returns what its dialog shows.
#[tauri::command]
pub(crate) async fn run_plugin_command(
    app: AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    command_id: String,
) -> Result<PluginView, String> {
    let config = load_config(&app);
    let host = Arc::clone(&state.plugins);
    let db = Arc::clone(&state.db);

    tauri::async_runtime::spawn_blocking(move || {
        let plugin = host.find_enabled(&plugin_id, &config)?;
        let games = lock_db(&db).load_games()?;
        let lock = host.lock_for(&plugin_id);
        let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
        host.engine.run_command(
            &db,
            &plugin,
            &config,
            current_language(),
            &command_id,
            &games,
            now_timestamp_ms(),
        )
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?
}

/// Opens a link shown by a plugin in the default browser. Only plain `https` addresses.
#[tauri::command]
pub(crate) fn open_plugin_link(app: AppHandle, url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_safe_link(trimmed) {
        return Err(format!("{}: {url}", T::UrlNotAllowed.s()));
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// Returns the live state of background / manual plugin batch metadata population.
#[tauri::command]
pub(crate) fn get_plugin_batch_status(state: State<'_, AppState>) -> PluginBatchStatus {
    state.plugins.current_batch_status()
}

/// Immediately triggers a batch refresh pass across all enabled gameDetails/badge plugins,
/// even when automatic background fill is disabled in Settings.
#[tauri::command]
pub(crate) fn start_plugin_batch_fill(state: State<'_, AppState>) -> PluginBatchStatus {
    state.plugins.trigger_manual_batch_fill();
    state.plugins.current_batch_status()
}

/// Starts the thread that, whenever the library or the settings change, quietly asks the
/// plugins that label the game cards about the games they have no fresh answer for.
pub(crate) fn spawn_background_fill(app: AppHandle, db: SharedDb, host: Arc<PluginHost>) {
    let spawned = std::thread::Builder::new()
        .name("kanso-plugins".to_string())
        .spawn(move || {
            let mut seen = host.generation();
            loop {
                seen = host.wait_for_change(seen, FILL_RECHECK);
                fill_once(&app, &db, &host, seen);
            }
        });
    if let Err(err) = spawned {
        eprintln!("Kanso: plugins will not update in the background: {err}");
    }
}

fn fill_once(app: &AppHandle, db: &SharedDb, host: &PluginHost, generation: u64) {
    let manual_force = {
        let mut guard = host.force_batch.lock().unwrap_or_else(|p| p.into_inner());
        let val = *guard;
        *guard = false;
        val
    };
    let config = load_config(app);
    if !manual_force && !config.plugin_background_fill {
        host.set_batch_status(app, PluginBatchStatus::default());
        return;
    }

    let pause = Duration::from_millis(u64::from(config.plugin_batch_pause_ms.clamp(150, 10_000)));
    let lang = current_language();
    let (plugins, _) = load_plugins(&host.dir);
    let workers: Vec<&Plugin> = plugins
        .iter()
        .filter(|plugin| {
            is_enabled(plugin, &config)
                && plugin.manifest.game_details
                && (manual_force || (plugin.manifest.background && shows_badge(plugin, &config)))
        })
        .collect();
    if workers.is_empty() {
        host.set_batch_status(app, PluginBatchStatus::default());
        return;
    }

    let mut games = lock_db(db).load_games().unwrap_or_default();
    // Labels are for the cards of the library on disk; other games are asked on demand
    games.retain(|game| !game.is_hidden && game.is_installed);
    // What was played last gets its labels first
    games.sort_by_key(|game| Reverse(game.last_played_at));

    let now_check = now_timestamp_ms();
    let mut pending: Vec<(&Plugin, &DetectedGame)> = Vec::new();
    {
        let db_guard = lock_db(db);
        for plugin in &workers {
            for game in &games {
                if host
                    .engine
                    .needs_game_data(&db_guard, plugin, &config, lang, &game.id, now_check)
                {
                    pending.push((*plugin, game));
                }
            }
        }
    }

    let total = pending.len();
    if total == 0 {
        host.set_batch_status(app, PluginBatchStatus::default());
        return;
    }

    let mut done = 0usize;
    let mut failed_plugins: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for (plugin, game) in pending {
        // The library or the settings changed: yield cleanly so the new pass runs immediately.
        if host.generation() != generation {
            if manual_force {
                *host.force_batch.lock().unwrap_or_else(|p| p.into_inner()) = true;
            }
            return;
        }
        let failures = failed_plugins.get(&plugin.manifest.id).copied().unwrap_or(0);
        if failures >= FILL_MAX_FAILURES {
            done += 1;
            continue;
        }

        host.set_batch_status(
            app,
            PluginBatchStatus {
                running: true,
                done,
                total,
                current_plugin_id: Some(plugin.manifest.id.clone()),
                current_game_title: Some(game.title.clone()),
            },
        );

        let now = now_timestamp_ms();
        let lock = host.lock_for(&plugin.manifest.id);
        let (prev_badge, answer) = {
            let _running = lock.lock().unwrap_or_else(|p| p.into_inner());
            if host.generation() != generation {
                if manual_force {
                    *host.force_batch.lock().unwrap_or_else(|p| p.into_inner()) = true;
                }
                return;
            }
            let prev = if plugin.manifest.badge {
                cached_badge(db, &plugin.manifest.id, &game.id)
            } else {
                None
            };
            let ans = host.engine.game_data(db, plugin, &config, lang, game, false, now);
            (prev, ans)
        };
        done += 1;
        if answer.error.is_some() {
            failed_plugins.insert(plugin.manifest.id.clone(), failures + 1);
        } else {
            failed_plugins.insert(plugin.manifest.id.clone(), 0);
            let next_badge = answer.data.as_ref().and_then(|data| data.badge.as_ref());
            if plugin.manifest.badge && (next_badge.is_some() || prev_badge.as_ref() != next_badge) {
                let _ = app.emit(BADGES_UPDATED_EVENT, ());
            }
        }
        if done < total {
            let _ = host.wait_for_change(generation, pause);
        }
    }

    host.set_batch_status(
        app,
        PluginBatchStatus {
            running: false,
            done,
            total,
            current_plugin_id: None,
            current_game_title: None,
        },
    );
}
