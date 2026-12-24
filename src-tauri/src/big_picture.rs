//! Big Picture, the full-screen view for a controller and a TV: the window, starting in it,
//! and coming back to the front when a game started from it closes.

use crate::{lock_db, show_main_window, AppState, SharedDb};
use kanso_core::playtime::{path_key, FollowStep, GameFollower, ProcessLister, ProcessMatcher};
use kanso_core::power::{self, PowerAction};
use kanso_core::{now_timestamp_ms, T};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Asks Kanso, started or already open, for Big Picture. For shortcuts and for other programs.
const OPEN_ARGUMENT: &str = "--big-picture";
/// Sent when Big Picture is asked for from outside while Kanso is open.
const OPEN_EVENT: &str = "big-picture:open";
/// Sent with the id of the game started from Big Picture when it opens, and with nothing when
/// it closes.
const PLAYING_EVENT: &str = "big-picture:playing";
/// Seconds between two looks for the game that was started.
const LOOK_INTERVAL_SECS: u64 = 3;
/// Between the yes and the PC going to sleep or shutting down.
const BEFORE_POWER: Duration = Duration::from_millis(900);

#[derive(Default)]
pub(crate) struct BigPicture {
    on: AtomicBool,
    /// Grows with every game started that can be followed.
    launches: AtomicU64,
    /// Which of them was the last one seen open.
    opened: AtomicU64,
}

pub(crate) type SharedBigPicture = Arc<BigPicture>;

impl BigPicture {
    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// Whether a later game took the place of `launch`: one that was seen open or, while this
    /// one is not open yet, one that was started. A game that is open is followed until then,
    /// whatever became of the ones started after it.
    fn is_replaced(&self, launch: u64, is_open: bool) -> bool {
        self.opened.load(Ordering::Acquire) > launch || !is_open && self.launches.load(Ordering::Acquire) > launch
    }
}

/// Whether the arguments Kanso was started with ask for Big Picture.
fn asked_for<S: AsRef<str>>(arguments: impl IntoIterator<Item = S>) -> bool {
    arguments
        .into_iter()
        .any(|argument| argument.as_ref().trim().eq_ignore_ascii_case(OPEN_ARGUMENT))
}

/// Puts the window in full screen on the screen it is on, or back to the size and place it
/// had, which the window keeps by itself.
fn switch(app: &AppHandle, big_picture: &BigPicture, enabled: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| T::OperationFailed.s().to_string())?;
    if enabled {
        // Full screen asked of a window that is minimized or in the tray would not show
        let _ = window.show();
        let _ = window.unminimize();
    }
    window
        .set_fullscreen(enabled)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?;
    big_picture.on.store(enabled, Ordering::Release);
    if enabled {
        let _ = window.set_focus();
    }
    Ok(())
}

/// Starts in Big Picture when the settings or the arguments ask for it: before the interface
/// is drawn, so that the desktop window is not seen first.
pub(crate) fn start_if_asked(app: &AppHandle, big_picture: &BigPicture, start_in: bool) {
    if !start_in && !asked_for(std::env::args().skip(1)) {
        return;
    }
    if let Err(err) = switch(app, big_picture, true) {
        eprintln!("Kanso: could not start in Big Picture: {err}");
    }
}

/// A second launch of Kanso: brings the open window back, in Big Picture when asked for.
pub(crate) fn on_second_launch(app: &AppHandle, arguments: &[String]) {
    show_main_window(app);
    if !asked_for(arguments.iter().skip(1)) {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    match switch(app, &state.big_picture, true) {
        Ok(()) => {
            let _ = app.emit(OPEN_EVENT, ());
        }
        Err(err) => eprintln!("Kanso: could not open Big Picture: {err}"),
    }
}

/// Whether Kanso is in Big Picture: what the interface asks when it starts.
#[tauri::command]
pub(crate) fn is_big_picture(state: State<'_, AppState>) -> bool {
    state.big_picture.is_on()
}

#[tauri::command]
pub(crate) fn set_big_picture(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    switch(&app, &state.big_picture, enabled)
}

/// What the power menu can offer on this PC.
#[tauri::command]
pub(crate) fn power_actions() -> Vec<PowerAction> {
    power::available()
}

/// Puts the PC to sleep, restarts it or shuts it down. Only from Big Picture, whose menu asks
/// first; the play time measured so far is written before.
#[tauri::command]
pub(crate) async fn run_power_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: PowerAction,
) -> Result<(), String> {
    if !state.big_picture.is_on() {
        return Err(T::OperationFailed.s().to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        crate::playtime::flush_sessions(&app);
        // The button is let go first: a controller still pressed could wake the PC up again
        std::thread::sleep(BEFORE_POWER);
        power::perform(action)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|done| done)
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// What tells that the game started is open.
enum Sign {
    /// A process of the game, recognised as the play time tracker does.
    Game(ProcessMatcher),
    /// The emulator it runs in, by the path of its executable.
    Emulator(String),
}

/// Follows a game just started from Big Picture and brings Kanso back to the front when it
/// closes. `emulator` is the executable of the emulator that runs it, if any. Works with the
/// measuring of play time switched off too: nothing seen here is kept.
pub(crate) fn follow_game(app: &AppHandle, state: &AppState, game_id: &str, emulator: Option<String>) {
    let app = app.clone();
    let db: SharedDb = Arc::clone(&state.db);
    let big_picture = Arc::clone(&state.big_picture);
    let game_id = game_id.to_string();
    let spawned = std::thread::Builder::new()
        .name("kanso-big-picture".to_string())
        .spawn(move || {
            let sign = match emulator {
                Some(executable) => Sign::Emulator(path_key(&executable)),
                None => {
                    let matcher = ProcessMatcher::with_steam(&lock_db(&db).load_games().unwrap_or_default());
                    if !matcher.knows(&game_id) {
                        return;
                    }
                    Sign::Game(matcher)
                }
            };
            let launch = big_picture.launches.fetch_add(1, Ordering::AcqRel) + 1;
            let mut is_open = false;
            let mut follower = GameFollower::new(now_timestamp_ms());
            let mut lister = ProcessLister::new();
            loop {
                std::thread::sleep(Duration::from_secs(LOOK_INTERVAL_SECS));
                if big_picture.is_replaced(launch, is_open) {
                    return;
                }
                let executables = lister.executables();
                let running = match &sign {
                    Sign::Game(matcher) => matcher.running_games(executables).contains(&game_id),
                    Sign::Emulator(emulator) => executables.iter().any(|executable| path_key(executable) == *emulator),
                };
                match follower.observe(now_timestamp_ms(), running) {
                    FollowStep::Opening | FollowStep::Playing => {}
                    FollowStep::Opened => {
                        is_open = true;
                        big_picture.opened.fetch_max(launch, Ordering::AcqRel);
                        let _ = app.emit(PLAYING_EVENT, Some(&game_id));
                    }
                    FollowStep::Closed => {
                        let _ = app.emit(PLAYING_EVENT, None::<&str>);
                        // Left meanwhile, on purpose: the desktop view does not jump forward
                        if big_picture.is_on() {
                            show_main_window(&app);
                        }
                        return;
                    }
                    FollowStep::NeverOpened => return,
                }
            }
        });
    if let Err(err) = spawned {
        eprintln!("Kanso: will not come back by itself when the game closes: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_picture_is_asked_for_with_its_own_argument() {
        assert!(asked_for(["--big-picture"]));
        assert!(asked_for(["C:\\Kanso\\kanso.exe", " --Big-Picture "]));
        assert!(!asked_for(["--big-picture=no", "big-picture", ""]));
        assert!(!asked_for(Vec::<String>::new()));
    }

    #[test]
    fn a_game_is_followed_until_a_later_one_is_open() {
        let big_picture = BigPicture::default();
        let launched = |launches, opened| {
            big_picture.launches.store(launches, Ordering::Release);
            big_picture.opened.store(opened, Ordering::Release);
        };
        launched(1, 0);
        assert!(!big_picture.is_replaced(1, false));
        // A second one was started: it may never open
        launched(2, 1);
        assert!(!big_picture.is_replaced(1, true) && !big_picture.is_replaced(2, false));
        launched(2, 2);
        assert!(big_picture.is_replaced(1, true) && !big_picture.is_replaced(2, true));
        // Of those still opening only the last one is waited for
        launched(4, 2);
        assert!(!big_picture.is_replaced(2, true) && big_picture.is_replaced(3, false) && !big_picture.is_replaced(4, false));
    }
}
