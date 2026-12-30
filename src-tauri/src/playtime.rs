//! Play time, achievements and what is running right now.

use crate::emulators::EmulatedSessions;
use crate::{game_not_found, load_config, lock_db, AppState, SharedDb, GAME_UPDATED_EVENT};
use kanso_core::achievements::read_achievements_from_config_dir;
use kanso_core::playtime::{
    path_key, ProcessLister, ProcessMatcher, SessionTracker, TrackerEvent, POLL_INTERVAL_SECS, SOURCE_KANSO,
};
use kanso_core::scanner::steam::{detect_steam_root, steam_account_config_dir};
use kanso_core::{now_timestamp_ms, GameAchievements, GamePlatform, PlaySession};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Sent with the ids of the games seen running whenever that list changes.
const RUNNING_GAMES_EVENT: &str = "playtime:running";
/// Sent whenever play sessions were added, made longer or given to another game: the statistics
/// on screen read them again.
pub(crate) const SESSIONS_WRITTEN_EVENT: &str = "playtime:sessions-written";

#[derive(Default)]
pub(crate) struct ActiveTracker {
    tracker: SessionTracker,
    rows: HashMap<String, i64>,
}

pub(crate) type SharedTracker = Arc<Mutex<ActiveTracker>>;

pub(crate) fn new_shared_tracker() -> SharedTracker {
    Arc::new(Mutex::new(ActiveTracker::default()))
}

/// Ends and writes out all currently open play sessions (e.g. on quit or installer exit).
pub(crate) fn flush_sessions(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(mut active) = state.playtime_tracker.lock() else {
        return;
    };
    let ActiveTracker { tracker, rows } = &mut *active;
    record_all(app, &state.db, rows, tracker.finish_all(), now_timestamp_ms());
}

/// The achievements Steam lists for a game, read from its client's cache at this moment.
/// `null` for games of other stores, without achievements, or never opened in Steam's library.
#[tauri::command]
pub(crate) fn get_game_achievements(
    state: State<'_, AppState>,
    game_id: String,
) -> Result<Option<GameAchievements>, String> {
    let game = lock_db(&state.db)
        .get_game(&game_id)?
        .ok_or_else(|| game_not_found(&game_id))?;
    if game.platform != GamePlatform::Steam {
        return Ok(None);
    }
    Ok(game.platform_app_id.as_deref().and_then(|appid| {
        let config_dir = steam_account_config_dir(&detect_steam_root()?)?;
        read_achievements_from_config_dir(&config_dir, appid)
    }))
}

/// Play sessions that started at or after `since_ms`, oldest first, for the statistics.
#[tauri::command]
pub(crate) fn get_play_sessions(
    state: State<'_, AppState>,
    since_ms: u64,
) -> Result<Vec<PlaySession>, String> {
    lock_db(&state.db).load_play_sessions(since_ms)
}

#[tauri::command]
pub(crate) fn get_running_games(state: State<'_, AppState>) -> Vec<String> {
    state
        .running_games
        .lock()
        .map(|running| running.clone())
        .unwrap_or_default()
}

/// Starts the thread that measures play time for as long as Kanso runs (the tray counts).
///
/// A store game is recognised by the folder its process runs from. An emulated game is not a
/// process of its own: it is credited while the emulator Kanso started it with keeps running
/// (`emulated`), and no longer once that emulator has closed.
pub(crate) fn spawn_tracker(
    app: AppHandle,
    db: SharedDb,
    running: Arc<Mutex<Vec<String>>>,
    emulated: EmulatedSessions,
    shared_tracker: SharedTracker,
) {
    let spawned = std::thread::Builder::new()
        .name("kanso-playtime".to_string())
        .spawn(move || {
            let mut lister = ProcessLister::new();
            loop {
                std::thread::sleep(Duration::from_secs(POLL_INTERVAL_SECS));
                let now = now_timestamp_ms();

                let (finish, seen) = if load_config(&app).track_playtime {
                    let games = lock_db(&db).load_games().unwrap_or_default();
                    let matcher = ProcessMatcher::new(&games);
                    let watching_emulators = emulated.lock().map(|e| !e.is_empty()).unwrap_or(false);
                    let mut seen = BTreeSet::new();
                    if !matcher.is_empty() || watching_emulators {
                        let executables = lister.executables();
                        if watching_emulators {
                            seen.extend(emulated_running(&emulated, &executables, now));
                        }
                        seen.extend(matcher.running_games(executables));
                    }
                    (false, seen)
                } else {
                    if let Ok(mut pending) = emulated.lock() {
                        pending.clear();
                    }
                    (true, BTreeSet::new())
                };

                let now_running = {
                    let Ok(mut active) = shared_tracker.lock() else {
                        continue;
                    };
                    let ActiveTracker { tracker, rows } = &mut *active;
                    let events = if finish {
                        tracker.finish_all()
                    } else {
                        tracker.observe(now, &seen)
                    };
                    record_all(&app, &db, rows, events, now);
                    tracker.running()
                };

                let changed = running
                    .lock()
                    .map(|mut shared| {
                        let changed = *shared != now_running;
                        *shared = now_running.clone();
                        changed
                    })
                    .unwrap_or(false);
                if changed {
                    let _ = app.emit(RUNNING_GAMES_EVENT, now_running);
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("Kanso: play time will not be measured: {err}");
    }
}

/// How long after starting an emulator its process may still be missing from the list.
const EMULATOR_START_GRACE_MS: u64 = 90_000;

/// The emulated games whose emulator is running. Once an emulator was seen running and
/// subsequently exits (allowing 1 poll grace for video driver / core restarts), it is dropped
/// so manually reopening the emulator later is not credited to the previous game.
fn emulated_running(emulated: &EmulatedSessions, executables: &[String], now: u64) -> Vec<String> {
    let running: std::collections::HashSet<String> = executables.iter().map(|exe| path_key(exe)).collect();
    let Ok(mut sessions) = emulated.lock() else {
        return Vec::new();
    };
    sessions.retain(|exe, run| {
        if running.contains(exe) {
            run.seen_running = true;
            run.missed_polls = 0;
            true
        } else if run.seen_running {
            run.missed_polls = run.missed_polls.saturating_add(1);
            run.missed_polls <= 1
        } else {
            now.saturating_sub(run.started_at) < EMULATOR_START_GRACE_MS
        }
    });
    sessions
        .iter()
        .filter(|(exe, _)| running.contains(*exe))
        .map(|(_, run)| run.game_id.clone())
        .collect()
}

/// Writes what the tracker's events mean to the database and tells the interface.
fn record_all(
    app: &AppHandle,
    db: &SharedDb,
    rows: &mut HashMap<String, i64>,
    events: Vec<TrackerEvent>,
    now: u64,
) {
    let mut written = false;
    for event in events {
        written |= record(app, db, rows, event, now);
    }
    if written {
        let _ = app.emit(SESSIONS_WRITTEN_EVENT, ());
    }
}

/// Writes one event, and returns whether a play session was written.
fn record(
    app: &AppHandle,
    db: &SharedDb,
    rows: &mut HashMap<String, i64>,
    event: TrackerEvent,
    now: u64,
) -> bool {
    let (game_id, started_at, seconds, add_minutes, ended) = match event {
        TrackerEvent::Started { .. } => return false,
        TrackerEvent::Progress {
            game_id,
            started_at,
            session_seconds,
            add_minutes,
        } => (game_id, started_at, session_seconds, add_minutes, false),
        TrackerEvent::Ended {
            game_id,
            started_at,
            session_seconds,
            add_minutes,
        } => (game_id, started_at, session_seconds, add_minutes, true),
    };

    let db = lock_db(db);
    let written = match rows.get(&game_id) {
        Some(row) => db.set_play_session_seconds(*row, seconds).is_ok(),
        // A session shorter than half a minute (a launcher, a crash) leaves no trace
        None if add_minutes > 0 => {
            let session = PlaySession {
                game_id: game_id.clone(),
                started_at,
                seconds,
                source: SOURCE_KANSO.to_string(),
            };
            match db.insert_play_session(&session) {
                Ok(row) => {
                    rows.insert(game_id.clone(), row);
                    true
                }
                Err(_) => false,
            }
        }
        None => false,
    };
    if ended {
        rows.remove(&game_id);
    }
    if add_minutes > 0 {
        if let Ok(Some(updated)) = db.add_playtime(&game_id, add_minutes, now) {
            let _ = app.emit(GAME_UPDATED_EVENT, updated);
        }
    }
    written
}
