//! Portable, single-file local backup (`.kanso-backup.json`) for settings, smart collections,
//! library curations, play sessions and installed user themes.
//!
//! API keys and secret plugin credentials are never written to backup files; importing a backup
//! preserves any API keys and local folders already configured on the target machine.

use crate::cleaner::clean_game_title;
use crate::config::{sanitize_collections, AppConfig};
use crate::db::LibraryDb;
use crate::i18n::{Lang, T};
use crate::metadata::{canonical_genre_key, dedup_custom_genres_against, translate_genre};
use crate::models::{
    now_timestamp_ms, sanitize_game_notes, sanitize_launch_args, DetectedGame, GamePlatform,
    PlaySession,
};
use crate::store::LibraryStore;
use crate::theme::{list_user_themes, save_user_theme, Theme};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

/// Current `.kanso-backup.json` schema version.
pub const BACKUP_FORMAT_VERSION: u32 = 1;
/// Maximum backup file size accepted on import (32 MB).
const MAX_BACKUP_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum number of game entries accepted from a single backup file.
const MAX_BACKUP_GAMES: usize = 10_000;
/// Maximum number of play sessions accepted from a single backup file.
const MAX_BACKUP_SESSIONS: usize = 100_000;
/// Maximum number of user themes accepted from a single backup file.
const MAX_BACKUP_THEMES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub games_count: usize,
    pub sessions_count: usize,
    pub themes_count: usize,
    pub collections_count: usize,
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
    let raw = path.to_string_lossy();
    raw.starts_with(r"\\") || raw.starts_with("//")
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
    game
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
    let is_json = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if is_unc_path(dest) || !is_json {
        return Err(format!("{} {}", T::CannotSave.s(), dest.display()));
    }

    let clean_config = strip_config_secrets(config, secret_plugin_keys);
    let collections_count = clean_config.collections.len();

    let games: Vec<DetectedGame> = db
        .load_games()?
        .into_iter()
        .map(portable_game_snapshot)
        .collect();
    let play_sessions = db.load_play_sessions(0)?;

    let (installed_themes, _) = list_user_themes(themes_dir);
    let themes: Vec<Value> = installed_themes
        .iter()
        .filter_map(|theme| serde_json::from_str::<Value>(&theme.to_json()).ok())
        .collect();

    let summary = BackupSummary {
        games_count: games.len(),
        sessions_count: play_sessions.len(),
        themes_count: themes.len(),
        collections_count,
    };

    let payload = KansoBackupFile {
        kanso_backup: BACKUP_FORMAT_VERSION,
        created_at: now_timestamp_ms(),
        app_version: app_version.trim().chars().take(32).collect(),
        config: clean_config,
        games,
        play_sessions,
        themes,
    };

    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("{} {}: {e}", T::CannotCreateFolder.s(), parent.display())
            })?;
        }
    }

    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;
    let tmp = dest.with_extension("json.tmp");
    fs::write(&tmp, format!("{serialized}\n"))
        .and_then(|()| fs::rename(&tmp, dest))
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;

    Ok(summary)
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

/// Restores themes, settings, smart collections, library curations and play sessions from `source`,
/// merging non-destructively with local credentials and installed games.
pub fn import_backup_file(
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
    if !meta.is_file() || meta.len() > MAX_BACKUP_FILE_BYTES {
        return Err(format!("{}: {}", T::BackupInvalid.s(), source.display()));
    }
    let raw = fs::read_to_string(source)
        .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), source.display()))?;
    let parsed: KansoBackupFile = serde_json::from_str(&raw)
        .map_err(|e| format!("{}: {e}", T::BackupInvalid.s()))?;
    if parsed.kanso_backup == 0 || parsed.kanso_backup > BACKUP_FORMAT_VERSION {
        return Err(format!(
            "{}: kansoBackup {} (max {BACKUP_FORMAT_VERSION})",
            T::BackupInvalid.s(),
            parsed.kanso_backup
        ));
    }

    // 1. Restore user themes first so `config.theme_id` resolves cleanly
    let mut themes_imported = 0usize;
    for entry in parsed.themes.iter().take(MAX_BACKUP_THEMES) {
        let Ok(theme_json) = serde_json::to_string(entry) else {
            continue;
        };
        let Ok(theme) = Theme::from_json(&theme_json) else {
            continue;
        };
        if save_user_theme(themes_dir, &theme, None).is_ok() {
            themes_imported += 1;
        }
    }

    // 2. Merge AppConfig, keeping local API keys, local custom folders and valid local emulators intact
    let local_config = AppConfig::load_from_file(config_path).unwrap_or_default();
    let mut merged_config = parsed.config.sanitized();
    if merged_config.steamgriddb_api_key.is_empty() && !local_config.steamgriddb_api_key.is_empty() {
        merged_config.steamgriddb_api_key = local_config.steamgriddb_api_key.clone();
    }
    let mut combined_folders = local_config.custom_folders.clone();
    combined_folders.extend(merged_config.custom_folders);
    merged_config.custom_folders = combined_folders;

    let local_emulators: std::collections::HashMap<String, crate::config::EmulatorSetting> = local_config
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
            && Path::new(&incoming_emu.exe_path).is_absolute()
            && Path::new(&incoming_emu.exe_path).is_file();
        if !incoming_exe_ok {
            incoming_emu.exe_path = local_entry.map(|e| e.exe_path.clone()).unwrap_or_default();
        }
        let mut combined_emu_folders = local_entry.map(|e| e.folders.clone()).unwrap_or_default();
        for folder in incoming_emu.folders {
            let folder_path = Path::new(&folder);
            if folder_path.is_absolute()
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
        let entry = merged_config.plugins.entry(plugin_id.clone()).or_default();
        for (key, value) in &local_state.settings {
            if !value.trim().is_empty() && !entry.settings.contains_key(key) {
                entry.settings.insert(key.clone(), value.clone());
            }
        }
    }

    let mut combined_collections = local_config.collections;
    let mut existing_col_ids: HashSet<String> =
        combined_collections.iter().map(|c| c.id.clone()).collect();
    for mut incoming_col in merged_config.collections {
        if !incoming_col.id.is_empty() && existing_col_ids.contains(&incoming_col.id) {
            incoming_col.id.clear();
        }
        if !incoming_col.id.is_empty() {
            existing_col_ids.insert(incoming_col.id.clone());
        }
        combined_collections.push(incoming_col);
    }
    merged_config.collections = sanitize_collections(combined_collections);
    let collections_imported = merged_config.collections.len();

    let saved_config = merged_config.save_to_file(config_path)?;
    let target_lang = saved_config.lang().unwrap_or(active_lang);

    // 3. Merge games into LibraryStore + SQLite
    let mut store = LibraryStore::load(db)?;
    let mut games_imported = 0usize;

    for mut incoming in parsed.games.into_iter().take(MAX_BACKUP_GAMES) {
        let id = incoming.id.trim().to_string();
        let title = incoming.title.trim().to_string();
        if id.is_empty()
            || id.len() > 200
            || id.chars().any(char::is_control)
            || title.is_empty()
        {
            continue;
        }
        incoming.id = id.clone();
        incoming.title = title.clone();
        if incoming.clean_title.trim().is_empty() {
            incoming.clean_title = clean_game_title(&title);
        }
        incoming.notes = sanitize_game_notes(incoming.notes.as_deref());
        incoming.launch_args = sanitize_launch_args(incoming.launch_args.as_deref());

        if let Some(existing) = store.get_game_mut(&id) {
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
            if incoming.platform != GamePlatform::Plugin {
                let dir_exists = !incoming.install_dir.trim().is_empty()
                    && !incoming.install_dir.starts_with(r"\\")
                    && !incoming.install_dir.starts_with("//")
                    && Path::new(&incoming.install_dir).is_absolute()
                    && Path::new(&incoming.install_dir).is_dir();
                incoming.is_installed = dir_exists;
                if !dir_exists {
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
                if exe.starts_with(r"\\") || exe.starts_with("//") {
                    incoming.executable_path = None;
                }
            }
            incoming.custom_genres = merge_custom_genres(
                &[],
                &incoming.custom_genres,
                &incoming.genres,
                target_lang,
            );
            store.upsert_game(incoming);
            games_imported += 1;
        }
    }

    store.save_all(db)?;
    let _ = crate::owned::translate_cached_genres(db, target_lang);

    // 4. Import deduplicated play sessions
    let bounded_sessions: Vec<PlaySession> = parsed
        .play_sessions
        .into_iter()
        .take(MAX_BACKUP_SESSIONS)
        .collect();
    let sessions_imported = db.import_play_sessions(&bounded_sessions)?;

    Ok(BackupImportReport {
        games_imported,
        sessions_imported,
        themes_imported,
        collections_imported,
        config: saved_config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CustomCollection, PluginState};
    use crate::models::GameStatus;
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

        // Re-importing the exact same backup must not duplicate play sessions
        let second = import_backup_file(
            &backup_file,
            &dst_cfg_path,
            &mut dst_db,
            &dst_themes,
            Lang::En,
        )
        .unwrap();
        assert_eq!(second.sessions_imported, 0);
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
        fs::write(&local_exe, b"exe").unwrap();
        fs::create_dir_all(&local_roms).unwrap();
        let local_cover = dir.path().join("foreign-cover.png");
        fs::write(&local_cover, b"png").unwrap();

        AppConfig {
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
        let report = import_backup_file(&backup_path, &cfg_path, &mut db, &themes_dir, Lang::En).unwrap();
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
}
