//! Play time measured by Kanso itself, for the stores whose clients do not expose it.
//!
//! While Kanso is open (the tray counts), it periodically lists the running processes and
//! recognises library games by the folder their executables run from. Time is credited poll by
//! poll, so a PC left asleep with a game open does not add hours. Steam games are left to
//! Steam, whose own counter Kanso reads; what that counter gains between two scans is logged
//! as a session too, so the statistics have a history for every store.

use crate::models::{DetectedGame, GamePlatform, PlaySession};
use crate::platform::Os;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Mutex;

/// Seconds between two looks at the running processes.
pub const POLL_INTERVAL_SECS: u64 = 15;
/// Most time a single poll may credit: a longer gap means the PC was asleep or Kanso stalled.
const MAX_CREDIT_SECS: u64 = POLL_INTERVAL_SECS * 3;
/// Polls a game may go unseen before its session is closed (a restart, a launcher handing over
/// to the real executable).
const MISSED_POLLS_TO_END: u8 = 2;

/// [`PlaySession::source`] of a session measured by Kanso.
pub const SOURCE_KANSO: &str = "kanso";
/// [`PlaySession::source`] of time taken from Steam's own counter.
pub const SOURCE_STEAM: &str = "steam";

/// Form of a path used for comparisons: forward slashes, no trailing slash, and lower case on
/// Windows and on a Mac, where the letter case of a path does not matter.
pub fn path_key(path: &str) -> String {
    path_key_on(Os::HERE, path)
}

fn path_key_on(os: Os, path: &str) -> String {
    let unified = path.trim().replace('\\', "/");
    let has_leading = unified.starts_with('/');
    let mut collapsed = String::with_capacity(unified.len());
    if has_leading {
        collapsed.push('/');
    }
    let mut first = true;
    for part in unified.split('/').filter(|s| !s.is_empty()) {
        if !first {
            collapsed.push('/');
        }
        collapsed.push_str(part);
        first = false;
    }
    match os {
        Os::Windows | Os::MacOs => collapsed.to_lowercase(),
        Os::Other => collapsed,
    }
}

/// [`path_key`] of where `path` really is, once the links in it are followed. A Mac tells the
/// program of a process that way, however it was started; Windows tells it as it was started, and
/// there the path is left alone.
pub fn real_path_key(path: &str) -> String {
    if Os::HERE.is_mac() {
        path_key(&real_path(path))
    } else {
        path_key(path)
    }
}

/// The paths already followed, so that the disk is asked once for each and not at every look at
/// the running processes.
static REAL_PATHS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

/// Where `path` really is. One that is not there now is given back as it is, and asked again.
fn real_path(path: &str) -> String {
    let mut known = REAL_PATHS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(real) = known.get(path) {
        return real.clone();
    }
    let Ok(real) = std::fs::canonicalize(path) else {
        return path.to_string();
    };
    let real = real.to_string_lossy().into_owned();
    known.insert(path.to_string(), real.clone());
    real
}

/// Has the paths of the games followed again: a scan may find that they lead elsewhere now.
pub(crate) fn forget_real_paths() {
    REAL_PATHS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
}

/// `true` for a folder that can never identify a single game: a filesystem root (`/`, `C:`), and
/// on a Mac the folders everybody's apps and files are in.
fn is_root_key(os: Os, key: &str) -> bool {
    key.is_empty()
        || key == "/"
        || (key.len() == 2 && key.ends_with(':'))
        || (os.is_mac() && is_shared_mac_folder(key))
}

/// Whether the folder with this [`path_key`] is one that a Mac shares among apps: where apps are
/// installed, a home folder, a whole disk, where Homebrew and the like put the programs of all.
fn is_shared_mac_folder(key: &str) -> bool {
    let parts: Vec<&str> = key.trim_start_matches('/').split('/').collect();
    matches!(
        parts.as_slice(),
        ["applications" | "users" | "volumes"]
            | ["applications", "utilities"]
            | ["users" | "volumes", _]
            | ["users", _, "applications" | "desktop" | "documents" | "downloads" | ".local"]
            | ["usr" | "opt"]
            | ["usr", _]
            | ["opt", "homebrew" | "local"]
    )
}

/// Whether the folder at `path` holds more than one game's files wherever it is found, so that it
/// must not be written down as the folder of one.
pub(crate) fn is_shared_folder(os: Os, path: &str) -> bool {
    is_root_key(os, &path_key_on(os, path))
}

/// The app a [`path_key`] leads to or into: `hades.app` for `/games/hades.app/contents/macos/hades`.
fn app_name(key: &str) -> Option<&str> {
    key.split('/').find(|part| part.ends_with(".app"))
}

/// The name of the app a process runs from when macOS runs a copy of it. An app that was
/// downloaded and never moved is started from a folder made for the occasion,
/// `.../AppTranslocation/<number>/d/Hades.app`, and there is no asking where it really is.
fn translocated_app(key: &str) -> Option<&str> {
    let (_, copy) = key.split_once("/apptranslocation/")?;
    app_name(copy)
}

#[derive(Debug, Clone)]
struct Candidate {
    id: String,
    /// Folder whose executables all belong to the game; `None` when the folder is shared.
    dir: Option<String>,
    exe: Option<String>,
    profile_exes: Vec<String>,
}

impl Candidate {
    /// Whether `exe` is the game's own program, or one of its launch profiles'. On a Mac that can
    /// be an app, a folder: any program inside it is the game's.
    fn runs(&self, exe: &str) -> bool {
        self.exe.iter().chain(&self.profile_exes).any(|own| {
            exe == own || (own.ends_with(".app") && is_inside(exe, own))
        })
    }

    fn is_app(&self, name: &str) -> bool {
        self.exe.iter().chain(&self.profile_exes).chain(&self.dir).any(|own| app_name(own) == Some(name))
    }
}

fn is_inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// Recognises which library games a list of running executables belongs to.
#[derive(Debug, Clone)]
pub struct ProcessMatcher {
    os: Os,
    candidates: Vec<Candidate>,
}

impl ProcessMatcher {
    /// Every installed game except Steam's is a candidate. A game is recognised by any executable inside
    /// its install folder, or only by its own executable (or one of its launch profiles' executables)
    /// when that folder is a filesystem root or also contains other games.
    pub fn new(games: &[DetectedGame]) -> Self {
        Self::of(games, |game| game.platform != GamePlatform::Steam)
    }

    /// Like [`Self::new`], with Steam's games too: for telling whether a game is open, not for
    /// measuring how long, which Steam does by itself for its own.
    pub fn with_steam(games: &[DetectedGame]) -> Self {
        Self::of(games, |_| true)
    }

    /// Whether the game `id` can be told apart from the others by the processes it runs.
    pub fn knows(&self, id: &str) -> bool {
        self.candidates.iter().any(|candidate| candidate.id == id)
    }

    fn of(games: &[DetectedGame], wanted: impl Fn(&DetectedGame) -> bool) -> Self {
        Self::of_on(Os::HERE, games, wanted, real_path_key)
    }

    /// [`Self::of`] on `os`, where `key` gives the form in which paths are compared.
    fn of_on(
        os: Os,
        games: &[DetectedGame],
        wanted: impl Fn(&DetectedGame) -> bool,
        key: impl Fn(&str) -> String,
    ) -> Self {
        let mut candidates: Vec<Candidate> = games
            .iter()
            .filter(|game| game.platform != GamePlatform::Emulator && game.is_installed && wanted(game))
            .map(|game| {
                let primary_exe = game
                    .executable_path
                    .as_deref()
                    .map(&key)
                    .filter(|exe| !exe.is_empty());
                let mut profile_exes = Vec::new();
                for profile in &game.launch_profiles {
                    if let Some(key) = profile
                        .executable_path
                        .as_deref()
                        .map(&key)
                        .filter(|k| !k.is_empty())
                    {
                        if primary_exe.as_deref() != Some(key.as_str())
                            && !profile_exes.contains(&key)
                        {
                            profile_exes.push(key);
                        }
                    }
                }
                Candidate {
                    id: game.id.clone(),
                    dir: Some(key(&game.install_dir)).filter(|dir| !is_root_key(os, dir)),
                    exe: primary_exe,
                    profile_exes,
                }
            })
            .collect();

        let dirs: Vec<String> = candidates.iter().filter_map(|c| c.dir.clone()).collect();
        for candidate in &mut candidates {
            let shared = candidate.dir.as_deref().is_some_and(|dir| {
                let prefix = format!("{dir}/");
                dirs.iter().any(|other| other.starts_with(&prefix))
                    || dirs.iter().filter(|other| other.as_str() == dir).count() > 1
            });
            if shared {
                candidate.dir = None;
            }
        }
        candidates.retain(|c| c.dir.is_some() || c.exe.is_some() || !c.profile_exes.is_empty());
        Self { os, candidates }
    }

    pub fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    /// Ids of the games that own at least one of `executables` (full paths).
    pub fn running_games<I, S>(&self, executables: I) -> BTreeSet<String>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut running = BTreeSet::new();
        if self.candidates.is_empty() {
            return running;
        }
        for executable in executables {
            let exe = path_key_on(self.os, executable.as_ref());
            if let Some(app) = translocated_app(&exe).filter(|_| self.os.is_mac()) {
                // All that is left of where it was is its name: enough when one game has it
                let mut same_name = self.candidates.iter().filter(|c| c.is_app(app));
                if let (Some(only), None) = (same_name.next(), same_name.next()) {
                    running.insert(only.id.clone());
                }
                continue;
            }
            let owner = self
                .candidates
                .iter()
                .filter(|c| c.runs(&exe) || c.dir.as_deref().is_some_and(|dir| is_inside(&exe, dir)))
                // Exact exe matches beat shared/fallback matches; otherwise the most specific folder wins
                .max_by_key(|c| (c.runs(&exe), c.dir.as_deref().map_or(0, str::len)));
            if let Some(owner) = owner {
                running.insert(owner.id.clone());
            }
        }
        running
    }
}

/// What changed for a game between two polls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackerEvent {
    /// The game was seen running for the first time.
    Started { game_id: String },
    /// The session crossed one or more whole minutes: add them to the game's total.
    Progress {
        game_id: String,
        started_at: u64,
        session_seconds: u64,
        add_minutes: u32,
    },
    /// The game is no longer running. `add_minutes` rounds the session to the nearest minute.
    Ended {
        game_id: String,
        started_at: u64,
        session_seconds: u64,
        add_minutes: u32,
    },
}

#[derive(Debug, Clone)]
struct OpenSession {
    started_at: u64,
    seconds: u64,
    credited_minutes: u64,
    missed_polls: u8,
}

/// Turns "these games are running now" observations into play time.
#[derive(Debug, Clone, Default)]
pub struct SessionTracker {
    sessions: HashMap<String, OpenSession>,
    last_poll_ms: Option<u64>,
}

impl SessionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Games with a session in progress, sorted.
    pub fn running(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.sessions.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// Records that exactly `running` are running at `now_ms` and returns what follows from it.
    pub fn observe(&mut self, now_ms: u64, running: &BTreeSet<String>) -> Vec<TrackerEvent> {
        let elapsed = self
            .last_poll_ms
            .map(|last| now_ms.saturating_sub(last) / 1000)
            .unwrap_or(0)
            .min(MAX_CREDIT_SECS);
        self.last_poll_ms = Some(now_ms);
        let mut events = Vec::new();

        for game_id in running {
            match self.sessions.get_mut(game_id) {
                Some(session) => {
                    session.seconds += elapsed;
                    session.missed_polls = 0;
                    let minutes = session.seconds / 60;
                    if minutes > session.credited_minutes {
                        events.push(TrackerEvent::Progress {
                            game_id: game_id.clone(),
                            started_at: session.started_at,
                            session_seconds: session.seconds,
                            add_minutes: minutes_delta(minutes, session.credited_minutes),
                        });
                        session.credited_minutes = minutes;
                    }
                }
                None => {
                    self.sessions.insert(
                        game_id.clone(),
                        OpenSession {
                            started_at: now_ms,
                            seconds: 0,
                            credited_minutes: 0,
                            missed_polls: 0,
                        },
                    );
                    events.push(TrackerEvent::Started {
                        game_id: game_id.clone(),
                    });
                }
            }
        }

        let mut ended: Vec<String> = Vec::new();
        for (game_id, session) in &mut self.sessions {
            if running.contains(game_id) {
                continue;
            }
            session.missed_polls += 1;
            if session.missed_polls >= MISSED_POLLS_TO_END {
                ended.push(game_id.clone());
            }
        }
        ended.sort();
        for game_id in ended {
            if let Some(session) = self.sessions.remove(&game_id) {
                events.push(end_event(game_id, &session));
            }
        }
        events
    }

    /// Closes every open session (Kanso is quitting, or tracking was switched off).
    pub fn finish_all(&mut self) -> Vec<TrackerEvent> {
        let mut ids: Vec<String> = self.sessions.keys().cloned().collect();
        ids.sort();
        self.last_poll_ms = None;
        ids.into_iter()
            .filter_map(|id| self.sessions.remove(&id).map(|session| end_event(id, &session)))
            .collect()
    }
}

fn minutes_delta(minutes: u64, credited: u64) -> u32 {
    u32::try_from(minutes.saturating_sub(credited)).unwrap_or(u32::MAX)
}

/// What a session of `seconds` adds to its game's total once it is over: the nearest minute.
fn whole_minutes(seconds: u64) -> u64 {
    seconds.saturating_add(30) / 60
}

/// The minutes Kanso measured of each game in `sessions`, counted as it adds them to the game's
/// total. Steam's sessions are left out: their total is Steam's own.
pub fn measured_minutes<'a>(sessions: impl IntoIterator<Item = &'a PlaySession>) -> HashMap<&'a str, u32> {
    let mut minutes: HashMap<&str, u32> = HashMap::new();
    for session in sessions.into_iter().filter(|session| session.source == SOURCE_KANSO) {
        let total = minutes.entry(session.game_id.as_str()).or_default();
        *total = total.saturating_add(u32::try_from(whole_minutes(session.seconds)).unwrap_or(u32::MAX));
    }
    minutes
}

fn end_event(game_id: String, session: &OpenSession) -> TrackerEvent {
    let rounded = whole_minutes(session.seconds);
    TrackerEvent::Ended {
        game_id,
        started_at: session.started_at,
        session_seconds: session.seconds,
        add_minutes: minutes_delta(rounded, session.credited_minutes),
    }
}

/// Sessions implied by Steam's own counters: for every Steam game whose playtime grew between
/// the library as stored (`before`) and a fresh scan (`after`), the difference becomes a
/// session ending when Steam says the game was last played. Games seen for the first time
/// contribute nothing: when their hours were played is unknown.
pub fn steam_sessions_between(
    before: &[DetectedGame],
    after: &[DetectedGame],
    now_ms: u64,
) -> Vec<PlaySession> {
    let steam_before: Vec<&DetectedGame> = before
        .iter()
        .filter(|game| game.platform == GamePlatform::Steam)
        .collect();
    let has_steam_stats = steam_before
        .iter()
        .any(|game| game.playtime_minutes.is_some());
    let known: HashMap<&str, u32> = steam_before
        .into_iter()
        .filter_map(|game| {
            let previous = game
                .playtime_minutes
                .or_else(|| has_steam_stats.then_some(0))?;
            Some((game.id.as_str(), previous))
        })
        .collect();

    after
        .iter()
        .filter(|game| game.platform == GamePlatform::Steam)
        .filter_map(|game| {
            let previous = *known.get(game.id.as_str())?;
            let gained = game.playtime_minutes?.checked_sub(previous).filter(|m| *m > 0)?;
            let seconds = u64::from(gained) * 60;
            let ended_at = game.last_played_at.filter(|at| *at <= now_ms).unwrap_or(now_ms);
            Some(PlaySession {
                game_id: game.id.clone(),
                started_at: ended_at.saturating_sub(seconds * 1000),
                seconds,
                source: SOURCE_STEAM.to_string(),
            })
        })
        .collect()
}

/// How long after its launch a game may still have no process: a store's client may first
/// update the game, or ask something.
const OPENING_LIMIT_MS: u64 = 10 * 60_000;

/// A game seen open for less than this may still be handing over: its executable starts the
/// client of its publisher and ends, and the client starts the game again.
const HAND_OVER_MS: u64 = 3 * 60_000;
/// How long such a game must be gone to count as closed.
const HAND_OVER_LIMIT_MS: u64 = 45_000;

/// What following a launched game says at one look at the running processes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowStep {
    /// Not open yet.
    Opening,
    /// Seen open for the first time.
    Opened,
    Playing,
    /// It was open and has closed.
    Closed,
    /// It never opened: nothing more to wait for.
    NeverOpened,
}

/// Follows one game from its launch until it closes, so that Kanso can come back to the front
/// then. A game that hands over from a launcher to its real executable is not taken as closed.
#[derive(Debug, Clone)]
pub struct GameFollower {
    launched_at: u64,
    /// When it was seen open for the first and for the last time.
    seen: Option<(u64, u64)>,
    missed_looks: u8,
}

impl GameFollower {
    pub fn new(launched_at: u64) -> Self {
        Self { launched_at, seen: None, missed_looks: 0 }
    }

    pub fn observe(&mut self, now_ms: u64, running: bool) -> FollowStep {
        if running {
            self.missed_looks = 0;
            let first = self.seen.map(|(first, _)| first);
            self.seen = Some((first.unwrap_or(now_ms), now_ms));
            return if first.is_some() { FollowStep::Playing } else { FollowStep::Opened };
        }
        let Some((first, last)) = self.seen else {
            let waited = now_ms.saturating_sub(self.launched_at);
            return if waited < OPENING_LIMIT_MS { FollowStep::Opening } else { FollowStep::NeverOpened };
        };
        self.missed_looks = self.missed_looks.saturating_add(1);
        let may_hand_over = last.saturating_sub(first) < HAND_OVER_MS;
        if self.missed_looks < MISSED_POLLS_TO_END
            || may_hand_over && now_ms.saturating_sub(last) < HAND_OVER_LIMIT_MS
        {
            FollowStep::Playing
        } else {
            FollowStep::Closed
        }
    }
}

/// A process that is running: its number and the full path of its executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningProcess {
    pub pid: u32,
    pub executable: String,
}

/// Lists the executables of the running processes. Kept alive between polls so that paths
/// already resolved are not asked for again.
///
/// On a Mac the system is asked directly: there `sysinfo` gives a program the path it was started
/// with, which may be relative, go through a link or be spelt in another letter case.
pub struct ProcessLister {
    #[cfg(not(target_os = "macos"))]
    system: Option<sysinfo::System>,
}

impl Default for ProcessLister {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessLister {
    pub fn new() -> Self {
        Self {
            #[cfg(not(target_os = "macos"))]
            system: sysinfo::System::new().ok(),
        }
    }

    /// Full paths of the executables of every process that can be inspected; processes of
    /// other users or of the system that refuse are simply left out.
    pub fn executables(&mut self) -> Vec<String> {
        self.processes().into_iter().map(|process| process.executable).collect()
    }

    /// The same processes, each with its number.
    #[cfg(target_os = "macos")]
    pub fn processes(&mut self) -> Vec<RunningProcess> {
        mac::pids()
            .into_iter()
            .filter_map(|pid| Some(RunningProcess { pid, executable: program_of(pid)? }))
            .collect()
    }

    /// The same processes, each with its number.
    #[cfg(not(target_os = "macos"))]
    pub fn processes(&mut self) -> Vec<RunningProcess> {
        let Some(system) = self.system.as_mut() else {
            return Vec::new();
        };
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::OnlyIfNotSet),
        );
        system
            .processes()
            .values()
            .filter_map(|process| {
                Some(RunningProcess {
                    pid: process.pid().as_u32(),
                    executable: process.exe()?.to_string_lossy().to_string(),
                })
            })
            .filter(|process| !process.executable.is_empty())
            .collect()
    }
}

/// The program process `pid` runs, where it really is on the disk. `None` when the process has
/// ended or cannot be looked at.
#[cfg(target_os = "macos")]
pub fn program_of(pid: u32) -> Option<String> {
    mac::program_of(i32::try_from(pid).ok()?)
}

#[cfg(target_os = "macos")]
mod mac {
    use std::os::unix::ffi::OsStringExt;

    /// The numbers of all the processes there are.
    pub(super) fn pids() -> Vec<u32> {
        // SAFETY: without a buffer the call only counts.
        let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        // A few more: others may start between the two calls
        let mut pids = vec![0 as libc::pid_t; usize::try_from(count).unwrap_or(0) + 64];
        let bytes = libc::c_int::try_from(std::mem::size_of_val(pids.as_slice())).unwrap_or(libc::c_int::MAX);
        // SAFETY: the buffer is valid for writing for `bytes` bytes for the whole call.
        let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        pids.truncate(usize::try_from(count).unwrap_or(0));
        pids.into_iter().filter_map(|pid| u32::try_from(pid).ok()).filter(|pid| *pid != 0).collect()
    }

    pub(super) fn program_of(pid: libc::pid_t) -> Option<String> {
        let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer is valid for writing for the length given for the whole call.
        let length = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
        path.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
        Some(std::ffi::OsString::from_vec(path).to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, platform: GamePlatform, dir: &str, exe: Option<&str>) -> DetectedGame {
        DetectedGame::new_detected(
            id.to_string(),
            id.to_string(),
            id.to_string(),
            platform,
            None,
            dir.to_string(),
            exe.map(ToString::to_string),
            None,
        )
    }

    fn running(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn games_are_recognised_by_any_executable_inside_their_folder() {
        let games = [
            game("epic:alan", GamePlatform::Epic, "/games/Alan Wake 2", None),
            game("gog:witcher", GamePlatform::Gog, "/games/The Witcher 3/", Some("/games/The Witcher 3/bin/x64/witcher3.exe")),
            game("steam:1", GamePlatform::Steam, "/steam/steamapps/common/Portal", None),
        ];
        let matcher = ProcessMatcher::new(&games);

        let found = matcher.running_games([
            "/games/Alan Wake 2/AlanWake2.exe",
            "/games/The Witcher 3/bin/x64/witcher3.exe",
            "/steam/steamapps/common/Portal/portal.exe",
            "/games/Alan Wake 2 Demo/demo.exe",
            "/usr/bin/bash",
        ]);
        assert_eq!(found, running(&["epic:alan", "gog:witcher"]), "Steam is left to Steam");

        // A launcher handing over to the real executable in a subfolder is still the same game
        assert_eq!(
            matcher.running_games(["/games/Alan Wake 2/Binaries/Win64/Game-Shipping.exe"]),
            running(&["epic:alan"])
        );
        assert!(matcher.running_games(Vec::<String>::new()).is_empty());
    }

    #[test]
    fn steam_games_are_recognised_only_when_asked_for() {
        let mut absent = game("steam:2", GamePlatform::Steam, "/steam/steamapps/common/Absent", None);
        absent.is_installed = false;
        let games = [
            game("steam:1", GamePlatform::Steam, "/steam/steamapps/common/Portal", None),
            game("epic:alan", GamePlatform::Epic, "/games/Alan Wake 2", None),
            game("emulator:wii", GamePlatform::Emulator, "/roms/wii", Some("/roms/wii/zelda.rvz")),
            game("plugin:none", GamePlatform::Plugin, "", None),
            absent,
        ];
        let matcher = ProcessMatcher::with_steam(&games);
        assert_eq!(
            matcher.running_games(["/steam/steamapps/common/Portal/portal.exe", "/steam/steam.exe"]),
            running(&["steam:1"]),
            "the game, not the client it was started from"
        );
        assert!(matcher.knows("steam:1") && matcher.knows("epic:alan"));
        for unknown in ["steam:2", "emulator:wii", "plugin:none", "nothing"] {
            assert!(!matcher.knows(unknown), "{unknown} has no process of its own to look for");
        }
        assert!(!ProcessMatcher::new(&games).knows("steam:1"));
    }

    /// A matcher by the rules of `os`, for games that are not on this disk.
    fn matcher_on(os: Os, games: &[DetectedGame]) -> ProcessMatcher {
        ProcessMatcher::of_on(os, games, |_| true, |path| path_key_on(os, path))
    }

    #[test]
    fn a_mac_app_is_recognised_by_any_program_inside_it() {
        let app = "/Applications/Hades.app";
        let mut witcher = game("gog:witcher", GamePlatform::Gog, "/Games/Witcher", Some("/Games/Witcher/Launcher.app"));
        witcher.launch_profiles = vec![crate::models::LaunchProfile {
            id: "mods".into(),
            executable_path: Some("/Games/Mods/Loader.app".into()),
            ..Default::default()
        }];
        let matcher = matcher_on(Os::MacOs, &[game("standalone:hades", GamePlatform::Standalone, app, Some(app)), witcher]);

        for process in [
            "/Applications/Hades.app/Contents/MacOS/Hades",
            "/applications/HADES.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper",
        ] {
            assert_eq!(matcher.running_games([process]), running(&["standalone:hades"]), "{process}");
        }
        assert_eq!(matcher.running_games(["/Games/Mods/Loader.app/Contents/MacOS/Loader"]), running(&["gog:witcher"]));
        assert!(matcher.running_games(["/Applications/Hades II.app/Contents/MacOS/Hades II"]).is_empty());
        assert!(matcher.running_games(["/Applications/Hades.app.old/Contents/MacOS/Hades"]).is_empty());
    }

    #[test]
    fn the_folders_a_mac_shares_never_stand_for_one_game() {
        let shared = [
            "/", "/Applications", "/Applications/Utilities/", "/Users/ada", "/Users/ada/Applications",
            "/Users/ada/Downloads", "/Users/Shared", "/Volumes/Games", "/usr/local", "/opt/homebrew", "/Users/ada/.local",
        ];
        for dir in shared {
            let games = [game("standalone:x", GamePlatform::Standalone, dir, None)];
            let process = format!("{}/Safari.app/Contents/MacOS/Safari", dir.trim_end_matches('/'));
            assert!(matcher_on(Os::MacOs, &games).is_empty(), "{dir}");
            assert!(matcher_on(Os::MacOs, &games).running_games([process]).is_empty(), "{dir}");
        }
        for dir in ["/Applications/Celeste", "/Users/ada/Games", "/Users/Shared/Epic Games/Alba", "/Volumes/Games/Alba", "/opt/alba"] {
            assert!(!matcher_on(Os::MacOs, &[game("epic:x", GamePlatform::Epic, dir, None)]).is_empty(), "{dir}");
        }
        // They are nothing special elsewhere
        assert!(!is_root_key(Os::Other, "/applications") && !is_root_key(Os::Windows, "/users/ada"));
        assert!(is_root_key(Os::Windows, "c:"));
    }

    #[test]
    fn an_app_that_macos_runs_from_a_copy_is_recognised_by_its_name_when_one_game_has_it() {
        let app = |id: &str, path: &str| game(id, GamePlatform::Standalone, path, Some(path));
        let copy = "/private/var/folders/x/T/AppTranslocation/0F3C-11/d/Hades.app/Contents/MacOS/Hades";
        let hades = app("standalone:hades", "/Users/ada/Downloads/Hades.app");
        let celeste = app("standalone:celeste", "/Users/ada/Downloads/Celeste.app");

        let games = [hades.clone(), celeste.clone()];
        assert_eq!(matcher_on(Os::MacOs, &games).running_games([copy]), running(&["standalone:hades"]));
        // Two of them: which one runs cannot be told, and no time is counted for the wrong one
        let games = [hades, celeste, app("standalone:hades-2", "/Volumes/Games/Hades.app")];
        assert!(matcher_on(Os::MacOs, &games).running_games([copy]).is_empty());
    }

    #[test]
    fn letter_case_counts_only_where_the_system_says_so() {
        let games = [game("epic:alan", GamePlatform::Epic, "/Games/Alan Wake", None)];
        let process = ["/games/ALAN WAKE/alan"];
        assert_eq!(matcher_on(Os::Windows, &games).running_games(process), running(&["epic:alan"]));
        assert_eq!(matcher_on(Os::MacOs, &games).running_games(process), running(&["epic:alan"]));
        assert!(matcher_on(Os::Other, &games).running_games(process).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_game_reached_through_a_link_is_recognised_where_it_really_is() {
        let disk = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(disk.path()).unwrap();
        std::fs::create_dir_all(real.join("Alba")).unwrap();
        std::os::unix::fs::symlink(real.join("Alba"), real.join("Link")).unwrap();
        let link = real.join("Link").to_string_lossy().into_owned();
        let matcher = ProcessMatcher::new(&[game("epic:alba", GamePlatform::Epic, &link, None)]);
        assert_eq!(matcher.running_games([real.join("Alba/alba").to_string_lossy()]), running(&["epic:alba"]));
    }

    #[test]
    fn a_launched_game_is_followed_until_it_closes() {
        let mut follower = GameFollower::new(1_000);
        assert_eq!(follower.observe(4_000, false), FollowStep::Opening);
        assert_eq!(follower.observe(7_000, true), FollowStep::Opened);
        assert_eq!(follower.observe(10_000, true), FollowStep::Playing);
        // Its executable starts the publisher's client and ends: the game comes 30 seconds later
        for now in (13_000..40_000).step_by(3_000) {
            assert_eq!(follower.observe(now, false), FollowStep::Playing, "{now}");
        }
        let later = 40_000 + HAND_OVER_MS;
        assert_eq!(follower.observe(40_000, true), FollowStep::Playing);
        assert_eq!(follower.observe(later, true), FollowStep::Playing);
        // Played for a while, two looks without it are enough
        assert_eq!(follower.observe(later + 3_000, false), FollowStep::Playing);
        assert_eq!(follower.observe(later + 6_000, false), FollowStep::Closed);

        // Open for a moment and not coming back
        let mut brief = GameFollower::new(1_000);
        assert_eq!(brief.observe(4_000, true), FollowStep::Opened);
        assert_eq!(brief.observe(7_000, false), FollowStep::Playing);
        assert_eq!(brief.observe(4_000 + HAND_OVER_LIMIT_MS - 1, false), FollowStep::Playing);
        assert_eq!(brief.observe(4_000 + HAND_OVER_LIMIT_MS, false), FollowStep::Closed);

        // A client that updates the game first is waited for, not forever
        let mut never = GameFollower::new(1_000);
        assert_eq!(never.observe(1_000 + OPENING_LIMIT_MS - 1, false), FollowStep::Opening);
        assert_eq!(never.observe(1_000 + OPENING_LIMIT_MS, false), FollowStep::NeverOpened);
        // A clock set back while waiting is no reason to give up
        assert_eq!(GameFollower::new(9_000).observe(1_000, false), FollowStep::Opening);
    }

    #[test]
    fn a_folder_shared_by_several_games_only_matches_exact_executables() {
        let games = [
            // An executable dropped straight into the folder that also holds other games
            game("standalone:loose", GamePlatform::Standalone, "/games", Some("/games/loose.exe")),
            game("standalone:inner", GamePlatform::Standalone, "/games/Inner", Some("/games/Inner/inner.exe")),
            // A filesystem root can never identify a game
            game("standalone:root", GamePlatform::Standalone, "/", Some("/rootgame")),
            game("standalone:nothing", GamePlatform::Standalone, "/", None),
        ];
        let matcher = ProcessMatcher::new(&games);

        assert_eq!(matcher.running_games(["/games/Inner/helper.exe"]), running(&["standalone:inner"]));
        assert_eq!(matcher.running_games(["/games/loose.exe"]), running(&["standalone:loose"]));
        assert!(matcher.running_games(["/games/other.exe", "/usr/bin/env"]).is_empty());
        assert_eq!(matcher.running_games(["/rootgame"]), running(&["standalone:root"]));
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_match_whatever_their_case_and_slashes() {
        let games = [game("epic:a", GamePlatform::Epic, r"D:\Games\Alan Wake 2\", None)];
        let matcher = ProcessMatcher::new(&games);
        assert_eq!(
            matcher.running_games([r"d:\games\ALAN WAKE 2\AlanWake2.exe"]),
            running(&["epic:a"])
        );
        assert!(ProcessMatcher::new(&[game("epic:r", GamePlatform::Epic, r"D:\", None)]).is_empty());
    }

    #[test]
    fn time_is_credited_poll_by_poll_in_whole_minutes() {
        let mut tracker = SessionTracker::new();
        let ids = running(&["epic:a"]);
        let mut now = 1_000_000;

        assert_eq!(
            tracker.observe(now, &ids),
            [TrackerEvent::Started { game_id: "epic:a".into() }]
        );
        assert_eq!(tracker.running(), ["epic:a"]);

        // Three more polls: 45 s, nothing to credit yet
        for _ in 0..3 {
            now += 15_000;
            assert!(tracker.observe(now, &ids).is_empty());
        }
        now += 15_000;
        assert_eq!(
            tracker.observe(now, &ids),
            [TrackerEvent::Progress {
                game_id: "epic:a".into(),
                started_at: 1_000_000,
                session_seconds: 60,
                add_minutes: 1,
            }]
        );

        // Two polls without the game close the session; the 40 s played since round up
        now += 15_000;
        tracker.observe(now, &ids);
        now += 15_000;
        tracker.observe(now, &ids);
        now += 10_000;
        tracker.observe(now, &ids);
        now += 15_000;
        assert!(tracker.observe(now, &running(&[])).is_empty(), "one missed poll is tolerated");
        now += 15_000;
        assert_eq!(
            tracker.observe(now, &running(&[])),
            [TrackerEvent::Ended {
                game_id: "epic:a".into(),
                started_at: 1_000_000,
                session_seconds: 100,
                add_minutes: 1,
            }]
        );
        assert!(tracker.running().is_empty());
    }

    #[test]
    fn the_minutes_of_the_sessions_are_those_added_to_the_total() {
        let mut tracker = SessionTracker::new();
        let hades = running(&["epic:hades"]);
        let (mut total, mut sessions, mut now) = (0, Vec::new(), 1_700_000_000_000);
        // Sessions that end before and after the half minute, and one too short to be kept
        for polls in [5, 7, 13, 1] {
            let mut events = Vec::new();
            for _ in 0..=polls {
                events.extend(tracker.observe(now, &hades));
                now += POLL_INTERVAL_SECS * 1000;
            }
            events.extend(tracker.finish_all());
            for event in events {
                if let TrackerEvent::Progress { add_minutes, .. } = event {
                    total += add_minutes;
                } else if let TrackerEvent::Ended { game_id, started_at, session_seconds, add_minutes } = event {
                    total += add_minutes;
                    let source = SOURCE_KANSO.to_string();
                    sessions.push(PlaySession { game_id, started_at, seconds: session_seconds, source });
                }
            }
        }
        assert_eq!((total, sessions.len()), (6, 4));
        let of_steam = PlaySession { source: SOURCE_STEAM.to_string(), ..sessions[0].clone() };
        sessions.push(of_steam);
        assert_eq!(measured_minutes(&sessions), HashMap::from([("epic:hades", 6)]));
    }

    #[test]
    fn a_sleeping_pc_does_not_add_hours_and_a_brief_absence_keeps_the_session() {
        let mut tracker = SessionTracker::new();
        let ids = running(&["gog:b"]);
        tracker.observe(0, &ids);

        // Eight hours pass between two polls (the PC slept): only one poll's worth counts
        assert!(tracker.observe(8 * 3_600_000, &ids).is_empty(), "45 s credited, no minute yet");

        // Missing for one poll (the launcher handing over), then back: same session
        let t = 8 * 3_600_000;
        assert!(tracker.observe(t + 15_000, &running(&[])).is_empty());
        assert_eq!(
            tracker.observe(t + 30_000, &ids),
            [TrackerEvent::Progress {
                game_id: "gog:b".into(),
                started_at: 0,
                session_seconds: 60,
                add_minutes: 1,
            }]
        );

        // Quitting Kanso closes what is open; a session of a few seconds adds nothing
        tracker.observe(t + 45_000, &running(&["gog:b", "ea:c"]));
        let closed = tracker.finish_all();
        assert_eq!(closed.len(), 2);
        assert!(closed.contains(&TrackerEvent::Ended {
            game_id: "ea:c".into(),
            started_at: t + 45_000,
            session_seconds: 0,
            add_minutes: 0,
        }));
        assert!(closed.contains(&TrackerEvent::Ended {
            game_id: "gog:b".into(),
            started_at: 0,
            session_seconds: 75,
            add_minutes: 0,
        }));
    }

    #[test]
    fn steam_counter_growth_between_scans_becomes_a_session() {
        let mut stored = game("steam:10", GamePlatform::Steam, "/s/10", None);
        stored.playtime_minutes = Some(600);
        let mut unchanged = game("steam:20", GamePlatform::Steam, "/s/20", None);
        unchanged.playtime_minutes = Some(30);
        let mut other_store = game("epic:x", GamePlatform::Epic, "/e/x", None);
        other_store.playtime_minutes = Some(10);

        let mut played = stored.clone();
        played.playtime_minutes = Some(690);
        played.last_played_at = Some(5_000_000_000);
        let mut brand_new = game("steam:30", GamePlatform::Steam, "/s/30", None);
        brand_new.playtime_minutes = Some(4_000);
        let mut other_store_after = other_store.clone();
        other_store_after.playtime_minutes = Some(50);

        let mut unplayed_before = game("steam:15", GamePlatform::Steam, "/s/15", None);
        let mut played_first_time = unplayed_before.clone();
        played_first_time.playtime_minutes = Some(45);
        played_first_time.last_played_at = Some(5_500_000_000);
        unplayed_before.playtime_minutes = None;

        let sessions = steam_sessions_between(
            &[stored, unchanged.clone(), other_store, unplayed_before.clone()],
            &[played, unchanged, brand_new, other_store_after, played_first_time.clone()],
            6_000_000_000,
        );
        assert_eq!(
            sessions,
            [
                PlaySession {
                    game_id: "steam:10".into(),
                    started_at: 5_000_000_000 - 90 * 60_000,
                    seconds: 90 * 60,
                    source: SOURCE_STEAM.into(),
                },
                PlaySession {
                    game_id: "steam:15".into(),
                    started_at: 5_500_000_000 - 45 * 60_000,
                    seconds: 45 * 60,
                    source: SOURCE_STEAM.into(),
                },
            ]
        );

        // When no Steam stats existed at all before, None -> Some must not fabricate a session.
        assert!(steam_sessions_between(&[unplayed_before], &[played_first_time], 6_000_000_000).is_empty());
    }

    #[test]
    fn the_process_list_contains_this_very_test_binary() {
        let me = std::env::current_exe().expect("current exe");
        let me = path_key(&me.to_string_lossy());
        let listed = ProcessLister::new().executables();
        assert!(
            listed.iter().any(|path| path_key(path) == me),
            "{me} not among {} processes",
            listed.len()
        );
    }

    #[test]
    fn recognises_alternative_executables_from_launch_profiles() {
        let mut skyrim = game(
            "gog:skyrim",
            GamePlatform::Gog,
            r"D:\Games",
            Some(r"D:\Games\SkyrimSE.exe"),
        );
        skyrim.launch_profiles = vec![crate::models::LaunchProfile {
            id: "skse".to_string(),
            name: "SKSE64".to_string(),
            executable_path: Some(r"D:\Modding\MO2\ModOrganizer.exe".to_string()),
            args: None,
            env: Default::default(),
            working_dir: None,
        }];
        let other = game(
            "gog:other",
            GamePlatform::Gog,
            r"D:\Games",
            Some(r"D:\Games\Other.exe"),
        );
        let matcher = ProcessMatcher::new(&[skyrim, other]);
        let matched = matcher.running_games([r"D:\Modding\MO2\ModOrganizer.exe"]);
        assert_eq!(matched, BTreeSet::from(["gog:skyrim".to_string()]));
    }
}
