use crate::i18n::{Lang, T};
use crate::platform::Os;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::Path;

/// Fonts chosen for legibility that can replace a theme's fonts.
const READABLE_FONTS: [&str; 2] = ["atkinson", "opendyslexic"];

/// Preferences for people who need larger text, stronger contrast or less motion. They apply
/// on top of whatever theme is selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccessibilityConfig {
    /// Size of text and controls, in percent of the theme's own size.
    pub text_scale: u32,
    /// Stronger text and border colors.
    pub high_contrast: bool,
    /// No transitions, zooms or other animations.
    pub reduce_motion: bool,
    /// `atkinson` (low vision) or `opendyslexic` instead of the theme's fonts.
    pub readable_font: Option<String>,
    /// Scrollbars always visible instead of only under the pointer.
    pub always_show_scrollbars: bool,
    /// A thick outline around the element that has keyboard focus.
    pub strong_focus: bool,
}

impl Default for AccessibilityConfig {
    fn default() -> Self {
        Self {
            text_scale: 100,
            high_contrast: false,
            reduce_motion: false,
            readable_font: None,
            always_show_scrollbars: false,
            strong_focus: false,
        }
    }
}

impl AccessibilityConfig {
    fn sanitized(self) -> Self {
        Self {
            text_scale: self.text_scale.clamp(80, 160),
            readable_font: self
                .readable_font
                .map(|font| font.trim().to_ascii_lowercase())
                .filter(|font| READABLE_FONTS.contains(&font.as_str())),
            ..self
        }
    }
}

/// What the user may choose for the animations; the first is the default.
const ANIMATION_CHOICES: [&str; 5] = ["theme", "off", "subtle", "smooth", "lively"];

/// What the cover of a game can tell under the pointer, besides its title, in the order it
/// is shown. Anything else in `config.json` is dropped.
pub const CARD_INFO_CHOICES: [&str; 7] =
    ["genres", "tags", "playtime", "lastPlayed", "status", "achievements", "badges"];
/// What it tells until the user chooses.
const CARD_INFO_DEFAULT: [&str; 3] = ["genres", "playtime", "badges"];

/// The parts of the side panel the user can leave out: the Home page, the Store page, the
/// list of tags. Anything else in `config.json` is dropped.
pub const HIDEABLE_SECTIONS: [&str; 4] = ["home", "store", "news", "tags"];

/// The parts of the Home page the user can leave out.
pub const HOME_SECTIONS: [&str; 5] = ["resume", "upNext", "mostPlayed", "recommendations", "deals"];
/// Most games lined up to play next.
pub const MAX_UP_NEXT: usize = 5;
/// What a part of Home added by a plugin is called in [`HomeConfig::hidden`]: this, then the
/// plugin's id.
const HOME_PLUGIN_PREFIX: &str = "plugin:";

/// A place the user named for the weather on the Home page. Kept coarse on purpose: the
/// coordinates are rounded to two decimals (about a kilometre), which is all a forecast
/// needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherPlace {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

// Coordinates that are not numbers never get past `sanitized`: equality holds
impl Eq for WeatherPlace {}

/// Longest wait, in minutes, before Big Picture's screensaver starts.
pub const MAX_SCREENSAVER_MINUTES: u32 = 60;

/// How the user wants Big Picture, the full-screen view for a controller and a TV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BigPictureConfig {
    /// Open Kanso straight in Big Picture. Off until the user turns it on.
    pub start_in: bool,
    /// The short sounds of moving and choosing.
    pub sounds: bool,
    /// Minutes without a command before the screensaver starts; 0 for never, at most
    /// [`MAX_SCREENSAVER_MINUTES`].
    pub screensaver_minutes: u32,
    /// Smaller covers in its Library, and more of them at once.
    pub compact_library: bool,
    /// Come back from a game, and go back to it, with the Guide button of an Xbox controller.
    /// Off until the user turns it on: an experiment, and others answer to that button too.
    pub guide_button: bool,
}

impl Default for BigPictureConfig {
    fn default() -> Self {
        Self {
            start_in: false,
            sounds: true,
            screensaver_minutes: 5,
            compact_library: false,
            guide_button: false,
        }
    }
}

impl BigPictureConfig {
    fn sanitized(self) -> Self {
        Self { screensaver_minutes: self.screensaver_minutes.min(MAX_SCREENSAVER_MINUTES), ..self }
    }
}

/// How the user wants the Home page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HomeConfig {
    /// Parts left out: names from [`HOME_SECTIONS`], and `plugin:<id>` for the part a plugin
    /// adds.
    pub hidden: Vec<String>,
    /// The moving background of the season and of the holidays.
    pub effects: bool,
    /// Let the background follow the weather at `place`. Off until the user turns it on and
    /// names a place: it is the one thing on the Home page that asks a site (Open-Meteo)
    /// about somewhere.
    pub weather: bool,
    pub place: Option<WeatherPlace>,
    /// The games lined up to play next, in order: ids of library games, at most
    /// [`MAX_UP_NEXT`].
    pub up_next: Vec<String>,
}

impl Default for HomeConfig {
    fn default() -> Self {
        Self { hidden: Vec::new(), effects: true, weather: false, place: None, up_next: Vec::new() }
    }
}

impl HomeConfig {
    /// Whether the user left out the part of Home that the plugin `plugin_id` adds.
    pub fn hides_plugin(&self, plugin_id: &str) -> bool {
        self.hidden
            .iter()
            .any(|item| item.strip_prefix(HOME_PLUGIN_PREFIX) == Some(plugin_id))
    }

    /// Forgets that the part of the plugin `plugin_id` was left out (the plugin was removed).
    pub fn forget_plugin(&mut self, plugin_id: &str) {
        self.hidden
            .retain(|item| item.strip_prefix(HOME_PLUGIN_PREFIX) != Some(plugin_id));
    }

    fn sanitized(self) -> Self {
        let place = self.place.and_then(|place| {
            let name: String = place.name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
            let fits = place.latitude.is_finite()
                && place.longitude.is_finite()
                && (-90.0..=90.0).contains(&place.latitude)
                && (-180.0..=180.0).contains(&place.longitude);
            (!name.is_empty() && fits).then(|| WeatherPlace {
                name,
                latitude: (place.latitude * 100.0).round() / 100.0,
                longitude: (place.longitude * 100.0).round() / 100.0,
            })
        });
        // The parts of plugins: well-formed ids only, each once. Whether such a plugin is
        // installed is not checked: an entry for one that is not hides nothing.
        let plugin_parts: BTreeSet<&str> = self
            .hidden
            .iter()
            .filter_map(|item| item.trim().strip_prefix(HOME_PLUGIN_PREFIX))
            .filter(|id| is_valid_plugin_id(id))
            .collect();
        let mut seen = HashSet::new();
        Self {
            hidden: HOME_SECTIONS
                .iter()
                .filter(|choice| self.hidden.iter().any(|item| item.trim() == **choice))
                .map(|choice| choice.to_string())
                .chain(
                    plugin_parts
                        .into_iter()
                        .take(MAX_PLUGIN_STATES)
                        .map(|id| format!("{HOME_PLUGIN_PREFIX}{id}")),
                )
                .collect(),
            effects: self.effects,
            // Without a place there is no weather to ask about
            weather: self.weather && place.is_some(),
            place,
            up_next: self
                .up_next
                .iter()
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty() && id.len() <= 200 && !id.chars().any(char::is_control) && seen.insert(id.clone()))
                .take(MAX_UP_NEXT)
                .collect(),
        }
    }
}

/// The stores whose deals the Store page lists.
pub const DEAL_STORES: [&str; 5] = ["steam", "epic", "gog", "microsoft", "others"];
/// Most deals the user can keep as liked, and most they can hide.
const MAX_LIKED_DEALS: usize = 60;
const MAX_HIDDEN_DEALS: usize = 300;

/// A deal the user liked: enough of it to show it again, to open it and to say when it is
/// about to end, even once the store no longer lists it among its discounts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LikedDeal {
    /// The deal's id, as the Store page knows it: `steam:2406770`.
    pub id: String,
    pub store: String,
    pub title: String,
    /// The store's page of the game. Opening it goes through the same check as any deal:
    /// `https` on the store's own domain.
    pub url: String,
    /// When the offer ends, in milliseconds since the epoch; `None` when the store does not
    /// say.
    pub ends_at: Option<u64>,
}

/// How the user wants the Store page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StoreConfig {
    /// Stores left out, from [`DEAL_STORES`].
    pub hidden_stores: Vec<String>,
    /// Deals the user does not want to see, by id.
    pub hidden_deals: Vec<String>,
    pub liked: Vec<LikedDeal>,
}

impl StoreConfig {
    fn sanitized(self) -> Self {
        let plain = |text: &str, max: usize| -> String { text.trim().chars().filter(|c| !c.is_control()).take(max).collect() };
        let is_id = |id: &str| !id.is_empty() && id.len() <= 120 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'));
        let mut seen = HashSet::new();
        let liked = self
            .liked
            .into_iter()
            .filter_map(|deal| {
                let id = deal.id.trim().to_string();
                let store = deal.store.trim().to_ascii_lowercase();
                let url = plain(&deal.url, 500);
                (is_id(&id) && DEAL_STORES.contains(&store.as_str()) && url.starts_with("https://") && seen.insert(id.clone())).then(|| LikedDeal {
                    id,
                    store,
                    title: plain(&deal.title, 160),
                    url,
                    ends_at: deal.ends_at,
                })
            })
            .take(MAX_LIKED_DEALS)
            .collect();
        let mut seen = HashSet::new();
        Self {
            hidden_stores: DEAL_STORES
                .iter()
                .filter(|choice| self.hidden_stores.iter().any(|item| item.trim() == **choice))
                .map(|choice| choice.to_string())
                .collect(),
            hidden_deals: self
                .hidden_deals
                .iter()
                .map(|id| id.trim().to_string())
                .filter(|id| is_id(id) && seen.insert(id.clone()))
                .take(MAX_HIDDEN_DEALS)
                .collect(),
            liked,
        }
    }
}

/// Most emulators remembered, folders per emulator and extensions per emulator.
const MAX_EMULATORS: usize = 48;
const MAX_EMULATOR_FOLDERS: usize = 16;
const MAX_EMULATOR_EXTENSIONS: usize = 32;
/// Longest command line for starting a game in an emulator.
const MAX_EMULATOR_ARGS_CHARS: usize = 400;

/// An emulator the user told Kanso about, or what they added to one Kanso found by itself
/// (see [`crate::emulators`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EmulatorSetting {
    /// Id of an emulator Kanso knows (`dolphin`), or `custom-…` for one it does not.
    pub id: String,
    /// Name of an emulator Kanso does not know. A known one keeps its own.
    pub name: String,
    /// Its executable. Empty for a known emulator that Kanso found by itself.
    pub exe_path: String,
    /// Folders with its games, besides those the emulator's own settings list.
    pub folders: Vec<String>,
    /// File extensions of its games, without the dot. A known emulator has its own list.
    pub extensions: Vec<String>,
    /// Arguments that start a game, `{rom}` standing for the game file. Empty: the usual
    /// ones of that emulator.
    pub args: String,
}

impl EmulatorSetting {
    fn sanitized(self) -> Option<Self> {
        self.sanitized_on(Os::HERE)
    }

    fn sanitized_on(self, os: Os) -> Option<Self> {
        let id = self.id.trim().to_ascii_lowercase();
        if !is_valid_plugin_id(&id) {
            return None;
        }
        let plain = |text: &str, max: usize| -> String {
            text.trim().chars().filter(|c| !c.is_control()).take(max).collect()
        };
        let mut seen = HashSet::new();
        let folders: Vec<String> = self
            .folders
            .iter()
            .map(|folder| folder.trim().to_string())
            .filter(|folder| {
                !folder.is_empty()
                    && !folder.chars().any(char::is_control)
                    && crate::models::is_absolute_local_path(folder)
                    && seen.insert(normalize_folder_key(folder))
            })
            .take(MAX_EMULATOR_FOLDERS)
            .collect();
        let mut seen = HashSet::new();
        let extensions: Vec<String> = self
            .extensions
            .iter()
            .map(|extension| extension.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|extension| {
                (1..=10).contains(&extension.len())
                    && extension.bytes().all(|b| b.is_ascii_alphanumeric())
                    && seen.insert(extension.clone())
            })
            .take(MAX_EMULATOR_EXTENSIONS)
            .collect();
        let exe_path = plain(&self.exe_path, 1000);
        let exe_path = if !exe_path.is_empty() && crate::models::is_absolute_local_path(&exe_path) {
            exe_path
        } else {
            String::new()
        };
        // An app picked on a Mac: the program inside it is what is kept
        let app = Some(Path::new(&exe_path)).filter(|path| os.is_mac() && crate::mac_bundle::is_app_path(path));
        let exe_path = match app.and_then(crate::emulators::bundle::program_in) {
            Some(program) => program.to_string_lossy().into_owned(),
            None => exe_path,
        };
        // An emulator added as one Kanso did not know, which it has learnt since: it becomes
        // the known one, with that emulator's own name, files and way of finding games. Its name
        // on Windows is known everywhere: settings travel in a backup. The one on a Mac says less,
        // and counts only for a program that is there
        let learnt = Some(&id).filter(|id| id.starts_with("custom-")).and_then(|_| {
            let name = exe_path.rsplit(['\\', '/']).next()?;
            let program = Path::new(&exe_path);
            crate::emulators::identify_name(name).or_else(|| {
                Some(program)
                    .filter(|program| os.is_mac() && program.is_file())
                    .and_then(|program| crate::emulators::identify_on(os, program))
            })
        });
        if let Some(def) = learnt {
            return Some(Self {
                id: def.id.to_string(),
                name: String::new(),
                exe_path,
                folders,
                extensions: Vec::new(),
                args: plain(&self.args, MAX_EMULATOR_ARGS_CHARS),
            });
        }
        Some(Self {
            id,
            name: plain(&self.name, 60),
            exe_path,
            folders,
            extensions,
            args: plain(&self.args, MAX_EMULATOR_ARGS_CHARS),
        })
    }
}

/// Most plugins whose state is remembered.
const MAX_PLUGIN_STATES: usize = 64;
/// Longest value of a plugin setting (an API key, a country code, ...).
const MAX_PLUGIN_SETTING_CHARS: usize = 2000;

/// What the user decided about one plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PluginState {
    pub enabled: bool,
    /// Whether the plugin's short label is shown on the game cards.
    pub show_badge: bool,
    /// Values of the settings the plugin declares (API keys included: like the SteamGridDB
    /// key they never leave this PC except towards the plugin's own service).
    pub settings: BTreeMap<String, String>,
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            enabled: false,
            show_badge: true,
            settings: BTreeMap::new(),
        }
    }
}

/// `true` for a well-formed plugin id: 2–40 lower-case letters, digits and dashes, starting
/// with a letter or digit. Ids double as folder names, so nothing else is accepted.
pub fn is_valid_plugin_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
        // The one word of this shape that every object of the interface already answers to:
        // a plugin by this name could be mistaken for something that is not a plugin
        && id != "constructor"
}

/// Supported sort orders for the library view and smart collections.
pub const LIBRARY_SORTS: [&str; 5] = ["title", "recent", "playtime", "launches", "achievements"];
/// Base library slices a smart collection can start from.
pub const COLLECTION_BASES: [&str; 5] = ["all", "favorites", "recent", "notInstalled", "hidden"];
/// Maximum number of saved smart collections kept in `config.json`.
pub const MAX_COLLECTIONS: usize = 32;
/// Maximum file size accepted when importing a `.kanso-collections.json` file (2 MB).
const MAX_COLLECTIONS_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Match combinators for multi-rule smart collections and list filters.
pub const COLLECTION_MATCH_MODES: [&str; 2] = ["all", "any"];

fn sanitize_collection_platform_list(items: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clean = if let Some(plugin_id) = trimmed.strip_prefix("plugin:") {
            let clean_id = plugin_id.trim().to_ascii_lowercase();
            is_valid_plugin_id(&clean_id).then(|| format!("plugin:{clean_id}"))
        } else {
            crate::models::GamePlatform::parse(trimmed).map(|p| p.as_str().to_string())
        };
        if let Some(val) = clean {
            if seen.insert(val.clone()) {
                out.push(val);
            }
        }
        if out.len() >= 24 {
            break;
        }
    }
    out
}

fn sanitize_collection_string_list(items: &[String], max_len: usize, max_count: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let cleaned: String = raw
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| !c.is_control())
            .take(max_len)
            .collect();
        if cleaned.is_empty() {
            continue;
        }
        if seen.insert(cleaned.to_ascii_lowercase()) {
            out.push(cleaned);
        }
        if out.len() >= max_count {
            break;
        }
    }
    out
}

fn sanitize_collection_status_list(items: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        let norm = if trimmed.eq_ignore_ascii_case("none") {
            Some("none".to_string())
        } else {
            crate::models::GameStatus::parse(trimmed).map(|st| st.as_str().to_string())
        };
        if let Some(val) = norm {
            if seen.insert(val.clone()) {
                out.push(val);
            }
        }
        if out.len() >= 10 {
            break;
        }
    }
    out
}

/// A saved smart collection (dynamic filter + optional boolean rules & sort) stored in
/// `config.json` and shareable as a standalone `.json` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomCollection {
    /// Stable slug (`rpg-backlog`, `co-op-serale`). Generated from `name` if omitted in JSON.
    pub id: String,
    /// Display name shown in the sidebar and Command Palette.
    pub name: String,
    /// Base slice from [`COLLECTION_BASES`].
    pub collection: String,
    /// Optional store/platform filter (`steam`, `gog`, ...).
    pub platform: Option<String>,
    /// Optional genre filter (matched across UI languages via canonical genre keys).
    pub genre: Option<String>,
    /// Optional Steam community tag filter.
    pub tag: Option<String>,
    /// Optional backlog status filter (`backlog`, `playing`, `finished`, `abandoned`, `none`).
    pub status: Option<String>,
    /// Optional search query filter.
    pub query: String,
    /// Optional sort order from [`LIBRARY_SORTS`].
    pub sort: Option<String>,
    /// `"all"` (AND) or `"any"` (OR) across active rule clauses (`"all"` by default).
    pub match_mode: String,
    pub platforms: Vec<String>,
    pub exclude_platforms: Vec<String>,
    pub genres: Vec<String>,
    /// `"any"` or `"all"` across `genres`.
    pub genres_mode: String,
    pub tags: Vec<String>,
    /// `"any"` or `"all"` across `tags`.
    pub tags_mode: String,
    pub exclude_statuses: Vec<String>,
    pub min_playtime_minutes: Option<u32>,
    pub max_playtime_minutes: Option<u32>,
    pub never_played: Option<bool>,
    pub installed: Option<bool>,
}

impl Default for CustomCollection {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            collection: COLLECTION_BASES[0].to_string(),
            platform: None,
            genre: None,
            tag: None,
            status: None,
            query: String::new(),
            sort: None,
            match_mode: "all".to_string(),
            platforms: Vec::new(),
            exclude_platforms: Vec::new(),
            genres: Vec::new(),
            genres_mode: "any".to_string(),
            tags: Vec::new(),
            tags_mode: "any".to_string(),
            exclude_statuses: Vec::new(),
            min_playtime_minutes: None,
            max_playtime_minutes: None,
            never_played: None,
            installed: None,
        }
    }
}

fn slugify_collection_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || matches!(ch, '-' | '_' | '.')) && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed == "constructor" {
        "collection".to_string()
    } else {
        trimmed
    }
}

impl CustomCollection {
    pub fn sanitized(self) -> Option<Self> {
        let plain = |text: &str, max: usize| -> String {
            text.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .filter(|c| !c.is_control())
                .take(max)
                .collect()
        };
        let name = plain(&self.name, 60);
        if name.is_empty() {
            return None;
        }
        let explicit_id = slugify_collection_id(&self.id);
        let id = if explicit_id.is_empty() {
            let from_name = slugify_collection_id(&name);
            if from_name.is_empty() {
                "collection".to_string()
            } else {
                from_name
            }
        } else {
            explicit_id
        };
        let collection = COLLECTION_BASES
            .iter()
            .find(|choice| self.collection.trim().eq_ignore_ascii_case(choice))
            .copied()
            .unwrap_or(COLLECTION_BASES[0])
            .to_string();
        let platform = self
            .platform
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|raw| {
                if let Some(plugin_id) = raw.strip_prefix("plugin:") {
                    let clean_id = plugin_id.trim().to_ascii_lowercase();
                    is_valid_plugin_id(&clean_id).then(|| format!("plugin:{clean_id}"))
                } else {
                    crate::models::GamePlatform::parse(raw).map(|p| p.as_str().to_string())
                }
            });
        let genre = self
            .genre
            .as_deref()
            .map(|g| plain(g, 40))
            .filter(|g| !g.is_empty());
        let tag = self
            .tag
            .as_deref()
            .map(|t| plain(t, 60))
            .filter(|t| !t.is_empty());
        let status = self.status.as_deref().map(str::trim).and_then(|raw| {
            if raw.eq_ignore_ascii_case("none") {
                Some("none".to_string())
            } else {
                crate::models::GameStatus::parse(raw).map(|st| st.as_str().to_string())
            }
        });
        let query = plain(&self.query, 80);
        let sort = self
            .sort
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| LIBRARY_SORTS.contains(&s.as_str()));

        let match_mode = if self.match_mode.trim().eq_ignore_ascii_case("any") {
            "any".to_string()
        } else {
            "all".to_string()
        };
        let platforms = sanitize_collection_platform_list(&self.platforms);
        let exclude_platforms = sanitize_collection_platform_list(&self.exclude_platforms);
        let genres = sanitize_collection_string_list(&self.genres, 40, 24);
        let genres_mode = if self.genres_mode.trim().eq_ignore_ascii_case("all") {
            "all".to_string()
        } else {
            "any".to_string()
        };
        let tags = sanitize_collection_string_list(&self.tags, 60, 24);
        let tags_mode = if self.tags_mode.trim().eq_ignore_ascii_case("all") {
            "all".to_string()
        } else {
            "any".to_string()
        };
        let exclude_statuses = sanitize_collection_status_list(&self.exclude_statuses);
        let mut min_playtime_minutes = self.min_playtime_minutes.map(|m| m.min(60_000_000));
        let mut max_playtime_minutes = self.max_playtime_minutes.map(|m| m.min(60_000_000));
        if let (Some(min_m), Some(max_m)) = (min_playtime_minutes, max_playtime_minutes) {
            if min_m > max_m {
                min_playtime_minutes = Some(max_m);
                max_playtime_minutes = Some(min_m);
            }
        }

        Some(Self {
            id,
            name,
            collection,
            platform,
            genre,
            tag,
            status,
            query,
            sort,
            match_mode,
            platforms,
            exclude_platforms,
            genres,
            genres_mode,
            tags,
            tags_mode,
            exclude_statuses,
            min_playtime_minutes,
            max_playtime_minutes,
            never_played: self.never_played,
            installed: self.installed,
        })
    }
}

/// Sanitizes and deduplicates a list of smart collections, assigning unique suffixes if two
/// hand-written entries omit `id` and happen to slugify to the same string.
pub fn sanitize_collections(items: Vec<CustomCollection>) -> Vec<CustomCollection> {
    let mut used_ids = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let had_explicit_id = !slugify_collection_id(&raw.id).is_empty();
        let Some(mut clean) = raw.sanitized() else {
            continue;
        };
        if !used_ids.insert(clean.id.clone()) {
            if had_explicit_id {
                continue;
            }
            let base = clean.id.clone();
            let mut suffix = 2usize;
            loop {
                let candidate = format!("{base}-{suffix}");
                if used_ids.insert(candidate.clone()) {
                    clean.id = candidate;
                    break;
                }
                suffix += 1;
            }
        }
        out.push(clean);
        if out.len() >= MAX_COLLECTIONS {
            break;
        }
    }
    out
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollectionsEnvelope {
    #[serde(default = "default_collections_version")]
    kanso_collections: u32,
    collections: Vec<CustomCollection>,
}

fn default_collections_version() -> u32 {
    1
}

/// Exports smart collections to a standalone `.json` file (`{ "kansoCollections": 1, "collections": [...] }`).
pub fn export_collections_file(collections: &[CustomCollection], dest: &Path) -> Result<usize, String> {
    let raw = dest.to_string_lossy();
    let is_json = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if crate::models::is_unc_path_str(&raw) || !is_json {
        return Err(format!("{} {}", T::CannotSave.s(), dest.display()));
    }
    let clean = sanitize_collections(collections.to_vec());
    let count = clean.len();
    let payload = CollectionsEnvelope {
        kanso_collections: 1,
        collections: clean,
    };
    let serialized = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("{} {}: {e}", T::CannotCreateFolder.s(), parent.display()))?;
        }
    }
    let content = format!("{serialized}\n");
    crate::models::write_bytes_atomic(dest, content.as_bytes())
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;
    Ok(count)
}

/// Reads smart collections from a `.json` file (either `{ "kansoCollections": 1, "collections": [...] }`
/// or a plain `[...]` JSON array).
pub fn import_collections_file(source: &Path) -> Result<Vec<CustomCollection>, String> {
    let raw_path = source.to_string_lossy();
    if crate::models::is_unc_path_str(&raw_path) {
        return Err(format!("{} {}", T::CannotRead.s(), source.display()));
    }
    let meta = fs::metadata(source)
        .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), source.display()))?;
    if meta.len() > MAX_COLLECTIONS_FILE_BYTES {
        return Err(format!("{} {}", T::InvalidFormat.s(), source.display()));
    }
    let text = fs::read_to_string(source)
        .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), source.display()))?;
    parse_collections_json(&text)
        .map_err(|detail| format!("{} {}: {detail}", T::InvalidFormat.s(), source.display()))
}

/// Parses smart collections JSON from a string.
pub fn parse_collections_json(raw: &str) -> Result<Vec<CustomCollection>, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let raw_items: Vec<CustomCollection> = match value {
        serde_json::Value::Array(_) => serde_json::from_value(value).map_err(|e| e.to_string())?,
        serde_json::Value::Object(_) => {
            let env: CollectionsEnvelope =
                serde_json::from_value(value).map_err(|e| e.to_string())?;
            if env.kanso_collections > 1 {
                return Err(format!("kansoCollections {} (max 1)", env.kanso_collections));
            }
            env.collections
        }
        _ => return Err("expected JSON object or array".to_string()),
    };
    Ok(sanitize_collections(raw_items))
}

/// User configuration persisted locally inside the OS AppData directory (`config.json`).
/// API keys are never stored in repository `.env` files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    /// Optional SteamGridDB API key configured by the user in Settings.
    pub steamgriddb_api_key: String,
    /// User-added directories scanned for standalone `.exe` games.
    pub custom_folders: Vec<String>,
    /// User-added individual game `.exe` paths managed manually.
    pub custom_executables: Vec<String>,
    /// Whether Kanso should minimize to the system tray when launching a game.
    pub minimize_to_tray_on_launch: bool,
    /// Interface language (`it`, `en`, `es`, `ru`). `None` until the user or the first-run
    /// detection picks one.
    pub language: Option<String>,
    /// Id of the selected theme; `None` means the built-in default.
    pub theme_id: Option<String>,
    pub accessibility: AccessibilityConfig,
    /// Whether Kanso measures play time for the games whose store does not expose it.
    pub track_playtime: bool,
    /// Per-plugin choices, by plugin id. A plugin without an entry uses its own default.
    pub plugins: BTreeMap<String, PluginState>,
    /// How much the interface moves: `theme` (as the active theme says), `off`, `subtle`,
    /// `smooth` or `lively`.
    pub animations: String,
    /// What a cover tells about its game under the pointer, from [`CARD_INFO_CHOICES`]. An
    /// empty list is a choice too: the title alone.
    pub card_info: Vec<String>,
    /// Parts of the side panel the user hid, from [`HIDEABLE_SECTIONS`]. With the Home page
    /// hidden, Kanso opens on the library.
    pub hidden_sections: Vec<String>,
    /// How the user wants the Home page.
    pub home: HomeConfig,
    /// How the user wants the Store page.
    pub store: StoreConfig,
    /// The news sources the user chose, by id; `None` until they choose, and then the News
    /// page reads the sources of the interface's language.
    pub news_sources: Option<Vec<String>>,
    /// Feeds the user added by hand, read along with the sources chosen.
    pub news_feeds: Vec<crate::news::CustomFeed>,
    /// Whether Kanso may ask NVIDIA's public repository which version of DLSS is the newest
    /// and download its libraries from there. Off until the user turns it on: with it off
    /// Kanso only reads the versions in the games' folders and contacts nobody about DLSS.
    pub dlss_updates: bool,
    /// Emulators added by the user, and folders added to the ones Kanso found.
    pub emulators: Vec<EmulatorSetting>,
    /// The user says they have Xbox Game Pass for PC, linked to their Battle.net account:
    /// the games it makes installable there are listed (see
    /// [`crate::battlenet_account::game_pass_games`]). Kanso cannot find this out by itself.
    pub has_game_pass: bool,
    /// The user asked for the games of the Game Pass catalog for PC to be listed as not
    /// installed (see [`crate::gamepass`]): a few hundred games, from Microsoft's public
    /// catalog.
    pub game_pass_catalog: bool,
    /// Whether Kanso checks GitHub Releases on startup and offers to install newer versions
    /// in-app. On by default; can be turned off in Settings → General.
    pub check_for_updates: bool,
    /// A release version (`X.Y.Z`) the user chose to skip so the prompt stays quiet until a
    /// newer version comes out.
    pub skipped_update_version: Option<String>,
    /// Saved smart collections (dynamic filters + optional sort) shown in the sidebar.
    pub collections: Vec<CustomCollection>,
    /// Whether connected gamepads/controllers can navigate the launcher UI.
    pub gamepad_navigation: bool,
    /// Whether clicking the Genres heading in the sidebar also unfolds the genres list
    /// alongside opening the Genres grid. On by default; when turned off in Settings, the
    /// list unfolds only via its chevron button.
    pub expand_genres_on_click: bool,
    /// Whether opening a game sheet while the window is not maximized/fullscreen uses compact
    /// essentials-only mode. On by default; can be toggled in Settings → General.
    pub compact_detail_windowed: bool,
    /// How the user wants Big Picture.
    pub big_picture: BigPictureConfig,
    /// Store / source scanner IDs skipped during library scans (from [`SCANNABLE_PLATFORMS`]).
    pub disabled_scanners: Vec<String>,
    /// Periodic automated backup snapshot schedule, retention, and optional custom folder.
    pub auto_backup: AutoBackupConfig,
    /// Default format, column set, and card privacy options for catalog exports.
    pub export_defaults: ExportDefaultsConfig,
    /// Whether enabled plugins automatically populate entries in the background.
    pub plugin_background_fill: bool,
    /// Delay in milliseconds between consecutive background plugin queue requests (`150..=10000`).
    pub plugin_batch_pause_ms: u32,
}

/// Platform / source IDs that can be individually toggled on or off in Settings → Library.
pub const SCANNABLE_PLATFORMS: [&str; 14] = [
    "steam",
    "epic",
    "gog",
    "ubisoft",
    "ea",
    "Battle.net",
    "xbox",
    "amazon",
    "rockstar",
    "riot",
    "hoyoplay",
    "emulators",
    "customFolders",
    "customExecutables",
];

fn normalize_scanner_id(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("battlenet") {
        return Some("Battle.net");
    }
    if trimmed.eq_ignore_ascii_case("custom_folders") || trimmed.eq_ignore_ascii_case("customfolders") {
        return Some("customFolders");
    }
    if trimmed.eq_ignore_ascii_case("custom_executables")
        || trimmed.eq_ignore_ascii_case("customexecutables")
    {
        return Some("customExecutables");
    }
    SCANNABLE_PLATFORMS
        .iter()
        .find(|known| known.eq_ignore_ascii_case(trimmed))
        .copied()
}

/// Periodic automated backup settings (`config.json` `"autoBackup"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoBackupConfig {
    /// Whether periodic snapshot creation runs automatically on startup / hourly checks.
    pub enabled: bool,
    /// Minimum hours between automatic snapshots (`1..=2160`, i.e. 1 hour to 90 days).
    pub interval_hours: u32,
    /// Maximum automatic snapshots kept in the folder before oldest ones rotate (`2..=30`).
    pub max_snapshots: u32,
    /// Optional custom folder path (`None` uses the default `backups/` subfolder).
    pub custom_dir: Option<String>,
}

impl Default for AutoBackupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_hours: 168,
            max_snapshots: 5,
            custom_dir: None,
        }
    }
}

impl AutoBackupConfig {
    pub fn sanitized(self) -> Self {
        let custom_dir = self
            .custom_dir
            .as_deref()
            .map(str::trim)
            .filter(|p| {
                !p.is_empty()
                    && !crate::models::is_unc_path_str(p)
                    && !p.chars().any(char::is_control)
            })
            .map(|p| p.chars().take(520).collect());
        Self {
            enabled: self.enabled,
            interval_hours: self.interval_hours.clamp(1, 2160),
            max_snapshots: self.max_snapshots.clamp(2, 30),
            custom_dir,
        }
    }
}

/// Default catalog export preferences (`config.json` `"exportDefaults"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportDefaultsConfig {
    pub format: String,
    pub columns: Vec<String>,
    pub include_notes_in_share: bool,
}

impl Default for ExportDefaultsConfig {
    fn default() -> Self {
        Self {
            format: crate::export::ExportFormat::Markdown.as_str().to_string(),
            columns: crate::export::DEFAULT_EXPORT_COLUMNS
                .iter()
                .map(|c| (*c).to_string())
                .collect(),
            include_notes_in_share: false,
        }
    }
}

impl ExportDefaultsConfig {
    pub fn sanitized(self) -> Self {
        let format = crate::export::ExportFormat::parse(&self.format)
            .unwrap_or(crate::export::ExportFormat::Markdown)
            .as_str()
            .to_string();
        let columns = crate::export::normalize_export_columns(&self.columns)
            .into_iter()
            .map(str::to_string)
            .collect();
        Self {
            format,
            columns,
            include_notes_in_share: self.include_notes_in_share,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            steamgriddb_api_key: String::new(),
            custom_folders: Vec::new(),
            custom_executables: Vec::new(),
            minimize_to_tray_on_launch: false,
            language: None,
            theme_id: None,
            accessibility: AccessibilityConfig::default(),
            track_playtime: true,
            plugins: BTreeMap::new(),
            animations: ANIMATION_CHOICES[0].to_string(),
            card_info: CARD_INFO_DEFAULT.iter().map(|item| item.to_string()).collect(),
            hidden_sections: Vec::new(),
            home: HomeConfig::default(),
            store: StoreConfig::default(),
            news_sources: None,
            news_feeds: Vec::new(),
            dlss_updates: false,
            emulators: Vec::new(),
            has_game_pass: false,
            game_pass_catalog: false,
            check_for_updates: true,
            skipped_update_version: None,
            collections: Vec::new(),
            gamepad_navigation: true,
            expand_genres_on_click: true,
            compact_detail_windowed: true,
            big_picture: BigPictureConfig::default(),
            disabled_scanners: Vec::new(),
            auto_backup: AutoBackupConfig::default(),
            export_defaults: ExportDefaultsConfig::default(),
            plugin_background_fill: true,
            plugin_batch_pause_ms: 850,
        }
    }
}

impl AppConfig {
    /// Returns `true` when a non-empty SteamGridDB API key has been configured.
    pub fn has_api_key(&self) -> bool {
        !self.steamgriddb_api_key.trim().is_empty()
    }

    /// The configured interface language, if it is one Kanso supports.
    pub fn lang(&self) -> Option<Lang> {
        self.language.as_deref().and_then(Lang::from_code)
    }

    /// Returns `true` when the given source scanner (`steam`, `amazon`, `customFolders`, ...)
    /// is disabled by the user in Settings.
    pub fn is_scanner_disabled(&self, id: &str) -> bool {
        let Some(canonical) = normalize_scanner_id(id) else {
            return false;
        };
        self.disabled_scanners
            .iter()
            .filter_map(|item| normalize_scanner_id(item))
            .any(|item| item == canonical)
    }

    /// Normalizes fields by trimming whitespace and deduplicating custom folder paths.
    pub fn sanitized(self) -> Self {
        let mut seen = HashSet::new();
        let mut folders = Vec::new();
        for folder in self.custom_folders {
            let trimmed = folder.trim().to_string();
            if !crate::models::is_absolute_local_path(&trimmed) {
                continue;
            }
            let dedup_key = normalize_folder_key(&trimmed);
            if seen.insert(dedup_key) {
                folders.push(trimmed);
            }
        }
        let mut seen_exes = HashSet::new();
        let mut executables = Vec::new();
        for exe in self.custom_executables {
            let trimmed = exe.trim().to_string();
            if trimmed.chars().count() > 520
                || trimmed.chars().any(char::is_control)
                || !crate::models::is_absolute_local_path(&trimmed)
            {
                continue;
            }
            let dedup_key = trimmed.replace('\\', "/").to_lowercase();
            if seen_exes.insert(dedup_key) {
                executables.push(trimmed);
                if executables.len() >= 500 {
                    break;
                }
            }
        }

        Self {
            steamgriddb_api_key: self.steamgriddb_api_key.trim().to_string(),
            custom_folders: folders,
            custom_executables: executables,
            minimize_to_tray_on_launch: self.minimize_to_tray_on_launch,
            // Unsupported codes are dropped rather than stored
            language: self
                .language
                .as_deref()
                .and_then(Lang::from_code)
                .map(|lang| lang.code().to_string()),
            theme_id: self
                .theme_id
                .map(|id| id.trim().to_string())
                .filter(|id| !id.is_empty()),
            accessibility: self.accessibility.sanitized(),
            track_playtime: self.track_playtime,
            // Anything else is not a choice: back to what the theme says
            animations: Some(self.animations.trim().to_ascii_lowercase())
                .filter(|choice| ANIMATION_CHOICES.contains(&choice.as_str()))
                .unwrap_or_else(|| ANIMATION_CHOICES[0].to_string()),
            // Known names only, once each, in the order Kanso shows them
            card_info: CARD_INFO_CHOICES
                .iter()
                .filter(|choice| self.card_info.iter().any(|item| item.trim() == **choice))
                .map(|choice| choice.to_string())
                .collect(),
            hidden_sections: HIDEABLE_SECTIONS
                .iter()
                .filter(|choice| self.hidden_sections.iter().any(|item| item.trim() == **choice))
                .map(|choice| choice.to_string())
                .collect(),
            home: self.home.sanitized(),
            store: self.store.sanitized(),
            // Only sources Kanso knows, each once, in the order Kanso lists them
            news_sources: self.news_sources.map(|chosen| {
                crate::news::NEWS_SOURCES
                    .iter()
                    .filter(|source| chosen.iter().any(|id| id.trim() == source.id))
                    .map(|source| source.id.to_string())
                    .collect()
            }),
            news_feeds: {
                let mut seen = HashSet::new();
                self.news_feeds
                    .into_iter()
                    .filter_map(crate::news::CustomFeed::sanitized)
                    .filter(|feed| seen.insert(feed.url.clone()))
                    .take(crate::news::MAX_CUSTOM_FEEDS)
                    .collect()
            },
            dlss_updates: self.dlss_updates,
            emulators: {
                // One entry per emulator: a later one with the same id is a leftover
                let mut seen = HashSet::new();
                self.emulators
                    .into_iter()
                    .filter_map(EmulatorSetting::sanitized)
                    .filter(|emulator| seen.insert(emulator.id.clone()))
                    .take(MAX_EMULATORS)
                    .collect()
            },
            has_game_pass: self.has_game_pass,
            game_pass_catalog: self.game_pass_catalog,
            check_for_updates: self.check_for_updates,
            skipped_update_version: self
                .skipped_update_version
                .as_deref()
                .and_then(crate::updater::AppVersion::parse)
                .map(|v| v.to_string()),
            collections: sanitize_collections(self.collections),
            gamepad_navigation: self.gamepad_navigation,
            expand_genres_on_click: self.expand_genres_on_click,
            compact_detail_windowed: self.compact_detail_windowed,
            big_picture: self.big_picture.sanitized(),
            disabled_scanners: SCANNABLE_PLATFORMS
                .iter()
                .filter(|known| {
                    self.disabled_scanners
                        .iter()
                        .filter_map(|raw| normalize_scanner_id(raw))
                        .any(|norm| norm == **known)
                })
                .map(|known| known.to_string())
                .collect(),
            auto_backup: self.auto_backup.sanitized(),
            export_defaults: self.export_defaults.sanitized(),
            plugin_background_fill: self.plugin_background_fill,
            plugin_batch_pause_ms: self.plugin_batch_pause_ms.clamp(150, 10_000),
            plugins: self
                .plugins
                .into_iter()
                .filter(|(id, _)| is_valid_plugin_id(id))
                .take(MAX_PLUGIN_STATES)
                .map(|(id, state)| {
                    let settings = state
                        .settings
                        .into_iter()
                        .filter(|(key, _)| !key.is_empty() && key.len() <= 40)
                        .map(|(key, value)| {
                            let value: String =
                                value.trim().chars().take(MAX_PLUGIN_SETTING_CHARS).collect();
                            (key, value)
                        })
                        .collect();
                    (id, PluginState { settings, ..state })
                })
                .collect(),
        }
    }

    /// Loads `AppConfig` from disk, returning `AppConfig::default()` if the file does not exist yet.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("{} {}: {e}", T::CannotRead.s(), path.display()))?;
        let parsed: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("{} {}: {e}", T::InvalidFormat.s(), path.display()))?;
        Ok(parsed.sanitized())
    }

    /// Saves the sanitized `AppConfig` to disk, creating parent directories if needed.
    pub fn save_to_file(&self, path: &Path) -> Result<Self, String> {
        let clean = self.clone().sanitized();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("{} {}: {e}", T::CannotCreateFolder.s(), parent.display())
            })?;
        }
        let serialized = serde_json::to_string_pretty(&clean)
            .map_err(|e| format!("{} config.json: {e}", T::CannotSave.s()))?;
        // Write to a sibling file and rename over the target: a crash mid-write can no longer
        // leave a truncated config.json (and with it a lost API key) behind
        crate::models::write_bytes_atomic(path, serialized.as_bytes())
            .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), path.display()))?;
        Ok(clean)
    }
}

fn normalize_folder_key(path: &str) -> String {
    path.replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn saves_and_loads_sanitized_config() {
        let dir = tempdir().expect("tempdir");
        let cfg_path = dir.path().join("appdata").join("config.json");

        // Missing file returns default config without error
        let initial = AppConfig::load_from_file(&cfg_path).expect("default config");
        assert!(!initial.has_api_key());
        assert!(initial.custom_folders.is_empty());

        let input = AppConfig {
            store: StoreConfig::default(),
            dlss_updates: true,
            news_sources: Some(vec![" pcgamer ".to_string(), "no-such-site".to_string(), "pcgamer".to_string()]),
            news_feeds: vec![
                crate::news::CustomFeed { name: " Mine ".to_string(), url: "https://www.example.org/feed".to_string(), ..Default::default() },
                crate::news::CustomFeed { name: "Again".to_string(), url: "https://www.example.org/feed".to_string(), ..Default::default() },
                crate::news::CustomFeed { name: "Plain".to_string(), url: "http://www.example.org/feed".to_string(), ..Default::default() },
            ],
            steamgriddb_api_key: "  sgdb_secret_key_123  ".to_string(),
            custom_folders: vec![
                r"D:\Games\".to_string(),
                r"d:/games".to_string(),
                "  ".to_string(),
                r"E:\IndieGames".to_string(),
            ],
            minimize_to_tray_on_launch: true,
            language: Some("EN-us".to_string()),
            theme_id: Some("  nord ".to_string()),
            accessibility: AccessibilityConfig {
                text_scale: 400,
                high_contrast: true,
                readable_font: Some(" OpenDyslexic ".to_string()),
                ..AccessibilityConfig::default()
            },
            track_playtime: false,
            has_game_pass: true,
            game_pass_catalog: true,
            check_for_updates: false,
            skipped_update_version: Some(" v0.3.0 ".to_string()),
            animations: " Lively ".to_string(),
            emulators: vec![
                EmulatorSetting {
                    id: " Dolphin ".to_string(),
                    exe_path: r" D:\Emu\Dolphin\Dolphin.exe ".to_string(),
                    folders: vec![r"D:\Roms\Wii".to_string(), r"d:/roms/wii/".to_string(), " ".to_string()],
                    extensions: vec![".ISO".to_string(), "rvz".to_string(), "iso".to_string(), "a b".to_string()],
                    args: " -b -e {rom}\n ".to_string(),
                    ..EmulatorSetting::default()
                },
                // The same emulator again, and an id that is not one
                EmulatorSetting { id: "dolphin".to_string(), ..EmulatorSetting::default() },
                EmulatorSetting { id: "../escape".to_string(), ..EmulatorSetting::default() },
                // Added by hand when Kanso did not know it, known since
                EmulatorSetting {
                    id: "custom-shadps4".to_string(),
                    name: "shadPS4".to_string(),
                    exe_path: r"D:\shadPS4\shadPS4.exe".to_string(),
                    folders: vec![r"D:\Giochi PS4".to_string()],
                    extensions: vec!["bin".to_string()],
                    ..EmulatorSetting::default()
                },
                // One Kanso still does not know stays as the user described it
                EmulatorSetting {
                    id: "custom-openbor".to_string(),
                    name: " OpenBOR ".to_string(),
                    exe_path: r"D:\OpenBOR\OpenBOR.exe".to_string(),
                    extensions: vec!["pak".to_string()],
                    ..EmulatorSetting::default()
                },
            ],
            hidden_sections: vec![" tags ".to_string(), "library".to_string(), "home".to_string(), "tags".to_string()],
            home: HomeConfig {
                hidden: [
                    "plugin:steam-news", "deals", "everything", "plugin:../../etc", " plugin:daily-pick ", "resume",
                    "plugin:", "plugin:Daily Pick", "plugins", "plugin:steam-news", "PLUGIN:x1",
                ]
                .map(str::to_string)
                .to_vec(),
                effects: false,
                weather: true,
                place: Some(WeatherPlace { name: "  Torino\n ".to_string(), latitude: 45.070_312, longitude: 7.686_856 }),
                up_next: ["steam:1", " steam:2 ", "steam:1", "", "gog:3", "epic:4", "ea:5", "xbox:6"].map(str::to_string).to_vec(),
            },
            card_info: vec![
                "badges".to_string(),
                " genres ".to_string(),
                "badges".to_string(),
                "<b>".to_string(),
            ],
            plugins: BTreeMap::from([
                (
                    "price-history".to_string(),
                    PluginState {
                        enabled: true,
                        show_badge: false,
                        settings: BTreeMap::from([
                            ("apiKey".to_string(), "  itad-key  ".to_string()),
                            (String::new(), "dropped".to_string()),
                        ]),
                    },
                ),
                ("../escape".to_string(), PluginState::default()),
            ]),
            collections: vec![
                CustomCollection {
                    id: String::new(),
                    name: "  GDR   Backlog ".to_string(),
                    collection: " ALL ".to_string(),
                    platform: Some("Steam".to_string()),
                    genre: Some(" GDR ".to_string()),
                    tag: None,
                    status: Some("backlog".to_string()),
                    query: String::new(),
                    sort: Some("Playtime".to_string()),
                    ..Default::default()
                },
                CustomCollection {
                    name: "   ".to_string(),
                    ..Default::default()
                },
            ],
            gamepad_navigation: false,
            expand_genres_on_click: false,
            compact_detail_windowed: false,
            big_picture: BigPictureConfig {
                start_in: true,
                sounds: false,
                screensaver_minutes: 9_000,
                compact_library: true,
                guide_button: true,
            },
            ..AppConfig::default()
        };

        let saved = input.save_to_file(&cfg_path).expect("save config");
        assert!(!initial.dlss_updates, "asking NVIDIA about DLSS is off until the user turns it on");
        assert!(saved.dlss_updates);
        assert_eq!(initial.news_sources, None, "no choice yet: the sources of the language");
        assert_eq!(saved.news_sources.as_deref(), Some(&["pcgamer".to_string()][..]), "known sources only, each once");
        assert_eq!(saved.news_feeds.len(), 1, "feeds added by hand: https only, each once");
        assert_eq!(saved.news_feeds[0].name, "Mine");
        assert_eq!(saved.steamgriddb_api_key, "sgdb_secret_key_123");
        assert_eq!(saved.custom_folders, vec![r"D:\Games\", r"E:\IndieGames"]);
        assert!(saved.has_api_key());
        assert_eq!(saved.language.as_deref(), Some("en"));
        assert_eq!(saved.lang(), Some(Lang::En));
        assert_eq!(saved.theme_id.as_deref(), Some("nord"));
        assert_eq!(saved.accessibility.text_scale, 160, "clamped");
        assert!(saved.accessibility.high_contrast && !saved.accessibility.reduce_motion);
        assert_eq!(saved.accessibility.readable_font.as_deref(), Some("opendyslexic"));

        assert!(!saved.track_playtime);
        assert_eq!(saved.card_info, ["genres", "badges"], "known names, once, in Kanso's order");
        assert_eq!(saved.hidden_sections, ["home", "tags"], "only what can be hidden, once each");
        assert_eq!(
            saved.home.hidden,
            ["resume", "deals", "plugin:daily-pick", "plugin:steam-news"],
            "known parts of Home, in Kanso's order, then the parts of plugins by id, each once"
        );
        assert!(saved.home.hides_plugin("daily-pick") && saved.home.hides_plugin("steam-news"));
        assert!(!saved.home.hides_plugin("play-tonight") && !saved.home.hides_plugin("deals"));
        let mut forgotten = saved.home.clone();
        forgotten.forget_plugin("steam-news");
        assert_eq!(forgotten.hidden, ["resume", "deals", "plugin:daily-pick"]);
        assert!(!saved.home.effects && saved.home.weather);
        assert_eq!(
            saved.home.place,
            Some(WeatherPlace { name: "Torino".to_string(), latitude: 45.07, longitude: 7.69 }),
            "a place is kept coarse: about a kilometre"
        );
        assert_eq!(saved.home.up_next, ["steam:1", "steam:2", "gog:3", "epic:4", "ea:5"], "five at most, each once");
        // The Store page: known stores, plain ids, liked deals that can be opened safely
        let store = AppConfig {
            store: StoreConfig {
                hidden_stores: vec!["gog".to_string(), "amazon".to_string(), "steam".to_string()],
                hidden_deals: vec![" steam:10 ".to_string(), "steam:10".to_string(), "x y".to_string(), "<b>".to_string(), "gog:1207".to_string()],
                liked: vec![
                    LikedDeal { id: "steam:2406770".to_string(), store: "Steam".to_string(), title: "  Hades\u{7} II ".to_string(), url: "https://store.steampowered.com/app/2406770".to_string(), ends_at: Some(1_795_208_400_000) },
                    LikedDeal { id: "steam:2406770".to_string(), store: "steam".to_string(), title: "again".to_string(), url: "https://store.steampowered.com/app/2406770".to_string(), ends_at: None },
                    LikedDeal { id: "gog:1".to_string(), store: "gog".to_string(), title: "Plain link".to_string(), url: "http://www.gog.com/game/x".to_string(), ends_at: None },
                    LikedDeal { id: "x:1".to_string(), store: "elsewhere".to_string(), title: "Unknown store".to_string(), url: "https://example.com".to_string(), ends_at: None },
                ],
            },
            ..AppConfig::default()
        }
        .sanitized()
        .store;
        assert_eq!(store.hidden_stores, ["steam", "gog"]);
        assert_eq!(store.hidden_deals, ["steam:10", "gog:1207"]);
        assert_eq!(
            store.liked,
            [LikedDeal { id: "steam:2406770".to_string(), store: "steam".to_string(), title: "Hades II".to_string(), url: "https://store.steampowered.com/app/2406770".to_string(), ends_at: Some(1_795_208_400_000) }],
            "each once; a link that is not https, or a store Kanso does not list, is dropped"
        );
        // Weather with no place, or a place that is not one, is no weather
        let nowhere = AppConfig { home: HomeConfig { weather: true, ..HomeConfig::default() }, ..AppConfig::default() }.sanitized();
        assert!(!nowhere.home.weather && nowhere.home.effects, "the seasonal background is on until switched off");
        let off_the_map = AppConfig {
            home: HomeConfig { weather: true, place: Some(WeatherPlace { name: "X".to_string(), latitude: 123.0, longitude: 0.0 }), ..HomeConfig::default() },
            ..AppConfig::default()
        }
        .sanitized();
        assert_eq!((off_the_map.home.weather, off_the_map.home.place), (false, None));
        assert_eq!(
            saved.emulators[..1],
            [EmulatorSetting {
                id: "dolphin".to_string(),
                name: String::new(),
                exe_path: r"D:\Emu\Dolphin\Dolphin.exe".to_string(),
                folders: vec![r"D:\Roms\Wii".to_string()],
                extensions: vec!["iso".to_string(), "rvz".to_string()],
                args: "-b -e {rom}".to_string(),
            }]
        );
        assert_eq!(
            saved.emulators[1..],
            [
                EmulatorSetting {
                    id: "shadps4".to_string(),
                    exe_path: r"D:\shadPS4\shadPS4.exe".to_string(),
                    folders: vec![r"D:\Giochi PS4".to_string()],
                    ..EmulatorSetting::default()
                },
                EmulatorSetting {
                    id: "custom-openbor".to_string(),
                    name: "OpenBOR".to_string(),
                    exe_path: r"D:\OpenBOR\OpenBOR.exe".to_string(),
                    extensions: vec!["pak".to_string()],
                    ..EmulatorSetting::default()
                },
            ]
        );
        assert_eq!(saved.plugins.len(), 1, "ids that are not plain names are dropped");
        let plugin = &saved.plugins["price-history"];
        assert!(plugin.enabled && !plugin.show_badge);
        assert_eq!(
            plugin.settings,
            BTreeMap::from([("apiKey".to_string(), "itad-key".to_string())])
        );

        let reloaded = AppConfig::load_from_file(&cfg_path).expect("reload config");
        assert_eq!(reloaded, saved);

        // A config written before these settings existed, and an unknown font name
        fs::write(&cfg_path, r#"{"steamgriddbApiKey":"k","language":"it"}"#).unwrap();
        let old = AppConfig::load_from_file(&cfg_path).expect("old config");
        assert_eq!(old.accessibility, AccessibilityConfig::default());
        assert!(old.track_playtime, "measuring play time is on unless switched off");
        assert!(old.check_for_updates, "checking for updates is on unless switched off");
        assert!(old.gamepad_navigation, "gamepad navigation is on unless switched off");
        assert!(old.expand_genres_on_click, "genres list unfolds on click unless switched off");
        assert!(old.compact_detail_windowed, "windowed game sheet opens compact unless switched off");
        assert_eq!(
            old.big_picture,
            BigPictureConfig {
                start_in: false,
                sounds: true,
                screensaver_minutes: 5,
                compact_library: false,
                guide_button: false,
            },
            "Kanso opens on the desktop view until asked otherwise"
        );
        assert!(old.collections.is_empty());
        assert_eq!(old.skipped_update_version, None);
        assert!(!saved.check_for_updates);
        assert!(!saved.gamepad_navigation);
        assert!(!saved.expand_genres_on_click);
        assert!(!saved.compact_detail_windowed);
        assert_eq!(
            saved.big_picture,
            BigPictureConfig {
                start_in: true,
                sounds: false,
                screensaver_minutes: MAX_SCREENSAVER_MINUTES,
                compact_library: true,
                guide_button: true,
            }
        );
        assert_eq!(saved.collections.len(), 1);
        assert_eq!(saved.collections[0].id, "gdr-backlog");
        assert_eq!(saved.collections[0].platform.as_deref(), Some("steam"));
        assert_eq!(saved.collections[0].sort.as_deref(), Some("playtime"));
        assert_eq!(saved.skipped_update_version.as_deref(), Some("0.3.0"));
        assert!(old.plugins.is_empty());
        let odd = AppConfig {
            accessibility: AccessibilityConfig {
                text_scale: 10,
                readable_font: Some("comic sans".to_string()),
                ..AccessibilityConfig::default()
            },
            skipped_update_version: Some("not-a-version".to_string()),
            ..old
        }
        .sanitized();
        assert_eq!(odd.accessibility.text_scale, 80);
        assert_eq!(odd.accessibility.readable_font, None);
        assert_eq!(odd.skipped_update_version, None);
    }
    #[test]
    fn the_cover_tells_the_usual_three_things_until_the_user_chooses() {
        // A config.json written before the setting existed
        let old: AppConfig = serde_json::from_str("{}").expect("old config");
        assert_eq!(old.sanitized().card_info, ["genres", "playtime", "badges"]);
        // Nothing at all is a choice, not a missing value
        let bare: AppConfig = serde_json::from_str(r#"{"cardInfo": []}"#).expect("bare config");
        assert!(bare.sanitized().card_info.is_empty());
        let all: AppConfig = serde_json::from_str(
            r#"{"cardInfo": ["badges", "achievements", "status", "lastPlayed", "playtime", "tags", "genres", "url(x)"]}"#,
        )
        .expect("full config");
        assert_eq!(all.sanitized().card_info, CARD_INFO_CHOICES);
    }

    #[test]
    fn exports_and_imports_smart_collections_json() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("collections.kanso-collections.json");
        let list = vec![
            CustomCollection {
                id: String::new(),
                name: "Co-op Serale".to_string(),
                collection: "favorites".to_string(),
                tag: Some("Co-op online".to_string()),
                sort: Some("recent".to_string()),
                ..Default::default()
            },
            // Same slug when hand-written without id gets a -2 suffix
            CustomCollection {
                id: String::new(),
                name: "Co-op Serale".to_string(),
                collection: "notInstalled".to_string(),
                platform: Some("GOG".to_string()),
                sort: Some("unknown".to_string()),
                ..Default::default()
            },
        ];
        assert_eq!(export_collections_file(&list, &file).unwrap(), 2);
        let imported = import_collections_file(&file).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].id, "co-op-serale");
        assert_eq!(imported[1].id, "co-op-serale-2");
        assert_eq!(imported[1].platform.as_deref(), Some("gog"));
        assert_eq!(imported[1].sort, None, "unknown sort falls back to None");

        // Bare JSON array is also accepted for hand-written collection files, plus plugin:<id> and battlenet aliases
        let bare = parse_collections_json(
            r#"[{"name":"Souls","tag":"Souls-like","status":"none"},{"name":"Itch","platform":"plugin:itch-library"},{"name":"BNet","platform":"battlenet"}]"#,
        )
        .unwrap();
        assert_eq!(bare.len(), 3);
        assert_eq!(bare[0].id, "souls");
        assert_eq!(bare[0].status.as_deref(), Some("none"));
        assert_eq!(bare[1].platform.as_deref(), Some("plugin:itch-library"));
        assert_eq!(bare[2].platform.as_deref(), Some("Battle.net"));
    }

    #[test]
    fn sanitizes_boolean_collections_scanners_auto_backup_and_export_defaults() {
        let cfg = AppConfig {
            disabled_scanners: vec![
                "AMAZON".into(),
                "battlenet".into(),
                "custom_folders".into(),
                "custom_executables".into(),
                "unknown".into(),
                "amazon".into(),
            ],
            auto_backup: AutoBackupConfig {
                enabled: false,
                interval_hours: 0,
                max_snapshots: 99,
                custom_dir: Some(r"\\nas\share\backups".into()),
            },
            export_defaults: ExportDefaultsConfig {
                format: "CSV".into(),
                columns: vec!["TITLE".into(), "invalidCol".into(), "playtime".into(), "title".into()],
                include_notes_in_share: true,
            },
            plugin_background_fill: false,
            plugin_batch_pause_ms: 10,
            collections: vec![CustomCollection {
                id: String::new(),
                name: "Hardcore RPG".into(),
                match_mode: "ANY".into(),
                platforms: vec!["Amazon Games".into(), "badPlatform".into()],
                exclude_platforms: vec!["riot client".into()],
                genres: vec!["RPG".into(), "rpg".into()],
                genres_mode: "ALL".into(),
                tags: vec!["Souls-like".into()],
                tags_mode: "invalid".into(),
                exclude_statuses: vec!["Abandoned".into(), "none".into()],
                min_playtime_minutes: Some(600),
                max_playtime_minutes: Some(120),
                never_played: Some(false),
                installed: Some(true),
                ..Default::default()
            }],
            ..Default::default()
        }
        .sanitized();

        assert_eq!(
            cfg.disabled_scanners,
            ["Battle.net", "amazon", "customFolders", "customExecutables"]
        );
        assert!(cfg.is_scanner_disabled("amazon"));
        assert!(cfg.is_scanner_disabled("battlenet"));
        assert!(cfg.is_scanner_disabled("customexecutables"));
        assert!(!cfg.is_scanner_disabled("steam"));

        assert!(!cfg.auto_backup.enabled);
        assert_eq!(cfg.auto_backup.interval_hours, 1);
        assert_eq!(cfg.auto_backup.max_snapshots, 30);
        assert_eq!(cfg.auto_backup.custom_dir, None, "UNC auto-backup path rejected");

        assert_eq!(cfg.export_defaults.format, "csv");
        assert_eq!(cfg.export_defaults.columns, ["title", "playtime"]);
        assert!(cfg.export_defaults.include_notes_in_share);

        assert!(!cfg.plugin_background_fill);
        assert_eq!(cfg.plugin_batch_pause_ms, 150);

        let col = &cfg.collections[0];
        assert_eq!(col.match_mode, "any");
        assert_eq!(col.platforms, ["amazon"]);
        assert_eq!(col.exclude_platforms, ["riot"]);
        assert_eq!(col.genres, ["RPG"]);
        assert_eq!(col.genres_mode, "all");
        assert_eq!(col.tags_mode, "any");
        assert_eq!(col.exclude_statuses, ["abandoned", "none"]);
        assert_eq!(col.min_playtime_minutes, Some(120));
        assert_eq!(col.max_playtime_minutes, Some(600));
    }

    #[test]
    fn sanitizes_custom_executables_with_dedup_limits_and_safety_filters() {
        let too_long = format!("C:/Games/{}.exe", "a".repeat(520));
        let mut many = vec![
            "  D:\\Games\\Hades\\Hades.exe  ".to_string(),
            "d:/games/hades/hades.exe".to_string(),
            "  ".to_string(),
            r"\\server\share\game.exe".to_string(),
            "//server/share/game.exe".to_string(),
            "relative/game.exe".to_string(),
            "C:drive_relative.exe".to_string(),
            "C:/Games/bad\npath.exe".to_string(),
            too_long,
        ];
        for i in 0..510 {
            many.push(format!(r"E:\Lib\Game{i}\game{i}.exe"));
        }

        let cfg = AppConfig {
            custom_folders: vec![
                "  C:\\Games\\Indie  ".to_string(),
                "relative/folder".to_string(),
                r"\\nas\games".to_string(),
            ],
            custom_executables: many,
            ..Default::default()
        }
        .sanitized();

        assert_eq!(cfg.custom_folders, vec![r"C:\Games\Indie"]);
        assert_eq!(cfg.custom_executables.len(), 500);
        assert_eq!(cfg.custom_executables[0], r"D:\Games\Hades\Hades.exe");
        assert_eq!(cfg.custom_executables[1], r"E:\Lib\Game0\game0.exe");
    }

    #[test]
    fn an_emulator_picked_on_a_mac_is_kept_as_the_program_inside_its_app() {
        use crate::mac_bundle::testing;
        let folder = tempfile::tempdir().unwrap();
        let app = |name: &str, program: &str| testing::app(folder.path(), name, &[("CFBundleExecutable", program)]);
        let saved = |id: &str, exe: &Path, os: Os| {
            let setting = EmulatorSetting {
                id: id.to_string(),
                name: "Mine".to_string(),
                exe_path: exe.to_string_lossy().into_owned(),
                ..EmulatorSetting::default()
            };
            let kept = setting.sanitized_on(os).unwrap();
            (kept.id, kept.name, PathBuf::from(kept.exe_path))
        };
        let (dolphin, openbor) = (app("Dolphin", "Dolphin"), app("OpenBOR", "engine"));
        let program = dolphin.join("Contents/MacOS/Dolphin");
        assert_eq!(saved("dolphin", &dolphin, Os::MacOs).2, program);
        // Known since it was added by hand, by its app or by its program
        for picked in [&dolphin, &program] {
            assert_eq!(saved("custom-dolphin", picked, Os::MacOs), ("dolphin".to_string(), String::new(), program.clone()));
        }
        assert_eq!(
            saved("custom-openbor", &openbor, Os::MacOs),
            ("custom-openbor".to_string(), "Mine".to_string(), openbor.join("Contents/MacOS/engine"))
        );
        // A name is not enough on a Mac: the program has to be there
        let gone = folder.path().join("Gone.app/Contents/MacOS/Dolphin");
        assert_eq!(saved("custom-gone", &gone, Os::MacOs).0, "custom-gone");
        // Windows takes a path as it is written, and its names are known on a Mac too
        assert_eq!(saved("custom-dolphin", &dolphin, Os::Windows), ("custom-dolphin".to_string(), "Mine".to_string(), dolphin.clone()));
        assert_eq!(saved("custom-shadps4", Path::new(r"D:\shadPS4\shadPS4.exe"), Os::MacOs).0, "shadps4");
    }
}
