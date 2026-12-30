//! Portable, single-file local backup (`.kanso-backup.json`) for settings, smart collections,
//! library curations, play sessions and installed user themes.
//!
//! API keys and secret plugin credentials are never written to backup files; importing a backup
//! preserves any API keys and local folders already configured on the target machine.

use crate::cleaner::clean_game_title;
use crate::config::{sanitize_collections, AppConfig, AutoBackupConfig};
use crate::db::LibraryDb;
use crate::i18n::{Lang, T};
use crate::mac_bundle::is_launchable_on;
use crate::metadata::{canonical_genre_key, dedup_custom_genres_against, translate_genre};
use crate::models::{
    is_unc_path_str, now_timestamp_ms, sanitize_game_notes, sanitize_launch_args,
    sanitize_launch_profiles, sanitize_launch_uri, DetectedGame, GamePlatform, PlaySession,
    MAX_LAUNCH_PROFILES,
};
use crate::platform::Os;
use crate::playtime::measured_minutes;
use crate::store::LibraryStore;
use crate::theme::{list_user_themes, save_user_theme, Theme};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Current `.kanso-backup.json` schema version.
pub const BACKUP_FORMAT_VERSION: u32 = 1;
/// Largest backup Kanso reads, and so the largest it writes: a file that could not be restored must
/// never pass for a backup. A theme brings its fonts along, up to 16 MB of text, so this has room
/// for some thirty of the heaviest. Games, sessions and themes are not counted: all come back.
const MAX_BACKUP_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub games_count: usize,
    pub sessions_count: usize,
    pub themes_count: usize,
    pub collections_count: usize,
}

#[derive(Debug, Clone)]
pub struct BackupSnapshotData {
    pub games: Vec<DetectedGame>,
    pub play_sessions: Vec<PlaySession>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupImportReport {
    pub games_imported: usize,
    pub sessions_imported: usize,
    pub themes_imported: usize,
    pub collections_imported: usize,
    pub config: AppConfig,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KansoBackupFile {
    kanso_backup: u32,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    app_version: String,
    #[serde(default)]
    config: AppConfig,
    #[serde(default)]
    games: Vec<DetectedGame>,
    #[serde(default)]
    play_sessions: Vec<PlaySession>,
    #[serde(default)]
    themes: Vec<Value>,
}

fn is_unc_path(path: &Path) -> bool {
    is_unc_path_str(&path.to_string_lossy())
}

fn looks_like_secret_key_name(key: &str) -> bool {
    let lower = key.trim().to_ascii_lowercase();
    lower.contains("apikey")
        || lower.contains("api_key")
        || lower.contains("secret")
        || lower.contains("token")
        || lower.contains("password")
}

fn strip_config_secrets(
    config: &AppConfig,
    secret_plugin_keys: &BTreeSet<(String, String)>,
) -> AppConfig {
    let mut redacted = config.clone().sanitized();
    redacted.steamgriddb_api_key.clear();
    for (plugin_id, state) in &mut redacted.plugins {
        state.settings.retain(|key, _| {
            !secret_plugin_keys.contains(&(plugin_id.clone(), key.clone()))
                && !looks_like_secret_key_name(key)
        });
    }
    redacted
}

fn portable_game_snapshot(mut game: DetectedGame) -> DetectedGame {
    // Local filesystem cover paths point to one user's AppData folder and are re-fetched
    // automatically on another machine; remote https covers stay portable.
    if !game
        .cover_path
        .as_deref()
        .is_some_and(|p| p.starts_with("https://"))
    {
        game.cover_path = None;
    }
    game.notes = sanitize_game_notes(game.notes.as_deref());
    game.launch_args = sanitize_launch_args(game.launch_args.as_deref());
    game.launch_profiles = sanitize_launch_profiles(&game.launch_profiles);
    game.launch_uri = sanitize_launch_uri(&game.platform, game.launch_uri.as_deref());
    if let Some(active) = game.active_launch_profile.as_deref() {
        game.active_launch_profile = game
            .launch_profiles
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(active))
            .map(|p| p.id.clone());
    }
    game
}

/// Reads all portable backup records from `db` so the DB mutex can be released immediately
/// before theme discovery, JSON serialization, and disk writes.
pub fn collect_backup_snapshot(db: &LibraryDb) -> Result<BackupSnapshotData, String> {
    let games = db
        .load_games()?
        .into_iter()
        .map(portable_game_snapshot)
        .collect();
    let play_sessions = db.load_play_sessions(0)?;
    Ok(BackupSnapshotData {
        games,
        play_sessions,
    })
}

fn backup_too_large(max_bytes: u64) -> String {
    T::BackupTooLarge.s().replace("{max}", &(max_bytes / (1024 * 1024)).to_string())
}

/// Writes `serialized` to `dest`, unless it is larger than `max_bytes`: then `dest` stays as it was.
fn write_backup_file_atomic(dest: &Path, mut serialized: String, max_bytes: u64) -> Result<(), String> {
    serialized.push('\n');
    if serialized.len() as u64 > max_bytes {
        return Err(backup_too_large(max_bytes));
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("{} {}: {e}", T::CannotCreateFolder.s(), parent.display())
            })?;
        }
    }
    crate::models::write_bytes_atomic(dest, serialized.as_bytes())
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))
}

/// Writes a previously collected [`BackupSnapshotData`] cleanly without holding a DB lock.
pub fn export_backup_snapshot(
    dest: &Path,
    app_version: &str,
    config: &AppConfig,
    snapshot: &BackupSnapshotData,
    themes_dir: &Path,
    secret_plugin_keys: &BTreeSet<(String, String)>,
) -> Result<BackupSummary, String> {
    let is_json = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_unc_path(dest) || !is_json {
        return Err(format!("{} {}", T::CannotSave.s(), dest.display()));
    }

    let clean_config = strip_config_secrets(config, secret_plugin_keys);
    let collections_count = clean_config.collections.len();

    let (installed_themes, _) = list_user_themes(themes_dir);
    let themes: Vec<Value> = installed_themes
        .iter()
        .filter_map(|theme| {
            let mut val = serde_json::from_str::<Value>(&theme.to_json()).ok()?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("id".to_string(), Value::String(theme.id.clone()));
            }
            Some(val)
        })
        .collect();

    let summary = BackupSummary {
        games_count: snapshot.games.len(),
        sessions_count: snapshot.play_sessions.len(),
        themes_count: themes.len(),
        collections_count,
    };

    let payload = KansoBackupFile {
        kanso_backup: BACKUP_FORMAT_VERSION,
        created_at: now_timestamp_ms(),
        app_version: app_version.trim().chars().take(32).collect(),
        config: clean_config,
        games: snapshot.games.clone(),
        play_sessions: snapshot.play_sessions.clone(),
        themes,
    };

    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;
    write_backup_file_atomic(dest, serialized, MAX_BACKUP_FILE_BYTES)?;
    Ok(summary)
}

/// Writes a complete, secret-free `.kanso-backup.json` snapshot to `dest`.
pub fn export_backup_file(
    dest: &Path,
    app_version: &str,
    config: &AppConfig,
    db: &LibraryDb,
    themes_dir: &Path,
    secret_plugin_keys: &BTreeSet<(String, String)>,
) -> Result<BackupSummary, String> {
    let snapshot = collect_backup_snapshot(db)?;
    export_backup_snapshot(
        dest,
        app_version,
        config,
        &snapshot,
        themes_dir,
        secret_plugin_keys,
    )
}

fn merge_custom_genres(
    existing_custom: &[String],
    incoming_custom: &[String],
    store_genres: &[String],
    lang: Lang,
) -> Vec<String> {
    let mut seen: HashSet<String> = store_genres
        .iter()
        .map(|g| canonical_genre_key(g))
        .filter(|k| !k.is_empty())
        .collect();
    let mut merged = Vec::new();
    for raw in existing_custom.iter().chain(incoming_custom.iter()) {
        let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let cleaned: String = collapsed.chars().filter(|c| !c.is_control()).take(40).collect();
        if cleaned.is_empty() {
            continue;
        }
        let normalized = translate_genre(&cleaned, lang)
            .map(ToString::to_string)
            .unwrap_or(cleaned);
        let key = canonical_genre_key(&normalized);
        if !key.is_empty() && seen.insert(key) {
            merged.push(normalized);
            if merged.len() >= 24 {
                break;
            }
        }
    }
    dedup_custom_genres_against(&merged, store_genres)
}

/// Minutes of play in the history here that Kanso measured after the backup was made, by game: the
/// totals of the backup cannot have them. There are none when it does not say when it was made. What
/// was played before that is left out even if the backup has no such session, because a store's
/// client may have counted it there; a session that is in the backup never counts as later, whatever
/// the clock of the other PC said.
fn minutes_since_backup(
    db: &LibraryDb,
    created_at: u64,
    backup_sessions: &[PlaySession],
) -> Result<HashMap<String, u32>, String> {
    if created_at == 0 {
        return Ok(HashMap::new());
    }
    let in_backup: HashSet<(&str, u64)> =
        backup_sessions.iter().map(|session| (session.game_id.trim(), session.started_at)).collect();
    let mut since = db.load_play_sessions(created_at)?;
    since.retain(|session| !in_backup.contains(&(session.game_id.as_str(), session.started_at)));
    Ok(measured_minutes(&since).into_iter().map(|(id, minutes)| (id.to_string(), minutes)).collect())
}

/// Tidies the id and the titles of a game of a backup; `false` when it has none to go by.
fn is_a_game(game: &mut DetectedGame) -> bool {
    game.id = game.id.trim().to_string();
    game.title = game.title.trim().to_string();
    if game.clean_title.trim().is_empty() {
        game.clean_title = clean_game_title(&game.title);
    }
    !game.id.is_empty()
        && game.id.len() <= 200
        && !game.id.chars().any(char::is_control)
        && !game.title.is_empty()
}

/// Restores themes, settings, smart collections, library curations and play sessions from `source`,
/// merging non-destructively with local credentials and installed games.
pub fn import_backup_file(
    source: &Path,
    config_path: &Path,
    db: &mut LibraryDb,
    themes_dir: &Path,
    active_lang: Lang,
) -> Result<BackupImportReport, String> {
    import_backup_file_on(Os::HERE, source, config_path, db, themes_dir, active_lang)
}

/// [`import_backup_file`] on `os`. The paths of another system are kept as they are, in the games
/// and in their launch profiles: they mean nothing here, but the library may go back there.
fn import_backup_file_on(
    os: Os,
    source: &Path,
    config_path: &Path,
    db: &mut LibraryDb,
    themes_dir: &Path,
    active_lang: Lang,
) -> Result<BackupImportReport, String> {
    if is_unc_path(source) {
        return Err(format!("{} {}", T::CannotRead.s(), source.display()));
    }
    let meta = fs::metadata(source)
        .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), source.display()))?;
    if !meta.is_file() {
        return Err(format!("{}: {}", T::BackupInvalid.s(), source.display()));
    }
    if meta.len() > MAX_BACKUP_FILE_BYTES {
        return Err(backup_too_large(MAX_BACKUP_FILE_BYTES));
    }
    let raw = fs::read_to_string(source)
        .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), source.display()))?;
    let parsed: KansoBackupFile = serde_json::from_str(&raw)
        .map_err(|e| format!("{}: {e}", T::BackupInvalid.s()))?;
    drop(raw);
    if parsed.kanso_backup == 0 || parsed.kanso_backup > BACKUP_FORMAT_VERSION {
        return Err(format!(
            "{}: kansoBackup {} (max {BACKUP_FORMAT_VERSION})",
            T::BackupInvalid.s(),
            parsed.kanso_backup
        ));
    }

    // 1. Restore user themes first so `config.theme_id` resolves cleanly without creating duplicates
    let mut known_themes = list_user_themes(themes_dir).0;
    let mut themes_imported = 0usize;
    // Two themes may share a name. An entry goes to the theme of its id; its name is used only
    // for a theme that no entry names by id and that this import has not written already
    let backup_theme_ids: HashSet<String> = parsed
        .themes
        .iter()
        .filter_map(|entry| entry.get("id").and_then(Value::as_str))
        .map(|id| id.trim().to_ascii_lowercase())
        .collect();
    let mut restored_ids: HashSet<String> = HashSet::new();
    for entry in &parsed.themes {
        let Ok(theme_json) = serde_json::to_string(entry) else {
            continue;
        };
        let Ok(theme) = Theme::from_json(&theme_json) else {
            continue;
        };
        let raw_id = entry
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let existing_id = raw_id
            .and_then(|rid| known_themes.iter().find(|existing| existing.id.eq_ignore_ascii_case(rid)))
            .or_else(|| {
                known_themes.iter().find(|existing| {
                    !restored_ids.contains(&existing.id)
                        && !backup_theme_ids.contains(&existing.id)
                        && existing.name.eq_ignore_ascii_case(&theme.name)
                })
            })
            .map(|existing| existing.id.clone());
        let safe_incoming_id = raw_id
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 64
                    && !s.starts_with('-')
                    && !s.ends_with('-')
                    && s.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            });
        let replace_target = existing_id.or(safe_incoming_id);
        if let Ok(saved) = save_user_theme(themes_dir, &theme, replace_target.as_deref()) {
            themes_imported += 1;
            restored_ids.insert(saved.id.clone());
            if let Some(pos) = known_themes.iter().position(|t| t.id == saved.id) {
                known_themes[pos] = saved;
            } else {
                known_themes.push(saved);
            }
        }
    }

    // 2. Merge AppConfig, keeping local API keys, local custom folders and valid local emulators intact
    let local_config = AppConfig::load_from_file(config_path).unwrap_or_default();
    let mut merged_config = parsed.config.sanitized();
    if merged_config.steamgriddb_api_key.is_empty() && !local_config.steamgriddb_api_key.is_empty() {
        merged_config.steamgriddb_api_key = local_config.steamgriddb_api_key.clone();
    }
    match merged_config.auto_backup.custom_dir.as_deref() {
        Some(incoming_dir) => {
            let p = Path::new(incoming_dir);
            if is_unc_path_str(incoming_dir) || !p.is_absolute() || !p.exists() {
                merged_config.auto_backup.custom_dir = local_config.auto_backup.custom_dir.clone();
            }
        }
        None => {
            if local_config.auto_backup.custom_dir.is_some() {
                merged_config.auto_backup.custom_dir = local_config.auto_backup.custom_dir.clone();
            }
        }
    }
    let mut combined_folders = local_config.custom_folders.clone();
    combined_folders.extend(merged_config.custom_folders.into_iter().filter(|raw| {
        let trimmed = raw.trim();
        !trimmed.is_empty()
            && !is_unc_path_str(trimmed)
            && Path::new(trimmed).is_absolute()
            && Path::new(trimmed).is_dir()
    }));
    merged_config.custom_folders = combined_folders;

    let mut combined_executables = local_config.custom_executables.clone();
    combined_executables.extend(merged_config.custom_executables.into_iter().filter(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() || is_unc_path_str(trimmed) {
            return false;
        }
        let path = Path::new(trimmed);
        path.is_absolute() && crate::scanner::standalone::is_custom_executable(os, path)
    }));
    merged_config.custom_executables = combined_executables;

    let local_emulators: HashMap<String, crate::config::EmulatorSetting> = local_config
        .emulators
        .into_iter()
        .map(|entry| (entry.id.clone(), entry))
        .collect();
    let mut merged_emulators = Vec::new();
    let mut seen_emulator_ids = HashSet::new();
    for mut incoming_emu in merged_config.emulators {
        seen_emulator_ids.insert(incoming_emu.id.clone());
        let local_entry = local_emulators.get(&incoming_emu.id);
        let incoming_exe_ok = !incoming_emu.exe_path.is_empty()
            && !is_unc_path_str(&incoming_emu.exe_path)
            && Path::new(&incoming_emu.exe_path).is_absolute()
            && is_launchable_on(os, Path::new(&incoming_emu.exe_path));
        if !incoming_exe_ok {
            incoming_emu.exe_path = local_entry.map(|e| e.exe_path.clone()).unwrap_or_default();
        }
        let mut combined_emu_folders = local_entry.map(|e| e.folders.clone()).unwrap_or_default();
        for folder in incoming_emu.folders {
            let folder_path = Path::new(&folder);
            if !is_unc_path_str(&folder)
                && folder_path.is_absolute()
                && folder_path.is_dir()
                && !combined_emu_folders
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&folder))
            {
                combined_emu_folders.push(folder);
            }
        }
        incoming_emu.folders = combined_emu_folders;
        if incoming_emu.args.is_empty() {
            if let Some(local_args) = local_entry.map(|e| &e.args).filter(|a| !a.is_empty()) {
                incoming_emu.args = local_args.clone();
            }
        }
        if !incoming_emu.exe_path.is_empty()
            || !incoming_emu.folders.is_empty()
            || !incoming_emu.args.is_empty()
        {
            merged_emulators.push(incoming_emu);
        }
    }
    for (id, local_emu) in local_emulators {
        if !seen_emulator_ids.contains(&id) {
            merged_emulators.push(local_emu);
        }
    }
    merged_config.emulators = merged_emulators;

    for (plugin_id, local_state) in &local_config.plugins {
        if let Some(entry) = merged_config.plugins.get_mut(plugin_id) {
            for (key, value) in &local_state.settings {
                if !value.trim().is_empty() && !entry.settings.contains_key(key) {
                    entry.settings.insert(key.clone(), value.clone());
                }
            }
        } else {
            merged_config
                .plugins
                .insert(plugin_id.clone(), local_state.clone());
        }
    }

    let mut combined_collections = sanitize_collections(local_config.collections);
    let existing_col_count = combined_collections.len();
    let mut existing_col_ids: HashSet<String> =
        combined_collections.iter().map(|c| c.id.clone()).collect();
    for incoming_col in sanitize_collections(merged_config.collections) {
        if existing_col_ids.insert(incoming_col.id.clone()) {
            combined_collections.push(incoming_col);
        }
    }
    merged_config.collections = sanitize_collections(combined_collections);
    let collections_imported = merged_config
        .collections
        .len()
        .saturating_sub(existing_col_count);

    // 3. Find the games the library knows by another id: from here on they go by the one they have
    // here, with their sessions and their place in the queue
    let mut store = LibraryStore::load(db)?;
    let mut games = parsed.games;
    games.retain_mut(is_a_game);
    let mut play_sessions = parsed.play_sessions;
    let moved = store.ids_of_moved_games(&db.load_play_sessions(0)?, &games, &play_sessions);
    let sessions = play_sessions.iter_mut().map(|session| &mut session.game_id);
    for id in games.iter_mut().map(|game| &mut game.id).chain(sessions).chain(&mut merged_config.home.up_next) {
        if let Some(id_here) = moved.get(id.trim()) {
            *id = id_here.clone();
        }
    }

    let saved_config = merged_config.save_to_file(config_path)?;
    let target_lang = saved_config.lang().unwrap_or(active_lang);

    // 4. Merge the play sessions, and with them the hours Kanso measured on the two sides. The
    // history here may still have some under an id of the backup: they go to the same game first
    let sessions_moved = db.move_play_sessions(&moved)?;
    let since_backup = minutes_since_backup(db, parsed.created_at, &play_sessions)?;
    let sessions_imported = sessions_moved + db.import_play_sessions(&play_sessions)?;
    let all_sessions = db.load_play_sessions(0)?;
    let measured = measured_minutes(&all_sessions);

    // 5. Merge games into LibraryStore + SQLite
    let mut games_imported = 0usize;
    // Where each game is in the store: looking for it, or sorting the store again, at every game of
    // a large library takes far longer than all the rest
    let mut positions: HashMap<String, usize> =
        store.games.iter().enumerate().map(|(position, game)| (game.id.clone(), position)).collect();

    for mut incoming in games {
        incoming.notes = sanitize_game_notes(incoming.notes.as_deref());
        incoming.launch_args = sanitize_launch_args(incoming.launch_args.as_deref());
        incoming.launch_profiles = sanitize_launch_profiles(&incoming.launch_profiles);
        incoming.launch_uri = sanitize_launch_uri(&incoming.platform, incoming.launch_uri.as_deref());
        if let Some(active) = incoming.active_launch_profile.as_deref() {
            incoming.active_launch_profile = incoming
                .launch_profiles
                .iter()
                .find(|p| p.id.eq_ignore_ascii_case(active))
                .map(|p| p.id.clone());
        }
        let since = since_backup.get(&incoming.id).copied().filter(|minutes| *minutes > 0);
        if let Some(since) = since.filter(|_| incoming.platform != GamePlatform::Steam) {
            incoming.playtime_minutes = Some(incoming.playtime_minutes.unwrap_or(0).saturating_add(since));
        }

        if let Some(&position) = positions.get(&incoming.id) {
            let existing = &mut store.games[position];
            existing.is_favorite |= incoming.is_favorite;
            existing.is_hidden |= incoming.is_hidden;
            if incoming.status.is_some() {
                existing.status = incoming.status;
            }
            if incoming.notes.is_some() {
                existing.notes = incoming.notes;
            }
            if incoming.launch_args.is_some() {
                existing.launch_args = incoming.launch_args;
            }
            if !incoming.launch_profiles.is_empty() {
                if existing.launch_profiles.is_empty() {
                    existing.launch_profiles = incoming.launch_profiles;
                } else {
                    for prof in incoming.launch_profiles {
                        if existing.launch_profiles.len() >= MAX_LAUNCH_PROFILES {
                            break;
                        }
                        if !existing
                            .launch_profiles
                            .iter()
                            .any(|e| e.id.eq_ignore_ascii_case(&prof.id))
                        {
                            existing.launch_profiles.push(prof);
                        }
                    }
                }
            }
            if existing.active_launch_profile.is_none() {
                if let Some(active) = incoming.active_launch_profile.as_deref() {
                    if let Some(matched) = existing
                        .launch_profiles
                        .iter()
                        .find(|p| p.id.eq_ignore_ascii_case(active))
                    {
                        existing.active_launch_profile = Some(matched.id.clone());
                    }
                }
            }
            existing.playtime_minutes = existing.playtime_minutes.max(incoming.playtime_minutes);
            existing.last_played_at = existing.last_played_at.max(incoming.last_played_at);
            existing.play_count = existing.play_count.max(incoming.play_count);
            if existing.steamgriddb_id.is_none() {
                existing.steamgriddb_id = incoming.steamgriddb_id;
            }
            if existing.steam_store_appid.is_none() {
                existing.steam_store_appid = incoming.steam_store_appid;
            }
            if incoming.custom_override && !existing.custom_override {
                existing.title = incoming.title;
                existing.clean_title = incoming.clean_title;
                existing.title_provisional = false;
                if incoming.short_description.is_some() {
                    existing.short_description = incoming.short_description;
                }
                if !incoming.genres.is_empty() {
                    existing.genres = incoming.genres;
                }
                existing.custom_override = true;
            }
            existing.custom_genres = merge_custom_genres(
                &existing.custom_genres,
                &incoming.custom_genres,
                &existing.genres,
                target_lang,
            );
            games_imported += 1;
        } else {
            if !incoming.install_dir.trim().is_empty()
                && !crate::models::is_absolute_local_path(&incoming.install_dir)
            {
                incoming.install_dir.clear();
            }
            if incoming.platform != GamePlatform::Plugin {
                let dir_exists = !incoming.install_dir.trim().is_empty()
                    && !is_unc_path_str(&incoming.install_dir)
                    && Path::new(&incoming.install_dir).is_absolute()
                    && Path::new(&incoming.install_dir).is_dir();
                let exe_exists = incoming.platform == GamePlatform::Standalone
                    && incoming.executable_path.as_deref().is_some_and(|raw| {
                        let trimmed = raw.trim();
                        !trimmed.is_empty()
                            && !is_unc_path_str(trimmed)
                            && Path::new(trimmed).is_absolute()
                            && is_launchable_on(os, Path::new(trimmed))
                    });
                incoming.is_installed = dir_exists || exe_exists;
                if !incoming.is_installed {
                    incoming.version = None;
                }
            }
            if !incoming
                .cover_path
                .as_deref()
                .is_some_and(|p| p.starts_with("https://"))
            {
                incoming.cover_path = None;
                incoming.metadata_attempted_at = 0;
            }
            if let Some(exe) = incoming.executable_path.as_deref() {
                if !crate::models::is_absolute_local_path(exe) {
                    incoming.executable_path = None;
                }
            }
            if !incoming.is_installed
                || incoming
                    .executable_path
                    .as_deref()
                    .is_none_or(|p| !is_launchable_on(os, Path::new(p)))
            {
                incoming.custom_launch = false;
            }
            incoming.custom_genres = merge_custom_genres(
                &[],
                &incoming.custom_genres,
                &incoming.genres,
                target_lang,
            );
            positions.insert(incoming.id.clone(), store.games.len());
            store.games.push(incoming);
            games_imported += 1;
        }
    }

    // A game was played for at least as long as its sessions say, now that all of them are here.
    // One of which the backup has no session is not its business: its total stays as it was
    let with_sessions: HashSet<&str> = play_sessions.iter().map(|session| session.game_id.trim()).collect();
    for game in store.games.iter_mut().filter(|game| game.platform != GamePlatform::Steam) {
        if with_sessions.contains(game.id.as_str()) {
            let minutes = measured.get(game.id.as_str()).copied().filter(|minutes| *minutes > 0);
            game.playtime_minutes = game.playtime_minutes.max(minutes);
        }
    }

    store.save_all(db)?;
    let _ = crate::owned::translate_cached_genres(db, target_lang);

    Ok(BackupImportReport {
        games_imported,
        sessions_imported,
        themes_imported,
        collections_imported,
        config: saved_config,
    })
}

/// Prefix used exclusively by automatic snapshots so rotation never removes manual backups.
pub const AUTO_BACKUP_FILE_PREFIX: &str = "kanso-auto-";
/// Extension shared with manual backups so automatic snapshots open identically on Restore.
pub const AUTO_BACKUP_FILE_SUFFIX: &str = ".kanso-backup.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoBackupEntry {
    pub file_name: String,
    pub path: String,
    pub created_at: u64,
    pub size_bytes: u64,
}

/// Resolves the active folder for periodic snapshots, falling back to `default_backups_dir`
/// whenever `custom_dir` is blank, relative, or a UNC network share.
pub fn resolve_auto_backup_dir(default_backups_dir: &Path, cfg: &AutoBackupConfig) -> PathBuf {
    if let Some(custom) = cfg.custom_dir.as_deref() {
        let candidate = Path::new(custom.trim());
        if !candidate.as_os_str().is_empty() && !is_unc_path(candidate) && candidate.is_absolute() {
            return candidate.to_path_buf();
        }
    }
    default_backups_dir.to_path_buf()
}

fn parse_auto_backup_timestamp_ms(file_name: &str, path: &Path) -> u64 {
    if let Some(stem) = file_name
        .strip_prefix(AUTO_BACKUP_FILE_PREFIX)
        .and_then(|s| s.strip_suffix(AUTO_BACKUP_FILE_SUFFIX))
    {
        if let Some(last_part) = stem.rsplit('_').next() {
            if let Ok(ts) = last_part.parse::<u64>() {
                return ts;
            }
        }
    }
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Lists existing automatic snapshots in `dir`, sorted newest-first.
pub fn list_auto_backups(dir: &Path) -> Vec<AutoBackupEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if !file_name.starts_with(AUTO_BACKUP_FILE_PREFIX)
            || !file_name.ends_with(AUTO_BACKUP_FILE_SUFFIX)
        {
            continue;
        }
        let path = entry.path();
        let created_at = parse_auto_backup_timestamp_ms(&file_name, &path);
        let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        out.push(AutoBackupEntry {
            file_name,
            path: path.to_string_lossy().into_owned(),
            created_at,
            size_bytes,
        });
    }
    out.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    out
}

/// Returns the resolved backup folder path when an automatic backup should run right now,
/// or `None` if disabled or not yet due. Checked without locking the database.
pub fn is_auto_backup_due(
    default_backups_dir: &Path,
    config: &AppConfig,
    force: bool,
    now_ms: u64,
) -> Option<PathBuf> {
    let ab = config.auto_backup.clone().sanitized();
    if !force && !ab.enabled {
        return None;
    }
    let dir = resolve_auto_backup_dir(default_backups_dir, &ab);
    if !force {
        let existing = list_auto_backups(&dir);
        let interval_ms = u64::from(ab.interval_hours).saturating_mul(3_600_000);
        if let Some(latest) = existing.first() {
            if now_ms.saturating_sub(latest.created_at) < interval_ms {
                return None;
            }
        }
    }
    Some(dir)
}

/// Writes and rotates an automatic backup from a pre-collected [`BackupSnapshotData`]
/// without holding a database lock during theme loading or file I/O.
#[allow(clippy::too_many_arguments)]
pub fn run_auto_backup_from_snapshot(
    default_backups_dir: &Path,
    app_version: &str,
    config: &AppConfig,
    snapshot: &BackupSnapshotData,
    themes_dir: &Path,
    secret_plugin_keys: &BTreeSet<(String, String)>,
    force: bool,
    now_ms: u64,
) -> Result<Option<AutoBackupEntry>, String> {
    let Some(dir) = is_auto_backup_due(default_backups_dir, config, force, now_ms) else {
        return Ok(None);
    };
    let ab = config.auto_backup.clone().sanitized();
    let file_name = format!("{AUTO_BACKUP_FILE_PREFIX}{now_ms}{AUTO_BACKUP_FILE_SUFFIX}");
    let dest = dir.join(&file_name);
    export_backup_snapshot(
        &dest,
        app_version,
        config,
        snapshot,
        themes_dir,
        secret_plugin_keys,
    )?;

    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    let max_keep = ab.max_snapshots.clamp(2, 30) as usize;
    let snapshots = list_auto_backups(&dir);
    for old in snapshots.into_iter().skip(max_keep) {
        let _ = fs::remove_file(&old.path);
    }

    Ok(Some(AutoBackupEntry {
        file_name,
        path: dest.to_string_lossy().into_owned(),
        created_at: now_ms,
        size_bytes,
    }))
}

/// Runs periodic auto-backup if enabled and due (or unconditionally when `force` is `true`),
/// rotating oldest `kanso-auto-*.kanso-backup.json` snapshots beyond `max_snapshots`.
pub fn run_auto_backup(
    default_backups_dir: &Path,
    app_version: &str,
    config: &AppConfig,
    db: &LibraryDb,
    themes_dir: &Path,
    secret_plugin_keys: &BTreeSet<(String, String)>,
    force: bool,
) -> Result<Option<AutoBackupEntry>, String> {
    run_auto_backup_at(
        default_backups_dir,
        app_version,
        config,
        db,
        themes_dir,
        secret_plugin_keys,
        force,
        now_timestamp_ms(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_auto_backup_at(
    default_backups_dir: &Path,
    app_version: &str,
    config: &AppConfig,
    db: &LibraryDb,
    themes_dir: &Path,
    secret_plugin_keys: &BTreeSet<(String, String)>,
    force: bool,
    now_ms: u64,
) -> Result<Option<AutoBackupEntry>, String> {
    if is_auto_backup_due(default_backups_dir, config, force, now_ms).is_none() {
        return Ok(None);
    }
    let snapshot = collect_backup_snapshot(db)?;
    run_auto_backup_from_snapshot(
        default_backups_dir,
        app_version,
        config,
        &snapshot,
        themes_dir,
        secret_plugin_keys,
        force,
        now_ms,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CustomCollection, PluginState};
    use crate::models::GameStatus;
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use std::collections::BTreeMap;
    use tempfile::tempdir;

    #[test]
    fn backup_round_trip_strips_secrets_and_merges_idempotently() {
        let src_dir = tempdir().unwrap();
        let src_themes = src_dir.path().join("themes");
        let backup_file = src_dir.path().join("my.kanso-backup.json");

        let custom_theme = Theme::from_json(r##"{"name":"Mio Tema","colors":{"accent":"#12ab56"}}"##).unwrap();
        save_user_theme(&src_themes, &custom_theme, None).unwrap();

        let src_db = LibraryDb::open_in_memory().unwrap();
        let mut game = DetectedGame::new_detected(
            "steam:620".into(),
            "Portal 2".into(),
            "Portal 2".into(),
            GamePlatform::Steam,
            Some("620".into()),
            r"C:\Steam\steamapps\common\Portal 2".into(),
            None,
            Some("steam://rungameid/620".into()),
        );
        game.is_favorite = true;
        game.status = Some(GameStatus::Finished);
        game.custom_genres = vec!["Co-op serale".into(), "Rompicapo".into()];
        game.notes = Some("# Appunti\nLivello segreto completato.".into());
        game.launch_args = Some("-novid -console".into());
        game.playtime_minutes = Some(840);
        game.cover_path = Some(r"C:\Users\Alice\AppData\Local\covers\steam_620.jpg".into());
        src_db.upsert_game(&game).unwrap();
        src_db
            .insert_play_session(&PlaySession {
                game_id: "steam:620".into(),
                started_at: 1_700_000_000_000,
                seconds: 3_600,
                source: "steam".into(),
            })
            .unwrap();

        let mut src_config = AppConfig {
            steamgriddb_api_key: "super_secret_sgdb".into(),
            theme_id: Some("mio-tema".into()),
            collections: vec![CustomCollection {
                id: String::new(),
                name: "Co-op Preferiti".into(),
                collection: "favorites".into(),
                sort: Some("playtime".into()),
                ..Default::default()
            }],
            plugins: BTreeMap::from([(
                "price-history".into(),
                PluginState {
                    enabled: true,
                    show_badge: true,
                    settings: BTreeMap::from([
                        ("apiKey".into(), "secret_itad_key".into()),
                        ("country".into(), "IT".into()),
                    ]),
                },
            )]),
            ..Default::default()
        };
        src_config = src_config.sanitized();

        let mut secret_keys = BTreeSet::new();
        secret_keys.insert(("price-history".into(), "apiKey".into()));

        let summary = export_backup_file(
            &backup_file,
            "0.3.4",
            &src_config,
            &src_db,
            &src_themes,
            &secret_keys,
        )
        .unwrap();
        assert_eq!(summary.games_count, 1);
        assert_eq!(summary.sessions_count, 1);
        assert_eq!(summary.themes_count, 1);
        assert_eq!(summary.collections_count, 1);

        // Secrets and machine-local cover paths must never appear in the exported JSON
        let exported_raw = fs::read_to_string(&backup_file).unwrap();
        assert!(!exported_raw.contains("super_secret_sgdb"));
        assert!(!exported_raw.contains("secret_itad_key"));
        assert!(!exported_raw.contains(r"C:\Users\Alice"));
        assert!(exported_raw.contains("\"country\": \"IT\""));

        // Import onto another machine that already has its own API key and 100 min on Portal 2
        let dst_dir = tempdir().unwrap();
        let dst_cfg_path = dst_dir.path().join("config.json");
        let dst_themes = dst_dir.path().join("themes");
        AppConfig {
            steamgriddb_api_key: "bob_local_sgdb".into(),
            custom_folders: vec![r"E:\LocalGames".into()],
            plugins: BTreeMap::from([(
                "local-only-plugin".into(),
                PluginState {
                    enabled: true,
                    show_badge: true,
                    settings: BTreeMap::from([("token".into(), "keep_me".into())]),
                },
            )]),
            ..Default::default()
        }
        .save_to_file(&dst_cfg_path)
        .unwrap();

        let mut dst_db = LibraryDb::open_in_memory().unwrap();
        let mut local_portal = DetectedGame::new_detected(
            "steam:620".into(),
            "Portal 2".into(),
            "Portal 2".into(),
            GamePlatform::Steam,
            Some("620".into()),
            r"D:\Steam\steamapps\common\Portal 2".into(),
            None,
            Some("steam://rungameid/620".into()),
        );
        local_portal.playtime_minutes = Some(100);
        dst_db.upsert_game(&local_portal).unwrap();

        let report = import_backup_file(
            &backup_file,
            &dst_cfg_path,
            &mut dst_db,
            &dst_themes,
            Lang::En,
        )
        .unwrap();
        assert_eq!(report.games_imported, 1);
        assert_eq!(report.sessions_imported, 1);
        assert_eq!(report.themes_imported, 1);
        assert_eq!(report.collections_imported, 1);
        assert_eq!(report.config.steamgriddb_api_key, "bob_local_sgdb");
        assert!(report.config.custom_folders.contains(&r"E:\LocalGames".to_string()));
        let local_plugin = report
            .config
            .plugins
            .get("local-only-plugin")
            .expect("local-only plugin must stay configured");
        assert!(local_plugin.enabled, "local-only enabled plugin must not be disabled");
        assert_eq!(local_plugin.settings.get("token").map(String::as_str), Some("keep_me"));

        let restored = dst_db.get_game("steam:620").unwrap().unwrap();
        assert!(restored.is_favorite);
        assert_eq!(restored.status, Some(GameStatus::Finished));
        assert_eq!(restored.playtime_minutes, Some(840));
        assert_eq!(
            restored.notes.as_deref(),
            Some("# Appunti\nLivello segreto completato.")
        );
        assert_eq!(restored.launch_args.as_deref(), Some("-novid -console"));
        // Known custom genre "Rompicapo" normalized to target Lang::En ("Puzzle")
        assert_eq!(restored.custom_genres, ["Co-op serale", "Puzzle"]);

        // Re-importing the exact same backup must not duplicate play sessions or smart collections
        let second = import_backup_file(
            &backup_file,
            &dst_cfg_path,
            &mut dst_db,
            &dst_themes,
            Lang::En,
        )
        .unwrap();
        assert_eq!(second.sessions_imported, 0);
        assert_eq!(second.collections_imported, 0);
        assert_eq!(second.config.collections.len(), 1);
        assert_eq!(dst_db.load_play_sessions(0).unwrap().len(), 1);
    }

    #[test]
    fn import_preserves_local_emulators_and_rejects_relative_install_dirs_or_foreign_cover_paths() {
        use crate::config::EmulatorSetting;
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("config.json");
        let themes_dir = dir.path().join("themes");
        let local_exe = dir.path().join("local-dolphin.exe");
        let local_roms = dir.path().join("roms");
        let local_single_exe = dir.path().join("local-game.exe");
        let incoming_valid_exe = dir.path().join("incoming-valid.exe");
        let incoming_txt = dir.path().join("notes.txt");
        fs::write(&local_exe, b"exe").unwrap();
        fs::write(&local_single_exe, b"exe").unwrap();
        fs::write(&incoming_valid_exe, b"exe").unwrap();
        fs::write(&incoming_txt, b"txt").unwrap();
        fs::create_dir_all(&local_roms).unwrap();
        let local_cover = dir.path().join("foreign-cover.png");
        fs::write(&local_cover, b"png").unwrap();

        AppConfig {
            custom_executables: vec![local_single_exe.to_string_lossy().into_owned()],
            emulators: vec![EmulatorSetting {
                id: "dolphin".into(),
                exe_path: local_exe.to_string_lossy().into_owned(),
                folders: vec![local_roms.to_string_lossy().into_owned()],
                ..Default::default()
            }],
            ..Default::default()
        }
        .save_to_file(&cfg_path)
        .unwrap();

        let backup_path = dir.path().join("edge.kanso-backup.json");
        let payload = serde_json::json!({
            "kansoBackup": 1,
            "config": {
                "customExecutables": [
                    incoming_valid_exe.to_string_lossy().to_string(),
                    "/nonexistent/other-pc/MissingGame.exe",
                    "\\\\nas\\share\\remote.exe",
                    incoming_txt.to_string_lossy().to_string()
                ],
                "emulators": [
                    {
                        "id": "dolphin",
                        "exePath": "/nonexistent/other-pc/Dolphin.exe",
                        "folders": ["/nonexistent/other-pc/roms"],
                        "args": "-b -e {rom}"
                    }
                ]
            },
            "games": [
                {
                    "id": "gog:999",
                    "title": "Relative Path Game",
                    "cleanTitle": "Relative Path Game",
                    "platform": "gog",
                    "installDir": ".",
                    "isInstalled": true,
                    "coverPath": local_cover.to_string_lossy().to_string(),
                    "metadataAttemptedAt": 12345
                }
            ]
        });
        fs::write(&backup_path, payload.to_string()).unwrap();

        let mut db = LibraryDb::open_in_memory().unwrap();
        let report =
            import_backup_file_on(Os::Windows, &backup_path, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();
        assert_eq!(
            report.config.custom_executables,
            vec![
                local_single_exe.to_string_lossy().to_string(),
                incoming_valid_exe.to_string_lossy().to_string()
            ]
        );
        let dolphin = report
            .config
            .emulators
            .iter()
            .find(|e| e.id == "dolphin")
            .expect("local dolphin kept");
        assert_eq!(dolphin.exe_path, local_exe.to_string_lossy());
        assert_eq!(dolphin.folders, [local_roms.to_string_lossy()]);
        assert_eq!(dolphin.args, "-b -e {rom}");

        let imported = db.get_game("gog:999").unwrap().unwrap();
        assert!(!imported.is_installed, "relative installDir '.' must not resolve against CWD");
        assert_eq!(imported.cover_path, None, "non-https cover paths from backup must be dropped");
        assert_eq!(imported.metadata_attempted_at, 0);
    }

    #[test]
    fn a_library_goes_from_a_pc_to_a_mac_and_back_without_losing_anything() {
        use crate::models::LaunchProfile;
        let dir = tempdir().unwrap();
        let themes_dir = dir.path().join("themes");
        let app = crate::mac_bundle::testing::app(dir.path(), "Celeste", &[("CFBundleExecutable", "Celeste")]);
        let app = app.to_string_lossy().into_owned();
        let payload = serde_json::json!({
            "kansoBackup": 1,
            "config": {
                "customFolders": [r"D:\Games\Indie"],
                "customExecutables": [app, r"D:\Games\Hades\Hades.exe"]
            },
            "games": [
                {
                    "id": "standalone:mac", "title": "Celeste", "cleanTitle": "Celeste", "platform": "standalone",
                    "installDir": app, "executablePath": app, "isInstalled": true, "customLaunch": true
                },
                {
                    "id": "standalone:pc", "title": "Hades", "cleanTitle": "Hades", "platform": "standalone",
                    "installDir": r"D:\Games\Hades", "executablePath": r"D:\Games\Hades\Hades.exe",
                    "isInstalled": true, "isFavorite": true, "playtimeMinutes": 90, "notes": "Again!",
                    "launchProfiles": [{
                        "id": "mods", "name": "Mods", "executablePath": r"D:\Games\Hades\Mods.exe",
                        "workingDir": r"D:\Games\Hades"
                    }],
                    "activeLaunchProfile": "mods"
                }
            ]
        });
        let backup = dir.path().join("pc.kanso-backup.json");
        fs::write(&backup, payload.to_string()).unwrap();

        let mut db = LibraryDb::open_in_memory().unwrap();
        let cfg_path = dir.path().join("config.json");
        let report = import_backup_file_on(Os::MacOs, &backup, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();
        assert_eq!(report.games_imported, 2);
        assert_eq!(report.config.custom_executables, [app.as_str()], "the app is still one of the user's games");
        assert!(report.config.custom_folders.is_empty(), "a folder of the PC would never be found");

        let celeste = db.get_game("standalone:mac").unwrap().unwrap();
        assert!(celeste.is_installed && celeste.custom_launch);
        let as_on_the_pc = |hades: &DetectedGame| {
            assert_eq!(hades.executable_path.as_deref(), Some(r"D:\Games\Hades\Hades.exe"));
            assert_eq!(hades.install_dir, r"D:\Games\Hades");
            assert_eq!((hades.is_favorite, hades.playtime_minutes), (true, Some(90)));
            assert_eq!(hades.notes.as_deref(), Some("Again!"));
            assert_eq!(hades.active_launch_profile.as_deref(), Some("mods"));
            let mods: &LaunchProfile = &hades.launch_profiles[0];
            assert_eq!(mods.executable_path.as_deref(), Some(r"D:\Games\Hades\Mods.exe"));
            assert_eq!(mods.working_dir.as_deref(), Some(r"D:\Games\Hades"));
        };
        let hades = db.get_game("standalone:pc").unwrap().unwrap();
        assert!(!hades.is_installed, "its program is on the PC");
        as_on_the_pc(&hades);

        // Saved on the Mac and read back on a PC, all of it is there again
        let snapshot = serde_json::json!({ "kansoBackup": 1, "config": {}, "games": db.load_games().unwrap() });
        fs::write(&backup, snapshot.to_string()).unwrap();
        let mut pc = LibraryDb::open_in_memory().unwrap();
        let pc_config = dir.path().join("pc-config.json");
        import_backup_file_on(Os::Windows, &backup, &pc_config, &mut pc, &themes_dir, Lang::En).unwrap();
        as_on_the_pc(&pc.get_game("standalone:pc").unwrap().unwrap());
        // An app is a folder: no PC can start it
        assert!(!pc.get_game("standalone:mac").unwrap().unwrap().custom_launch);
    }

    #[test]
    fn auto_backup_respects_interval_force_rotation_and_preserves_manual_files() {
        let dir = tempdir().unwrap();
        let default_backups = dir.path().join("backups");
        let themes_dir = dir.path().join("themes");
        fs::create_dir_all(&default_backups).unwrap();
        let manual_file = default_backups.join("manual-2026.kanso-backup.json");
        fs::write(&manual_file, b"{}").unwrap();

        let db = LibraryDb::open_in_memory().unwrap();
        let secrets = BTreeSet::new();
        let mut cfg = AppConfig {
            auto_backup: AutoBackupConfig {
                enabled: false,
                interval_hours: 24,
                max_snapshots: 2,
                custom_dir: Some(r"\\nas\share\backups".to_string()),
            },
            ..Default::default()
        };

        // Fallback from UNC custom_dir keeps using default_backups
        assert_eq!(resolve_auto_backup_dir(&default_backups, &cfg.auto_backup.clone().sanitized()), default_backups);

        // Disabled skips unless forced
        let t0 = 1_700_000_000_000u64;
        assert_eq!(
            run_auto_backup_at(&default_backups, "0.4.2", &cfg, &db, &themes_dir, &secrets, false, t0).unwrap(),
            None
        );

        // Force works even when disabled
        let forced = run_auto_backup_at(&default_backups, "0.4.2", &cfg, &db, &themes_dir, &secrets, true, t0)
            .unwrap()
            .expect("forced backup created");
        assert_eq!(forced.created_at, t0);

        cfg.auto_backup.enabled = true;
        // Too soon (< 24h)
        let t1 = t0 + 3_600_000;
        assert_eq!(
            run_auto_backup_at(&default_backups, "0.4.2", &cfg, &db, &themes_dir, &secrets, false, t1).unwrap(),
            None
        );

        // After 25h creates snapshot 2
        let t2 = t0 + 25 * 3_600_000;
        assert!(
            run_auto_backup_at(&default_backups, "0.4.2", &cfg, &db, &themes_dir, &secrets, false, t2)
                .unwrap()
                .is_some()
        );
        // After 50h creates snapshot 3 and rotates oldest (t0) because max_snapshots = 2
        let t3 = t0 + 50 * 3_600_000;
        assert!(
            run_auto_backup_at(&default_backups, "0.4.2", &cfg, &db, &themes_dir, &secrets, false, t3)
                .unwrap()
                .is_some()
        );

        let listed = list_auto_backups(&default_backups);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].created_at, t3);
        assert_eq!(listed[1].created_at, t2);
        assert!(manual_file.is_file(), "rotation must never delete non-auto manual backups");
    }

    #[test]
    fn import_sanitizes_and_merges_launch_profiles() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("config.json");
        let themes_dir = dir.path().join("themes");
        let backup_path = dir.path().join("profiles.kanso-backup.json");

        let mut env = std::collections::BTreeMap::new();
        env.insert("LD_PRELOAD".to_string(), "/bad.so".to_string());
        env.insert("MANGOHUD".to_string(), "1".to_string());

        let mut g = DetectedGame::new_detected(
            "steam:10".into(),
            "Counter".into(),
            "Counter".into(),
            GamePlatform::Steam,
            Some("10".into()),
            r"D:\Games\Counter".into(),
            None,
            None,
        );
        g.launch_profiles = vec![crate::models::LaunchProfile {
            id: "hud".into(),
            name: "MangoHUD".into(),
            executable_path: Some(r"\\unc\evil\bad.exe".into()),
            args: Some("-console".into()),
            env,
            working_dir: None,
        }];
        g.active_launch_profile = Some("hud".into());

        let payload = serde_json::json!({
            "kansoBackup": 1,
            "games": [g],
        });
        fs::write(&backup_path, payload.to_string()).unwrap();

        let mut db = LibraryDb::open_in_memory().unwrap();
        import_backup_file(&backup_path, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();

        let loaded = db.get_game("steam:10").unwrap().unwrap();
        assert_eq!(loaded.launch_profiles.len(), 1);
        assert_eq!(loaded.launch_profiles[0].executable_path, None);
        assert_eq!(loaded.launch_profiles[0].env.get("LD_PRELOAD"), None);
        assert_eq!(loaded.launch_profiles[0].env.get("MANGOHUD").map(String::as_str), Some("1"));
        assert_eq!(loaded.active_launch_profile.as_deref(), Some("hud"));
    }

    #[test]
    fn import_strips_disallowed_launch_uris_and_dedups_themes_and_profile_casing() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.json");
        let themes_dir = dir.path().join("themes");
        let backup_path = dir.path().join("sanitize.kanso-backup.json");

        let g = DetectedGame::new_detected(
            "steam:20".into(),
            "Portal".into(),
            "Portal".into(),
            GamePlatform::Steam,
            Some("20".into()),
            r"D:\Games\Portal".into(),
            None,
            Some("ms-msdt:/id PCWDiagnostic".into()),
        );
        let mut g_custom = DetectedGame::new_detected(
            "custom:1".into(),
            "Local".into(),
            "Local".into(),
            GamePlatform::Standalone,
            None,
            r"D:\Games\Local".into(),
            None,
            Some("file:///C:/Windows/System32/cmd.exe".into()),
        );
        g_custom.launch_profiles = vec![crate::models::LaunchProfile {
            id: "hud".into(),
            name: "HUD".into(),
            executable_path: None,
            args: None,
            env: Default::default(),
            working_dir: None,
        }];
        g_custom.active_launch_profile = Some("HUD".into());

        let theme_obj = serde_json::json!({
            "kansoTheme": 3,
            "id": "crimson",
            "name": "Crimson Custom",
            "colorScheme": "dark",
            "colors": {
                "accent": "#ff3366"
            }
        });
        let payload = serde_json::json!({
            "kansoBackup": 1,
            "games": [g, g_custom],
            "themes": [theme_obj],
        });
        fs::write(&backup_path, payload.to_string()).unwrap();

        let mut db = LibraryDb::open_in_memory().unwrap();
        import_backup_file(&backup_path, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();
        // Importing the same backup a second time must overwrite/update in place without creating -2 clones.
        import_backup_file(&backup_path, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();

        let loaded_steam = db.get_game("steam:20").unwrap().unwrap();
        assert_eq!(loaded_steam.launch_uri, None);

        let loaded_custom = db.get_game("custom:1").unwrap().unwrap();
        assert_eq!(loaded_custom.launch_uri, None);
        assert_eq!(loaded_custom.active_launch_profile.as_deref(), Some("hud"));

        let theme_files: Vec<_> = fs::read_dir(&themes_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(theme_files.len(), 1);
    }

    #[test]
    fn import_keeps_themes_that_share_a_name_apart() {
        let dir = tempdir().unwrap();
        let cfg_path = dir.path().join("config.json");
        let src_themes = dir.path().join("themes");
        let backup_path = dir.path().join("twins.kanso-backup.json");
        let named = |accent: &str| {
            Theme::from_json(&format!(r##"{{"name":"Mio Tema","colors":{{"accent":"{accent}"}}}}"##)).unwrap()
        };
        let installed = |themes_dir: &Path| -> Vec<(String, String)> {
            list_user_themes(themes_dir)
                .0
                .into_iter()
                .map(|theme| (theme.id, theme.colors.accent))
                .collect()
        };

        // "Save as new" without renaming: one name, two ids, two contents
        save_user_theme(&src_themes, &named("#12ab56"), None).unwrap();
        save_user_theme(&src_themes, &named("#ab1256"), None).unwrap();
        let both = [
            ("mio-tema".to_string(), "#12ab56".to_string()),
            ("mio-tema-2".to_string(), "#ab1256".to_string()),
        ];
        assert_eq!(installed(&src_themes), both);

        let mut db = LibraryDb::open_in_memory().unwrap();
        export_backup_file(&backup_path, "0.4.10", &AppConfig::default(), &db, &src_themes, &BTreeSet::new())
            .unwrap();

        // Restoring on the same PC leaves each theme with its own content
        let report = import_backup_file(&backup_path, &cfg_path, &mut db, &src_themes, Lang::En).unwrap();
        assert_eq!(report.themes_imported, 2);
        assert_eq!(installed(&src_themes), both);

        // A new PC gets both, however many times the backup is restored
        let new_pc = dir.path().join("new-pc-themes");
        import_backup_file(&backup_path, &cfg_path, &mut db, &new_pc, Lang::En).unwrap();
        assert_eq!(installed(&new_pc), both);
        import_backup_file(&backup_path, &cfg_path, &mut db, &new_pc, Lang::En).unwrap();
        assert_eq!(installed(&new_pc), both);

        // So does a PC that only had the second one
        let second_only = dir.path().join("second-only-themes");
        save_user_theme(&second_only, &named("#ab1256"), Some("mio-tema-2")).unwrap();
        import_backup_file(&backup_path, &cfg_path, &mut db, &second_only, Lang::En).unwrap();
        assert_eq!(installed(&second_only), both);

        // A theme installed under another id is still updated in place by its name, once
        let other_id = dir.path().join("other-id-themes");
        save_user_theme(&other_id, &named("#0000ff"), Some("tema-vecchio")).unwrap();
        import_backup_file(&backup_path, &cfg_path, &mut db, &other_id, Lang::En).unwrap();
        assert_eq!(
            installed(&other_id),
            [
                ("mio-tema-2".to_string(), "#ab1256".to_string()),
                ("tema-vecchio".to_string(), "#12ab56".to_string()),
            ]
        );
    }

    #[test]
    fn a_backup_with_two_themes_full_of_fonts_comes_back() {
        let dir = tempdir().unwrap();
        let themes = dir.path().join("themes");
        let backup = dir.path().join("fonts.kanso-backup.json");
        // As many fonts as a theme may carry, each as large as it may be
        let mut font = vec![0u8; 2 * 1024 * 1024];
        font[..4].copy_from_slice(b"wOF2");
        let data = STANDARD.encode(&font);
        let fonts: Vec<Value> = (0..6)
            .map(|index| serde_json::json!({ "family": format!("Face {index}"), "data": data }))
            .collect();
        let theme = serde_json::json!({ "name": "Mio Tema", "colors": { "accent": "#12ab56" }, "fontFiles": fonts });
        fs::create_dir_all(&themes).unwrap();
        for id in ["primo", "secondo"] {
            fs::write(themes.join(format!("{id}.json")), theme.to_string()).unwrap();
        }

        let mut db = LibraryDb::open_in_memory().unwrap();
        export_backup_file(&backup, "0.8.0", &AppConfig::default(), &db, &themes, &BTreeSet::new()).unwrap();
        assert!(fs::metadata(&backup).unwrap().len() > 32 * 1024 * 1024, "more than Kanso 0.8.0 read back");

        let new_pc = dir.path().join("new-pc");
        let restored = new_pc.join("themes");
        let report =
            import_backup_file(&backup, &new_pc.join("config.json"), &mut db, &restored, Lang::En).unwrap();
        assert_eq!(report.themes_imported, 2);
        for id in ["primo", "secondo"] {
            let raw = fs::read_to_string(restored.join(format!("{id}.json"))).unwrap();
            assert_eq!(raw.matches(&data).count(), 6, "{id} has all of its fonts");
        }
    }

    #[test]
    fn a_backup_too_large_to_be_restored_is_not_written() {
        let dir = tempdir().unwrap();
        let backup = dir.path().join("my.kanso-backup.json");
        // The line end counts too: a file is read back up to the very size it is written up to
        write_backup_file_atomic(&backup, "x".repeat(1023), 1024).unwrap();
        assert_eq!(fs::metadata(&backup).unwrap().len(), 1024);

        let too_large = write_backup_file_atomic(&backup, "y".repeat(1024), 1024);
        assert!(too_large.is_err());
        assert!(fs::read_to_string(&backup).unwrap().starts_with('x'), "the one there was stays");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "and nothing is left beside it");

        // Said also of a file that somebody else made
        let huge = dir.path().join("huge.kanso-backup.json");
        fs::File::create(&huge).unwrap().set_len(MAX_BACKUP_FILE_BYTES + 1).unwrap();
        let mut db = LibraryDb::open_in_memory().unwrap();
        let config = dir.path().join("config.json");
        let err = import_backup_file(&huge, &config, &mut db, dir.path(), Lang::En).unwrap_err();
        assert_eq!(err, backup_too_large(MAX_BACKUP_FILE_BYTES));
        assert!(err.contains("512"), "{err}");
    }

    #[test]
    fn a_backup_comes_back_whole_however_large_the_library_is() {
        const GAMES: usize = 10_050;
        const SESSIONS: usize = 100_050;
        const THEMES: usize = 66;
        let dir = tempdir().unwrap();
        let themes = dir.path().join("themes");
        let backup = dir.path().join("large.kanso-backup.json");
        for index in 0..THEMES {
            let theme = format!(r##"{{"name":"Tema {index}","colors":{{"accent":"#12ab56"}}}}"##);
            save_user_theme(&themes, &Theme::from_json(&theme).unwrap(), None).unwrap();
        }
        let snapshot = BackupSnapshotData {
            games: (0..GAMES)
                .map(|index| {
                    DetectedGame::new_detected(
                        format!("steam:{index}"),
                        format!("Game {index}"),
                        format!("Game {index}"),
                        GamePlatform::Steam,
                        Some(index.to_string()),
                        String::new(),
                        None,
                        None,
                    )
                })
                .collect(),
            play_sessions: (0..SESSIONS)
                .map(|index| PlaySession {
                    game_id: format!("steam:{}", index % GAMES),
                    started_at: 1_700_000_000_000 + index as u64 * 60_000,
                    seconds: 60,
                    source: "kanso".into(),
                })
                .collect(),
        };
        let summary =
            export_backup_snapshot(&backup, "0.8.0", &AppConfig::default(), &snapshot, &themes, &BTreeSet::new())
                .unwrap();

        let new_pc = dir.path().join("new-pc");
        let mut db = LibraryDb::open_in_memory().unwrap();
        let report =
            import_backup_file(&backup, &new_pc.join("config.json"), &mut db, &new_pc.join("themes"), Lang::En)
                .unwrap();
        assert_eq!((summary.games_count, report.games_imported), (GAMES, GAMES));
        assert_eq!((summary.sessions_count, report.sessions_imported), (SESSIONS, SESSIONS));
        assert_eq!((summary.themes_count, report.themes_imported), (THEMES, THEMES));
        assert_eq!(db.game_count().unwrap(), GAMES);
        assert_eq!(db.load_play_sessions(0).unwrap(), snapshot.play_sessions);
        assert_eq!(list_user_themes(&new_pc.join("themes")).0.len(), THEMES);
    }

    /// When the backups of the tests below were made.
    const BACKUP_MADE_AT: u64 = 1_790_000_000_000;

    fn timed_game(id: &str, platform: GamePlatform, minutes: Option<u32>) -> DetectedGame {
        let mut game =
            DetectedGame::new_detected(id.into(), id.into(), id.into(), platform, None, String::new(), None, None);
        game.playtime_minutes = minutes;
        game
    }

    /// A session measured by Kanso, begun `hours` after the backup was made, or before it.
    fn timed_session(id: &str, hours: i64, minutes: u64) -> PlaySession {
        PlaySession {
            game_id: id.into(),
            started_at: BACKUP_MADE_AT.saturating_add_signed(hours * 3_600_000),
            seconds: minutes * 60,
            source: "kanso".into(),
        }
    }

    fn library_of(games: &[DetectedGame], sessions: &[PlaySession]) -> LibraryDb {
        let mut db = LibraryDb::open_in_memory().unwrap();
        db.upsert_games(games).unwrap();
        for session in sessions {
            db.insert_play_session(session).unwrap();
        }
        db
    }

    /// Restores onto `db` a backup of `games` and `sessions` made at `created_at`.
    fn restore(db: &mut LibraryDb, created_at: u64, games: &[DetectedGame], sessions: &[PlaySession]) {
        let dir = tempdir().unwrap();
        let backup = dir.path().join("old-pc.kanso-backup.json");
        let payload = serde_json::json!({
            "kansoBackup": 1, "createdAt": created_at, "games": games, "playSessions": sessions
        });
        fs::write(&backup, payload.to_string()).unwrap();
        import_backup_file(&backup, &dir.path().join("config.json"), db, &dir.path().join("themes"), Lang::En).unwrap();
    }

    fn minutes_of(db: &LibraryDb, id: &str) -> Option<u32> {
        db.get_game(id).unwrap().expect("the game is in the library").playtime_minutes
    }

    #[test]
    fn a_backup_restored_after_playing_on_adds_the_hours_of_the_two_pcs() {
        const ID: &str = "epic:hades";
        let old_pc = [timed_game(ID, GamePlatform::Epic, Some(840))];
        let old_sessions = [timed_session(ID, -50, 600), timed_session(ID, -20, 240)];
        let mut new_pc =
            library_of(&[timed_game(ID, GamePlatform::Epic, Some(100))], &[timed_session(ID, 24, 60), timed_session(ID, 48, 40)]);

        restore(&mut new_pc, BACKUP_MADE_AT, &old_pc, &old_sessions);
        assert_eq!(minutes_of(&new_pc, ID), Some(940));

        // Kanso measured all of these hours: the same backup again, or an older one, adds nothing
        restore(&mut new_pc, BACKUP_MADE_AT, &old_pc, &old_sessions);
        assert_eq!(minutes_of(&new_pc, ID), Some(940));
        restore(&mut new_pc, BACKUP_MADE_AT - 30 * 3_600_000, &[timed_game(ID, GamePlatform::Epic, Some(600))], &old_sessions[..1]);
        assert_eq!(minutes_of(&new_pc, ID), Some(940));

        // Back on the old PC, played on in the meantime: a game's hours are the sum there too
        let mut old_pc = library_of(&old_pc, &old_sessions);
        old_pc.insert_play_session(&timed_session(ID, 60, 30)).unwrap();
        old_pc.add_playtime(ID, 30, BACKUP_MADE_AT).unwrap();
        let brought = collect_backup_snapshot(&new_pc).unwrap();
        restore(&mut old_pc, BACKUP_MADE_AT + 72 * 3_600_000, &brought.games, &brought.play_sessions);
        assert_eq!(minutes_of(&old_pc, ID), Some(970));
    }

    #[test]
    fn restored_hours_are_never_counted_twice() {
        const ID: &str = "gog:1207664663";
        // (what the case is, minutes and sessions here, minutes and sessions in the backup, total)
        type Side = (Option<u32>, Vec<PlaySession>);
        let cases: Vec<(&str, Side, Side, Option<u32>)> = vec![
            (
                "GOG Galaxy already counts here what was played on the old PC",
                (Some(6_000), vec![]),
                (Some(6_000), vec![timed_session(ID, -30, 500)]),
                Some(6_000),
            ),
            (
                "the same, and played on since",
                (Some(6_060), vec![timed_session(ID, 24, 60)]),
                (Some(6_000), vec![timed_session(ID, -30, 500)]),
                Some(6_060),
            ),
            (
                "the hours of GOG Galaxy are only in the backup",
                (Some(60), vec![timed_session(ID, 24, 60)]),
                (Some(6_000), vec![timed_session(ID, -30, 500)]),
                Some(6_060),
            ),
            (
                "played here before the backup was made: its hours may have those too",
                (Some(60), vec![timed_session(ID, -24, 60)]),
                (Some(6_000), vec![timed_session(ID, -30, 500)]),
                Some(6_000),
            ),
            (
                "the backup was made while the game was running",
                (Some(90), vec![timed_session(ID, -1, 90)]),
                (Some(60), vec![timed_session(ID, -1, 60)]),
                Some(90),
            ),
            (
                "a later backup has the whole of that session",
                (Some(60), vec![timed_session(ID, -1, 60)]),
                (Some(90), vec![timed_session(ID, -1, 90)]),
                Some(90),
            ),
            (
                "an earlier restore had brought the hours and not all the sessions",
                (Some(840), vec![timed_session(ID, -50, 600)]),
                (Some(840), vec![timed_session(ID, -50, 600), timed_session(ID, -20, 240)]),
                Some(840),
            ),
            (
                "an earlier restore had kept the larger total and all the sessions",
                (Some(840), vec![timed_session(ID, -50, 840), timed_session(ID, 24, 100)]),
                (Some(840), vec![timed_session(ID, -50, 840)]),
                Some(940),
            ),
            (
                "the clock of the old PC was put back after the last session and before the backup",
                (Some(6_000), vec![]),
                (Some(6_000), vec![timed_session(ID, 1, 60)]),
                Some(6_000),
            ),
            ("never played", (None, vec![]), (None, vec![]), None),
            ("played only here", (Some(60), vec![timed_session(ID, 24, 60)]), (None, vec![]), Some(60)),
            ("played only there", (None, vec![]), (Some(60), vec![timed_session(ID, -24, 60)]), Some(60)),
        ];
        for (case, here, there, expected) in cases {
            let mut db = library_of(&[timed_game(ID, GamePlatform::Gog, here.0)], &here.1);
            let backup = [timed_game(ID, GamePlatform::Gog, there.0)];
            for time in ["first", "second"] {
                restore(&mut db, BACKUP_MADE_AT, &backup, &there.1);
                assert_eq!(minutes_of(&db, ID), expected, "{case}, restored for the {time} time");
            }
        }
    }

    #[test]
    fn steam_keeps_its_own_total_whatever_the_sessions_say() {
        const ID: &str = "steam:620";
        let steam = |session: PlaySession| PlaySession { source: "steam".into(), ..session };
        let mut db = library_of(&[timed_game(ID, GamePlatform::Steam, Some(900))], &[steam(timed_session(ID, 24, 900))]);
        restore(
            &mut db,
            BACKUP_MADE_AT,
            &[timed_game(ID, GamePlatform::Steam, Some(840))],
            &[steam(timed_session(ID, -20, 240))],
        );
        assert_eq!(minutes_of(&db, ID), Some(900), "one counter for every PC of the account");
        assert_eq!(db.load_play_sessions(0).unwrap().len(), 2);
    }

    #[test]
    fn hours_are_added_for_games_only_one_of_the_two_lists() {
        // Taken out of the library here, with its sessions still in the history
        for (in_backup, expected) in [(Some(120), Some(165)), (Some(0), Some(45)), (None, Some(45))] {
            let mut db = library_of(&[], &[timed_session("ea:sims", 24, 45)]);
            restore(&mut db, BACKUP_MADE_AT, &[timed_game("ea:sims", GamePlatform::Ea, in_backup)], &[]);
            assert_eq!(minutes_of(&db, "ea:sims"), expected, "{in_backup:?} in the backup");
        }

        // Taken out of the library there
        let mut db = library_of(
            &[timed_game("ea:sims", GamePlatform::Ea, Some(45)), timed_game("ea:other", GamePlatform::Ea, Some(10))],
            &[timed_session("ea:sims", 24, 45), timed_session("ea:other", 24, 30)],
        );
        restore(&mut db, BACKUP_MADE_AT, &[], &[timed_session("ea:sims", -24, 120)]);
        assert_eq!(minutes_of(&db, "ea:sims"), Some(165));
        assert_eq!(minutes_of(&db, "ea:other"), Some(10), "the backup says nothing of it");
    }

    #[test]
    fn a_total_an_earlier_restore_left_too_low_is_put_right_by_a_backup_made_now() {
        const ID: &str = "epic:hades";
        let mut hades = timed_game(ID, GamePlatform::Epic, Some(840));
        hades.notes = Some("Written since".into());
        hades.status = Some(GameStatus::Finished);
        let mut db = library_of(&[hades.clone()], &[timed_session(ID, -50, 840), timed_session(ID, 24, 100)]);
        let now = collect_backup_snapshot(&db).unwrap();
        restore(&mut db, BACKUP_MADE_AT + 48 * 3_600_000, &now.games, &now.play_sessions);
        hades.playtime_minutes = Some(940);
        assert_eq!(db.get_game(ID).unwrap(), Some(hades), "the hours, and nothing else");
    }

    #[test]
    fn a_backup_that_does_not_say_when_it_was_made_never_adds_to_a_client_s_hours() {
        const ID: &str = "gog:1";
        let mut db = library_of(&[timed_game(ID, GamePlatform::Gog, Some(60))], &[timed_session(ID, 24, 60)]);
        restore(&mut db, 0, &[timed_game(ID, GamePlatform::Gog, Some(6_000))], &[]);
        assert_eq!(minutes_of(&db, ID), Some(6_000));
    }

    fn titled_game(id: &str, platform: GamePlatform, title: &str) -> DetectedGame {
        let mut game = timed_game(id, platform, None);
        game.title = title.into();
        game.clean_title = clean_game_title(title);
        game.is_installed = false;
        game
    }

    /// The ids of the library, in order.
    fn ids_of(db: &LibraryDb) -> Vec<String> {
        let mut ids: Vec<String> = db.load_games().unwrap().into_iter().map(|game| game.id).collect();
        ids.sort();
        ids
    }

    #[test]
    fn a_game_a_scan_moved_to_another_id_does_not_come_back_beside_itself() {
        const OLD: &str = "ubisoft:f40e304d-8e8a-4a2b-b4a4-000000000001";
        const NEW: &str = "ubisoft:5059";
        let mut before = titled_game(OLD, GamePlatform::Ubisoft, "Assassin's Creed\u{ae} Odyssey");
        before.playtime_minutes = Some(600);
        before.notes = Some("The sword is in Phokis".into());
        before.is_favorite = true;
        let mut db = library_of(&[before], &[timed_session(OLD, -20, 600)]);
        let backup = collect_backup_snapshot(&db).unwrap();

        // Installed since: the scan knows it by the number the launcher gives it
        let mut scanned = titled_game(NEW, GamePlatform::Ubisoft, "Assassin's Creed Odyssey");
        scanned.platform_app_id = Some("5059".into());
        scanned.is_installed = true;
        let mut store = LibraryStore::load(&db).unwrap();
        let (_, renames) =
            store.merge_with_scan_tracking_renames(crate::models::ScanReport { games: vec![scanned], warnings: vec![] });
        assert_eq!(renames, [(OLD.to_string(), NEW.to_string())]);
        db.replace_all_games_with_renames(&store.games, &renames).unwrap();
        db.insert_play_session(&timed_session(NEW, 24, 60)).unwrap();
        db.add_playtime(NEW, 60, BACKUP_MADE_AT).unwrap();
        let mut played = db.get_game(NEW).unwrap().unwrap();
        played.notes = None;
        db.upsert_game(&played).unwrap();

        for time in ["first", "second"] {
            restore(&mut db, BACKUP_MADE_AT, &backup.games, &backup.play_sessions);
            assert_eq!(ids_of(&db), [NEW], "restored for the {time} time");
            assert_eq!(
                db.load_play_sessions(0).unwrap(),
                [timed_session(NEW, -20, 600), timed_session(NEW, 24, 60)],
                "restored for the {time} time"
            );
            let game = db.get_game(NEW).unwrap().unwrap();
            assert_eq!(game.playtime_minutes, Some(660), "restored for the {time} time");
            assert!(game.is_installed && game.is_favorite);
            assert_eq!(game.notes.as_deref(), Some("The sword is in Phokis"));
        }

        // Under a title the user gave it, its sessions still tell which one it is
        let mut renamed = db.get_game(NEW).unwrap().unwrap();
        (renamed.title, renamed.clean_title) = ("AC Odyssey".into(), "AC Odyssey".into());
        renamed.custom_override = true;
        db.upsert_game(&renamed).unwrap();
        restore(&mut db, BACKUP_MADE_AT, &backup.games, &backup.play_sessions);
        assert_eq!(db.load_games().unwrap(), [renamed]);
        assert_eq!(db.load_play_sessions(0).unwrap().len(), 2);
    }

    #[test]
    fn a_game_that_changed_id_keeps_its_place_in_the_queue() {
        let dir = tempdir().unwrap();
        let (backup, config) = (dir.path().join("old.kanso-backup.json"), dir.path().join("config.json"));
        let payload = serde_json::json!({
            "kansoBackup": 1, "createdAt": BACKUP_MADE_AT,
            "config": { "home": { "upNext": ["gog:1", "epic:old", "epic:gone"] } },
            "games": [titled_game("epic:old", GamePlatform::Epic, "Hades"), titled_game("gog:1", GamePlatform::Gog, "Prey")],
        });
        fs::write(&backup, payload.to_string()).unwrap();
        let mut db = library_of(&[titled_game("epic:new", GamePlatform::Epic, "Hades")], &[]);
        let report = import_backup_file(&backup, &config, &mut db, &dir.path().join("themes"), Lang::En).unwrap();
        assert_eq!(report.config.home.up_next, ["gog:1", "epic:new", "epic:gone"]);
        assert_eq!(AppConfig::load_from_file(&config).unwrap().home.up_next, ["gog:1", "epic:new", "epic:gone"]);
        assert_eq!(ids_of(&db), ["epic:new", "gog:1"]);
    }

    #[test]
    fn a_new_pc_that_knows_the_game_by_another_id_gets_its_hours() {
        // An emulated game is told by its file, whatever its title; the others by their title
        let rom = |id: &str, title: &str, file: &str| {
            let mut game = titled_game(id, GamePlatform::Emulator, title);
            game.executable_path = Some(file.into());
            game
        };
        let cases = [
            (
                rom("emu:custom-shadps4:1", "CUSA03173", r"D:\Roms\Bloodborne\eboot.bin"),
                rom("emu:shadps4:1", "Bloodborne", "d:/roms/bloodborne/eboot.bin"),
            ),
            (
                titled_game("xbox:store-9nblggh1z7tw", GamePlatform::Xbox, "Forza Horizon\u{ae} 5"),
                titled_game("xbox:Microsoft.624F8B84B80", GamePlatform::Xbox, "Forza Horizon 5"),
            ),
        ];
        for (mut there, mut here) in cases {
            (there.playtime_minutes, here.playtime_minutes) = (Some(840), Some(60));
            let id = here.id.clone();
            let mut db = library_of(&[here], &[timed_session(&id, 24, 60)]);
            let old_sessions = [timed_session(&there.id, -20, 840)];
            restore(&mut db, BACKUP_MADE_AT, &[there], &old_sessions);
            assert_eq!(ids_of(&db), [id.as_str()]);
            assert_eq!(minutes_of(&db, &id), Some(900));
            assert_eq!(db.load_play_sessions(0).unwrap(), [timed_session(&id, -20, 840), timed_session(&id, 24, 60)]);
        }
    }

    #[test]
    fn sessions_left_under_the_old_id_do_not_come_in_twice() {
        const OLD: &str = "epic:old";
        const NEW: &str = "epic:new";
        let mut here = titled_game(NEW, GamePlatform::Epic, "Hades");
        here.playtime_minutes = Some(600);
        let mut there = titled_game(OLD, GamePlatform::Epic, "Hades");
        there.playtime_minutes = Some(600);
        // Only under the old id, or under both
        for history in [vec![timed_session(OLD, -20, 600)], vec![timed_session(OLD, -20, 590), timed_session(NEW, -20, 600)]] {
            let mut db = library_of(&[here.clone()], &history);
            restore(&mut db, BACKUP_MADE_AT, &[there.clone()], &[timed_session(OLD, -20, 600)]);
            assert_eq!(db.load_play_sessions(0).unwrap(), [timed_session(NEW, -20, 600)], "{history:?}");
            assert_eq!(minutes_of(&db, NEW), Some(600), "{history:?}");
        }
    }

    #[test]
    fn games_that_only_share_a_title_are_restored_apart() {
        let numbered = |id: &str, number: &str, title: &str| {
            let mut game = titled_game(id, GamePlatform::Gog, title);
            game.platform_app_id = Some(number.into());
            game
        };
        let pair = |platform: GamePlatform| (titled_game("a:1", platform.clone(), "Hades"), titled_game("a:2", platform, "Hades"));
        let cases = [
            ("two numbers of one store", numbered("gog:1", "1", "BioShock"), numbered("gog:2", "2", "BioShock Remastered")),
            ("two stores", titled_game("epic:hades", GamePlatform::Epic, "Hades"), titled_game("gog:hades", GamePlatform::Gog, "Hades")),
            ("Steam", pair(GamePlatform::Steam).0, pair(GamePlatform::Steam).1),
            ("loose programs", pair(GamePlatform::Standalone).0, pair(GamePlatform::Standalone).1),
            ("a plugin's games", pair(GamePlatform::Plugin).0, pair(GamePlatform::Plugin).1),
            ("game files that are not known", pair(GamePlatform::Emulator).0, pair(GamePlatform::Emulator).1),
        ];
        for (case, there, here) in cases {
            let mut db = library_of(std::slice::from_ref(&here), &[]);
            let sessions = [timed_session(&there.id, -20, 60)];
            restore(&mut db, BACKUP_MADE_AT, std::slice::from_ref(&there), &sessions);
            assert_eq!(db.game_count().unwrap(), 2, "{case}");
            assert_eq!(db.load_play_sessions(0).unwrap(), sessions, "{case}");
            assert_eq!(minutes_of(&db, &here.id), None, "{case}");
        }

        // Known as two on one side, where the other has only one of them
        let mut one = titled_game("epic:1", GamePlatform::Epic, "Hades");
        let two = titled_game("epic:2", GamePlatform::Epic, "Hades");
        one.playtime_minutes = Some(60);
        for (here, there) in [(vec![two.clone()], vec![one.clone(), two.clone()]), (vec![one.clone(), two], vec![one])] {
            let mut db = library_of(&here, &[]);
            restore(&mut db, BACKUP_MADE_AT, &there, &[]);
            assert_eq!(ids_of(&db), ["epic:1", "epic:2"]);
            assert_eq!((minutes_of(&db, "epic:1"), minutes_of(&db, "epic:2")), (Some(60), None));
        }
    }

    #[test]
    fn another_edition_takes_a_game_s_place_only_if_nothing_says_that_they_are_two() {
        // (minutes, installed) of the game in the backup and of the one here, and whether they are one
        let cases = [
            ((None, false), (None, true), true),
            ((Some(900), false), (None, true), true),
            ((None, false), (Some(60), true), true),
            ((Some(900), true), (None, false), true),
            ((Some(900), false), (Some(60), true), false),
            ((Some(900), true), (None, true), false),
        ];
        for (there, here, one) in cases {
            let edition = |id: &str, title: &str, (minutes, installed): (Option<u32>, bool)| {
                let mut game = titled_game(id, GamePlatform::Epic, title);
                (game.playtime_minutes, game.is_installed) = (minutes, installed);
                game
            };
            let mut db = library_of(&[edition("epic:new", "Alan Wake", here)], &[]);
            restore(&mut db, BACKUP_MADE_AT, &[edition("epic:old", "Alan Wake Remastered", there)], &[]);
            let expected: &[&str] = if one { &["epic:new"] } else { &["epic:new", "epic:old"] };
            assert_eq!(ids_of(&db), expected, "{there:?} in the backup, {here:?} here");
            assert_eq!(minutes_of(&db, "epic:new"), if one { there.0.max(here.0) } else { here.0 });
        }
    }

    #[test]
    fn an_edition_that_took_a_game_s_place_is_that_game_from_then_on() {
        // What the backup has of the edition: a note, or hours of before Kanso kept the sessions
        let noted = |id: &str, title: &str| {
            let mut game = titled_game(id, GamePlatform::Epic, title);
            game.notes = Some("Ask Ada for the save".into());
            game
        };
        let played = |id: &str, title: &str| {
            let mut game = titled_game(id, GamePlatform::Epic, title);
            game.playtime_minutes = Some(900);
            game
        };
        for past in [&noted as &dyn Fn(&str, &str) -> DetectedGame, &played] {
            let there = past("epic:old", "Alan Wake Remastered");
            let mut scanned = titled_game("epic:new", GamePlatform::Epic, "Alan Wake");
            scanned.is_installed = true;

            // The same backup, twice
            let mut db = library_of(std::slice::from_ref(&scanned), &[]);
            for time in ["first", "second"] {
                restore(&mut db, BACKUP_MADE_AT, std::slice::from_ref(&there), &[]);
                assert_eq!(ids_of(&db), ["epic:new"], "restored for the {time} time");
                let game = db.get_game("epic:new").unwrap().unwrap();
                assert_eq!((game.notes, game.playtime_minutes), (there.notes.clone(), there.playtime_minutes));
            }

            // Playing it does not make it another game
            db.insert_play_session(&timed_session("epic:new", 24, 60)).unwrap();
            db.add_playtime("epic:new", 60, BACKUP_MADE_AT).unwrap();
            restore(&mut db, BACKUP_MADE_AT, std::slice::from_ref(&there), &[]);
            assert_eq!(ids_of(&db), ["epic:new"]);
            assert_eq!(minutes_of(&db, "epic:new"), Some(there.playtime_minutes.unwrap_or(0) + 60));

            // A scan that gave the edition's past to the game it found, and then the backup
            let mut store = LibraryStore { games: vec![there.clone()] };
            let report = crate::models::ScanReport { games: vec![scanned], warnings: vec![] };
            assert_eq!(store.merge_with_scan_tracking_renames(report).1.len(), 1);
            let mut db = library_of(&store.games, &[]);
            restore(&mut db, BACKUP_MADE_AT, std::slice::from_ref(&there), &[]);
            assert_eq!(ids_of(&db), ["epic:new"]);

            // Another past is of another game
            let mut other = past("epic:new", "Alan Wake");
            other.notes = other.notes.map(|_| "Finished".into());
            other.playtime_minutes = other.playtime_minutes.map(|_| 60);
            let mut db = library_of(&[other], &[]);
            restore(&mut db, BACKUP_MADE_AT, &[there], &[]);
            assert_eq!(ids_of(&db), ["epic:new", "epic:old"]);
        }
    }

    #[test]
    fn two_games_with_the_same_start_are_not_taken_for_each_other() {
        // Kanso was opened with both running, so it gave their sessions the same start
        let timed = |id: &str, title: &str, minutes: u32| {
            let mut game = titled_game(id, GamePlatform::Xbox, title);
            (game.playtime_minutes, game.notes) = (Some(minutes), Some(format!("Notes of {title}")));
            game
        };
        let there = [timed("xbox:old-1", "Alba", 600), timed("xbox:old-2", "Braid", 30)];
        let sessions = [timed_session("xbox:old-1", -20, 600), timed_session("xbox:old-2", -20, 30)];
        let mut db = library_of(
            &[titled_game("xbox:z", GamePlatform::Xbox, "Alba"), titled_game("xbox:a", GamePlatform::Xbox, "Braid")],
            &[],
        );
        for time in ["first", "second", "third"] {
            restore(&mut db, BACKUP_MADE_AT, &there, &sessions);
            assert_eq!(ids_of(&db), ["xbox:a", "xbox:z"], "restored for the {time} time");
            for (id, title, minutes) in [("xbox:z", "Alba", 600), ("xbox:a", "Braid", 30)] {
                let game = db.get_game(id).unwrap().unwrap();
                assert_eq!(game.playtime_minutes, Some(minutes), "{title}, restored for the {time} time");
                assert_eq!(game.notes, Some(format!("Notes of {title}")), "restored for the {time} time");
            }
        }

        // Two emulated games, which go by their file, the ids in the opposite order
        let roms = |one: &str, two: &str, minutes: [Option<u32>; 2]| {
            [(one, "Alba", minutes[0]), (two, "Braid", minutes[1])].map(|(id, title, minutes)| {
                let mut game = titled_game(id, GamePlatform::Emulator, title);
                (game.playtime_minutes, game.executable_path) = (minutes, Some(format!("/roms/{title}.bin")));
                game
            })
        };
        let mut db = library_of(&roms("emu:builtin:2", "emu:builtin:1", [None, None]), &[]);
        for time in ["first", "second"] {
            restore(
                &mut db,
                BACKUP_MADE_AT,
                &roms("emu:custom:1", "emu:custom:2", [Some(600), Some(5)]),
                &[timed_session("emu:custom:1", -20, 600), timed_session("emu:custom:2", -20, 5)],
            );
            assert_eq!(ids_of(&db), ["emu:builtin:1", "emu:builtin:2"], "restored for the {time} time");
            assert_eq!(minutes_of(&db, "emu:builtin:2"), Some(600), "restored for the {time} time");
            assert_eq!(minutes_of(&db, "emu:builtin:1"), Some(5), "restored for the {time} time");
        }

        // Two editions that run together, the ids in the opposite order
        let editions = |one: &str, two: &str| [timed(one, "Alba", 60), timed(two, "Alba Remastered", 1)];
        let both = |one: &str, two: &str| [timed_session(one, -20, 60), timed_session(two, -20, 1)];
        let mut db = library_of(&editions("xbox:y", "xbox:x"), &both("xbox:y", "xbox:x"));
        restore(&mut db, BACKUP_MADE_AT, &editions("xbox:m", "xbox:n"), &both("xbox:m", "xbox:n"));
        assert_eq!(ids_of(&db), ["xbox:x", "xbox:y"]);
        assert_eq!((minutes_of(&db, "xbox:y"), minutes_of(&db, "xbox:x")), (Some(60), Some(1)));

        // With the session in common, the title tells them apart even between two editions
        let mut db = library_of(
            &[timed("xbox:z", "Alba Remastered", 660), timed("xbox:a", "Braid", 30)],
            &[timed_session("xbox:z", -20, 600), timed_session("xbox:a", -20, 30)],
        );
        restore(&mut db, BACKUP_MADE_AT, &there, &sessions);
        assert_eq!(ids_of(&db), ["xbox:a", "xbox:z"]);
        assert_eq!((minutes_of(&db, "xbox:z"), minutes_of(&db, "xbox:a")), (Some(660), Some(30)));

        // Without the title to tell them, neither takes the place of the one that is here
        let mut db = library_of(&[timed("xbox:z", "My game", 30)], &[timed_session("xbox:z", -20, 30)]);
        restore(&mut db, BACKUP_MADE_AT, &there, &sessions);
        assert_eq!(ids_of(&db), ["xbox:old-1", "xbox:old-2", "xbox:z"]);
        let mut db = library_of(
            &[timed("xbox:y", "My game", 30), timed("xbox:z", "Another", 30)],
            &[timed_session("xbox:y", -20, 30), timed_session("xbox:z", -20, 30)],
        );
        restore(&mut db, BACKUP_MADE_AT, &there[..1], &sessions[..1]);
        assert_eq!(ids_of(&db), ["xbox:old-1", "xbox:y", "xbox:z"]);
    }

    #[test]
    fn a_hidden_entry_does_not_hide_the_game_it_is_not() {
        let game = |id: &str, title: &str, minutes: Option<u32>, hidden: bool| {
            let mut game = titled_game(id, GamePlatform::Ubisoft, title);
            (game.playtime_minutes, game.is_hidden) = (minutes, hidden);
            game
        };
        let hidden_of = |db: &LibraryDb| {
            let mut ids: Vec<_> = db.load_games().unwrap().into_iter().map(|game| (game.id, game.is_hidden)).collect();
            ids.sort();
            ids
        };
        // Another edition, hidden on one side only
        for hidden in [true, false] {
            let mut db = library_of(&[game("ubisoft:here", "BioShock", Some(300), !hidden)], &[]);
            restore(&mut db, BACKUP_MADE_AT, &[game("ubisoft:there", "BioShock Remastered", None, hidden)], &[]);
            assert_eq!(hidden_of(&db), [("ubisoft:here".into(), !hidden), ("ubisoft:there".into(), hidden)]);
        }

        // The same minutes, but each its own: they are in its sessions
        let mut db = library_of(&[game("ubisoft:here", "BioShock", Some(30), false)], &[timed_session("ubisoft:here", 24, 30)]);
        let there = [game("ubisoft:there", "BioShock Remastered", Some(30), true)];
        for _ in 0..2 {
            restore(&mut db, BACKUP_MADE_AT, &there, &[timed_session("ubisoft:there", -20, 30)]);
            assert_eq!(hidden_of(&db), [("ubisoft:here".into(), false), ("ubisoft:there".into(), true)]);
        }

        // Hidden there, and two of the same title here: only one is hidden, however many times
        for hidden_here in [false, true] {
            let two = [game("ubisoft:1", "Anno 1800", None, false), game("ubisoft:2", "Anno 1800", None, hidden_here)];
            let mut db = library_of(&two, &[]);
            for _ in 0..2 {
                restore(&mut db, BACKUP_MADE_AT, &[game("ubisoft:there", "Anno 1800", None, true)], &[]);
                assert_eq!(hidden_of(&db), [("ubisoft:1".into(), !hidden_here), ("ubisoft:2".into(), hidden_here)]);
            }
        }

        // A double that was hidden, on either side: the game goes to the one in sight
        let pair = |side: &str| {
            [
                game(&format!("ubisoft:{side}-1"), "Anno 1800", Some(600), true),
                game(&format!("ubisoft:{side}-2"), "Anno 1800", Some(900), false),
            ]
        };
        let mut db = library_of(&[game("ubisoft:here", "Anno 1800", None, false)], &[]);
        restore(&mut db, BACKUP_MADE_AT, &pair("there"), &[]);
        assert_eq!(hidden_of(&db), [("ubisoft:here".into(), false), ("ubisoft:there-1".into(), true)]);
        assert_eq!(minutes_of(&db, "ubisoft:here"), Some(900));
        let mut db = library_of(&pair("here"), &[]);
        restore(&mut db, BACKUP_MADE_AT, &[game("ubisoft:there", "Anno 1800", Some(1_000), false)], &[]);
        assert_eq!(hidden_of(&db), [("ubisoft:here-1".into(), true), ("ubisoft:here-2".into(), false)]);
        assert_eq!((minutes_of(&db, "ubisoft:here-1"), minutes_of(&db, "ubisoft:here-2")), (Some(600), Some(1_000)));
    }

    #[test]
    fn the_hours_of_a_game_do_not_go_where_the_game_pass_catalog_takes_them_away() {
        let listed = |id: &str| {
            let mut game = titled_game(id, GamePlatform::Xbox, "Forza Horizon 5");
            game.launch_uri = Some(format!("{}9NBLGGH1Z7TW", crate::gamepass::XBOX_APP_PAGE_PREFIX));
            game
        };
        let mut own = titled_game("xbox:Microsoft.624F8B84B80", GamePlatform::Xbox, "Forza Horizon 5");
        own.playtime_minutes = Some(840);
        let mut db = library_of(&[listed("xbox:store-9nblggh1z7tw")], &[]);
        restore(&mut db, BACKUP_MADE_AT, &[own.clone()], &[]);
        let db = std::sync::Mutex::new(db);
        crate::owned::remove_game_pass_catalog(&db);
        assert_eq!(minutes_of(&db.lock().unwrap(), &own.id), Some(840));

        // Two entries of the catalog, or the catalog's in the backup and the user's here, are one game
        for here in [listed("xbox:Microsoft.624F8B84B80"), own] {
            let mut db = library_of(std::slice::from_ref(&here), &[]);
            restore(&mut db, BACKUP_MADE_AT, &[listed("xbox:store-9nblggh1z7tw")], &[]);
            assert_eq!(ids_of(&db), [here.id]);
        }
    }

    #[test]
    fn two_editions_that_both_moved_go_each_to_its_own() {
        let timed = |id: &str, title: &str, minutes: u32| {
            let mut game = titled_game(id, GamePlatform::Epic, title);
            game.playtime_minutes = Some(minutes);
            game
        };
        let mut db = library_of(
            &[
                titled_game("epic:new-remastered", GamePlatform::Epic, "BioShock\u{2122} Remastered"),
                titled_game("epic:new", GamePlatform::Epic, "BioShock"),
            ],
            &[],
        );
        restore(
            &mut db,
            BACKUP_MADE_AT,
            &[timed("epic:old", "BioShock", 10), timed("epic:old-remastered", "BioShock Remastered", 20)],
            &[],
        );
        assert_eq!(ids_of(&db), ["epic:new", "epic:new-remastered"]);
        assert_eq!(minutes_of(&db, "epic:new"), Some(10));
        assert_eq!(minutes_of(&db, "epic:new-remastered"), Some(20));

        // With one place for two games, the other comes back as it was
        let mut db = library_of(&[titled_game("epic:new", GamePlatform::Epic, "BioShock Remastered")], &[]);
        restore(
            &mut db,
            BACKUP_MADE_AT,
            &[timed("epic:old", "BioShock", 10), timed("epic:old-remastered", "BioShock Remastered", 20)],
            &[],
        );
        assert_eq!(ids_of(&db), ["epic:new", "epic:old"]);
        assert_eq!(minutes_of(&db, "epic:new"), Some(20));
    }
}
