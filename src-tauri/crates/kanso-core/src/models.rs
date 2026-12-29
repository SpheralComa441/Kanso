use crate::platform::Os;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Supported game source platforms.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GamePlatform {
    #[serde(rename = "steam", alias = "Steam")]
    Steam,
    #[serde(rename = "epic", alias = "Epic")]
    Epic,
    #[serde(rename = "gog", alias = "GOG")]
    Gog,
    #[serde(rename = "ea", alias = "EA")]
    Ea,
    #[serde(rename = "ubisoft", alias = "Ubisoft")]
    Ubisoft,
    #[serde(rename = "xbox", alias = "Xbox")]
    Xbox,
    #[serde(
        rename = "Battle.net",
        alias = "battlenet",
        alias = "battle.net",
        alias = "BattleNet"
    )]
    BattleNet,
    #[serde(
        rename = "amazon",
        alias = "Amazon",
        alias = "amazon games",
        alias = "Amazon Games"
    )]
    Amazon,
    #[serde(
        rename = "rockstar",
        alias = "Rockstar",
        alias = "rockstar games",
        alias = "Rockstar Games"
    )]
    Rockstar,
    #[serde(
        rename = "riot",
        alias = "Riot",
        alias = "riot games",
        alias = "Riot Games",
        alias = "riot client",
        alias = "Riot Client"
    )]
    Riot,
    #[serde(rename = "hoyoplay", alias = "HoYoPlay", alias = "hoyo", alias = "HoYo")]
    HoYoPlay,
    #[serde(rename = "standalone", alias = "Standalone", alias = "locale")]
    Standalone,
    /// A game file (a ROM, a disc image) that one of the user's emulators runs. The emulator
    /// is named by `platform_app_id` (see [`crate::emulators`]).
    #[serde(rename = "emulator", alias = "Emulator")]
    Emulator,
    /// A game a plugin's library lists (see [`crate::plugins::library`]). The plugin is named
    /// by `platform_app_id`, and the game is started by opening an address the plugin gave,
    /// checked against what its manifest declares.
    #[serde(rename = "plugin", alias = "Plugin")]
    Plugin,
}

impl GamePlatform {
    pub fn as_str(&self) -> &'static str {
        match self {
            GamePlatform::Steam => "steam",
            GamePlatform::Epic => "epic",
            GamePlatform::Gog => "gog",
            GamePlatform::Ea => "ea",
            GamePlatform::Ubisoft => "ubisoft",
            GamePlatform::Xbox => "xbox",
            GamePlatform::BattleNet => "Battle.net",
            GamePlatform::Amazon => "amazon",
            GamePlatform::Rockstar => "rockstar",
            GamePlatform::Riot => "riot",
            GamePlatform::HoYoPlay => "hoyoplay",
            GamePlatform::Standalone => "standalone",
            GamePlatform::Emulator => "emulator",
            GamePlatform::Plugin => "plugin",
        }
    }

    /// Whether nothing on `os` can answer for this store's games. On a Mac: Ubisoft Connect and the
    /// Xbox app do not exist there, and neither does the page of Windows' settings that
    /// uninstalls an Xbox game.
    fn has_no_client_on(&self, os: Os) -> bool {
        os.is_mac() && matches!(self, GamePlatform::Ubisoft | GamePlatform::Xbox)
    }

    /// Inverse of [`Self::as_str`], used when reading the platform column back from the database.
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("battlenet") {
            return Some(GamePlatform::BattleNet);
        }
        if trimmed.eq_ignore_ascii_case("amazon games") {
            return Some(GamePlatform::Amazon);
        }
        if trimmed.eq_ignore_ascii_case("rockstar games") {
            return Some(GamePlatform::Rockstar);
        }
        if trimmed.eq_ignore_ascii_case("riot games")
            || trimmed.eq_ignore_ascii_case("riot client")
        {
            return Some(GamePlatform::Riot);
        }
        if trimmed.eq_ignore_ascii_case("hoyo") {
            return Some(GamePlatform::HoYoPlay);
        }
        [
            GamePlatform::Steam,
            GamePlatform::Epic,
            GamePlatform::Gog,
            GamePlatform::Ea,
            GamePlatform::Ubisoft,
            GamePlatform::Xbox,
            GamePlatform::BattleNet,
            GamePlatform::Amazon,
            GamePlatform::Rockstar,
            GamePlatform::Riot,
            GamePlatform::HoYoPlay,
            GamePlatform::Standalone,
            GamePlatform::Emulator,
            GamePlatform::Plugin,
        ]
        .into_iter()
        .find(|platform| platform.as_str().eq_ignore_ascii_case(trimmed))
    }
}

/// Returns current Unix epoch timestamp in milliseconds.
pub fn now_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Where the user stands with a game. Set by hand, never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameStatus {
    /// Owned but not started yet.
    Backlog,
    Playing,
    Finished,
    Abandoned,
}

impl GameStatus {
    pub const ALL: [GameStatus; 4] = [
        GameStatus::Backlog,
        GameStatus::Playing,
        GameStatus::Finished,
        GameStatus::Abandoned,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            GameStatus::Backlog => "backlog",
            GameStatus::Playing => "playing",
            GameStatus::Finished => "finished",
            GameStatus::Abandoned => "abandoned",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str().eq_ignore_ascii_case(raw.trim()))
    }
}

/// A stretch of play time, the unit of the statistics page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaySession {
    pub game_id: String,
    /// When the session began (ms).
    pub started_at: u64,
    pub seconds: u64,
    /// `kanso` when Kanso measured it, `steam` when it is the difference between two readings
    /// of Steam's own counter.
    pub source: String,
}

fn default_true() -> bool {
    true
}

/// Unified representation of an installed game discovered on the system,
/// enriched with cached cover art, metadata, and optional user overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGame {
    /// Deterministic identifier (e.g. `steam:1091500`, `epic:...`, `battlenet:...`, `standalone:...`).
    pub id: String,
    /// Display title (either detected or customized by the user).
    pub title: String,
    /// Normalized title stripped of edition suffixes and trademark symbols for metadata APIs.
    pub clean_title: String,
    /// Platform source (`steam`, `epic`, `gog`, `ea`, `ubisoft`, `xbox`, `Battle.net`,
    /// `standalone`, `emulator`, or `plugin`).
    pub platform: GamePlatform,
    /// Platform-specific identifier (`appid` for Steam, `AppName` for Epic, registry key for Battle.net).
    pub platform_app_id: Option<String>,
    /// Root installation directory on disk.
    pub install_dir: String,
    /// Direct path to the game executable when known or overridden by the user.
    pub executable_path: Option<String>,
    /// Protocol URI used to launch the game through its parent client, if available.
    pub launch_uri: Option<String>,

    /// Matched or manually chosen SteamGridDB game ID.
    #[serde(default)]
    pub steamgriddb_id: Option<u64>,
    /// Local path inside `AppData/covers/` to the vertical cover image.
    #[serde(default)]
    pub cover_path: Option<String>,
    /// Short game description (fetched in Italian from Steam Store API or edited manually).
    #[serde(default)]
    pub short_description: Option<String>,
    /// Genre tags (e.g. `["Azione", "GDR"]`).
    #[serde(default)]
    pub genres: Vec<String>,
    /// Whether the game is marked as a favorite by the user.
    #[serde(default)]
    pub is_favorite: bool,
    /// Whether automatic metadata & cover lookup has already been attempted.
    #[serde(default)]
    pub metadata_synced: bool,
    /// Whether the user manually customized fields or selected a specific SteamGridDB entry.
    #[serde(default)]
    pub custom_override: bool,
    /// Whether the user explicitly customized the executable launch path (separating cover/title
    /// edits from bypassing store launcher URIs or Riot Client).
    #[serde(default)]
    pub custom_launch: bool,
    /// `true` while `title` is only a local best guess (the Steam manifest carried an
    /// `appid_<id>` placeholder instead of the game's name). Metadata sync replaces it with
    /// the official name and clears the flag.
    #[serde(default)]
    pub title_provisional: bool,
    /// Store classification of a Steam app (`game`, `music`, `dlc`, `application`, ...), or
    /// `unlisted` when the store has no page for it. `None` until first looked up.
    #[serde(default)]
    pub app_type: Option<String>,
    /// Hidden from every library view except "Nascosti" (soundtracks, tools, unwanted entries).
    #[serde(default)]
    pub is_hidden: bool,
    /// When automatic metadata lookup was last attempted (ms); `0` = never. Drives retry back-off.
    #[serde(default)]
    pub metadata_attempted_at: u64,
    /// When the game was last played (ms): the latest between a launch from Kanso and what
    /// the game's own client recorded (Steam).
    #[serde(default)]
    pub last_played_at: Option<u64>,
    /// How many times the game was launched from Kanso.
    #[serde(default)]
    pub play_count: u32,
    /// Language (`it`, `en`, ...) the cached description and genres were fetched in.
    #[serde(default)]
    pub metadata_lang: Option<String>,
    /// Steam community tags ("Souls-like", "Co-op online", ...), most relevant first.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Language the tags were fetched in; `None` until a lookup got an answer (even an empty one).
    #[serde(default)]
    pub tags_lang: Option<String>,
    /// Total playtime in minutes: what the game's own client recorded (Steam) or what Kanso
    /// measured while the game was running (every other store); `None` when unknown.
    #[serde(default)]
    pub playtime_minutes: Option<u32>,
    /// Backlog, playing, finished or abandoned, as chosen by the user.
    #[serde(default)]
    pub status: Option<GameStatus>,
    /// Achievements unlocked / available according to the game's client (Steam); `None` when
    /// unknown or the game has none.
    #[serde(default)]
    pub achievements_unlocked: Option<u32>,
    #[serde(default)]
    pub achievements_total: Option<u32>,
    /// Steam store page matched to a game from another store: `None` until looked up, empty
    /// when there is none. Read it through [`DetectedGame::steam_store_id`].
    #[serde(default)]
    pub steam_store_appid: Option<String>,
    /// `false` for a game that is in the library but not on disk: uninstalled since Kanso
    /// first saw it, or known to be owned without ever having been installed here.
    #[serde(default = "default_true")]
    pub is_installed: bool,
    /// Genres the user gave the game, besides the ones its store page lists. They are the
    /// user's: a sync that fetches the store's genres again leaves them alone.
    #[serde(default)]
    pub custom_genres: Vec<String>,
    /// The version installed, as the game's client or its files say it: a build number, a
    /// version string. `None` when nothing on disk says.
    #[serde(default)]
    pub version: Option<String>,
    /// A Steam game on this PC that belongs to someone else's account: played through
    /// family sharing.
    #[serde(default)]
    pub is_family_shared: bool,
    /// Personal notes written by the user on the game's sheet (Markdown-friendly plain text).
    #[serde(default)]
    pub notes: Option<String>,
    /// Optional command-line arguments passed when Kanso spawns the game's executable directly.
    #[serde(default)]
    pub launch_args: Option<String>,
    /// Saved custom launch configurations (alternative exe, args, env vars, working directory).
    #[serde(default)]
    pub launch_profiles: Vec<LaunchProfile>,
    /// ID of the profile selected by default when launching this game (`None` = standard launch).
    #[serde(default)]
    pub active_launch_profile: Option<String>,
    /// Last metadata/cover update timestamp in ms (also used for UI image cache busting).
    #[serde(default)]
    pub updated_at: u64,
}

/// A title often comes from the name of a file or an app, where the Mac writes an accent apart from
/// its letter ("e" and then the accent). Whoever types the title, or sells the game, writes one letter.
#[cfg(target_os = "macos")]
fn composed(title: String) -> String {
    if title.is_ascii() {
        return title;
    }
    objc2::rc::autoreleasepool(|_| {
        objc2_foundation::NSString::from_str(&title).precomposedStringWithCanonicalMapping().to_string()
    })
}

#[cfg(not(target_os = "macos"))]
fn composed(title: String) -> String {
    title
}

impl DetectedGame {
    /// Constructs a freshly scanned game entry prior to metadata enrichment.
    #[allow(clippy::too_many_arguments)]
    pub fn new_detected(
        id: String,
        title: String,
        clean_title: String,
        platform: GamePlatform,
        platform_app_id: Option<String>,
        install_dir: String,
        executable_path: Option<String>,
        launch_uri: Option<String>,
    ) -> Self {
        Self {
            id,
            title: composed(title),
            clean_title: composed(clean_title),
            platform,
            platform_app_id,
            install_dir,
            executable_path,
            launch_uri,
            steamgriddb_id: None,
            cover_path: None,
            short_description: None,
            genres: Vec::new(),
            is_favorite: false,
            metadata_synced: false,
            custom_override: false,
            custom_launch: false,
            title_provisional: false,
            app_type: None,
            is_hidden: false,
            metadata_attempted_at: 0,
            last_played_at: None,
            play_count: 0,
            metadata_lang: None,
            tags: Vec::new(),
            tags_lang: None,
            playtime_minutes: None,
            status: None,
            achievements_unlocked: None,
            achievements_total: None,
            steam_store_appid: None,
            is_installed: true,
            custom_genres: Vec::new(),
            version: None,
            is_family_shared: false,
            notes: None,
            launch_args: None,
            launch_profiles: Vec::new(),
            active_launch_profile: None,
            updated_at: now_timestamp_ms(),
        }
    }

    /// Address that asks the game's own client to uninstall it, for the stores that have
    /// one. Like the others, built from what is stored for the game, never from the
    /// interface. The client asks for confirmation itself: Kanso deletes nothing.
    pub fn uninstall_uri(&self) -> Option<String> {
        self.uninstall_uri_on(Os::HERE)
    }

    /// [`Self::uninstall_uri`] on `os`: a client that was never made for it has no address there.
    pub fn uninstall_uri_on(&self, os: Os) -> Option<String> {
        if !self.is_installed || self.platform.has_no_client_on(os) {
            return None;
        }
        let app_id = self
            .platform_app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let numeric = |id: &&str| id.bytes().all(|b| b.is_ascii_digit());
        match self.platform {
            // Two clients take the request and ask for confirmation themselves
            GamePlatform::Steam => app_id.filter(numeric).map(|id| format!("steam://uninstall/{id}")),
            GamePlatform::Ubisoft => app_id.filter(numeric).map(|id| format!("uplay://uninstall/{id}")),
            // The others have no such request: the game, or the library, is opened in the
            // client (for Xbox games, the installed apps of Windows) to uninstall it there
            GamePlatform::Gog => app_id.filter(numeric).map(|id| format!("goggalaxy://openGameView/{id}")),
            GamePlatform::Epic => Some("com.epicgames.launcher://store/library".to_string()),
            GamePlatform::Ea => Some("origin2://library/open".to_string()),
            GamePlatform::BattleNet => Some("battlenet://".to_string()),
            GamePlatform::Xbox => Some("ms-settings:appsfeatures".to_string()),
            GamePlatform::Amazon
            | GamePlatform::Rockstar
            | GamePlatform::Riot
            | GamePlatform::HoYoPlay
            | GamePlatform::Standalone
            | GamePlatform::Emulator
            | GamePlatform::Plugin => None,
        }
    }

    /// Address that asks the game's own client to install it, for the stores that have one.
    /// Built from what is stored for the game, never from the interface.
    pub fn install_uri(&self) -> Option<String> {
        self.install_uri_on(Os::HERE)
    }

    /// [`Self::install_uri`] on `os`: a client that was never made for it has no address there.
    pub fn install_uri_on(&self, os: Os) -> Option<String> {
        if self.platform.has_no_client_on(os) {
            return None;
        }
        let app_id = self
            .platform_app_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        match self.platform {
            GamePlatform::Steam => app_id
                .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
                .map(|id| format!("steam://install/{id}")),
            GamePlatform::Epic => self.epic_address("install"),
            GamePlatform::Gog => app_id
                .filter(|id| id.bytes().all(|b| b.is_ascii_digit()))
                .map(|id| format!("goggalaxy://openGameView/{id}")),
            // Ubisoft Connect opens on the game, where it offers the download
            GamePlatform::Ubisoft => self
                .launch_uri
                .clone()
                .filter(|uri| uri.starts_with("uplay://")),
            // The Battle.net app opens on the game, where it offers the download. Only a
            // game listed by the account knows the code the app calls it by
            GamePlatform::BattleNet => self
                .launch_uri
                .clone()
                .filter(|uri| uri.starts_with("battlenet://")),
            // The Xbox app, or the Microsoft Store, opens on the game's page, where it
            // offers the download: the address an account or the Game Pass catalog gave
            GamePlatform::Xbox => self
                .launch_uri
                .clone()
                .filter(|uri| uri.starts_with("msxbox://game/?productId=") || uri.starts_with("ms-windows-store://pdp/?PFN=")),
            // The one address its plugin gave: where the game is started once installed is
            // where it is got before. Whoever opens it checks it against the plugin's
            // manifest first ([`crate::plugins::library::is_allowed_address`])
            GamePlatform::Plugin => self.launch_uri.clone().filter(|uri| !uri.trim().is_empty()),
            GamePlatform::Ea
            | GamePlatform::Amazon
            | GamePlatform::Rockstar
            | GamePlatform::Riot
            | GamePlatform::HoYoPlay
            | GamePlatform::Standalone
            | GamePlatform::Emulator => None,
        }
    }

    /// The address that has Epic's launcher do `action` with this very game: the same as for
    /// launching it, with another action.
    pub fn epic_address(&self, action: &str) -> Option<String> {
        self.launch_uri
            .as_deref()
            .filter(|_| self.platform == GamePlatform::Epic)
            .and_then(|uri| uri.split('?').next())
            .filter(|base| base.starts_with("com.epicgames.launcher://apps/"))
            .map(|base| format!("{base}?action={action}"))
    }

    /// Appid of the game's Steam store page: its own for a Steam game, the matched one for a
    /// game from another store, `None` when there is none or it is not known yet.
    pub fn steam_store_id(&self) -> Option<&str> {
        let appid = if self.platform == GamePlatform::Steam {
            self.platform_app_id.as_deref()
        } else {
            self.steam_store_appid.as_deref()
        };
        appid
            .map(str::trim)
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    }
}

/// Candidate game returned by SteamGridDB (`/games/steam/{appid}` or `/search/autocomplete/{term}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SgdbGameMatch {
    pub id: u64,
    pub name: String,
    pub release_year: Option<i32>,
    pub verified: bool,
    pub types: Vec<String>,
}

/// Maximum number of saved custom launch profiles allowed per game.
pub const MAX_LAUNCH_PROFILES: usize = 8;
/// Longest display name allowed on a launch profile (in Unicode scalar values).
pub const MAX_LAUNCH_PROFILE_NAME_CHARS: usize = 48;
/// Maximum number of custom environment variable overrides per launch profile.
pub const MAX_LAUNCH_PROFILE_ENV_VARS: usize = 24;
/// Longest environment variable key or value stored on a launch profile.
const MAX_ENV_KEY_CHARS: usize = 64;
const MAX_ENV_VAL_CHARS: usize = 512;

/// Validates that a `launch_uri` matches an expected launcher scheme for `platform`.
/// Never allows arbitrary execution schemes like `file:`, `ms-msdt:`, or `javascript:`.
pub fn sanitize_launch_uri(platform: &GamePlatform, raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let allowed = match platform {
        GamePlatform::Steam => lower.starts_with("steam://"),
        GamePlatform::Epic => lower.starts_with("com.epicgames.launcher://"),
        GamePlatform::Gog => lower.starts_with("goggalaxy://"),
        GamePlatform::Ea => {
            lower.starts_with("origin://")
                || lower.starts_with("origin2://")
                || lower.starts_with("link2ea://")
        }
        GamePlatform::Ubisoft => lower.starts_with("uplay://"),
        GamePlatform::Xbox => {
            lower.starts_with("msxbox://") || lower.starts_with("ms-windows-store://")
        }
        GamePlatform::BattleNet => lower.starts_with("battlenet://"),
        GamePlatform::Plugin => crate::plugins::library::is_known_plugin_launch_uri(trimmed),
        GamePlatform::Standalone
        | GamePlatform::Amazon
        | GamePlatform::Rockstar
        | GamePlatform::Riot
        | GamePlatform::HoYoPlay
        | GamePlatform::Emulator => false,
    };
    allowed.then(|| trimmed.to_string())
}

/// Returns `true` when `path` is a Windows/POSIX UNC or device path (`\\server\share`,
/// `//host`, or mixed-slash `\/host` / `/\host` which Windows treats as UNC).
pub fn is_unc_path_str(path: &str) -> bool {
    let trimmed = path.trim();
    let bytes = trimmed.as_bytes();
    bytes.len() >= 2
        && matches!(bytes[0], b'\\' | b'/')
        && matches!(bytes[1], b'\\' | b'/')
}

/// Atomically writes `bytes` to `dest` via a unique sibling temp file renamed over it (`rename`
/// replaces an existing destination on Windows too). On any error the temp file is cleaned up
/// and an existing destination is left as it was.
pub(crate) fn write_bytes_atomic(dest: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

    let seq = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let base_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = dest.with_file_name(format!("{base_name}.{}.{seq}.tmp", std::process::id()));

    if let Err(err) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    move_into_place(&tmp, dest)
}

/// Renames `tmp` over `dest`. When that fails `tmp` is removed and `dest` is left as it was.
fn move_into_place(tmp: &std::path::Path, dest: &std::path::Path) -> std::io::Result<()> {
    if let Err(rename_err) = std::fs::rename(tmp, dest) {
        let _ = std::fs::remove_file(tmp);
        return Err(rename_err);
    }
    Ok(())
}

/// Returns whether `path` is an anchored local filesystem path (Windows `C:\...` / `C:/...`
/// or Unix `/...`) and not empty, drive-relative (`C:foo`), relative, or a UNC/device path.
pub fn is_absolute_local_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || is_unc_path_str(trimmed) {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
        return true;
    }
    trimmed.starts_with('/')
}

/// Whether `raw` is a path as `os` writes them. [`is_absolute_local_path`] accepts those of every
/// system, because a library travels between a PC and a Mac and keeps its paths as they are; this
/// one tells which of them can lead somewhere here.
pub fn is_native_local_path(os: Os, raw: &str) -> bool {
    let is_unix = raw.trim().starts_with('/');
    is_absolute_local_path(raw)
        && match os {
            Os::Windows => !is_unix,
            Os::MacOs => is_unix,
            Os::Other => true,
        }
}

/// Whether `raw` is a path of the other system, that nothing on this one answers to: it came with a
/// library brought from there.
pub(crate) fn is_from_another_system(os: Os, raw: &str) -> bool {
    is_absolute_local_path(raw)
        && !is_native_local_path(os, raw)
        && !std::path::Path::new(raw.trim()).exists()
}

/// A named per-game launch configuration (alternative executable, custom flags, env vars, working directory).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchProfile {
    pub id: String,
    pub name: String,
    pub executable_path: Option<String>,
    pub args: Option<String>,
    pub env: std::collections::BTreeMap<String, String>,
    pub working_dir: Option<String>,
}

/// Environment variable names blocked from user launch profiles to prevent loader/interpreter hijacking
/// or breaking system paths.
const BLOCKED_PROFILE_ENV_KEYS: &[&str] = &[
    "GLIBC_TUNABLES",
    "GCONV_PATH",
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SYSTEMROOT",
    "WINDIR",
    "IFS",
    "ENV",
    "BASH_ENV",
    "PROMPT_COMMAND",
    "SHELL",
    "NODE_OPTIONS",
    "PYTHONSTARTUP",
    "PYTHONPATH",
    "PYTHONHOME",
    "PERL5OPT",
    "PERL5LIB",
    "RUBYOPT",
    "RUBYLIB",
    "JAVA_TOOL_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "COR_PROFILER",
    "COR_PROFILER_PATH",
    "CORECLR_PROFILER",
    "CORECLR_PROFILER_PATH",
    "DOTNET_STARTUP_HOOKS",
    "HOME",
    "HOMEDRIVE",
    "HOMEPATH",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PROGRAMW6432",
    "SYSTEMDRIVE",
    "TEMP",
    "TMP",
    "TMPDIR",
    "CFFIXED_USER_HOME",
    "ZDOTDIR",
];

/// The variables of the loaders of macOS and Linux and of launchd: there are many, and new ones
/// come, so the whole families are blocked.
const BLOCKED_PROFILE_ENV_PREFIXES: &[&str] = &["DYLD_", "LD_", "__XPC_"];

/// Returns `true` if `key` is a valid, safe environment variable name allowed in launch profiles.
pub fn is_allowed_profile_env_key(key: &str) -> bool {
    let trimmed = key.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_ENV_KEY_CHARS {
        return false;
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let upper = trimmed.to_ascii_uppercase();
    !BLOCKED_PROFILE_ENV_KEYS.contains(&upper.as_str())
        && !BLOCKED_PROFILE_ENV_PREFIXES.iter().any(|prefix| upper.starts_with(prefix))
}

fn sanitize_profile_path(raw: Option<&str>) -> Option<String> {
    let cleaned: String = raw?
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(520)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || is_unc_path_str(trimmed) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn slugify_profile_id(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "profile".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Validates and normalizes a game's list of [`LaunchProfile`] entries:
/// - caps at [`MAX_LAUNCH_PROFILES`]
/// - drops empty names and strips control chars
/// - rejects UNC paths (`\\...` / `//...`) on `executable_path` and `working_dir`
/// - enforces safe environment variable keys (blocking loader/shell/system vars)
/// - guarantees unique non-empty ASCII profile IDs.
pub fn sanitize_launch_profiles(raw: &[LaunchProfile]) -> Vec<LaunchProfile> {
    let mut used_ids = std::collections::HashSet::new();
    let mut out = Vec::new();
    for profile in raw {
        if out.len() >= MAX_LAUNCH_PROFILES {
            break;
        }
        let clean_name: String = profile
            .name
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_LAUNCH_PROFILE_NAME_CHARS)
            .collect();
        let clean_name = clean_name.trim().to_string();
        if clean_name.is_empty() {
            continue;
        }
        let base_id = if profile.id.trim().is_empty() {
            slugify_profile_id(&clean_name)
        } else {
            slugify_profile_id(&profile.id)
        };
        let mut unique_id = base_id.clone();
        let mut suffix = 2u32;
        while !used_ids.insert(unique_id.to_ascii_lowercase()) {
            unique_id = format!("{base_id}-{suffix}");
            suffix = suffix.saturating_add(1);
        }
        let mut clean_env = std::collections::BTreeMap::new();
        for (raw_k, raw_v) in &profile.env {
            if clean_env.len() >= MAX_LAUNCH_PROFILE_ENV_VARS {
                break;
            }
            let key = raw_k.trim();
            if !is_allowed_profile_env_key(key) {
                continue;
            }
            if clean_env
                .keys()
                .any(|existing: &String| existing.eq_ignore_ascii_case(key))
            {
                continue;
            }
            let val: String = raw_v
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_ENV_VAL_CHARS)
                .collect();
            clean_env.insert(key.to_string(), val);
        }
        out.push(LaunchProfile {
            id: unique_id,
            name: clean_name,
            executable_path: sanitize_profile_path(profile.executable_path.as_deref()),
            args: sanitize_launch_args(profile.args.as_deref()),
            env: clean_env,
            working_dir: sanitize_profile_path(profile.working_dir.as_deref()),
        });
    }
    out
}

/// Payload used when manually editing a single game's fields in the UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameManualUpdate {
    pub id: String,
    pub title: String,
    pub executable_path: Option<String>,
    pub short_description: Option<String>,
    pub genres: Vec<String>,
    pub is_favorite: Option<bool>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub launch_args: Option<String>,
    #[serde(default)]
    pub launch_profiles: Option<Vec<LaunchProfile>>,
    #[serde(default)]
    pub active_launch_profile: Option<String>,
}

/// Longest personal note stored for a single game (in Unicode scalar values).
pub const MAX_GAME_NOTES_CHARS: usize = 8_000;
/// Longest custom command-line argument string stored for a single game.
pub const MAX_LAUNCH_ARGS_CHARS: usize = 400;
/// Maximum number of individual arguments produced by [`split_launch_args`].
pub const MAX_LAUNCH_ARGS_COUNT: usize = 32;

/// Normalizes personal notes written on a game's sheet: keeps line breaks and tabs, strips
/// other control characters, trims outer whitespace and caps length.
pub fn sanitize_game_notes(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned: String = normalized
        .trim()
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .take(MAX_GAME_NOTES_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Normalizes a game's custom launch argument string: single-line, no control characters,
/// capped at [`MAX_LAUNCH_ARGS_CHARS`].
pub fn sanitize_launch_args(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_LAUNCH_ARGS_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Splits a custom launch argument string into discrete argv items for `std::process::Command`
/// without ever invoking a shell. Supports `"..."` (with `\"` and `\\` escapes) and `'...'`.
pub fn split_launch_args(raw: &str) -> Vec<String> {
    let Some(clean) = sanitize_launch_args(Some(raw)) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = clean.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => {
                if ch == '\\' {
                    if let Some(&next @ ('"' | '\\')) = chars.peek() {
                        current.push(next);
                        chars.next();
                    } else {
                        current.push('\\');
                    }
                } else if ch == '"' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some(_) => unreachable!(),
            None => {
                if ch.is_whitespace() {
                    if in_token {
                        args.push(std::mem::take(&mut current));
                        in_token = false;
                        if args.len() >= MAX_LAUNCH_ARGS_COUNT {
                            return args;
                        }
                    }
                } else if ch == '"' || ch == '\'' {
                    in_token = true;
                    quote = Some(ch);
                } else {
                    in_token = true;
                    current.push(ch);
                }
            }
        }
    }

    if in_token && args.len() < MAX_LAUNCH_ARGS_COUNT {
        args.push(current);
    }
    args
}

/// Joins argv items into the one parameter string Windows hands to a program, quoted the way
/// `std::process::Command` does so the program reads the same items back: an empty item or one
/// with a space or a tab goes in double quotes, a `"` becomes `\"`, and the backslashes right
/// before a quote (the closing one too) are doubled.
pub fn windows_command_line(args: &[String]) -> String {
    let mut line = String::new();
    for (index, arg) in args.iter().enumerate() {
        if index > 0 {
            line.push(' ');
        }
        let quoted = arg.is_empty() || arg.contains([' ', '\t']);
        if quoted {
            line.push('"');
        }
        let mut backslashes = 0;
        for ch in arg.chars() {
            if ch == '\\' {
                backslashes += 1;
            } else {
                if ch == '"' {
                    line.push_str(&"\\".repeat(backslashes + 1));
                }
                backslashes = 0;
            }
            line.push(ch);
        }
        if quoted {
            line.push_str(&"\\".repeat(backslashes));
            line.push('"');
        }
    }
    line
}

/// Starts a program through the Windows shell (`ShellExecuteW`), which asks the user for
/// administrator rights when the program requires them: `CreateProcess` fails on such a program
/// instead. The shell takes no environment variables for the program. On failure returns the
/// shell's error code.
#[cfg(target_os = "windows")]
pub fn shell_open_executable(
    path: &std::path::Path,
    args: &[String],
    working_dir: Option<&std::path::Path>,
) -> Result<(), isize> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOW;

    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let parameters: Vec<u16> = windows_command_line(args).encode_utf16().chain(Some(0)).collect();
    let directory: Option<Vec<u16>> =
        working_dir.map(|dir| dir.as_os_str().encode_wide().chain(Some(0)).collect());

    // SAFETY: `verb`, `file`, `parameters` and `directory` are NUL-terminated UTF-16 buffers that
    // outlive the synchronous `ShellExecuteW` call. Return values <= 32 indicate an error code.
    let result = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            directory.as_ref().map_or(ptr::null(), |dir| dir.as_ptr()),
            SW_SHOW,
        )
    };
    if result <= 32 {
        return Err(result);
    }
    Ok(())
}

/// Aggregated result of a full library scan across every supported store and the custom folders.
/// Per-platform counts are derived from `games` by whoever needs them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub games: Vec<DetectedGame>,
    pub warnings: Vec<String>,
}

/// Output from a single platform scanner.
#[derive(Debug, Clone, Default)]
pub struct SourceScanOutput {
    pub games: Vec<DetectedGame>,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_cannot_set_what_changes_how_programs_are_loaded() {
        for blocked in [
            "DYLD_INSERT_LIBRARIES", "dyld_anything_new", "LD_PRELOAD", "Ld_Audit", "__XPC_DYLD_LIBRARY_PATH", "TMPDIR",
            "CFFIXED_USER_HOME", "zdotdir", " PATH ",
        ] {
            assert!(!is_allowed_profile_env_key(blocked), "{blocked}");
        }
        for allowed in ["MTL_HUD_ENABLED", "SDL_VIDEODRIVER", "OLD_SAVES", "DXVK_HUD", "LDAP"] {
            assert!(is_allowed_profile_env_key(allowed), "{allowed}");
        }
    }

    #[test]
    fn a_path_is_native_only_to_the_system_that_writes_it_so() {
        for (path, on_windows, on_a_mac) in [
            (r"C:\Games\Hades.exe", true, false),
            ("D:/Games", true, false),
            ("/Applications/Hades.app", false, true),
            (r"\\nas\games", false, false),
            ("Hades.app", false, false),
            ("", false, false),
        ] {
            assert_eq!(is_native_local_path(Os::Windows, path), on_windows, "{path}");
            assert_eq!(is_native_local_path(Os::MacOs, path), on_a_mac, "{path}");
        }
        assert!(is_native_local_path(Os::Other, "/games") && is_native_local_path(Os::Other, r"C:\Games"));
    }

    #[test]
    fn splits_quoted_and_escaped_launch_arguments_without_shell_expansion() {
        assert!(split_launch_args("   \n\t ").is_empty());
        assert_eq!(
            split_launch_args(r#"-dx12 -windowed --mod-dir "D:\My Mods\Pack 1" 'single arg' --name="A \"B\" C""#),
            vec![
                "-dx12",
                "-windowed",
                "--mod-dir",
                r"D:\My Mods\Pack 1",
                "single arg",
                r#"--name=A "B" C"#,
            ]
        );
        // Shell metacharacters stay literal argv tokens rather than executing commands
        assert_eq!(
            split_launch_args("-novid && calc.exe | echo $PATH"),
            vec!["-novid", "&&", "calc.exe", "|", "echo", "$PATH"]
        );
    }

    #[test]
    fn quotes_and_escapes_arguments_joined_into_a_windows_command_line() {
        let line = |args: &[&str]| {
            windows_command_line(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(line(&[]), "");
        assert_eq!(line(&["-popupwindow"]), "-popupwindow");
        assert_eq!(line(&["-screen-width", "1920"]), "-screen-width 1920");
        // An empty argument would vanish, one with a space or a tab would split: both are quoted
        assert_eq!(line(&[""]), r#""""#);
        assert_eq!(line(&["a b"]), r#""a b""#);
        assert_eq!(line(&["a\tb"]), "\"a\tb\"");
        assert_eq!(line(&["--name", "A B", "", "-x"]), r#"--name "A B" "" -x"#);
        // A quote inside an argument is escaped, and so are the backslashes right before it
        assert_eq!(line(&[r#"c"d"#]), r#"c\"d"#);
        assert_eq!(line(&[r#"say "hi" now"#]), r#""say \"hi\" now""#);
        assert_eq!(line(&[r#"a\"b"#]), r#"a\\\"b"#);
        assert_eq!(line(&[r#"a\\"b"#]), r#"a\\\\\"b"#);
        // Backslashes elsewhere stay as they are, unless they end an argument that is quoted
        assert_eq!(line(&[r"D:\Mods\Pack"]), r"D:\Mods\Pack");
        assert_eq!(line(&[r"D:\Mods\"]), r"D:\Mods\");
        assert_eq!(line(&[r"D:\My Mods\Pack 1"]), r#""D:\My Mods\Pack 1""#);
        assert_eq!(line(&[r"D:\My Mods\"]), r#""D:\My Mods\\""#);
        assert_eq!(line(&[r"D:\My Mods\\"]), r#""D:\My Mods\\\\""#);
    }

    #[test]
    fn sanitizes_notes_preserving_newlines_and_stripping_control_chars() {
        assert_eq!(sanitize_game_notes(None), None);
        assert_eq!(sanitize_game_notes(Some("   \n\r\n  ")), None);
        assert_eq!(
            sanitize_game_notes(Some("  # Build\r\n- Spada\u{0007} +10\r\n- Scudo  ")),
            Some("# Build\n- Spada +10\n- Scudo".to_string())
        );
    }

    #[test]
    fn parses_new_windows_platforms_and_aliases() {
        assert_eq!(GamePlatform::parse("amazon"), Some(GamePlatform::Amazon));
        assert_eq!(GamePlatform::parse("Amazon Games"), Some(GamePlatform::Amazon));
        assert_eq!(GamePlatform::parse("rockstar games"), Some(GamePlatform::Rockstar));
        assert_eq!(GamePlatform::parse("riot"), Some(GamePlatform::Riot));
        assert_eq!(GamePlatform::parse("Riot Client"), Some(GamePlatform::Riot));
        assert_eq!(GamePlatform::parse("hoyoplay"), Some(GamePlatform::HoYoPlay));
        assert_eq!(GamePlatform::parse("HoYo"), Some(GamePlatform::HoYoPlay));
    }

    #[test]
    fn sanitizes_launch_profiles_rejecting_unc_and_blocked_env_vars() {
        let mut bad_env = std::collections::BTreeMap::new();
        bad_env.insert("LD_PRELOAD".to_string(), "/evil.so".to_string());
        bad_env.insert("PATH".to_string(), r"C:\evil".to_string());
        bad_env.insert("DXVK_HUD".to_string(), "fps,devinfo\n".to_string());
        bad_env.insert("BAD KEY".to_string(), "1".to_string());

        let sanitized = sanitize_launch_profiles(&[
            LaunchProfile {
                id: String::new(),
                name: "   ".to_string(),
                ..Default::default()
            },
            LaunchProfile {
                id: "Modded".to_string(),
                name: "Modded DirectX 12".to_string(),
                executable_path: Some(r"\\server\share\game.exe".to_string()),
                args: Some("-dx12  \r\n -novid".to_string()),
                env: bad_env.clone(),
                working_dir: Some(r"D:\Games\Sub".to_string()),
            },
            LaunchProfile {
                id: "Modded".to_string(),
                name: "Modded Vulkan".to_string(),
                executable_path: Some(r"D:\Games\vk.exe".to_string()),
                args: None,
                env: bad_env,
                working_dir: Some("//nas/share/dir".to_string()),
            },
        ]);

        assert_eq!(sanitized.len(), 2);
        assert_eq!(sanitized[0].id, "modded");
        assert_eq!(sanitized[0].executable_path, None, "UNC exe must be stripped");
        assert_eq!(sanitized[0].working_dir.as_deref(), Some(r"D:\Games\Sub"));
        assert_eq!(sanitized[0].args.as_deref(), Some("-dx12   -novid"));
        assert_eq!(sanitized[0].env.len(), 1);
        assert_eq!(sanitized[0].env.get("DXVK_HUD").map(String::as_str), Some("fps,devinfo"));
        assert_eq!(sanitized[1].id, "modded-2");
        assert_eq!(sanitized[1].working_dir, None, "UNC workingDir must be stripped");
    }

    #[test]
    fn validates_local_paths_and_plugin_launch_uris() {
        assert!(is_absolute_local_path(r"C:\Games\Hades\Hades.exe"));
        assert!(is_absolute_local_path("D:/Games/Hades"));
        assert!(is_absolute_local_path("/home/deck/Games/hades"));
        assert!(!is_absolute_local_path(""));
        assert!(!is_absolute_local_path("   "));
        assert!(!is_absolute_local_path("relative/game.exe"));
        assert!(!is_absolute_local_path("C:relative.exe"));
        assert!(!is_absolute_local_path(r"\\nas\share\game.exe"));
        assert!(!is_absolute_local_path("//nas/share/game.exe"));
        assert!(!is_absolute_local_path(r"/\nas\share\game.exe"));
        assert!(!is_absolute_local_path(r"\/nas/share/game.exe"));
        assert!(is_unc_path_str(r"/\nas\share"));
        assert!(is_unc_path_str(r"\/nas/share"));

        assert_eq!(
            sanitize_launch_uri(&GamePlatform::Plugin, Some("https://play.example.org/app")).as_deref(),
            Some("https://play.example.org/app")
        );
        assert_eq!(
            sanitize_launch_uri(&GamePlatform::Plugin, Some("itch://games/12345")).as_deref(),
            Some("itch://games/12345")
        );
        assert_eq!(
            sanitize_launch_uri(&GamePlatform::Plugin, Some("heroic://launch/gog/1234")).as_deref(),
            Some("heroic://launch/gog/1234")
        );
        assert_eq!(
            sanitize_launch_uri(&GamePlatform::Plugin, Some("http://127.0.0.1/evil")),
            None
        );
        assert_eq!(
            sanitize_launch_uri(&GamePlatform::Plugin, Some("javascript:alert(1)")),
            None
        );
    }

    #[test]
    fn an_atomic_write_replaces_the_file_and_a_failed_one_leaves_it_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("config.json");
        write_bytes_atomic(&dest, b"old").unwrap();
        write_bytes_atomic(&dest, b"new").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no temp file is left behind");

        // The temp file cannot be moved into place (here it is gone): the file is not touched
        let gone = dir.path().join("config.json.tmp");
        assert!(move_into_place(&gone, &dest).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"new");
    }
}
