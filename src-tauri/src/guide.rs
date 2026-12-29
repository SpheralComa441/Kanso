//! Coming back to Big Picture from a game with the Guide button of the controller, and going
//! back to the game with it. An experiment, off until the user turns it on.

use crate::{show_main_window, AppState};
use kanso_core::guide_button::{GuideButton, GuideStep};
use kanso_core::open_game;
use kanso_core::platform::{features, Os};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Sent when the button is pressed with Kanso in front: the interface knows which game is open.
const PRESSED_EVENT: &str = "big-picture:guide";
/// Between two looks at the button: a press of the finger lasts longer.
const LOOK: Duration = Duration::from_millis(30);
/// The same while no controller is connected.
const LOOK_FOR_PADS: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(crate) struct Guide {
    /// The user turned it on.
    enabled: AtomicBool,
    /// Something is looking at the button.
    listening: Mutex<bool>,
}

fn is_wanted(state: &AppState) -> bool {
    state.guide.enabled.load(Ordering::Acquire) && state.big_picture.is_on()
}

/// Takes the choice of the user from the settings.
pub(crate) fn apply_setting(app: &AppHandle, enabled: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        // The choice may come from a PC, in a backup
        state.guide.enabled.store(enabled && features(Os::HERE).guide_button, Ordering::Release);
        listen_if_wanted(app);
    }
}

/// Looks at the button from now on, when the user wants it to and Kanso is in Big Picture. It
/// stops by itself when either is no longer so.
pub(crate) fn listen_if_wanted(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let mut listening = state.guide.listening.lock().unwrap_or_else(PoisonError::into_inner);
    if *listening || !is_wanted(&state) {
        return;
    }
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("kanso-guide-button".to_string())
        .spawn(move || listen(&app));
    match spawned {
        Ok(_) => *listening = true,
        Err(err) => eprintln!("Kanso: will not hear the Guide button: {err}"),
    }
}

fn listen(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut button = GuideButton::new();
    if button.is_none() {
        eprintln!("Kanso: the Guide button cannot be read on this PC");
    }
    let start = Instant::now();
    // Where one was when the button went down: Windows and other programs have their own answer
    // to it, and may already have put something in front by the time it is let go
    let mut from_kanso = false;
    loop {
        if button.is_none() || !is_wanted(&state) {
            let mut listening = state.guide.listening.lock().unwrap_or_else(PoisonError::into_inner);
            // Wanted again in the meantime: whoever asked saw this one still at work
            if button.is_none() || !is_wanted(&state) {
                *listening = false;
                return;
            }
        }
        let Some(button) = &mut button else {
            return;
        };
        match button.look(start.elapsed().as_millis() as u64) {
            Some(GuideStep::Down) => from_kanso = open_game::is_kanso_in_front(),
            Some(GuideStep::Pressed) if from_kanso => {
                let _ = app.emit(PRESSED_EVENT, ());
            }
            Some(GuideStep::Pressed) => come_forward(app),
            None => {}
        }
        std::thread::sleep(if button.is_any_connected() { LOOK } else { LOOK_FOR_PADS });
    }
}

/// Kanso in front of whatever is there. Not when it was closed to the notification area: it is
/// out of the way because the user put it there.
fn come_forward(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    let _ = window.unminimize();
    #[cfg(windows)]
    if let Ok(handle) = window.hwnd() {
        open_game::put_kanso_in_front(handle.0 as isize);
    }
    // Does nothing when it is in front already, and tries in its own way when it is not
    show_main_window(app);
}
