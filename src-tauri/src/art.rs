//! The wide pictures and the logos of Big Picture: which ones are there, and looking for the
//! others while the interface goes on (see [`kanso_core::art`]).

use crate::{load_config, lock_db, resolve_app_data_dir, AppState, FALLBACK_LANGUAGE};
use kanso_core::art::ArtIndex;
use kanso_core::{now_timestamp_ms, MetadataClient, T};
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

/// Sent with the pictures of a game once they are found (payload: a [`GamePictures`]).
const ART_EVENT: &str = "big-picture:art";
/// Games looked for at the same time.
const MAX_WORKERS: usize = 3;
/// Games waiting to be looked for: past this, the ones asked for first are let go.
const MAX_WAITING: usize = 120;
/// Games asked about in one call.
const MAX_ASKED: usize = 200;

/// The pictures of a game, as full paths the webview may load.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GamePictures {
    game_id: String,
    hero: Option<String>,
    logo: Option<String>,
    /// When they were looked for: tells the webview a new picture from the one it has seen.
    updated_at: u64,
}

#[derive(Default)]
pub(crate) struct Desk {
    index: Option<ArtIndex>,
    /// The games to look for, the most urgent first.
    waiting: VecDeque<String>,
    under_way: HashSet<String>,
    workers: usize,
    /// The screen shows the larger pictures better.
    large: bool,
}

pub(crate) type ArtDesk = Arc<Mutex<Desk>>;

fn lock(desk: &ArtDesk) -> MutexGuard<'_, Desk> {
    desk.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn resolve_art_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(resolve_app_data_dir(app)?.join("art"))
}

impl Desk {
    /// The index, read the first time it is asked for.
    fn index(&mut self, dir: &Path) -> &mut ArtIndex {
        self.index.get_or_insert_with(|| ArtIndex::load(dir))
    }

    fn pictures(&mut self, dir: &Path, game_id: &str) -> GamePictures {
        let (hero, logo) = self.index(dir).pictures(game_id);
        let text = |path: Option<PathBuf>| path.map(|path| path.to_string_lossy().to_string());
        let updated_at = self.index(dir).looked_at(game_id);
        GamePictures { game_id: game_id.to_string(), hero: text(hero), logo: text(logo), updated_at }
    }
}

/// The pictures known of the games `game_ids`, the most urgent first. The ones worth looking
/// for are looked for in the background, in that order and before those asked for earlier;
/// what is found arrives with [`ART_EVENT`]. Asked only by Big Picture, and only while it is
/// on: nothing is downloaded for who does not use it.
#[tauri::command(async)]
pub(crate) fn big_picture_art(
    app: AppHandle,
    state: State<'_, AppState>,
    mut game_ids: Vec<String>,
    large: bool,
) -> Result<Vec<GamePictures>, String> {
    let dir = resolve_art_dir(&app)?;
    let mut seen = HashSet::new();
    game_ids.retain(|id| seen.insert(id.clone()));
    game_ids.truncate(MAX_ASKED);
    let has_key = load_config(&app).has_api_key();
    let now = now_timestamp_ms();
    let games = {
        let db = lock_db(&state.db);
        game_ids
            .iter()
            .map(|id| db.get_game(id))
            .collect::<Result<Vec<_>, _>>()?
    };

    let mut desk = lock(&state.art);
    if desk.index.is_none() {
        // First time since Kanso started: the pictures of the games that left go too
        let library: HashSet<String> =
            lock_db(&state.db).load_games()?.into_iter().map(|game| game.id).collect();
        if !library.is_empty() {
            let _ = desk.index(&dir).forget_all_but(&library);
        }
    }
    desk.large = large;
    let known = game_ids.iter().map(|id| desk.pictures(&dir, id)).collect();
    if state.big_picture.is_on() {
        let due: Vec<String> = games
            .into_iter()
            .flatten()
            .filter(|game| !desk.under_way.contains(&game.id) && desk.index(&dir).is_due(game, has_key, now))
            .map(|game| game.id)
            .collect();
        desk.waiting.retain(|id| !due.contains(id));
        for id in due.into_iter().rev() {
            desk.waiting.push_front(id);
        }
        desk.waiting.truncate(MAX_WAITING);
        while desk.workers < MAX_WORKERS.min(desk.waiting.len() + desk.under_way.len()) {
            let (app, dir) = (app.clone(), dir.clone());
            let spawned = std::thread::Builder::new()
                .name("kanso-art".to_string())
                .spawn(move || look_for_the_waiting(&app, &dir));
            if spawned.is_err() {
                break;
            }
            desk.workers += 1;
        }
    }
    Ok(known)
}

/// What a worker does: one waiting game after the other, until there are none or Big Picture
/// is left.
fn look_for_the_waiting(app: &AppHandle, dir: &Path) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    loop {
        let (game_id, large) = {
            let mut desk = lock(&state.art);
            if !state.big_picture.is_on() {
                desk.waiting.clear();
            }
            let Some(game_id) = desk.waiting.pop_front() else {
                desk.workers = desk.workers.saturating_sub(1);
                return;
            };
            desk.under_way.insert(game_id.clone());
            (game_id, desk.large)
        };
        let found = look_for(app, &state, dir, &game_id, large);
        lock(&state.art).under_way.remove(&game_id);
        if let Some(pictures) = found {
            let _ = app.emit(ART_EVENT, pictures);
        }
    }
}

/// Looks for the pictures of one game and takes note of what came of it. `None` when there is
/// nothing to show, nor anything shown until now to take away.
fn look_for(app: &AppHandle, state: &AppState, dir: &Path, game_id: &str, large: bool) -> Option<GamePictures> {
    let game = lock_db(&state.db).get_game(game_id).ok().flatten()?;
    let known = lock(&state.art).index(dir).known(&game);
    let had_logo = known.logo.is_some();
    let config = load_config(app);
    let client = MetadataClient::new().with_language(config.lang().unwrap_or(FALLBACK_LANGUAGE));
    let api_key = config.has_api_key().then_some(config.steamgriddb_api_key.as_str());
    let entry = client.find_big_picture_art(&game, known, api_key, large, dir, now_timestamp_ms());
    let mut desk = lock(&state.art);
    if let Err(err) = desk.index(dir).record(game_id, entry) {
        eprintln!("Kanso: {}: {err}", T::OperationFailed.s());
    }
    let pictures = desk.pictures(dir, game_id);
    (had_logo || pictures.hero.is_some() || pictures.logo.is_some()).then_some(pictures)
}
