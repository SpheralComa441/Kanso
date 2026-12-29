//! The Game Pass catalog for PC in the library, when the user asks for it in the settings.
//!
//! The catalog is Microsoft's public one (see [`kanso_core::gamepass`]): reading it needs no
//! account and sends nothing about the user. It is read at most once a day, and again when
//! the language of the interface changes; what it no longer lists leaves the library unless
//! it is installed.
//!
//! On a Mac nothing here does anything: its games need the Xbox app of Windows. The setting and
//! the games of the catalog can still get there, in a backup made on a PC, and are left alone.

use crate::accounts::test_site;
use crate::{load_config, resolve_app_data_dir, SharedDb, GAMES_REMOVED_EVENT, GAMES_UPDATED_EVENT};
use kanso_core::gamepass::GamePassApi;
use kanso_core::models::now_timestamp_ms;
use kanso_core::owned::{remove_game_pass_catalog, sync_game_pass_catalog};
use kanso_core::platform::{features, Os};
use kanso_core::Lang;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

/// When the catalog was last read, and for which language: a note, not a setting.
const STAMP_FILE: &str = "gamepass-catalog.json";
/// The catalog changes a few times a month: once a day is plenty.
const READ_AGAIN_AFTER_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stamp {
    read_at: u64,
    language: String,
}

fn stamp_path(app: &AppHandle) -> Option<PathBuf> {
    Some(resolve_app_data_dir(app).ok()?.join(STAMP_FILE))
}

fn read_recently(app: &AppHandle, lang: Lang, now: u64) -> bool {
    stamp_path(app)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Stamp>(&text).ok())
        .is_some_and(|stamp| stamp.language == lang.code() && now.saturating_sub(stamp.read_at) < READ_AGAIN_AFTER_MS)
}

fn forget_stamp(app: &AppHandle) {
    if let Some(path) = stamp_path(app) {
        let _ = std::fs::remove_file(path);
    }
}

/// Whether the catalog is read: the user asked for it, on a system its games run on.
fn is_followed(os: Os, wanted: bool) -> bool {
    wanted && features(os).game_pass
}

/// Takes out of the library what the catalog brought, once the user has switched it off.
/// Returns the ids of the games removed.
fn take_out(os: Os, db: &SharedDb, listed: bool) -> Vec<String> {
    if listed || !features(os).game_pass {
        return Vec::new();
    }
    remove_game_pass_catalog(db)
}

fn api() -> GamePassApi {
    // A debug build can be pointed at a stand-in on this PC
    test_site("gamepass").map_or_else(GamePassApi::new, |site| GamePassApi::with_services(&site, &site))
}

/// Brings the library up to date with the catalog, if it has not been read today. A catalog
/// that cannot be read changes nothing: the next pass tries again.
pub(crate) fn sync_catalog(
    app: &AppHandle,
    db: &SharedDb,
    config_lock: &Arc<Mutex<()>>,
    lang: Lang,
) {
    if !is_followed(Os::HERE, load_config(app).game_pass_catalog) {
        return;
    }
    let now = now_timestamp_ms();
    if read_recently(app, lang, now) {
        return;
    }
    let catalog = match api().pc_catalog(lang) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("Kanso: Game Pass catalog: {error}");
            return;
        }
    };
    let (added, removed) = {
        let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
        if !load_config(app).game_pass_catalog {
            return;
        }
        let result = sync_game_pass_catalog(db, catalog, now);
        if let Some(path) = stamp_path(app) {
            let stamp = Stamp { read_at: now, language: lang.code().to_string() };
            let _ = std::fs::write(path, serde_json::to_string(&stamp).unwrap_or_default());
        }
        result
    };
    if !removed.is_empty() {
        let _ = app.emit(GAMES_REMOVED_EVENT, &removed);
    }
    if !added.is_empty() {
        let _ = app.emit(GAMES_UPDATED_EVENT, &added);
    }
}

/// The user switched the catalog on or off in the settings. Off: what it brought and is not
/// installed leaves the library at once. On: the next pass over the library reads it.
pub(crate) fn apply_setting(
    app: &AppHandle,
    db: &SharedDb,
    config_lock: &Arc<Mutex<()>>,
    listed: bool,
) {
    let removed = {
        let _cfg_guard = config_lock.lock().unwrap_or_else(|p| p.into_inner());
        forget_stamp(app);
        take_out(Os::HERE, db, listed)
    };
    if !removed.is_empty() {
        let _ = app.emit(GAMES_REMOVED_EVENT, &removed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanso_core::gamepass::XBOX_APP_PAGE_PREFIX;
    use kanso_core::{DetectedGame, GamePlatform, LibraryDb};

    #[test]
    fn a_mac_neither_reads_the_catalog_nor_takes_out_what_a_pc_brought() {
        assert!(is_followed(Os::Windows, true));
        assert!(!is_followed(Os::Windows, false));
        assert!(!is_followed(Os::MacOs, true));

        let mut game = DetectedGame::new_detected(
            "xbox:Studio.Game".into(),
            "Game".into(),
            "Game".into(),
            GamePlatform::Xbox,
            Some("9AAAAAAAAAAA".into()),
            String::new(),
            None,
            Some(format!("{XBOX_APP_PAGE_PREFIX}9AAAAAAAAAAA")),
        );
        game.is_installed = false;
        let mut library = LibraryDb::open_in_memory().unwrap();
        library.upsert_games(&[game]).unwrap();
        let db: SharedDb = Arc::new(Mutex::new(library));
        let games = || db.lock().unwrap().load_games().unwrap().len();

        assert!(take_out(Os::MacOs, &db, false).is_empty());
        assert_eq!(games(), 1);
        assert!(take_out(Os::Windows, &db, true).is_empty(), "switched on");
        assert_eq!(take_out(Os::Windows, &db, false), ["xbox:Studio.Game"]);
        assert_eq!(games(), 0);
    }
}
