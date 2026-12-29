//! The window a store's own sign-in page is shown in.
//!
//! This is the half of [`kanso_core::signin`] that touches a window: read that module first,
//! it is the contract. Here a window is opened on the address a [`SignInFlow`] names, and each
//! time a page finishes loading the flow is asked what to do, one [`Step`] at a time. Nothing
//! else happens in the window:
//!
//! - the only scripts ever run are the ones listed in [`kanso_core::signin::SCRIPTS`]
//!   (anything else is refused here, whatever a flow asks), and a flow asks for them only on
//!   the pages a store shows *after* the sign-in. Kanso adds no script of its own to the
//!   pages, intercepts no request and sees no key press: what the user types goes from the
//!   store's page to the store. What this code does see is the address of each page that
//!   finishes loading, which is what the flow goes by; only its host and path are remembered,
//!   for the message of a sign-in that fails;
//! - the window has a browser profile of its own, one folder per store under
//!   `signin/` in Kanso's data folder: its cookies are not the app's, nor another store's. On a
//!   Mac the profile is WebKit's to keep, in its own place, and the folder holds only its
//!   identifier (see [`web_data`]);
//! - it may open `https` addresses only (so may the pop-ups a store's page opens by itself,
//!   "sign in with..."), downloads nothing, and cannot call any command of Kanso: commands are
//!   granted to the main window alone (`capabilities/default.json`), and Tauri refuses them
//!   to pages that are not the app's own. Tauri's own startup code is in this window as in
//!   every other; with no command to call, it has nothing to do here.

use kanso_core::signin::{is_sign_in_page, page_name, SignInFlow, Step, SCRIPTS};
use kanso_core::Os;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::webview::{NewWindowFeatures, NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

/// How long the user has to sign in before the window gives up.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(20 * 60);
/// How long an unseen window may take to renew a session.
const RENEWAL_TIMEOUT: Duration = Duration::from_secs(45);
/// A page that has just shown may write what is to be read a moment later.
const READ_RETRY_PAUSE: Duration = Duration::from_millis(500);
const MAX_READS: u8 = 30;
/// An unseen window that meets a sign-in page waits this long before concluding that the
/// session is gone: a store may pass through such a page on its way to renewing it.
const SIGN_IN_PAGE_GRACE: Duration = Duration::from_secs(8);
/// How long a page Kanso asked for may take to begin to show, where the web view does not say
/// that it could not be reached.
const NO_PAGE_TIMEOUT: Duration = Duration::from_secs(30);
/// Between two looks at whether it is still on its way.
const PAGE_LOOK: Duration = Duration::from_secs(1);
/// Pages remembered for the message of a sign-in that did not go through.
const PAGES_REMEMBERED: usize = 12;
/// Pages remembered among those the window set off for: with many frames in a page they are many.
const SET_OFFS_REMEMBERED: usize = 64;

const LABEL_PREFIX: &str = "signin-";

/// How a run of the window ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// What the store handed over.
    Captured(String),
    /// The user closed the window.
    Cancelled,
    /// An unseen window met the store's sign-in form: the session is gone.
    SignInNeeded,
    /// Nothing came in time. The text names the last pages seen (no queries).
    TimedOut(String),
    /// A page Kanso asked for could not be reached.
    Unreachable,
    /// The store answered something unexpected; the text says what, and on which pages.
    Failed(String),
    /// A window for the same store is already open.
    Busy,
}

/// Where the browser profile of a store's sign-in window lives.
pub(crate) fn profile_dir(data_dir: &Path, store: &str) -> PathBuf {
    data_dir.join("signin").join(store)
}

fn label_of(store: &str) -> String {
    format!("{LABEL_PREFIX}{store}")
}

/// Whether the window may open `url`: secure pages only. A debug build may also be pointed
/// at a stand-in for the stores on this very PC (see `accounts::Sites`).
fn may_open(url: &Url) -> bool {
    url.scheme() == "https"
        || (cfg!(debug_assertions)
            && url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "localhost")))
}

/// What the window answers to an address it is about to open.
#[derive(Debug, PartialEq, Eq)]
enum Opening {
    Page,
    /// What a page writes by itself into a frame of its own, as captchas do. A Mac's web view
    /// asks about frames too: the others ask only about the window.
    PagesOwnContent,
    Refused,
}

fn opening_of(os: Os, url: &Url) -> Opening {
    if may_open(url) {
        Opening::Page
    } else if os.is_mac() && matches!(url.scheme(), "about" | "blob" | "data") {
        Opening::PagesOwnContent
    } else {
        Opening::Refused
    }
}

/// Whether the report that `finished` has loaded is not about the page in the window, which
/// began to show as `in_window`. A script must run in the page a flow asked to read, never in
/// the one the window is leaving. `set_off_for`: the pages the window was allowed to open since.
///
/// On Windows the address of a finished load is always that of the page in the window. The
/// Linux web view (development only) may instead give the address of a load that never took
/// place. A Mac's gives the address of the window at that moment: another one because the page
/// changed its own (`history.replaceState`), or because it is on its way to the next page.
fn is_of_another_page(os: Os, finished: &str, in_window: Option<&str>, set_off_for: &[String]) -> bool {
    if in_window.is_none_or(|page| page == finished) {
        return false;
    }
    match os {
        Os::Windows => false,
        Os::MacOs => set_off_for.iter().any(|page| page == finished),
        Os::Other => true,
    }
}

/// Watches for a page that never comes. A Mac's web view says nothing of a site that cannot be
/// reached: the window would stay blank, or on the page before, until the time is up.
#[derive(Default)]
struct MissingPage {
    looks_with_nothing_coming: u8,
}

impl MissingPage {
    /// One look: `awaited` is how long ago Kanso asked for a page that has not begun to show, if
    /// it did, and `is_loading` whether the web view is still at work on it. Answers whether to
    /// stop waiting. Twice in a row, because between a page and the next nothing is loading.
    fn look(&mut self, awaited: Option<Duration>, is_loading: bool) -> bool {
        let Some(awaited) = awaited else {
            self.looks_with_nothing_coming = 0;
            return false;
        };
        self.looks_with_nothing_coming = if is_loading { 0 } else { self.looks_with_nothing_coming + 1 };
        self.looks_with_nothing_coming >= 2 || awaited > NO_PAGE_TIMEOUT
    }
}

/// One run of a window: the flow it follows and where its outcome goes.
struct Run {
    flow: Mutex<Box<dyn SignInFlow>>,
    /// The window is shown to the user, who may sign in.
    visible: bool,
    outcome: Mutex<Sender<Outcome>>,
    /// The last pages that finished loading, as host and path.
    pages: Mutex<Vec<String>>,
    /// The address the window last set off for. A browser shows a page of its own, with an
    /// address of its own, where a site answers "not found": the page meant is this one.
    heading_for: Mutex<Option<Url>>,
    /// The page the window last began to show, as host and path.
    in_window: Mutex<Option<String>>,
    /// The pages it was allowed to set off for since then, as host and path. On a Mac those of
    /// the frames inside the page are among them.
    set_off_for: Mutex<Vec<String>>,
    /// When Kanso asked for a page (the first one, or a step of the flow) that has not begun to
    /// show yet.
    awaited_since: Mutex<Option<Instant>>,
}

/// Whether the address is a page of the web (not a browser's own error or blank page).
fn is_web_page(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Run {
    fn finish(&self, outcome: Outcome) {
        // Only the first outcome is listened to
        let _ = locked(&self.outcome).send(outcome);
    }

    fn remember(&self, url: &Url) {
        let mut pages = locked(&self.pages);
        let page = page_name(url);
        if pages.last() != Some(&page) {
            pages.push(page);
            if pages.len() > PAGES_REMEMBERED {
                pages.remove(0);
            }
        }
    }

    fn sets_off_for(&self, page: String) {
        let mut pages = locked(&self.set_off_for);
        if !pages.contains(&page) {
            pages.push(page);
            if pages.len() > SET_OFFS_REMEMBERED {
                pages.remove(0);
            }
        }
    }

    fn pages_seen(&self) -> String {
        locked(&self.pages).join(" > ")
    }

    /// Waits for the outcome, for no longer than `timeout`.
    fn wait(&self, window: &WebviewWindow, outcome: &Receiver<Outcome>, timeout: Duration) -> Outcome {
        let timed_out = |_| Outcome::TimedOut(self.pages_seen());
        if !Os::HERE.is_mac() {
            return outcome.recv_timeout(timeout).unwrap_or_else(timed_out);
        }
        let end = Instant::now() + timeout;
        let mut missing_page = MissingPage::default();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match outcome.recv_timeout(left.min(PAGE_LOOK)) {
                Ok(outcome) => return outcome,
                Err(err) if left <= PAGE_LOOK => return timed_out(err),
                Err(_) => {}
            }
            let awaited = locked(&self.awaited_since).map(|since| since.elapsed());
            if missing_page.look(awaited, awaited.is_some() && is_loading(window)) {
                return Outcome::Unreachable;
            }
        }
    }

    fn failed(&self, why: &str) {
        self.finish(Outcome::Failed(format!("{why} [{}]", self.pages_seen())));
    }
}

/// Whether a page is on its way to the window. Where the web view reports a page that could
/// not be reached there is no need to ask.
fn is_loading(window: &WebviewWindow) -> bool {
    #[cfg(target_os = "macos")]
    {
        let (tell, told) = mpsc::channel();
        // SAFETY: the web view of the window, on the main thread, where this runs.
        let asked = window.with_webview(move |view| {
            let _ = tell.send(unsafe { kanso_core::mac_app::is_loading(view.inner()) });
        });
        // No answer: the window is going, and says so by itself
        asked.is_err() || told.recv_timeout(PAGE_LOOK).unwrap_or(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        true
    }
}

/// Does what the flow asked for.
fn act(window: &WebviewWindow, run: &Arc<Run>, url: &Url, step: Step) {
    match step {
        Step::Wait | Step::Retry => {}
        Step::Go(address) => match address.parse::<Url>() {
            Ok(target) if may_open(&target) => {
                *locked(&run.awaited_since) = Some(Instant::now());
                if let Err(e) = window.navigate(target) {
                    run.failed(&format!("the page could not be opened: {e}"));
                }
            }
            _ => run.failed("the store's address is not a secure one"),
        },
        Step::Read(script) => read(window, run, url, script, 1),
        Step::Captured(handed_over) => run.finish(Outcome::Captured(handed_over)),
        Step::SignInNeeded => {
            // Shown to the user, the form is theirs to fill in; unseen, the run ends here
            if run.visible {
                return;
            }
            if !is_sign_in_page(url) {
                // The store said so itself
                run.finish(Outcome::SignInNeeded);
                return;
            }
            std::thread::sleep(SIGN_IN_PAGE_GRACE);
            if window.url().is_ok_and(|now| is_sign_in_page(&now)) {
                run.finish(Outcome::SignInNeeded);
            }
        }
        Step::Failed(why) => run.failed(&why),
    }
}

/// Runs one of the listed scripts on the page and hands the flow what it returned.
fn read(window: &WebviewWindow, run: &Arc<Run>, url: &Url, script: &'static str, attempt: u8) {
    if !SCRIPTS.contains(&script) {
        run.failed("a script that is not one of the listed ones was asked for");
        return;
    }
    let (window_then, run_then, url_then) = (window.clone(), Arc::clone(run), url.clone());
    let asked = window.eval_with_callback(script, move |result| {
        // The answer arrives on the web view's own thread: the rest happens off it
        let (window, run, url) = (window_then.clone(), Arc::clone(&run_then), url_then.clone());
        std::thread::spawn(move || {
            let step = locked(&run.flow).script_returned(&url, &result);
            match step {
                Step::Retry if attempt < MAX_READS => {
                    std::thread::sleep(READ_RETRY_PAUSE);
                    match window.url() {
                        // Still on that page (whatever it did to its own query or fragment)
                        Ok(now) if !is_web_page(&now) || page_name(&now) == page_name(&url) => {
                            read(&window, &run, &url, script, attempt + 1);
                        }
                        // It moved on without a page load: the flow decides afresh
                        Ok(now) => {
                            run.remember(&now);
                            let step = locked(&run.flow).page_loaded(&now);
                            act(&window, &run, &now, step);
                        }
                        // The window is gone
                        Err(_) => {}
                    }
                }
                Step::Retry => run.failed("the page did not hand over what was expected"),
                step => act(&window, &run, &url, step),
            }
        });
    });
    if let Err(e) = asked {
        run.failed(&format!("the page could not be read: {e}"));
    }
}

/// Opens the sign-in window of `store` and follows `flow` until the store hands something
/// over, the user closes the window, or time runs out. `visible` shows the window to the
/// user; otherwise it stays unseen and only renews a session the profile already holds.
///
/// Waits for the outcome: call it from a background thread, never from the main one.
static PROFILE_GENERATIONS: Mutex<Option<std::collections::HashMap<String, u64>>> = Mutex::new(None);
static ACTIVE_STORES: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);
static PROFILE_IO_LOCK: Mutex<()> = Mutex::new(());

struct ActiveStoreGuard(String);

impl Drop for ActiveStoreGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE_STORES.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(set) = active.as_mut() {
            set.remove(&self.0);
        }
    }
}

fn try_claim_store(store: &str) -> Option<ActiveStoreGuard> {
    let mut active = ACTIVE_STORES.lock().unwrap_or_else(|p| p.into_inner());
    let set = active.get_or_insert_with(std::collections::HashSet::new);
    if set.insert(store.to_string()) {
        Some(ActiveStoreGuard(store.to_string()))
    } else {
        None
    }
}

fn bump_profile_generation(store: &str) -> u64 {
    let mut map = PROFILE_GENERATIONS.lock().unwrap_or_else(|p| p.into_inner());
    let entry = map.get_or_insert_with(std::collections::HashMap::new).entry(store.to_string()).or_insert(0);
    *entry = entry.wrapping_add(1);
    *entry
}

fn current_profile_generation(store: &str) -> u64 {
    PROFILE_GENERATIONS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .and_then(|map| map.get(store).copied())
        .unwrap_or(0)
}

pub(crate) fn run(
    app: &AppHandle,
    data_dir: &Path,
    store: &str,
    title: &str,
    flow: Box<dyn SignInFlow>,
    visible: bool,
) -> Outcome {
    let label = label_of(store);
    let Some(_active_guard) = try_claim_store(store) else {
        if let Some(open) = app.get_webview_window(&label) {
            if visible && open.is_visible().unwrap_or(false) {
                let _ = open.set_focus();
            }
        }
        return Outcome::Busy;
    };
    if let Some(open) = app.get_webview_window(&label) {
        // The user asked again while their sign-in window is open: bring it forward
        if visible && open.is_visible().unwrap_or(false) {
            let _ = open.set_focus();
        }
        return Outcome::Busy;
    }
    let start = match flow.start_url().parse::<Url>() {
        Ok(start) if may_open(&start) => start,
        _ => return Outcome::Failed("the store's address is not a secure one".into()),
    };
    let profile = profile_dir(data_dir, store);
    #[cfg(target_os = "macos")]
    let web_data_id;
    {
        let _io_guard = PROFILE_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        bump_profile_generation(store);
        if let Err(e) = std::fs::create_dir_all(&profile) {
            return Outcome::Failed(format!("the browser profile could not be created: {e}"));
        }
        #[cfg(target_os = "macos")]
        match web_data::id_in(&profile) {
            Ok(id) => web_data_id = id,
            Err(e) => return Outcome::Failed(format!("the browser profile could not be created: {e}")),
        }
    }

    let (sender, outcome) = mpsc::channel();
    let run = Arc::new(Run {
        flow: Mutex::new(flow),
        visible,
        outcome: Mutex::new(sender),
        pages: Mutex::new(Vec::new()),
        heading_for: Mutex::new(None),
        in_window: Mutex::new(None),
        set_off_for: Mutex::default(),
        awaited_since: Mutex::new(Some(Instant::now())),
    });

    let run_on_load = Arc::clone(&run);
    let run_on_navigation = Arc::clone(&run);
    let (app_on_navigation, label_on_navigation) = (app.clone(), label.clone());
    let (app_on_new_window, store_on_new_window) = (app.clone(), store.to_string());
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(start))
        .title(title)
        .inner_size(520.0, 760.0)
        .min_inner_size(380.0, 480.0)
        .center()
        .visible(visible)
        .focused(visible)
        .skip_taskbar(!visible)
        .on_navigation(move |url| {
            match opening_of(Os::HERE, url) {
                Opening::Page => {}
                Opening::PagesOwnContent => return true,
                Opening::Refused => return false,
            }
            *locked(&run_on_navigation.heading_for) = Some(url.clone());
            run_on_navigation.sets_off_for(page_name(url));
            // The flow is told where the window is going (the address, nothing else), off
            // the web view's own thread. The window itself is not known yet while it is
            // being built: by then there is nothing to act on
            let (run, url, app) = (Arc::clone(&run_on_navigation), url.clone(), app_on_navigation.clone());
            let label = label_on_navigation.clone();
            std::thread::spawn(move || {
                let step = locked(&run.flow).setting_off(&url);
                if step == Step::Wait {
                    return;
                }
                if let Some(window) = app.get_webview_window(&label) {
                    act(&window, &run, &url, step);
                }
            });
            true
        })
        // A visible store page may open a window of its own ("sign in with..."): secure pages
        // only; unseen background renewal windows never open pop-ups.
        .on_new_window(move |url, features| {
            if visible && may_open(&url) {
                open_pop_up(&app_on_new_window, &store_on_new_window, features)
            } else {
                NewWindowResponse::Deny
            }
        })
        .on_download(|_, _| false)
        .on_page_load(move |window, payload| {
            let run = Arc::clone(&run_on_load);
            let url = match payload.url() {
                loaded if is_web_page(loaded) => loaded.clone(),
                // The browser's own error page: the page meant is the one it set off for
                loaded => locked(&run.heading_for).clone().unwrap_or_else(|| loaded.clone()),
            };
            if payload.event() == PageLoadEvent::Started {
                // The page now in the window
                *locked(&run.in_window) = Some(page_name(&url));
                locked(&run.set_off_for).clear();
                *locked(&run.awaited_since) = None;
                return;
            }
            if is_of_another_page(
                Os::HERE,
                &page_name(&url),
                locked(&run.in_window).as_deref(),
                &locked(&run.set_off_for),
            ) {
                return;
            }
            // Off the web view's own thread, like everything that follows
            std::thread::spawn(move || {
                run.remember(&url);
                let step = locked(&run.flow).page_loaded(&url);
                act(&window, &run, &url, step);
            });
        });
    #[cfg(target_os = "macos")]
    let builder = builder.data_store_identifier(web_data_id);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.data_directory(profile);
    let window = match builder.build() {
        Ok(window) => window,
        Err(e) => return Outcome::Failed(format!("the window could not be opened: {e}")),
    };

    let run_on_close = Arc::clone(&run);
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            run_on_close.finish(Outcome::Cancelled);
        }
    });
    if app.get_webview_window(&label).is_none() {
        run.finish(Outcome::Cancelled);
    }

    let timeout = if visible { SIGN_IN_TIMEOUT } else { RENEWAL_TIMEOUT };
    let outcome = run.wait(&window, &outcome, timeout);
    let _ = window.destroy();
    close_labelled(app, &pop_up_prefix(store));
    outcome
}

/// How the labels of the pop-ups of a store's window begin. Only a Mac has them: elsewhere the
/// web view opens and closes its pop-ups by itself.
fn pop_up_prefix(store: &str) -> String {
    format!("{}-popup-", label_of(store))
}

#[cfg(not(target_os = "macos"))]
fn open_pop_up(_app: &AppHandle, _store: &str, _features: NewWindowFeatures) -> NewWindowResponse<tauri::Wry> {
    NewWindowResponse::Allow
}

/// Opens the window a store's page asked for, with the same cookies and the same rules as the
/// page's own. One WebKit opens by itself would stay on the screen after its page has closed
/// it, and after the sign-in is over: nothing in Kanso could reach it.
#[cfg(target_os = "macos")]
fn open_pop_up(app: &AppHandle, store: &str, features: NewWindowFeatures) -> NewWindowResponse<tauri::Wry> {
    static OPENED: AtomicU64 = AtomicU64::new(0);
    let label = format!("{}{}", pop_up_prefix(store), OPENED.fetch_add(1, Ordering::Relaxed));
    // The address is WebKit's to load, in the window it is given
    let blank = WebviewUrl::External(Url::parse("about:blank").expect("an address"));
    let built = WebviewWindowBuilder::new(app, &label, blank)
        .title("")
        .inner_size(520.0, 640.0)
        .center()
        .window_features(features)
        .on_navigation(|url| opening_of(Os::HERE, url) != Opening::Refused)
        .on_download(|_, _| false)
        // No address bar here: the title says whose page this is, before a password goes in it
        .on_page_load(|window, payload| {
            if let (PageLoadEvent::Started, Some(host)) = (payload.event(), payload.url().host_str()) {
                let _ = window.set_title(host);
            }
        })
        .build();
    let window = match built {
        Ok(window) => window,
        Err(err) => {
            eprintln!("Kanso: could not open the window the store asked for: {err}");
            return NewWindowResponse::Deny;
        }
    };
    let opened = window.clone();
    let _ = window.with_webview(move |view| {
        // SAFETY: the web view of the window just made, on the main thread, where this runs.
        unsafe {
            kanso_core::mac_app::when_its_page_closes_it(view.inner(), move || {
                let _ = opened.destroy();
            });
        }
    });
    NewWindowResponse::Create { window }
}

/// Closes every window whose label begins with `prefix`.
fn close_labelled(app: &AppHandle, prefix: &str) {
    for (label, window) in app.webview_windows() {
        if label.starts_with(prefix) {
            let _ = window.destroy();
        }
    }
}

/// Closes every sign-in window (the app is closing: an unseen one must not keep it alive).
pub(crate) fn close_all(app: &AppHandle) {
    close_labelled(app, LABEL_PREFIX);
}

/// Closes the sign-in window of `store`, if one is open.
pub(crate) fn close(app: &AppHandle, store: &str) {
    if let Some(window) = app.get_webview_window(&label_of(store)) {
        let _ = window.destroy();
    }
}

/// Deletes the browser profile of a store's window: its cookies and everything else the
/// store's pages kept there. The browser lets go of the folder a moment after its window
/// closes, so this insists for a while, in the background; if a new sign-in window starts for
/// the same store meanwhile, its bumped generation stops this cleanup immediately.
pub(crate) fn remove_profile(app: &AppHandle, data_dir: &Path, store: &str) {
    let generation = {
        let _io_guard = PROFILE_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        #[cfg(target_os = "macos")]
        web_data::forget(app, &profile_dir(data_dir, store));
        #[cfg(not(target_os = "macos"))]
        let _ = app;
        bump_profile_generation(store)
    };
    let store_slug = store.to_string();
    let profile = profile_dir(data_dir, store);
    std::thread::spawn(move || {
        for _ in 0..20 {
            {
                let _io_guard = PROFILE_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
                if current_profile_generation(&store_slug) != generation {
                    return;
                }
                if !profile.exists() || std::fs::remove_dir_all(&profile).is_ok() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Deletes the browser profiles left behind by stores nobody is signed in to.
pub(crate) fn remove_orphan_profiles(app: &AppHandle, data_dir: &Path, signed_in: &[String]) {
    for entry in std::fs::read_dir(data_dir.join("signin")).into_iter().flatten().flatten() {
        let store = entry.file_name().to_string_lossy().to_string();
        if signed_in.contains(&store) {
            continue;
        }
        // This runs in the background: the user may be signing in to that store by now
        if let Some(_claimed) = try_claim_store(&store) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    #[cfg(target_os = "macos")]
    web_data::remove_orphans(app, data_dir);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// The browser profile of a sign-in window on a Mac. WebKit keeps it by itself, outside Kanso's
/// data folder (`~/Library/WebKit/com.kanso.launcher/WebsiteDataStore`), and tells one from
/// another by an identifier: that is what the store's folder under `signin/` holds.
#[cfg(target_os = "macos")]
mod web_data {
    use super::{AppHandle, Duration, Path, PathBuf, PROFILE_IO_LOCK};
    use std::io::{Read, Result};

    pub(super) type Id = [u8; 16];

    fn file_in(profile: &Path) -> PathBuf {
        profile.join("web-data-id")
    }

    /// The identifier a store's folder holds. Not one of zeros alone, on which WebKit ends the
    /// whole program.
    fn saved_in(profile: &Path) -> Option<Id> {
        let text = std::fs::read_to_string(file_in(profile)).ok()?;
        let id = u128::from_str_radix(text.trim(), 16).ok().filter(|id| *id != 0)?;
        Some(id.to_be_bytes())
    }

    /// The identifier for the next window of a store: the one its folder holds, or a new one,
    /// kept there. New at every sign-in and not the store's for good, because WebKit gives the
    /// old cookies back to an identifier used again before Kanso is restarted, even after
    /// having deleted them.
    pub(super) fn id_in(profile: &Path) -> Result<Id> {
        if let Some(id) = saved_in(profile) {
            return Ok(id);
        }
        let mut id = Id::default();
        std::fs::File::open("/dev/urandom")?.read_exact(&mut id)?;
        // The marks of a random UUID
        id[6] = id[6] & 0x0f | 0x40;
        id[8] = id[8] & 0x3f | 0x80;
        std::fs::write(file_in(profile), format!("{:032x}", u128::from_be_bytes(id)))?;
        Ok(id)
    }

    /// Deletes a store's folder at once, and what it named in the background.
    pub(super) fn forget(app: &AppHandle, profile: &Path) {
        let id = saved_in(profile);
        let _ = std::fs::remove_dir_all(profile);
        if let Some(id) = id {
            let app = app.clone();
            std::thread::spawn(move || remove(&app, id));
        }
    }

    /// Has WebKit delete what it kept under an identifier. It refuses for some seconds after
    /// the window is closed; if Kanso is quit meanwhile, the next start does it. Not on the
    /// main thread, which is where WebKit answers.
    fn remove(app: &AppHandle, id: Id) {
        for _ in 0..20 {
            if tauri::async_runtime::block_on(app.remove_data_store(id)).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// Deletes, in the background, what WebKit keeps under identifiers no store's folder holds.
    pub(super) fn remove_orphans(app: &AppHandle, data_dir: &Path) {
        let (app, signin) = (app.clone(), data_dir.join("signin"));
        std::thread::spawn(move || {
            // First what WebKit has, then what is in use: a window opened in between is of a
            // store that is not in the first list
            let Ok(kept) = tauri::async_runtime::block_on(app.fetch_data_store_identifiers()) else {
                return;
            };
            for id in orphans(kept, &signin) {
                remove(&app, id);
            }
        });
    }

    fn orphans(kept: Vec<Id>, signin: &Path) -> Vec<Id> {
        let _io_guard = PROFILE_IO_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let folders = std::fs::read_dir(signin).into_iter().flatten().flatten();
        let in_use: Vec<Id> = folders.filter_map(|entry| saved_in(&entry.path())).collect();
        kept.into_iter().filter(|id| !in_use.contains(id)).collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// An empty folder, deleted with what is in it when the test is over.
        struct Folder(PathBuf);

        impl Folder {
            fn new(name: &str) -> Self {
                let path = std::env::temp_dir().join(format!("kanso-{name}-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&path);
                std::fs::create_dir_all(&path).unwrap();
                Self(path)
            }

            fn store(&self, name: &str) -> PathBuf {
                let path = self.0.join(name);
                std::fs::create_dir_all(&path).unwrap();
                path
            }
        }

        impl Drop for Folder {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn a_store_keeps_its_identifier_until_its_folder_goes_and_then_has_another() {
            let folder = Folder::new("web-data-id");
            let ea = folder.store("ea");
            let id = id_in(&ea).unwrap();
            assert_eq!(id_in(&ea).unwrap(), id, "a renewal opens the profile of the sign-in");
            assert_ne!(id_in(&folder.store("battlenet")).unwrap(), id);

            std::fs::remove_dir_all(&ea).unwrap();
            assert_ne!(id_in(&folder.store("ea")).unwrap(), id, "never the old one, whose cookies may come back");
        }

        #[test]
        fn an_identifier_webkit_would_not_take_is_replaced() {
            let folder = Folder::new("web-data-bad");
            let store = folder.store("ea");
            for text in ["", "not an identifier", "00000000000000000000000000000000"] {
                std::fs::write(file_in(&store), text).unwrap();
                assert_eq!(saved_in(&store), None, "{text}");
                let id = id_in(&store).unwrap();
                assert_ne!(id, Id::default());
                assert_eq!(saved_in(&store), Some(id));
            }
        }

        #[test]
        fn only_what_no_store_uses_is_an_orphan() {
            let folder = Folder::new("web-data-orphans");
            let in_use = id_in(&folder.store("ea")).unwrap();
            assert_eq!(orphans(vec![in_use, [7; 16]], &folder.0), [[7; 16]]);
            assert_eq!(orphans(vec![[7; 16]], &folder.0.join("missing")), [[7; 16]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(url: &str) -> Url {
        Url::parse(url).unwrap()
    }

    #[test]
    fn a_sign_in_window_opens_secure_pages_only() {
        for os in [Os::Windows, Os::MacOs, Os::Other] {
            assert_eq!(opening_of(os, &address("https://signin.ea.com/p/juno/login")), Opening::Page);
            for refused in ["http://signin.ea.com/", "file:///etc/hosts", "origin2://game/launch", "javascript:alert(1)"] {
                assert_eq!(opening_of(os, &address(refused)), Opening::Refused, "{refused}");
            }
        }
    }

    #[test]
    fn a_mac_lets_a_page_write_into_its_own_frames() {
        for own in ["about:blank", "about:srcdoc", "data:text/html,x", "blob:https://store.example/1"] {
            assert_eq!(opening_of(Os::MacOs, &address(own)), Opening::PagesOwnContent, "{own}");
            // The others never ask about a frame: here it would be the window itself
            assert_eq!(opening_of(Os::Windows, &address(own)), Opening::Refused, "{own}");
        }
    }

    #[test]
    fn a_page_that_changes_its_own_address_while_it_loads_is_still_the_one_in_the_window() {
        let set_off_for = ["store.example/next".to_string(), "captcha.example/frame".to_string()];
        let is_other = |os, finished| is_of_another_page(os, finished, Some("store.example/login"), &set_off_for);
        assert!(!is_other(Os::MacOs, "store.example/login"));
        assert!(!is_other(Os::MacOs, "store.example/login/form"), "it renamed itself");
        assert!(is_other(Os::MacOs, "store.example/next"), "on its way, not there yet");

        // On Windows a report is always about the page in the window; on Linux any other is dropped
        assert!(!is_other(Os::Windows, "store.example/next"));
        assert!(!is_other(Os::Other, "store.example/login") && is_other(Os::Other, "store.example/login/form"));
        // Nothing has begun to show yet
        assert!(!is_of_another_page(Os::Other, "store.example/login", None, &[]));
    }

    #[test]
    fn a_page_that_cannot_be_reached_is_not_waited_for() {
        let just_asked = Some(Duration::from_secs(1));
        let mut missing_page = MissingPage::default();
        // Nothing is asked for: the user is on a page, however long it takes
        assert!((0..100).all(|_| !missing_page.look(None, false)));
        // On its way, for as long as a slow site may take, and not forever
        assert!((1..30).all(|seconds| !missing_page.look(Some(Duration::from_secs(seconds)), true)));
        assert!(missing_page.look(Some(NO_PAGE_TIMEOUT + PAGE_LOOK), true));
        // Asked for and no longer on its way: the site is not there
        let mut missing_page = MissingPage::default();
        assert!(!missing_page.look(just_asked, false));
        assert!(!missing_page.look(just_asked, true), "between a page and the next");
        assert!(!missing_page.look(just_asked, false));
        assert!(missing_page.look(just_asked, false));
    }
}
