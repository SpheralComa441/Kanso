//! Kanso as an app of a Mac: the menu bar, a window that is put away instead of closed, and
//! full screen, which on a Mac is an animation of the system's, can be left without going
//! through Kanso, and may not be asked for while another one is under way.

use crate::{show_main_window, AppState};
use kanso_core::{mac_app, T};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{
    AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu, HELP_SUBMENU_ID, WINDOW_SUBMENU_ID,
};
use tauri::{AppHandle, Emitter, Manager, Webview};
use tauri_plugin_opener::OpenerExt;

/// The items that are the interface's to answer: it hears each as an event of the same name.
const MENU_SETTINGS: &str = "menu:settings";
const MENU_CHECK_UPDATES: &str = "menu:check-updates";
const MENU_BIG_PICTURE: &str = "menu:big-picture";
const MENU_PROJECT_PAGE: &str = "menu:project-page";
const PROJECT_PAGE: &str = "https://github.com/SpheralComa441/Kanso";
/// Sent when the user leaves the full screen of Big Picture with the green button, or as
/// macOS lets them in any window: the interface goes back to the desktop view.
const LEFT_EVENT: &str = "big-picture:left";

/// Before asking again for a full screen that did not begin.
const FULL_SCREEN_RETRY: Duration = Duration::from_secs(2);
const FULL_SCREEN_RETRIES: u8 = 3;
/// How long Kanso may take to come to the front, and between a look and the next.
const FORWARD: Duration = Duration::from_millis(1200);
const LOOK: Duration = Duration::from_millis(100);

/// Where a second launch finds the Kanso that is open: the name `tauri-plugin-single-instance` gives
/// its socket.
const MEETING_PLACE: &str = "/tmp/com_kanso_launcher_si.sock";

/// Whether another user of this Mac has something there: anybody can write in that folder. Kanso
/// would hand its arguments to whoever listens, and quit.
pub(crate) fn is_meeting_place_taken() -> bool {
    mac_app::is_another_users(std::path::Path::new(MEETING_PLACE))
}

/// What the main window is doing with full screen.
#[derive(Default)]
struct FullScreen {
    /// From the end of the animation in to the end of the one out.
    is_shown: AtomicBool,
    /// The window is to be put away as soon as it is out.
    then_hide: AtomicBool,
}

static FULL_SCREEN: FullScreen =
    FullScreen { is_shown: AtomicBool::new(false), then_hide: AtomicBool::new(false) };

impl FullScreen {
    /// Whether the window can be hidden now. In full screen it has a space of its own, which
    /// would stay there, black: it leaves that first. `is_asked_for`: it is in full screen, or
    /// on its way there.
    fn may_hide(&self, is_asked_for: bool) -> bool {
        let is_out = is_over(self.is_shown.load(Ordering::Acquire), is_asked_for);
        self.then_hide.store(!is_out, Ordering::Release);
        is_out
    }

    fn must_hide_now(&self) -> bool {
        self.then_hide.swap(false, Ordering::AcqRel)
    }

    /// The window is wanted again: whatever was going to hide it no longer does.
    fn stay(&self) {
        self.then_hide.store(false, Ordering::Release);
    }
}

/// Whether full screen is over: neither on the screen nor asked for. One asked back out while it
/// was on its way in is still to be left, with an animation of its own, when it has just begun.
fn is_over(is_shown: bool, is_asked_for: bool) -> bool {
    !is_shown && !is_asked_for
}

/// What the Mac app needs once, when Kanso starts.
pub(crate) fn set_up(app: &AppHandle) {
    app.on_menu_event(on_menu_event);
    // Tauri's own menu, in English, stays when this one cannot be made
    if let Err(err) = set_menu_bar(app) {
        eprintln!("Kanso: could not create the menu bar: {err}");
    }
    if let Some(window) = app.get_webview_window("main").and_then(|window| window.ns_window().ok()) {
        let app = app.clone();
        // SAFETY: the main window, which is there until Kanso quits; the setup runs on the
        // main thread.
        unsafe { mac_app::watch_full_screen(window, move |is_shown| on_full_screen(&app, is_shown)) };
    }
}

/// The menu bar in the language of the interface. An app without one has no Cmd+C and Cmd+V
/// either: they are items of it.
pub(crate) fn set_menu_bar(app: &AppHandle) -> tauri::Result<()> {
    let separator = || PredefinedMenuItem::separator(app);
    let item = |id: &str, text: &str, keys: Option<&str>| MenuItem::with_id(app, id, text, true, keys);
    // macOS adds the rest (the icon, the copyright) from the app itself. The empty text is the
    // build number, which Kanso does not have: macOS would repeat the version in its place
    let about = AboutMetadata {
        name: Some(app.package_info().name.clone()),
        version: Some(app.package_info().version.to_string()),
        short_version: Some(String::new()),
        ..Default::default()
    };
    let kanso = Submenu::with_items(
        app,
        "Kanso",
        true,
        &[
            &PredefinedMenuItem::about(app, Some(T::MenuAbout.s()), Some(about))?,
            &separator()?,
            &item(MENU_SETTINGS, T::MenuSettings.s(), Some("Cmd+,"))?,
            &item(MENU_CHECK_UPDATES, T::MenuCheckForUpdates.s(), None)?,
            &separator()?,
            &PredefinedMenuItem::services(app, Some(T::MenuServices.s()))?,
            &separator()?,
            &PredefinedMenuItem::hide(app, Some(T::MenuHide.s()))?,
            &PredefinedMenuItem::hide_others(app, Some(T::MenuHideOthers.s()))?,
            &PredefinedMenuItem::show_all(app, Some(T::MenuShowAll.s()))?,
            &separator()?,
            &PredefinedMenuItem::quit(app, Some(T::MenuQuit.s()))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        T::MenuEdit.s(),
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(T::MenuUndo.s()))?,
            &PredefinedMenuItem::redo(app, Some(T::MenuRedo.s()))?,
            &separator()?,
            &PredefinedMenuItem::cut(app, Some(T::MenuCut.s()))?,
            &PredefinedMenuItem::copy(app, Some(T::MenuCopy.s()))?,
            &PredefinedMenuItem::paste(app, Some(T::MenuPaste.s()))?,
            &PredefinedMenuItem::select_all(app, Some(T::MenuSelectAll.s()))?,
        ],
    )?;
    let view =
        Submenu::with_items(app, T::MenuView.s(), true, &[&item(MENU_BIG_PICTURE, "Big Picture", Some("Shift+Cmd+F"))?])?;
    let window = Submenu::with_id_and_items(
        app,
        WINDOW_SUBMENU_ID,
        T::MenuWindow.s(),
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(T::MenuMinimize.s()))?,
            &PredefinedMenuItem::maximize(app, Some(T::MenuZoom.s()))?,
            &PredefinedMenuItem::close_window(app, Some(T::MenuCloseWindow.s()))?,
            &separator()?,
            &PredefinedMenuItem::bring_all_to_front(app, Some(T::MenuBringAllToFront.s()))?,
        ],
    )?;
    let help = Submenu::with_id_and_items(
        app,
        HELP_SUBMENU_ID,
        T::MenuHelp.s(),
        true,
        &[&item(MENU_PROJECT_PAGE, T::MenuProjectPage.s(), None)?],
    )?;
    app.set_menu(Menu::with_items(app, &[&kanso, &edit, &view, &window, &help])?)?;
    Ok(())
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        // The menu is there with the window put away too
        id @ (MENU_SETTINGS | MENU_CHECK_UPDATES | MENU_BIG_PICTURE) => {
            show_main_window(app);
            let _ = app.emit(id, ());
        }
        MENU_PROJECT_PAGE => {
            if let Err(err) = app.opener().open_url(PROJECT_PAGE, None::<&str>) {
                eprintln!("Kanso: could not open the project page: {err}");
            }
        }
        _ => {}
    }
}

/// Puts the window away: the Dock icon and the one in the menu bar bring it back.
pub(crate) fn hide_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = if FULL_SCREEN.may_hide(window.is_fullscreen().unwrap_or(false)) {
        window.hide()
    } else {
        window.set_fullscreen(false)
    };
}

/// What comes before the main window is shown: Kanso may be hidden as a whole (Cmd+H), or
/// about to put the window away.
pub(crate) fn before_showing(app: &AppHandle) {
    FULL_SCREEN.stay();
    let _ = app.show();
}

/// The Dock icon was clicked, or Kanso opened again while open. With the window in sight there
/// is nothing to do: in front of it there may be the page of a store the user is signing in on.
pub(crate) fn on_reopen(app: &AppHandle) {
    let is_in_sight = app.get_webview_window("main").is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    });
    if !is_in_sight {
        show_main_window(app);
    }
}

/// The window has finished going into full screen, or out of it.
fn on_full_screen(app: &AppHandle, is_shown: bool) {
    FULL_SCREEN.is_shown.store(is_shown, Ordering::Release);
    let app = app.clone();
    // Off this thread, so that the questions below are answered after Tauri has heard the same
    // news: it may have been asked meanwhile to go back in, and does so at this moment
    std::thread::spawn(move || {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        if is_over(is_shown, window.is_fullscreen().unwrap_or(false)) {
            if app.try_state::<AppState>().is_some_and(|state| state.big_picture.leave()) {
                let _ = app.emit(LEFT_EVENT, ());
            }
            if FULL_SCREEN.must_hide_now() {
                let _ = window.hide();
                return;
            }
        }
        // The animation takes the keyboard away from the page
        let page: &Webview = window.as_ref();
        let _ = page.set_focus();
    });
}

/// Asks again for the full screen of Big Picture when it does not begin: macOS turns the
/// request down while it is busy with another animation, as when Kanso is opened from an app
/// that is itself in full screen.
pub(crate) fn insist_on_full_screen(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..FULL_SCREEN_RETRIES {
            std::thread::sleep(FULL_SCREEN_RETRY);
            let is_wanted = app.try_state::<AppState>().is_some_and(|state| state.big_picture.is_on());
            let Some(window) = app.get_webview_window("main").filter(|_| is_wanted) else {
                return;
            };
            if window.is_fullscreen().unwrap_or(true) {
                return;
            }
            let _ = window.set_fullscreen(true);
        }
    });
}

fn comes_forward() -> bool {
    let start = std::time::Instant::now();
    while !mac_app::is_in_front() {
        if start.elapsed() > FORWARD {
            return false;
        }
        std::thread::sleep(LOOK);
    }
    true
}

/// Sees that Kanso, whose window was just shown, is in front. Since macOS 14 an app that asks
/// for it by itself may be refused; having the system open it is the other way to ask.
pub(crate) fn insist_on_the_front(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if comes_forward() {
            return;
        }
        // Refused, or not even asked: a window coming out of the Dock cannot take the front yet
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
        }
        if !(mac_app::open_itself() && comes_forward()) {
            eprintln!("Kanso: another app stayed in front");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_in_full_screen_is_hidden_only_once_it_is_out_of_it() {
        let full_screen = FullScreen::default();
        assert!(full_screen.may_hide(false));
        assert!(!full_screen.must_hide_now(), "hidden already");

        // On its way in, in, and on its way out: each time it leaves first
        for (is_asked_for, is_shown) in [(true, false), (true, true), (false, true)] {
            full_screen.is_shown.store(is_shown, Ordering::Release);
            assert!(!full_screen.may_hide(is_asked_for));
            assert!(full_screen.must_hide_now());
            assert!(!full_screen.must_hide_now(), "once");
        }
    }

    #[test]
    fn a_second_launch_looks_for_the_first_where_the_plugin_does() {
        let config: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let name = config["identifier"].as_str().unwrap().replace(['.', '-'], "_");
        assert_eq!(MEETING_PLACE, format!("/tmp/{name}_si.sock"));
    }

    #[test]
    fn a_window_put_away_while_it_goes_into_full_screen_is_hidden_only_after_both_animations() {
        let full_screen = FullScreen::default();
        // Asked for by the user or by Big Picture, and the animation has not ended
        assert!(!full_screen.may_hide(true));
        // It ends, and Tauri asks at once for the way out: full screen is no longer wanted, but the
        // window is still in it
        let hides = |is_shown, is_asked_for| is_over(is_shown, is_asked_for) && full_screen.must_hide_now();
        assert!(!hides(true, false), "hidden with its space still there");
        assert!(hides(false, false));
    }

    #[test]
    fn a_window_wanted_back_while_it_leaves_full_screen_is_not_hidden() {
        let full_screen = FullScreen::default();
        full_screen.is_shown.store(true, Ordering::Release);
        assert!(!full_screen.may_hide(true));
        full_screen.stay();
        assert!(!full_screen.must_hide_now());
    }
}
