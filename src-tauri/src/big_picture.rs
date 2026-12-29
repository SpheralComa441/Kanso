//! Big Picture, the full-screen view for a controller and a TV: the window, starting in it,
//! and coming back to the front when a game started from it closes.

#[cfg(target_os = "macos")]
use crate::mac;
use crate::{guide, lock_db, show_main_window, AppState, SharedDb};
use kanso_core::playtime::{path_key, FollowStep, GameFollower, ProcessLister, ProcessMatcher};
use kanso_core::power::{self, PowerAction};
use kanso_core::{now_timestamp_ms, Os, T};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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
    /// The emulators the games started from here run in: the id of the game, the path of the
    /// executable.
    emulators: Mutex<HashMap<String, String>>,
    /// The window was in full screen before Big Picture, as a Mac lets it be, and stays so after.
    was_full_screen: AtomicBool,
}

pub(crate) type SharedBigPicture = Arc<BigPicture>;

impl BigPicture {
    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// Big Picture is asked for, in a window that already `is_full_screen` or not.
    fn begins_in(&self, is_full_screen: bool) {
        if !self.is_on() {
            self.was_full_screen.store(is_full_screen, Ordering::Release);
        }
    }

    /// Whether the window is to be in full screen with Big Picture on, or off.
    fn wants_full_screen(&self, enabled: bool) -> bool {
        enabled || self.was_full_screen.load(Ordering::Acquire)
    }

    /// The window left full screen by itself. Answers whether it was Big Picture's.
    #[cfg(target_os = "macos")]
    pub(crate) fn leave(&self) -> bool {
        self.was_full_screen.store(false, Ordering::Release);
        self.on.swap(false, Ordering::AcqRel)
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
        #[cfg(target_os = "macos")]
        mac::before_showing(app);
        let _ = window.show();
        let _ = window.unminimize();
        // Only a Mac's window can be in full screen without Big Picture
        if Os::HERE.is_mac() {
            big_picture.begins_in(window.is_fullscreen().unwrap_or(false));
        }
    }
    window
        .set_fullscreen(big_picture.wants_full_screen(enabled))
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?;
    big_picture.on.store(enabled, Ordering::Release);
    if enabled {
        let _ = window.set_focus();
        #[cfg(target_os = "macos")]
        mac::insist_on_full_screen(app);
        guide::listen_if_wanted(app);
    }
    Ok(())
}

/// Kanso in front of whatever is there.
fn come_back(app: &AppHandle) {
    show_main_window(app);
    #[cfg(target_os = "macos")]
    mac::insist_on_the_front(app);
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
    come_back(app);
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

/// What acts on the PC and on the games is for Big Picture alone.
pub(crate) fn only_in_big_picture(state: &AppState) -> Result<(), String> {
    if state.big_picture.is_on() {
        Ok(())
    } else {
        Err(T::OperationFailed.s().to_string())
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
    only_in_big_picture(&state)?;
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

/// What tells that a game is open.
pub(crate) enum Sign {
    /// A process of the game, recognised as the play time tracker does.
    Game(ProcessMatcher),
    /// The emulator it runs in, by the path of its executable.
    Emulator(String),
}

impl Sign {
    /// `None` when the game cannot be told apart from the others.
    fn of(db: &SharedDb, game_id: &str, emulator: Option<String>) -> Option<Self> {
        if let Some(executable) = emulator {
            return Some(Self::Emulator(path_key(&executable)));
        }
        let matcher = ProcessMatcher::with_steam(&lock_db(db).load_games().unwrap_or_default());
        matcher.knows(game_id).then_some(Self::Game(matcher))
    }

    /// The sign of a game that may be open now, wherever in Kanso it was started from.
    pub(crate) fn of_open(state: &AppState, game_id: &str) -> Option<Self> {
        let from_here = state.big_picture.emulators.lock().ok().and_then(|started| started.get(game_id).cloned());
        let emulator = from_here.or_else(|| {
            let sessions = state.emulated_sessions.lock().ok()?;
            let (emulator, _) = sessions.iter().find(|(_, run)| run.game_id == game_id)?;
            Some(emulator.clone())
        });
        Self::of(&state.db, game_id, emulator)
    }

    /// Whether a process with this executable belongs to the game.
    pub(crate) fn is_in(&self, game_id: &str, executable: &str) -> bool {
        match self {
            Self::Game(matcher) => matcher.running_games([executable]).contains(game_id),
            Self::Emulator(emulator) => path_key(executable) == *emulator,
        }
    }
}

/// Follows a game just started from Big Picture and brings Kanso back to the front when it
/// closes. `emulator` is the executable of the emulator that runs it, if any. Works with the
/// measuring of play time switched off too: nothing seen here is kept.
pub(crate) fn follow_game(app: &AppHandle, state: &AppState, game_id: &str, emulator: Option<String>) {
    let app = app.clone();
    let db: SharedDb = Arc::clone(&state.db);
    let big_picture = Arc::clone(&state.big_picture);
    let game_id = game_id.to_string();
    if let (Some(emulator), Ok(mut started)) = (&emulator, big_picture.emulators.lock()) {
        started.insert(game_id.clone(), emulator.clone());
    }
    let spawned = std::thread::Builder::new()
        .name("kanso-big-picture".to_string())
        .spawn(move || {
            let Some(sign) = Sign::of(&db, &game_id, emulator) else {
                return;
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
                let running = lister.executables().iter().any(|executable| sign.is_in(&game_id, executable));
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
                            come_back(&app);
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
    fn the_window_goes_back_to_what_it_was_when_big_picture_ends() {
        let big_picture = BigPicture::default();
        assert!(big_picture.wants_full_screen(true) && !big_picture.wants_full_screen(false));

        // A Mac's window the user had put in full screen stays there
        big_picture.begins_in(true);
        assert!(big_picture.wants_full_screen(false));
        big_picture.begins_in(false);
        assert!(!big_picture.wants_full_screen(false));

        // Asked for twice: the second time the full screen is Big Picture's own
        big_picture.on.store(true, Ordering::Release);
        big_picture.begins_in(true);
        assert!(!big_picture.wants_full_screen(false));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn full_screen_left_by_the_user_ends_big_picture_once() {
        let big_picture = BigPicture::default();
        assert!(!big_picture.leave(), "the desktop view, put in full screen and taken out of it");
        big_picture.begins_in(true);
        big_picture.on.store(true, Ordering::Release);
        assert!(big_picture.leave());
        assert!(!big_picture.is_on() && !big_picture.wants_full_screen(false));
        assert!(!big_picture.leave());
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
