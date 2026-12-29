//! Signing in to store accounts, and bringing their libraries in.
//!
//! Two ways of signing in, and in neither does Kanso see, keep or send the password: it is
//! typed on the store's own page and goes to the store.
//!
//! - **Epic and GOG** sign in in the user's browser and end on a code, which the user pastes
//!   here. Kanso exchanges the code with the store for a session token.
//! - **Xbox** signs in in the user's browser too, on Microsoft's page, which then sends the
//!   browser back to Kanso on this PC with the code ([`crate::browser_signin`]): nothing is
//!   copied by hand.
//! - **Ubisoft, EA and Battle.net** have no such code: the store's own page is shown in a
//!   window of Kanso ([`crate::signin_window`]), and once the store has signed the user in
//!   Kanso reads what the page was handed ([`kanso_core::signin`] says exactly what).
//!
//! What stays on the PC afterwards, and nowhere else: for Epic, GOG, Xbox and Ubisoft a session
//! token in `accounts.json`, encrypted for the current user (by Windows, or with a key in the
//! keychain of a Mac: see [`kanso_core::secrets`]); for EA and Battle.net
//! the cookies of the store's site, in the browser profile of that store's window. Each is
//! sent only to the store it came from, to renew the session and to read the list of games.
//! Signing out deletes it.
//!
//! The interface never handles a token: it asks for a sign-in and is told who is signed in.
//!
//! Only the stores with a client on this system are offered and read ([`offered_on`]): the games of
//! the others could not be installed. What an account of theirs left here is not touched.

use crate::browser_signin::{Listener, Wait};
use crate::signin_window::{self, Outcome};
use crate::{resolve_app_data_dir, AppState, SharedDb, GAMES_REMOVED_EVENT, GAMES_UPDATED_EVENT};
use kanso_core::accounts::{
    authorization_code_in, AccountStore, AccountSummary, StoreAccount, StoreError,
    SESSION_IN_WINDOW_PROFILE,
};
use kanso_core::battlenet_account::{self, BattleNetFlow};
use kanso_core::ea_account::{EaApi, EaFlow};
use kanso_core::epic_account::{self, EpicApi};
use kanso_core::gog_account::{self, GogApi};
use kanso_core::models::{now_timestamp_ms, DetectedGame};
use kanso_core::owned::{merge_owned_games, OwnedGame};
use kanso_core::platform::{has_scanner, Os};
use kanso_core::signin::SignInFlow;
use kanso_core::ubisoft_account::{UbisoftApi, UbisoftFlow, UbisoftLibrary, UbisoftSession};
use kanso_core::xbox_account::{self, Callback, SignInAttempt, XboxApi};
use kanso_core::T;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

/// A store's account changed state (signed in, signed out, session refused).
const ACCOUNTS_CHANGED_EVENT: &str = "accounts:changed";
/// Pause between two questions to a store's catalog while reading an account's library.
const CATALOG_PAUSE: Duration = Duration::from_millis(150);
/// A store read through its window is not read again this soon.
const WINDOW_SYNC_INTERVAL: Duration = Duration::from_secs(10 * 60);

const EPIC: &str = "epic";
const GOG: &str = "gog";
const UBISOFT: &str = "ubisoft";
const EA: &str = "ea";
const BATTLENET: &str = "Battle.net";
const XBOX: &str = "xbox";

/// How the user signs in to a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Method {
    /// In the browser, ending on a code to paste.
    Code,
    /// On the store's page, in a window of Kanso.
    Window,
    /// In the browser, which the store sends back to Kanso on this PC when the user is done.
    Browser,
}

/// A store Kanso can sign in to.
struct Store {
    /// The store's name in the library and in `accounts.json`.
    platform: &'static str,
    /// The name of its sign-in window and of that window's browser profile folder.
    slug: &'static str,
    name: &'static str,
    method: Method,
}

const STORES: &[Store] = &[
    Store { platform: EPIC, slug: "epic", name: "Epic Games", method: Method::Code },
    Store { platform: GOG, slug: "gog", name: "GOG", method: Method::Code },
    Store { platform: UBISOFT, slug: "ubisoft", name: "Ubisoft Connect", method: Method::Window },
    Store { platform: EA, slug: "ea", name: "EA app", method: Method::Window },
    Store { platform: BATTLENET, slug: "battlenet", name: "Battle.net", method: Method::Window },
    Store { platform: XBOX, slug: "xbox", name: "Xbox", method: Method::Browser },
];

/// The stores whose accounts are of use on `os`.
fn offered_on(os: Os) -> impl Iterator<Item = &'static Store> {
    STORES.iter().filter(move |store| has_scanner(os, store.platform))
}

/// What the interface shows about a store's account.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StoreAccountInfo {
    platform: String,
    method: Method,
    /// Someone signed in (even if the session has since been refused).
    connected: bool,
    display_name: Option<String>,
    /// The store no longer accepts the saved session.
    needs_sign_in: bool,
    /// What the last reading of the account's library found, in words for the user: how
    /// many games, how many of them through a subscription, how many left out and why.
    /// `None` until the library has been read in this run of Kanso. Or why it cannot be read: the
    /// key to the session is not at hand.
    library: Option<String>,
}

/// How a sign-in in a window ended.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WindowSignIn {
    /// `false`: the user closed the window before signing in.
    signed_in: bool,
    account: StoreAccountInfo,
    /// Signed in, but the first reading of the library did not go through: why.
    note: Option<String>,
}

fn account_store(app: &AppHandle) -> Result<AccountStore, String> {
    Ok(AccountStore::new(&resolve_app_data_dir(app)?))
}

fn info_of_from(summaries: &[AccountSummary], store: &Store) -> StoreAccountInfo {
    let summary = summaries.iter().find(|summary| summary.platform == store.platform);
    StoreAccountInfo {
        platform: store.platform.to_string(),
        method: store.method,
        connected: summary.is_some(),
        needs_sign_in: summary.is_some_and(|summary| summary.needs_sign_in),
        library: summary.and_then(|summary| {
            if summary.is_locked {
                return Some(T::KeychainLocked.s().to_string());
            }
            library_notes().as_ref()?.get(store.platform).map(LibraryNote::format)
        }),
        display_name: summary.map(|summary| summary.display_name.clone()).filter(|name| !name.is_empty()),
    }
}

fn info_of(accounts: &AccountStore, store: &Store) -> StoreAccountInfo {
    info_of_from(&accounts.summaries(), store)
}

/// Structured library summary per store, formatted in the active UI language on read so
/// changing languages immediately updates Settings without re-syncing stores.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LibraryNote {
    Count(usize),
    Ubisoft {
        from_this_pc: usize,
        account_games: usize,
        subscription: Option<(usize, usize)>,
        left_out: Vec<(String, usize)>,
    },
}

impl LibraryNote {
    fn format(&self) -> String {
        match self {
            Self::Count(games) => T::AccountGames.s().replace("{n}", &games.to_string()),
            Self::Ubisoft {
                from_this_pc,
                account_games,
                subscription,
                left_out,
            } => {
                let mut parts = vec![
                    T::ClientGames.s().replace("{n}", &from_this_pc.to_string()),
                    T::AccountGames.s().replace("{n}", &account_games.to_string()),
                ];
                if let Some((mine, offered)) = subscription {
                    parts.push(
                        T::AccountSubscriptionGames
                            .s()
                            .replace("{n}", &mine.to_string())
                            .replace("{total}", &offered.to_string()),
                    );
                }
                if !left_out.is_empty() {
                    let total: usize = left_out.iter().map(|(_, count)| count).sum();
                    let platforms: Vec<String> = left_out
                        .iter()
                        .take(6)
                        .map(|(platform, count)| format!("{platform} {count}"))
                        .collect();
                    parts.push(
                        T::AccountGamesLeftOut
                            .s()
                            .replace("{n}", &total.to_string())
                            .replace("{platforms}", &platforms.join(", ")),
                    );
                }
                parts.join(" · ")
            }
        }
    }
}

/// What the last reading of each account's library found (see [`StoreAccountInfo::library`]).
/// Kept for this run only: it is a report, not a setting.
static LIBRARY_NOTES: Mutex<Option<HashMap<&'static str, LibraryNote>>> = Mutex::new(None);

fn library_notes() -> std::sync::MutexGuard<'static, Option<HashMap<&'static str, LibraryNote>>> {
    LIBRARY_NOTES.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Notes how many games the account of `store` lists.
fn note_library(store: &Store, games: usize) {
    library_notes()
        .get_or_insert_with(HashMap::new)
        .insert(store.platform, LibraryNote::Count(games));
}

/// What a reading of the Ubisoft account means for the library, and the games to add.
///
/// The account's list says which games the account has on a console only: entries an earlier
/// version of Kanso made of those are removed. What the account may install on this PC,
/// including what a subscription or Xbox Game Pass gives, is in the Ubisoft Connect client's
/// own records: those games go first, since they come with the number the launcher installs
/// them by, and the account's list adds what the client does not know.
fn ubisoft_games(app: &AppHandle, db: &SharedDb, store: &Store, library: UbisoftLibrary) -> Vec<OwnedGame> {
    let removed = kanso_core::owned::remove_absent_games(db, &library.not_for_pc);
    if !removed.is_empty() {
        let _ = app.emit(GAMES_REMOVED_EVENT, &removed);
    }
    let mut games = kanso_core::scanner::ubisoft_cache::read_owned_ubisoft_games_of_this_pc();
    note_ubisoft_library(store, &library, games.len());
    games.extend(library.games);
    games
}

/// The user said in the settings that they have (or no longer have) Xbox Game Pass linked to
/// Battle.net: the games it makes installable there join the library, or leave it. A game
/// that is installed stays; one the Battle.net account owns anyway comes back the next time
/// the account is read.
pub(crate) fn apply_game_pass(app: &AppHandle, db: &SharedDb, has_game_pass: bool) {
    let games = battlenet_account::game_pass_games();
    if has_game_pass {
        add_to_library(db, games, &|added| {
            let _ = app.emit(GAMES_UPDATED_EVENT, added);
        });
    } else {
        let ids: Vec<String> = games.into_iter().map(|owned| owned.game.id).collect();
        let removed = kanso_core::owned::remove_absent_games(db, &ids);
        if !removed.is_empty() {
            let _ = app.emit(GAMES_REMOVED_EVENT, &removed);
        }
    }
}

/// Notes what was made of the Ubisoft account's list: the games the client on this PC
/// lists, the ones of the account, the ones a subscription brought, the ones left out as not
/// playable on a PC.
fn note_ubisoft_library(store: &Store, library: &UbisoftLibrary, from_this_pc: usize) {
    library_notes().get_or_insert_with(HashMap::new).insert(
        store.platform,
        LibraryNote::Ubisoft {
            from_this_pc,
            account_games: library.games.len(),
            subscription: library.subscription,
            left_out: library.left_out.clone(),
        },
    );
}

fn supported(platform: &str, method: Method) -> Result<&'static Store, String> {
    offered_on(Os::HERE)
        .find(|store| store.platform == platform && store.method == method)
        .ok_or_else(|| T::StoreNotSupported.s().to_string())
}

/// The message for a pasted code that did not go through.
fn code_failure(error: StoreError) -> String {
    match error {
        StoreError::Refused(detail) => format!("{} ({detail})", T::SignInRefused.s()),
        StoreError::Unreachable => T::StoreUnreachable.s().to_string(),
        StoreError::Unexpected(detail) => format!("{}: {detail}", T::SignInFailed.s()),
    }
}

/// The message for a store that did not answer as expected after a sign-in in its window.
fn store_failure(error: &StoreError) -> String {
    match error {
        StoreError::Unreachable => T::StoreUnreachable.s().to_string(),
        other => format!("{}: {other}", T::SignInFailed.s()),
    }
}

/// The addresses of the stores' sites and services. Always the real ones in the program that
/// is distributed; a debug build can be pointed at stand-ins on this PC, to try the sign-in
/// windows without an account (`KANSO_SIGNIN_TEST_SITES`, a list of `name=address`).
pub(crate) fn test_site(name: &str) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let sites = std::env::var("KANSO_SIGNIN_TEST_SITES").ok()?;
    sites.split(',').find_map(|site| {
        let (key, address) = site.split_once('=')?;
        (key.trim() == name).then(|| address.trim().to_string())
    })
}

fn ubisoft_api() -> UbisoftApi {
    test_site("ubisoft_api").map_or_else(UbisoftApi::new, |site| UbisoftApi::with_services(&site, &site))
}

fn xbox_api() -> XboxApi {
    test_site("xbox").map_or_else(XboxApi::new, |site| XboxApi::with_services(&site, &site, &site, &site))
}

fn ea_api() -> EaApi {
    test_site("ea_api").map_or_else(EaApi::new, |site| EaApi::with_service(&site))
}

/// The steps of a store's sign-in window. `visible`: shown to the user, who may sign in.
fn flow_of(store: &Store, visible: bool) -> Box<dyn SignInFlow> {
    match store.platform {
        UBISOFT => Box::new(test_site("ubisoft").map_or_else(UbisoftFlow::new, |site| UbisoftFlow::at(&site))),
        EA => Box::new(match (test_site("ea_www"), test_site("ea_accounts")) {
            (Some(www), Some(accounts)) => EaFlow::at(&www, &accounts, visible),
            _ => EaFlow::new(visible),
        }),
        _ => Box::new(match test_site("battlenet") {
            Some(site) => BattleNetFlow::at(&site, visible),
            None => BattleNetFlow::new(visible),
        }),
    }
}

/// When each store was last read through its window, so that it is not read twice in a row.
static WINDOW_SYNCS: Mutex<Option<HashMap<&'static str, Instant>>> = Mutex::new(None);

fn window_syncs() -> std::sync::MutexGuard<'static, Option<HashMap<&'static str, Instant>>> {
    WINDOW_SYNCS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn mark_read_now(store: &Store) {
    window_syncs().get_or_insert_with(HashMap::new).insert(store.slug, Instant::now());
}

fn read_recently(store: &Store) -> bool {
    window_syncs()
        .as_ref()
        .and_then(|syncs| syncs.get(store.slug))
        .is_some_and(|at| at.elapsed() < WINDOW_SYNC_INTERVAL)
}

/// Away from the main thread: a Mac may first ask the user to unlock the keychain.
#[tauri::command]
pub(crate) async fn list_store_accounts(app: AppHandle) -> Result<Vec<StoreAccountInfo>, String> {
    let accounts = account_store(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let summaries = accounts.summaries();
        offered_on(Os::HERE).map(|store| info_of_from(&summaries, store)).collect()
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// Opens the store's own sign-in page in the browser. The address is built here, never taken
/// from the interface.
#[tauri::command]
pub(crate) fn open_store_sign_in(app: AppHandle, platform: String) -> Result<(), String> {
    let url = match supported(&platform, Method::Code)?.platform {
        EPIC => epic_account::sign_in_url(),
        _ => gog_account::sign_in_url(),
    };
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// Signs in with what the store's page ended on. `pasted` may be the code alone, the text of
/// the page or the address of the page.
#[tauri::command]
pub(crate) async fn store_sign_in(
    app: AppHandle,
    platform: String,
    pasted: String,
) -> Result<StoreAccountInfo, String> {
    let store = supported(&platform, Method::Code)?;
    let accounts = account_store(&app)?;
    let code = authorization_code_in(&pasted).ok_or_else(|| T::SignInCodeMissing.s().to_string())?;

    let info = tauri::async_runtime::spawn_blocking(move || {
        // Who signed in, and the token that keeps the session
        let signed_in = match store.platform {
            EPIC => EpicApi::new().exchange_code(&code).map(|session| {
                (session.account_id.clone(), session.display_name.clone(), session.refresh_token.clone())
            }),
            _ => {
                let api = GogApi::new();
                api.exchange_code(&code).map(|session| {
                    // The name is a courtesy: a sign-in does not fail for want of it
                    let name = api.username(&session).unwrap_or_default();
                    (name.clone(), name, session.refresh_token.clone())
                })
            }
        };
        let (account_id, display_name, refresh_token) = signed_in.map_err(code_failure)?;
        accounts.save(
            store.platform,
            &StoreAccount { account_id, display_name, refresh_token, connected_at: now_timestamp_ms() },
        )?;
        Ok::<_, String>(info_of(&accounts, store))
    })
    .await
    .map_err(|e| format!("{}: {e}", T::SignInFailed.s()))??;
    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());
    Ok(info)
}

/// Set while a sign-in in the browser waits for the user: one at a time.
static BROWSER_SIGN_IN_RUNNING: AtomicBool = AtomicBool::new(false);
/// Set by the interface when the user gives up on the sign-in under way.
static BROWSER_SIGN_IN_CANCELLED: AtomicBool = AtomicBool::new(false);

struct BrowserSignInGuard;

impl Drop for BrowserSignInGuard {
    fn drop(&mut self) {
        BROWSER_SIGN_IN_RUNNING.store(false, Ordering::SeqCst);
    }
}

/// Opens Microsoft's own sign-in page in the user's browser and waits for Microsoft to send
/// the browser back to Kanso, on this PC, with the authorization code (or for the user to
/// give up). The password is typed on Microsoft's page, in the user's browser: it never
/// passes through here. `signed_in` is `false` when the user gave up.
#[tauri::command]
pub(crate) async fn store_sign_in_browser(app: AppHandle, platform: String) -> Result<WindowSignIn, String> {
    let store = supported(&platform, Method::Browser)?;
    if BROWSER_SIGN_IN_RUNNING.swap(true, Ordering::SeqCst) {
        return Err(T::SignInWindowBusy.s().to_string());
    }
    let guard = BrowserSignInGuard;
    BROWSER_SIGN_IN_CANCELLED.store(false, Ordering::SeqCst);
    let background = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        sign_in_with_browser(&background, store)
    })
    .await
    .map_err(|e| format!("{}: {e}", T::SignInFailed.s()))?
}

/// The user gave up on the sign-in they started in the browser: Kanso stops listening.
#[tauri::command]
pub(crate) fn cancel_store_sign_in_browser() {
    BROWSER_SIGN_IN_CANCELLED.store(true, Ordering::SeqCst);
}

fn sign_in_with_browser(app: &AppHandle, store: &'static Store) -> Result<WindowSignIn, String> {
    let accounts = account_store(app)?;
    let attempt = SignInAttempt::new().ok_or_else(|| T::SignInFailed.s().to_string())?;
    // Listening comes first: a port another program holds is known before the browser opens
    let listener = Listener::on(xbox_account::CALLBACK_PORT)
        .ok_or_else(|| T::SignInPortBusy.s().replace("{port}", &xbox_account::CALLBACK_PORT.to_string()))?;
    app.opener()
        .open_url(attempt.sign_in_url(), None::<&str>)
        .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))?;

    let read = |request_line: &str| match attempt.read_callback(request_line) {
        Callback::Code(code) => Some((Ok(code), T::BrowserSignInDone.s().to_string())),
        Callback::Refused(why) => Some((Err(why), T::BrowserSignInRefused.s().to_string())),
        Callback::NotOurs => None,
    };
    let code = match listener.wait_for_sign_in(&read, &BROWSER_SIGN_IN_CANCELLED) {
        Wait::Answered(Ok(code)) => code,
        Wait::Answered(Err(why)) => return Err(format!("{} ({why})", T::SignInRefused.s())),
        Wait::Cancelled => return Ok(WindowSignIn { signed_in: false, account: info_of(&accounts, store), note: None }),
        Wait::TimedOut => return Err(T::BrowserSignInTimedOut.s().to_string()),
    };

    let api = xbox_api();
    let session = api.exchange_code(&code, &attempt).map_err(code_failure)?;
    // Signing in to Xbox Live is part of the sign-in: an account Xbox Live refuses (no Xbox
    // profile) has no library to read
    let identity = api.identity(&session).map_err(code_failure)?;
    if BROWSER_SIGN_IN_CANCELLED.load(Ordering::SeqCst) {
        return Ok(WindowSignIn { signed_in: false, account: info_of(&accounts, store), note: None });
    }
    accounts.save(
        store.platform,
        &StoreAccount {
            account_id: identity.xuid.clone(),
            display_name: identity.gamertag.clone(),
            refresh_token: session.refresh_token.clone(),
            connected_at: now_timestamp_ms(),
        },
    )?;
    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());
    Ok(WindowSignIn { signed_in: true, account: info_of(&accounts, store), note: None })
}

/// Shows the store's own sign-in page in a window and waits for the user to sign in there
/// (or to close the window). The password is typed on the store's page: it never passes
/// through here. What the store hands over once the user is signed in is kept as described
/// at the top of this file, and the account's games are read straight away.
#[tauri::command]
pub(crate) async fn store_sign_in_window(
    app: AppHandle,
    state: State<'_, AppState>,
    platform: String,
) -> Result<WindowSignIn, String> {
    let store = supported(&platform, Method::Window)?;
    let db = Arc::clone(&state.db);
    let background = app.clone();
    tauri::async_runtime::spawn_blocking(move || sign_in_with_window(&background, &db, store))
        .await
        .map_err(|e| format!("{}: {e}", T::SignInFailed.s()))?
}

fn sign_in_with_window(app: &AppHandle, db: &SharedDb, store: &'static Store) -> Result<WindowSignIn, String> {
    let data_dir = resolve_app_data_dir(app)?;
    let accounts = AccountStore::new(&data_dir);
    let title = format!("Kanso · {}", T::SignInOn.s().replace("{store}", store.name));

    let outcome = signin_window::run(app, &data_dir, store.slug, &title, flow_of(store, true), true);
    // Nobody signed in: whatever the store's pages left in the window's profile goes
    if !matches!(outcome, Outcome::Captured(_) | Outcome::Busy) && accounts.session(store.platform) == Ok(None) {
        signin_window::remove_profile(app, &data_dir, store.slug);
    }
    let handed_over = match outcome {
        Outcome::Captured(handed_over) => handed_over,
        Outcome::Cancelled => {
            return Ok(WindowSignIn { signed_in: false, account: info_of(&accounts, store), note: None })
        }
        Outcome::Busy => return Err(T::SignInWindowBusy.s().to_string()),
        Outcome::TimedOut(pages) => return Err(format!("{} [{pages}]", T::SignInTimedOut.s())),
        Outcome::Unreachable => return Err(store_failure(&StoreError::Unreachable)),
        Outcome::SignInNeeded => return Err(T::SignInFailed.s().to_string()),
        Outcome::Failed(why) => return Err(format!("{}: {why}", T::SignInFailed.s())),
    };

    // Who signed in, what keeps the session, and the games of the account
    let (account_id, display_name, kept, games) = match store.platform {
        UBISOFT => {
            // The window's profile, with the cookies of Ubisoft's page, is not needed after
            // capture regardless of whether parsing succeeds or fails.
            signin_window::remove_profile(app, &data_dir, store.slug);
            let session = UbisoftSession::from_kept(&handed_over)
                .ok_or_else(|| format!("{}: no session", T::SignInFailed.s()))?;
            let games = ubisoft_api().library(&session).map(|library| ubisoft_games(app, db, store, library));
            (session.user_id.clone(), session.name.clone(), session.to_kept(), games)
        }
        EA => {
            // The token is used here and now, and kept nowhere: the session is the cookies
            // of EA's site in the window's profile
            let api = ea_api();
            let player = match api.player(&handed_over) {
                Ok(player) => player,
                Err(error @ (StoreError::Refused(_) | StoreError::Unreachable)) => {
                    if accounts.session(store.platform) == Ok(None) {
                        signin_window::remove_profile(app, &data_dir, store.slug);
                    }
                    return Err(store_failure(&error));
                }
                // The name is a courtesy: a sign-in does not fail for want of it
                Err(StoreError::Unexpected(_)) => Default::default(),
            };
            (player.id, player.name, SESSION_IN_WINDOW_PROFILE.to_string(), api.owned_games(&handed_over))
        }
        _ => {
            let games = battlenet_account::games_in(&handed_over)
                .ok_or_else(|| StoreError::Unexpected("library: the answer lists no games".into()));
            (String::new(), String::new(), SESSION_IN_WINDOW_PROFILE.to_string(), games)
        }
    };

    accounts.save(
        store.platform,
        &StoreAccount { account_id, display_name, refresh_token: kept, connected_at: now_timestamp_ms() },
    )?;
    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());

    let note = match games {
        Ok(games) => {
            if store.platform != UBISOFT {
                note_library(store, games.len());
            }
            add_to_library(db, games, &|added| {
                let _ = app.emit(GAMES_UPDATED_EVENT, added);
            });
            mark_read_now(store);
            None
        }
        Err(error) => Some(format!("{}: {error}", T::LibraryNotListed.s())),
    };
    Ok(WindowSignIn { signed_in: true, account: info_of(&accounts, store), note })
}

/// Signs out: the session is forgotten, and with it the browser profile of the store's
/// window. Games already in the library stay.
#[tauri::command]
pub(crate) fn store_sign_out(app: AppHandle, platform: String) -> Result<(), String> {
    let store = STORES
        .iter()
        .find(|store| store.platform == platform)
        .ok_or_else(|| T::StoreNotSupported.s().to_string())?;
    let data_dir = resolve_app_data_dir(&app)?;
    AccountStore::new(&data_dir).remove(store.platform)?;
    match store.method {
        Method::Window => {
            signin_window::close(&app, store.slug);
            signin_window::remove_profile(&app, &data_dir, store.slug);
            window_syncs().get_or_insert_with(HashMap::new).remove(store.slug);
        }
        Method::Browser => cancel_store_sign_in_browser(),
        Method::Code => {}
    }
    library_notes().get_or_insert_with(HashMap::new).remove(store.platform);
    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());
    Ok(())
}

/// At startup: deletes the browser profiles of sign-in windows nobody is signed in through
/// (a sign-out whose folder was still in use, a sign-in window closed halfway). On a thread of its
/// own: a Mac may first ask the user to unlock the keychain.
pub(crate) fn remove_unused_window_profiles(app: &AppHandle) {
    let Ok(data_dir) = resolve_app_data_dir(app) else {
        return;
    };
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("kanso-signin-profiles".to_string()).spawn(move || {
        if let Some(in_use) = window_profiles_in_use(&AccountStore::new(&data_dir)) {
            signin_window::remove_orphan_profiles(&app, &data_dir, &in_use);
        }
    });
    if let Err(err) = spawned {
        eprintln!("Kanso: the unused sign-in profiles stay: {err}");
    }
}

/// The browser profiles that hold somebody's session. `None` when it cannot be told, because the
/// key to the accounts is not at hand: a profile deleted then would sign its owner out.
fn window_profiles_in_use(accounts: &AccountStore) -> Option<Vec<String>> {
    // Ubisoft's session lives in `accounts.json`: its window keeps nothing
    let stores = || STORES.iter().filter(|store| store.method == Method::Window && store.platform != UBISOFT);
    // The user may take a while to unlock the keychain, and sign in somewhere meanwhile: who is
    // signed in is read once the key is there
    if stores().any(|store| accounts.session(store.platform).is_err()) {
        return None;
    }
    let in_use = stores().filter(|store| accounts.session(store.platform) != Ok(None));
    Some(in_use.map(|store| store.slug.to_string()).collect())
}

fn add_to_library(db: &SharedDb, games: Vec<OwnedGame>, on_added: &dyn Fn(&[DetectedGame])) {
    let added = merge_owned_games(db, games, now_timestamp_ms());
    if !added.is_empty() {
        on_added(&added);
    }
}

/// Brings in the games of every store account someone is signed in to; `on_added` gets each
/// group of games as it is stored. A session a store no longer accepts is dropped (the
/// interface then asks to sign in again); a store that cannot be reached is left for the
/// next time.
pub(crate) fn sync_store_accounts(app: &AppHandle, db: &SharedDb, on_added: &dyn Fn(&[DetectedGame])) {
    let Ok(data_dir) = resolve_app_data_dir(app) else {
        return;
    };
    let accounts = AccountStore::new(&data_dir);
    let notes_before = library_notes().clone();
    for store in offered_on(Os::HERE) {
        let Some(account) = accounts.load(store.platform) else {
            continue;
        };
        let connected_at = account.connected_at;
        let outcome = match store.platform {
            EPIC => sync_epic_account(&accounts, account, db, on_added),
            GOG => sync_gog_account(&accounts, account, db, on_added),
            XBOX => sync_xbox_account(&accounts, account, db, on_added),
            UBISOFT => sync_ubisoft_account(app, &accounts, account, db, on_added),
            _ => sync_window_account(app, &accounts, account, db, store, on_added),
        };
        match outcome {
            Ok(()) => {}
            Err(StoreError::Refused(_)) => {
                if matches!(
                    accounts.mark_session_refused_if_same_session(store.platform, connected_at),
                    Ok(true)
                ) {
                    let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());
                }
            }
            Err(StoreError::Unreachable) => {}
            Err(StoreError::Unexpected(detail)) => eprintln!("Kanso: {}: {detail}", store.name),
        }
    }
    if *library_notes() != notes_before {
        let _ = app.emit(ACCOUNTS_CHANGED_EVENT, ());
    }
}

/// Epic: renews the session, reads the account's library and asks the catalog about what the
/// library does not know, a few items at a time.
fn sync_epic_account(
    accounts: &AccountStore,
    account: StoreAccount,
    db: &SharedDb,
    on_added: &dyn Fn(&[DetectedGame]),
) -> Result<(), StoreError> {
    let api = EpicApi::new();
    let session = api.refresh(&account.refresh_token)?;
    // Renewing spent the old token: the new one has to be kept before anything else
    let renewed = StoreAccount {
        account_id: session.account_id.clone(),
        display_name: if session.display_name.is_empty() {
            account.display_name.clone()
        } else {
            session.display_name.clone()
        },
        refresh_token: session.refresh_token.clone(),
        connected_at: account.connected_at,
    };
    if !matches!(accounts.save_if_same_session(EPIC, account.connected_at, &renewed), Ok(true)) {
        return Ok(());
    }

    let assets = api.library(&session)?;
    loop {
        if !accounts
            .load(EPIC)
            .is_some_and(|a| a.connected_at == account.connected_at)
        {
            return Ok(());
        }
        let step = kanso_core::owned::sync_epic_library_step(
            db,
            &api,
            &session,
            &assets,
            CATALOG_PAUSE,
            now_timestamp_ms(),
        )?;
        if !step.added.is_empty() {
            on_added(&step.added);
        }
        if step.remaining == 0 {
            if !accounts
                .load(EPIC)
                .is_some_and(|a| a.connected_at == account.connected_at)
            {
                return Ok(());
            }
            if let Some(store) = STORES.iter().find(|store| store.platform == EPIC) {
                let epic_games = crate::lock_db(db)
                    .load_games()
                    .unwrap_or_default()
                    .iter()
                    .filter(|game| game.platform.as_str() == EPIC)
                    .count();
                note_library(store, epic_games);
            }
            return Ok(());
        }
        std::thread::sleep(CATALOG_PAUSE);
    }
}

/// GOG: renews the session and reads the account's library, which names every game.
fn sync_gog_account(
    accounts: &AccountStore,
    account: StoreAccount,
    db: &SharedDb,
    on_added: &dyn Fn(&[DetectedGame]),
) -> Result<(), StoreError> {
    let api = GogApi::new();
    let connected_at = account.connected_at;
    let session = api.refresh(&account.refresh_token)?;
    let renewed = StoreAccount { refresh_token: session.refresh_token.clone(), ..account };
    if !matches!(accounts.save_if_same_session(GOG, connected_at, &renewed), Ok(true)) {
        return Ok(());
    }

    let games = api.library(&session)?;
    if !accounts.load(GOG).is_some_and(|a| a.connected_at == connected_at) {
        return Ok(());
    }
    if let Some(store) = STORES.iter().find(|store| store.platform == GOG) {
        note_library(store, games.len());
    }
    add_to_library(db, games, on_added);
    Ok(())
}

/// Xbox: renews the Microsoft session, signs it in to Xbox Live and reads the PC games the
/// account has played.
fn sync_xbox_account(
    accounts: &AccountStore,
    account: StoreAccount,
    db: &SharedDb,
    on_added: &dyn Fn(&[DetectedGame]),
) -> Result<(), StoreError> {
    let api = xbox_api();
    let connected_at = account.connected_at;
    let session = api.refresh(&account.refresh_token)?;
    // Renewing may replace the token: the new one has to be kept before anything else
    let renewed = StoreAccount { refresh_token: session.refresh_token.clone(), ..account };
    if !matches!(accounts.save_if_same_session(XBOX, connected_at, &renewed), Ok(true)) {
        return Ok(());
    }

    let games = api.library(&api.identity(&session)?)?;
    if !accounts.load(XBOX).is_some_and(|a| a.connected_at == connected_at) {
        return Ok(());
    }
    if let Some(store) = STORES.iter().find(|store| store.platform == XBOX) {
        note_library(store, games.len());
    }
    add_to_library(db, games, on_added);
    Ok(())
}

/// Ubisoft: renews the session with the ticket Ubisoft issued for that (when the user chose
/// to be remembered on Ubisoft's page) and reads the account's library. No window is opened.
fn sync_ubisoft_account(
    app: &AppHandle,
    accounts: &AccountStore,
    account: StoreAccount,
    db: &SharedDb,
    on_added: &dyn Fn(&[DetectedGame]),
) -> Result<(), StoreError> {
    let kept = UbisoftSession::from_kept(&account.refresh_token)
        .ok_or_else(|| StoreError::Refused("the saved session cannot be read".into()))?;
    let api = ubisoft_api();
    let connected_at = account.connected_at;
    let session = if kept.renewable() {
        let session = api.renew(&kept)?;
        // Renewing replaced the ticket: the new one has to be kept before anything else
        let renewed = StoreAccount { refresh_token: session.to_kept(), ..account };
        if !matches!(accounts.save_if_same_session(UBISOFT, connected_at, &renewed), Ok(true)) {
            return Ok(());
        }
        session
    } else {
        // Not remembered: the session lasts a few hours, then Ubisoft refuses it
        kept
    };

    let library = api.library(&session)?;
    if !accounts.load(UBISOFT).is_some_and(|a| a.connected_at == connected_at) {
        return Ok(());
    }
    if let Some(store) = STORES.iter().find(|store| store.platform == UBISOFT) {
        add_to_library(db, ubisoft_games(app, db, store, library), on_added);
    }
    Ok(())
}

/// EA and Battle.net: the session is the cookies in the store's window profile, so the
/// library is read through that window, opened unseen. If the store shows its sign-in form
/// instead, the session is gone and the user has to sign in again.
fn sync_window_account(
    app: &AppHandle,
    accounts: &AccountStore,
    account: StoreAccount,
    db: &SharedDb,
    store: &'static Store,
    on_added: &dyn Fn(&[DetectedGame]),
) -> Result<(), StoreError> {
    if read_recently(store) {
        return Ok(());
    }
    let connected_at = account.connected_at;
    let Ok(data_dir) = resolve_app_data_dir(app) else {
        return Ok(());
    };
    let handed_over = match signin_window::run(app, &data_dir, store.slug, store.name, flow_of(store, false), false) {
        Outcome::Captured(handed_over) => handed_over,
        Outcome::SignInNeeded => return Err(StoreError::Refused("the store asks to sign in again".into())),
        // The user is signing in right now, or closed the app
        Outcome::Busy | Outcome::Cancelled => return Ok(()),
        Outcome::Unreachable => return Err(StoreError::Unreachable),
        Outcome::TimedOut(pages) => return Err(StoreError::Unexpected(format!("no answer in time [{pages}]"))),
        Outcome::Failed(why) => return Err(StoreError::Unexpected(why)),
    };
    let games = match store.platform {
        EA => ea_api().owned_games(&handed_over)?,
        _ => battlenet_account::games_in(&handed_over)
            .ok_or_else(|| StoreError::Unexpected("library: the answer lists no games".into()))?,
    };
    if !accounts
        .load(store.platform)
        .is_some_and(|a| a.connected_at == connected_at)
    {
        return Ok(());
    }
    note_library(store, games.len());
    add_to_library(db, games, on_added);
    mark_read_now(store);
    Ok(())
}

/// Debug builds only: signs in to the three window stores, reads their libraries again
/// through the unseen windows and signs out, printing each outcome. With
/// `KANSO_SIGNIN_TEST_SITES` naming stand-ins for the stores, this exercises the sign-in
/// windows end to end without an account. Never compiled into the distributed program.
#[cfg(debug_assertions)]
pub(crate) fn run_self_test_if_asked(app: &AppHandle, db: &SharedDb) {
    if std::env::var("KANSO_SIGNIN_SELFTEST").is_err() {
        return;
    }
    let (app, db) = (app.clone(), Arc::clone(db));
    std::thread::spawn(move || {
        let Ok(data_dir) = resolve_app_data_dir(&app) else {
            return;
        };
        let count = |platform: &str| {
            crate::lock_db(&db)
                .load_games()
                .unwrap_or_default()
                .iter()
                .filter(|game| game.platform.as_str() == platform)
                .count()
        };
        std::thread::sleep(Duration::from_secs(2));
        let stores = || offered_on(Os::HERE).filter(|store| store.method == Method::Window);
        for store in stores() {
            let outcome = sign_in_with_window(&app, &db, store);
            let profile = signin_window::profile_dir(&data_dir, store.slug);
            eprintln!("selftest sign-in {}: {outcome:?} games={} profile={}", store.slug, count(store.platform), profile.exists());
        }
        *window_syncs() = None;
        sync_store_accounts(&app, &db, &|added| eprintln!("selftest sync added {}", added.len()));
        let accounts = AccountStore::new(&data_dir);
        for store in stores() {
            eprintln!("selftest after sync {}: {:?} games={}", store.slug, info_of(&accounts, store), count(store.platform));
            let signed_out = store_sign_out(app.clone(), store.platform.to_string());
            std::thread::sleep(Duration::from_secs(3));
            let profile = signin_window::profile_dir(&data_dir, store.slug);
            eprintln!("selftest sign-out {}: {signed_out:?} account={} profile={}", store.slug, accounts.load(store.platform).is_some(), profile.exists());
        }
        eprintln!("selftest done");
        app.exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanso_core::config::SCANNABLE_PLATFORMS;

    fn offered(os: Os) -> Vec<&'static str> {
        offered_on(os).map(|store| store.platform).collect()
    }

    #[test]
    fn windows_offers_the_accounts_of_every_store() {
        assert_eq!(offered(Os::Windows), ["epic", "gog", "ubisoft", "ea", "Battle.net", "xbox"]);
        assert_eq!(offered(Os::Other), offered(Os::Windows));
    }

    #[test]
    fn a_mac_offers_the_accounts_of_the_stores_it_has_a_client_for() {
        assert_eq!(offered(Os::MacOs), ["epic", "gog", "ea", "Battle.net"]);
    }

    /// What is offered is decided by the scanner of the same name: one spelt otherwise would
    /// always be offered.
    #[test]
    fn every_store_with_accounts_is_a_scanner_too() {
        for store in STORES {
            assert!(SCANNABLE_PLATFORMS.contains(&store.platform), "{}", store.platform);
        }
    }

    #[test]
    fn a_session_whose_key_is_not_at_hand_is_connected_and_says_why_it_waits() {
        let store = STORES.iter().find(|store| store.platform == EA).unwrap();
        let summary = |is_locked, needs_sign_in| AccountSummary {
            platform: EA.to_string(),
            display_name: "Player One".to_string(),
            connected_at: 1,
            needs_sign_in,
            is_locked,
        };
        let locked = info_of_from(&[summary(true, false)], store);
        assert!(locked.connected && !locked.needs_sign_in);
        assert!(T::KeychainLocked.all_on(Os::HERE).contains(&locked.library.unwrap().as_str()));

        let refused = info_of_from(&[summary(false, true)], store);
        assert!(refused.connected && refused.needs_sign_in && refused.library.is_none());
    }

    /// Nobody is signed in, so that no key is needed: the tests of this program would ask the
    /// keychain of whoever runs them.
    #[test]
    fn with_nobody_signed_in_no_profile_is_in_use() {
        let dir = std::env::temp_dir().join(format!("kanso-no-accounts-{}", std::process::id()));
        let accounts = AccountStore::new(&dir);
        assert_eq!(window_profiles_in_use(&accounts), Some(Vec::new()));
        assert!(accounts.summaries().is_empty());
    }
}
