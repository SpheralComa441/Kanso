//! Where an emulator keeps its games, as its own settings say.
//!
//! Most emulators have a "games folders" list in a settings file, next to the executable
//! (portable installs) or in the user's profile. Kanso reads that list and nothing else: it
//! never writes to an emulator's files. File names, sections and keys were checked against
//! each emulator's source code; see `docs/EMULATORS.md` for the table.

use super::bundle;
use crate::mac_bundle;
use crate::platform::Os;
use std::fs;
use std::path::{Path, PathBuf};

/// The folders of the user's profile that emulators keep their settings in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places {
    /// The system these are the folders of: it decides what emulators are called there and where
    /// each keeps its settings.
    pub os: Os,
    /// The user's own folder, on a Mac: most of what follows from it is always in the same place.
    pub home: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME` or `~/.config`, on a Mac: where emulators born on Linux keep settings.
    pub config_home: Option<PathBuf>,
    /// `%APPDATA%` (Roaming).
    pub appdata: Option<PathBuf>,
    /// `%LOCALAPPDATA%`.
    pub local_appdata: Option<PathBuf>,
    /// The user's Documents folder; more than one where OneDrive may have moved it.
    pub documents: Vec<PathBuf>,
    /// `Program Files`, `Program Files (x86)`, per-user programs: where installers put things.
    /// On a Mac the two Applications folders.
    pub program_dirs: Vec<PathBuf>,
    /// The user's Desktop, Documents and Downloads: where unpacked programs often stay.
    pub profile_dirs: Vec<PathBuf>,
}

impl Places {
    /// Those of the user running Kanso, from the environment.
    pub fn of_this_pc() -> Self {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty());
        if Os::HERE.is_mac() {
            return Self::on_a_mac(var("HOME"), var("XDG_CONFIG_HOME"));
        }
        let profile = var("USERPROFILE");
        let local_appdata = var("LOCALAPPDATA");
        let mut documents = Vec::new();
        let mut profile_dirs = Vec::new();
        if let Some(profile) = &profile {
            documents.push(profile.join("Documents"));
            documents.push(profile.join("OneDrive").join("Documents"));
            for folder in ["Desktop", "Documents", "Downloads"] {
                profile_dirs.push(profile.join(folder));
            }
            profile_dirs.push(profile.join("OneDrive").join("Desktop"));
            profile_dirs.push(profile.join("OneDrive").join("Documents"));
        }
        let mut program_dirs: Vec<PathBuf> =
            ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"].iter().filter_map(|name| var(name)).collect();
        if let Some(local) = &local_appdata {
            program_dirs.push(local.join("Programs"));
        }
        if let Some(drive) = var("SystemDrive") {
            // "C:" alone is the current folder of that drive: the root needs its separator
            program_dirs.push(PathBuf::from(format!("{}\\", drive.to_string_lossy().trim_end_matches('\\'))));
        }
        program_dirs.dedup();
        Self {
            os: Os::HERE,
            home: None,
            config_home: None,
            appdata: var("APPDATA"),
            local_appdata,
            documents,
            program_dirs,
            profile_dirs,
        }
    }

    /// Those of a Mac, from the user's folder and `$XDG_CONFIG_HOME`, which few have.
    fn on_a_mac(home: Option<PathBuf>, config_home: Option<PathBuf>) -> Self {
        let in_home = |folder: &str| home.iter().map(|home| home.join(folder)).collect::<Vec<PathBuf>>();
        Self {
            os: Os::MacOs,
            config_home: config_home.filter(|dir| dir.is_absolute()).or_else(|| in_home(".config").pop()),
            appdata: None,
            local_appdata: None,
            documents: in_home("Documents"),
            program_dirs: [vec![PathBuf::from("/Applications")], in_home("Applications")].concat(),
            profile_dirs: ["Desktop", "Documents", "Downloads"].into_iter().flat_map(in_home).collect(),
            home,
        }
    }

    /// `~/Library/Application Support/<folder>`, on a Mac.
    pub(super) fn app_support(&self, folder: &str) -> Option<PathBuf> {
        Some(self.home.as_ref()?.join("Library/Application Support").join(folder))
    }

    fn first_documents(&self, folder: &str) -> Option<PathBuf> {
        self.documents.iter().map(|documents| documents.join(folder)).find(|path| path.is_dir())
    }
}

/// One `key = value` line of a settings file, with the section it is in.
struct Entry {
    section: String,
    key: String,
    value: String,
}

/// Reads an INI-like file (INI, `.cfg`, the flat part of a TOML file): sections in square
/// brackets, `key = value` lines, repeated keys kept. Values lose their quotes.
fn read_entries(path: &Path) -> Vec<Entry> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    // Some emulators write a byte-order mark; none of these files is large
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let mut section = String::new();
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = ['"', '\'']
            .iter()
            .find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote))
            .unwrap_or(value);
        entries.push(Entry {
            section: section.clone(),
            key: key.trim().to_string(),
            value: value.to_string(),
        });
    }
    entries
}

fn values_of<'a>(entries: &'a [Entry], section: &str, key: impl Fn(&str) -> bool + 'a) -> impl Iterator<Item = &'a str> + 'a {
    let section = section.to_string();
    entries
        .iter()
        .filter(move |entry| entry.section.eq_ignore_ascii_case(&section) && key(&entry.key))
        .map(|entry| entry.value.as_str())
}

/// The first of `candidates` that is a file.
fn first_file(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_file())
}

/// `user/` next to the executable when it exists (a portable install), else the emulator's
/// folder in `%APPDATA%`: how the Switch and 3DS emulators of the yuzu and Citra families
/// decide where their settings are.
fn qt_config(exe_dir: &Path, places: &Places, appdata_names: &[&str]) -> Option<PathBuf> {
    let portable = exe_dir.join("user");
    let mut roots = Vec::new();
    if portable.is_dir() {
        roots.push(portable);
    } else if let Some(appdata) = &places.appdata {
        roots.extend(appdata_names.iter().map(|name| appdata.join(name)));
    }
    first_file(roots.into_iter().map(|root| root.join("config").join("qt-config.ini")))
}

/// On a Mac, the folder the emulator `id` has its settings in, its program being in `program_dir`:
/// next to the app when it is portable, else where its source code says. `None` for an emulator
/// with no list of games folders (Snes9x and Mesen have none on a Mac).
fn mac_settings_dir(id: &str, program_dir: &Path, places: &Places) -> Option<PathBuf> {
    let beside = bundle::folder_of(places.os, program_dir);
    let beside_has = |names: &[&str]| names.iter().any(|name| beside.join(name).is_file());
    let portable = |folder: &str| Some(beside.join(folder)).filter(|dir| dir.is_dir());
    let config = |folder: &str| Some(places.config_home.as_ref()?.join(folder));
    match id {
        "dolphin" if beside_has(&["portable.txt"]) => Some(beside.join("User")),
        "dolphin" => places.app_support("Dolphin"),
        "pcsx2" if beside_has(&["portable.ini", "portable.txt"]) => Some(beside),
        "pcsx2" => places.app_support("PCSX2"),
        // The one that looks next to its program, inside the app
        "duckstation" if ["portable.txt", "settings.ini"].iter().any(|name| program_dir.join(name).is_file()) => {
            Some(program_dir.to_path_buf())
        }
        "duckstation" => places.app_support("DuckStation"),
        // Its memory stick, which the user can move: where to is among PPSSPP's own preferences
        "ppsspp" => mac_bundle::read_info(&places.home.as_ref()?.join("Library/Preferences/org.ppsspp.ppsspp.plist"))
            .and_then(|own| Some(PathBuf::from(own.get("UserPreferredMemoryStickDirectoryPath")?.as_string()?)))
            .or_else(|| Some(places.home.as_ref()?.join(".config/ppsspp"))),
        "cemu" => portable("portable").or_else(|| places.app_support("Cemu")),
        "ryujinx" => [Some(program_dir.join("portable")), Some(program_dir.to_path_buf()), portable("portable"), places.app_support("Ryujinx")]
            .into_iter()
            .flatten()
            .find(|dir| dir.join("Config.json").is_file()),
        "shadps4" => portable("user").or_else(|| places.app_support("shadPS4")),
        "yuzu" | "suyu" | "eden" | "citron" | "sudachi" => portable("user").map(|user| user.join("config")).or_else(|| config(id)),
        "azahar" | "lime3ds" | "citra" => {
            // The folders of a Linux setup first, as they do, then the Mac's; and like on Windows
            // what the emulator each comes from left behind
            let names: &[(&str, &str)] = &[("azahar-emu", "Azahar"), ("lime3ds-emu", "Lime3DS"), ("citra-emu", "Citra")];
            let own = names.iter().skip(match id {
                "azahar" => 0,
                "lime3ds" => 1,
                _ => 2,
            });
            portable("user").map(|user| user.join("config")).or_else(|| {
                own.flat_map(|(linux, mac)| [config(linux), places.app_support(mac).map(|dir| dir.join("config"))])
                    .flatten()
                    .find(|dir| dir.join("qt-config.ini").is_file())
            })
        }
        "xemu" if beside_has(&["xemu.toml"]) => Some(beside),
        "xemu" => places.app_support("xemu/xemu"),
        "melonds" => portable("portable").or_else(|| Some(places.home.as_ref()?.join("Library/Preferences/melonDS"))),
        "mgba" if beside_has(&["portable.ini"]) => Some(beside),
        "mgba" => config("mgba"),
        "flycast" => Some(places.home.as_ref()?.join(".flycast")).filter(|dir| dir.is_dir()).or_else(|| places.app_support("Flycast")),
        _ => None,
    }
}

/// Whether a folder is too wide to be one of games: a whole drive is where someone last browsed.
/// On a Mac so is the user's own folder, or one that holds it: PPSSPP starts browsing from there.
/// Reading all of it would also have macOS ask about folder after folder.
fn is_too_wide(folder: &Path, places: &Places) -> bool {
    folder.parent().is_none()
        || places.os.is_mac()
            && (places.home.as_ref().is_some_and(|home| home.starts_with(folder))
                || folder.starts_with("/Volumes") && folder.components().count() <= 3)
}

/// Game folders from a Qt settings file: `[UI]`, `Paths\gamedirs\<n>\path`. The first entries
/// are the emulated console's own storage (`SDMC`, `UserNAND`, `SysNAND`), not folders.
fn qt_game_dirs(config: &Path) -> Vec<String> {
    let entries = read_entries(config);
    values_of(&entries, "UI", |key| {
        let key = key.to_ascii_lowercase();
        key.starts_with("paths\\gamedirs\\") && key.ends_with("\\path")
    })
    .filter(|value| !["SDMC", "UserNAND", "SysNAND", "INSTALLED", "SYSTEM"].contains(value))
    // Qt writes a backslash as two
    .map(|value| value.replace("\\\\", "\\"))
    .collect()
}

/// The text between `<tag>` and `</tag>`, for each occurrence inside `text`.
fn xml_elements<'a>(text: &'a str, tag: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else {
            break;
        };
        found.push(&after[..end]);
        rest = &after[end + close.len()..];
    }
    found
}

/// The strings of the array `key` in the section `section` of a TOML file, whether written on
/// one line or on several. Only what this module needs of TOML: `"basic"` strings with their
/// backslash escapes and `'literal'` ones.
fn toml_string_array(text: &str, section: &str, key: &str) -> Vec<String> {
    let mut in_section = false;
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let mut body = String::new();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            in_section = name.trim() == section;
            continue;
        }
        let Some((name, value)) = line.split_once('=').filter(|_| in_section) else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        // The array may go on over the next lines
        body.push_str(value);
        while !closed_array(&body) {
            let Some(more) = lines.next() else {
                break;
            };
            body.push('\n');
            body.push_str(more);
        }
        break;
    }

    let mut values = Vec::new();
    let mut chars = body.trim_start().strip_prefix('[').unwrap_or_default().chars();
    while let Some(c) = chars.next() {
        match c {
            ']' => break,
            '\'' => values.push(chars.by_ref().take_while(|c| *c != '\'').collect()),
            '"' => {
                let mut value = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') | Some('r') | Some('t') => value.push(' '),
                            Some(escaped) => value.push(escaped),
                            None => break,
                        },
                        c => value.push(c),
                    }
                }
                values.push(value);
            }
            _ => {}
        }
    }
    values
}

/// Whether the text of a TOML array has reached its closing bracket, strings aside.
fn closed_array(body: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in body.chars() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ']' => return true,
            None => {}
        }
    }
    false
}

/// The folders the emulator `id`, whose program is in `exe_dir`, lists as holding its games.
/// Only folders that exist are returned, each once; a path relative to the emulator is
/// resolved against its folder. An emulator without such a list gives none.
pub fn game_folders(id: &str, exe_dir: &Path, places: &Places) -> Vec<PathBuf> {
    // A Mac has the same files, under the same names, in other folders
    let mac = places.os.is_mac();
    let mac_dir = if mac { mac_settings_dir(id, exe_dir, places) } else { None };
    let mac_file = |name: &str| mac_dir.as_ref().map(|dir| dir.join(name));
    let raw: Vec<String> = match id {
        "dolphin" => {
            // portable.txt next to the executable, an old Documents folder, or %APPDATA%
            let user_dir = if mac {
                mac_dir
            } else if exe_dir.join("portable.txt").is_file() {
                Some(exe_dir.join("User"))
            } else {
                places
                    .first_documents("Dolphin Emulator")
                    .or_else(|| places.appdata.as_ref().map(|appdata| appdata.join("Dolphin Emulator")))
            };
            let entries = user_dir
                .map(|dir| read_entries(&dir.join("Config").join("Dolphin.ini")))
                .unwrap_or_default();
            values_of(&entries, "General", |key| {
                key.to_ascii_lowercase()
                    .strip_prefix("isopath")
                    .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(str::to_string)
            .collect()
        }
        "pcsx2" | "duckstation" => {
            let config = if mac {
                mac_file(if id == "pcsx2" { "inis/PCSX2.ini" } else { "settings.ini" })
            } else if id == "pcsx2" {
                let portable = exe_dir.join("portable.ini").is_file() || exe_dir.join("portable.txt").is_file();
                let root = if portable { Some(exe_dir.to_path_buf()) } else { places.first_documents("PCSX2") };
                root.map(|root| root.join("inis").join("PCSX2.ini"))
            } else {
                let portable = exe_dir.join("portable.txt").is_file() || exe_dir.join("settings.ini").is_file();
                let root = if portable {
                    Some(exe_dir.to_path_buf())
                } else {
                    places
                        .first_documents("DuckStation")
                        .or_else(|| places.local_appdata.as_ref().map(|local| local.join("DuckStation")))
                };
                root.map(|root| root.join("settings.ini"))
            };
            let entries = config.map(|path| read_entries(&path)).unwrap_or_default();
            values_of(&entries, "GameList", |key| {
                key.eq_ignore_ascii_case("Paths") || key.eq_ignore_ascii_case("RecursivePaths")
            })
            .map(str::to_string)
            .collect()
        }
        "ppsspp" => {
            // Without installed.txt the memory stick is next to the executable; with it, it is
            // where that file says, or in Documents
            let marker = exe_dir.join("installed.txt");
            let memstick = if mac {
                mac_dir
            } else if marker.is_file() {
                let written = fs::read_to_string(&marker).unwrap_or_default();
                let written = written.trim_start_matches('\u{feff}').trim();
                if written.is_empty() {
                    places.first_documents("PPSSPP")
                } else {
                    Some(PathBuf::from(written))
                }
            } else {
                Some(exe_dir.join("memstick"))
            };
            let entries = memstick
                .map(|dir| read_entries(&dir.join("PSP").join("SYSTEM").join("ppsspp.ini")))
                .unwrap_or_default();
            let pinned = values_of(&entries, "PinnedPaths", |key| key.to_ascii_lowercase().starts_with("path"));
            let current = values_of(&entries, "General", |key| key.eq_ignore_ascii_case("CurrentDirectory"));
            pinned.chain(current).map(str::to_string).collect()
        }
        "cemu" => {
            let portable = exe_dir.join("portable");
            let config = if mac {
                mac_file("settings.xml")
            } else if portable.is_dir() {
                Some(portable.join("settings.xml"))
            } else {
                first_file(
                    [Some(exe_dir.join("settings.xml")), places.appdata.as_ref().map(|a| a.join("Cemu").join("settings.xml"))]
                        .into_iter()
                        .flatten(),
                )
            };
            let text = config.and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default();
            xml_elements(&text, "GamePaths")
                .into_iter()
                .flat_map(|block| xml_elements(block, "Entry"))
                .map(|entry| {
                    entry
                        .trim()
                        .replace("&amp;", "&")
                        .replace("&apos;", "'")
                        .replace("&quot;", "\"")
                        .replace("&lt;", "<")
                        .replace("&gt;", ">")
                })
                .collect()
        }
        "ryujinx" => {
            let portable = exe_dir.join("portable");
            let config = first_file(
                [
                    mac_file("Config.json"),
                    portable.is_dir().then(|| portable.join("Config.json")),
                    Some(exe_dir.join("Config.json")),
                    places.appdata.as_ref().map(|appdata| appdata.join("Ryujinx").join("Config.json")),
                ]
                .into_iter()
                .flatten(),
            );
            config
                .and_then(|path| fs::read_to_string(path).ok())
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok())
                .and_then(|json| json.get("game_dirs").and_then(|dirs| dirs.as_array().cloned()))
                .unwrap_or_default()
                .iter()
                .filter_map(|dir| dir.as_str().map(str::to_string))
                .collect()
        }
        "shadps4" => {
            // A `user` folder where the emulator (or its launcher) is started, else %APPDATA%;
            // config.json since version 0.16, config.toml before
            let user_dir = mac_dir.or_else(|| {
                Some(exe_dir.join("user"))
                    .filter(|dir| dir.is_dir())
                    .or_else(|| places.appdata.as_ref().map(|appdata| appdata.join("shadPS4")))
            });
            let from_json = user_dir.as_ref().and_then(|dir| {
                let text = fs::read_to_string(dir.join("config.json")).ok()?;
                let json = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok()?;
                let dirs = json.get("General")?.get("install_dirs")?.as_array()?;
                Some(
                    dirs.iter()
                        // A folder switched off in shadPS4 is not one of its games folders
                        .filter(|dir| dir.get("enabled").and_then(serde_json::Value::as_bool) != Some(false))
                        .filter_map(|dir| dir.get("path").and_then(serde_json::Value::as_str).or_else(|| dir.as_str()))
                        .map(str::to_string)
                        .collect::<Vec<String>>(),
                )
            });
            from_json.unwrap_or_else(|| {
                user_dir
                    .and_then(|dir| fs::read_to_string(dir.join("config.toml")).ok())
                    .map(|text| toml_string_array(&text, "GUI", "installDirs"))
                    .unwrap_or_default()
            })
        }
        "yuzu" | "suyu" | "eden" | "citron" | "sudachi" | "azahar" | "lime3ds" | "citra" if mac => {
            mac_file("qt-config.ini").map(|config| qt_game_dirs(&config)).unwrap_or_default()
        }
        "yuzu" | "suyu" | "eden" | "citron" | "sudachi" => qt_config(exe_dir, places, &[id])
            .map(|config| qt_game_dirs(&config))
            .unwrap_or_default(),
        "azahar" | "lime3ds" | "citra" => {
            let names: &[&str] = match id {
                "azahar" => &["Azahar", "Lime3DS", "Citra"],
                "lime3ds" => &["Lime3DS", "Citra"],
                _ => &["Citra"],
            };
            qt_config(exe_dir, places, names).map(|config| qt_game_dirs(&config)).unwrap_or_default()
        }
        "xemu" => {
            let config = first_file(
                [mac_file("xemu.toml"), Some(exe_dir.join("xemu.toml")), places.appdata.as_ref().map(|a| a.join("xemu").join("xemu").join("xemu.toml"))]
                    .into_iter()
                    .flatten(),
            );
            let entries = config.map(|path| read_entries(&path)).unwrap_or_default();
            values_of(&entries, "general", |key| key == "games_dir").map(str::to_string).collect()
        }
        "snes9x" => {
            let entries = read_entries(&exe_dir.join("snes9x.conf"));
            values_of(&entries, "Settings\\Win\\Files", |key| key.eq_ignore_ascii_case("Dir:Roms"))
                .map(str::to_string)
                .collect()
        }
        // No list of folders of their own: where the user last opened a game from
        "melonds" => {
            let portable = exe_dir.join("portable");
            let roots: Vec<PathBuf> = if mac {
                mac_dir.into_iter().collect()
            } else if portable.is_dir() {
                vec![portable]
            } else {
                [Some(exe_dir.to_path_buf()), places.appdata.as_ref().map(|a| a.join("melonDS"))]
                    .into_iter()
                    .flatten()
                    .collect()
            };
            let entries: Vec<Entry> = roots
                .iter()
                .flat_map(|root| ["melonDS.toml", "melonDS.ini"].into_iter().map(move |file| root.join(file)))
                .flat_map(|path| read_entries(&path))
                .collect();
            entries
                .iter()
                .filter(|entry| entry.key == "LastROMFolder")
                // A TOML string writes a backslash as two
                .map(|entry| entry.value.replace("\\\\", "\\"))
                .collect()
        }
        "mgba" => {
            let root = if mac {
                mac_dir
            } else if exe_dir.join("portable.ini").is_file() {
                Some(exe_dir.to_path_buf())
            } else {
                places.appdata.as_ref().map(|appdata| appdata.join("mGBA"))
            };
            let entries = root.map(|root| read_entries(&root.join("qt.ini"))).unwrap_or_default();
            // The games opened most recently: their folders are where the games are
            values_of(&entries, "mru", |key| key.bytes().all(|b| b.is_ascii_digit()))
                .filter_map(|file| Path::new(file).parent().map(|folder| folder.to_string_lossy().into_owned()))
                .collect()
        }
        "flycast" => {
            let config = first_file(
                [mac_file("emu.cfg"), Some(exe_dir.join("emu.cfg")), places.appdata.as_ref().map(|a| a.join("Flycast").join("emu.cfg"))]
                    .into_iter()
                    .flatten(),
            );
            let entries = config.map(|path| read_entries(&path)).unwrap_or_default();
            values_of(&entries, "config", |key| key.eq_ignore_ascii_case("Dreamcast.ContentPath"))
                .flat_map(|list| list.split(';'))
                .map(str::to_string)
                .collect()
        }
        _ => Vec::new(),
    };

    let base = bundle::folder_of(places.os, exe_dir);
    let mut folders: Vec<PathBuf> = Vec::new();
    for text in raw {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let path = PathBuf::from(text);
        let path = if path.is_relative() { base.join(path) } else { path };
        if is_too_wide(&path, places) || !path.is_dir() {
            continue;
        }
        if !folders.contains(&path) {
            folders.push(path);
        }
    }
    folders
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A scratch folder for one test, with the profile folders emulators look into.
    pub(crate) struct Scratch {
        pub root: PathBuf,
    }

    impl Scratch {
        pub(crate) fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("kanso-emu-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            // The temporary folder of a Mac is reached through a link, and there Kanso keeps real paths
            #[cfg(unix)]
            let root = fs::canonicalize(root).unwrap();
            Self { root }
        }

        pub(crate) fn places(&self) -> Places {
            Places {
                os: Os::Windows,
                home: None,
                config_home: None,
                appdata: Some(self.root.join("AppData").join("Roaming")),
                local_appdata: Some(self.root.join("AppData").join("Local")),
                documents: vec![self.root.join("Documents")],
                program_dirs: vec![self.root.join("Program Files")],
                profile_dirs: Vec::new(),
            }
        }

        /// The same for a Mac: a user's folder, and an Applications folder of its own.
        pub(crate) fn mac_places(&self) -> Places {
            let mut places = Places::on_a_mac(Some(self.root.join("Home")), None);
            places.program_dirs[0] = self.root.join("Applications");
            places
        }

        pub(crate) fn dir(&self, relative: &str) -> PathBuf {
            let path = self.root.join(relative);
            fs::create_dir_all(&path).unwrap();
            path
        }

        pub(crate) fn file(&self, relative: &str, contents: &str) -> PathBuf {
            let path = self.root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn names(folders: &[PathBuf], root: &Path) -> Vec<String> {
        folders
            .iter()
            .map(|folder| folder.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect()
    }

    #[test]
    fn reads_the_games_folders_each_emulator_lists() {
        let s = Scratch::new("settings");
        let places = s.places();
        for folder in ["Roms/GC", "Roms/Wii", "Roms/PS2", "Roms/PS2b", "Roms/PSX", "Roms/PSP", "Roms/WiiU", "Roms/Switch", "Roms/3DS", "Roms/Xbox", "Roms/DC", "Roms/Naomi"] {
            s.dir(folder);
        }
        let at = |name: &str| s.root.join(name).to_string_lossy().to_string();

        // Dolphin, settings in %APPDATA%: numbered keys, one of them a folder that is gone
        let dolphin = s.dir("Emu/Dolphin");
        s.file(
            "AppData/Roaming/Dolphin Emulator/Config/Dolphin.ini",
            &format!("[General]\nISOPaths = 3\nISOPath0 = {}\nISOPath1 = {}\nISOPath2 = {}\nRecursiveISOPaths = True\n[Interface]\nISOPath9 = {}\n", at("Roms/GC"), at("Roms/Wii"), at("Roms/Gone"), at("Roms/PS2")),
        );
        assert_eq!(names(&game_folders("dolphin", &dolphin, &places), &s.root), ["Roms/GC", "Roms/Wii"]);
        // A portable Dolphin reads its own User folder, not the profile's
        s.file("Emu/Dolphin/portable.txt", "");
        s.file("Emu/Dolphin/User/Config/Dolphin.ini", &format!("[General]\nISOPath0 = {}\n", at("Roms/Wii")));
        assert_eq!(names(&game_folders("dolphin", &dolphin, &places), &s.root), ["Roms/Wii"]);

        // PCSX2: repeated keys, in Documents; portable when portable.ini is there
        let pcsx2 = s.dir("Emu/PCSX2");
        s.file("Documents/PCSX2/inis/PCSX2.ini", &format!("[UI]\nTheme = dark\n[GameList]\nRecursivePaths = {}\nPaths = {}\nExcludedPaths = {}\n", at("Roms/PS2"), at("Roms/PS2b"), at("Roms/PSX")));
        assert_eq!(names(&game_folders("pcsx2", &pcsx2, &places), &s.root), ["Roms/PS2", "Roms/PS2b"]);

        // DuckStation: next to the executable when settings.ini is there, else %LOCALAPPDATA%
        let duck = s.dir("Emu/Duck");
        s.file("AppData/Local/DuckStation/settings.ini", &format!("[GameList]\nRecursivePaths = {}\n", at("Roms/PSX")));
        assert_eq!(names(&game_folders("duckstation", &duck, &places), &s.root), ["Roms/PSX"]);
        s.file("Emu/Duck/settings.ini", &format!("[GameList]\nRecursivePaths = {}\n", at("Roms/PS2")));
        assert_eq!(names(&game_folders("duckstation", &duck, &places), &s.root), ["Roms/PS2"]);

        // PPSSPP: pinned folders and the last one browsed, on its memory stick
        let ppsspp = s.dir("Emu/PPSSPP");
        s.file("Emu/PPSSPP/memstick/PSP/SYSTEM/ppsspp.ini", &format!("\u{feff}[General]\nCurrentDirectory = {}\n[PinnedPaths]\nPath0 = {}\n", at("Roms/PSP"), at("Roms/PSP")));
        assert_eq!(names(&game_folders("ppsspp", &ppsspp, &places), &s.root), ["Roms/PSP"]);

        // Cemu: XML, with an escaped ampersand
        let cemu = s.dir("Emu/Cemu");
        s.dir("Roms/Wii U & more");
        s.file("AppData/Roaming/Cemu/settings.xml", &format!("<?xml version=\"1.0\"?>\n<content>\n  <GamePaths>\n    <Entry>{}</Entry>\n    <Entry>{}</Entry>\n  </GamePaths>\n  <GameCache><Entry>x</Entry></GameCache>\n</content>", at("Roms/WiiU"), at("Roms/Wii U &amp; more")));
        assert_eq!(names(&game_folders("cemu", &cemu, &places), &s.root), ["Roms/WiiU", "Roms/Wii U & more"]);

        // shadPS4: a list of folders that can each be switched off; the old file before 0.16
        let shad = s.dir("Emu/shadPS4");
        s.dir("Roms/PS4 off");
        s.file(
            "AppData/Roaming/shadPS4/config.json",
            &serde_json::json!({"General": {"install_dirs": [
                {"path": at("Roms/PS4"), "enabled": true},
                {"path": at("Roms/PS4 off"), "enabled": false},
                {"path": at("Roms/gone"), "enabled": true}
            ], "addon_install_dir": ""}, "GPU": {}})
            .to_string(),
        );
        s.dir("Roms/PS4");
        assert_eq!(names(&game_folders("shadps4", &shad, &places), &s.root), ["Roms/PS4"]);
        // A `user` folder next to the executable is the one read; there, the old settings
        s.dir("Roms/PS4 old");
        s.dir("Roms/PS4 more");
        s.file(
            "Emu/shadPS4/user/config.toml",
            &format!(
                "[General]\nisPS4Pro = false\n\n[GUI]\ninstallDirs = [\n  {},\n  '{}',\n]\ninstallDirsEnabled = [true, true]\naddonInstallDir = \"\"\n\n[Settings]\nconsoleLanguage = 1\n",
                serde_json::to_string(&at("Roms/PS4 old")).unwrap(),
                at("Roms/PS4 more"),
            ),
        );
        assert_eq!(names(&game_folders("shadps4", &shad, &places), &s.root), ["Roms/PS4 old", "Roms/PS4 more"]);
        assert_eq!(toml_string_array("[GUI]\ninstallDirs = [\"D:\\\\Giochi PS4\", 'E:\\PS4 [1]', \"a]b\"]\nother = [\"x\"]\n", "GUI", "installDirs"), [r"D:\Giochi PS4", r"E:\PS4 [1]", "a]b"]);
        assert!(toml_string_array("[Other]\ninstallDirs = [\"x\"]\n[GUI]\ninstallDirs = \"not a list\"\n", "GUI", "installDirs").is_empty());

        // Ryujinx: JSON
        let ryujinx = s.dir("Emu/Ryujinx");
        s.file("AppData/Roaming/Ryujinx/Config.json", &serde_json::json!({"version": 60, "game_dirs": [at("Roms/Switch"), 7], "autoload_dirs": []}).to_string());
        assert_eq!(names(&game_folders("ryujinx", &ryujinx, &places), &s.root), ["Roms/Switch"]);

        // The yuzu family: Qt settings, the console's own storage skipped, backslashes doubled
        let eden = s.dir("Emu/Eden");
        let doubled = at("Roms/Switch").replace('\\', "\\\\");
        s.file("AppData/Roaming/eden/config/qt-config.ini", &format!("[UI]\nPaths\\gamedirs\\size=4\nPaths\\gamedirs\\1\\path=SDMC\nPaths\\gamedirs\\2\\path=UserNAND\nPaths\\gamedirs\\3\\path=SysNAND\nPaths\\gamedirs\\4\\path={doubled}\nPaths\\gamedirs\\4\\deep_scan=true\n"));
        assert_eq!(names(&game_folders("eden", &eden, &places), &s.root), ["Roms/Switch"]);
        assert!(game_folders("yuzu", &eden, &places).is_empty(), "each fork has its own folder");

        // Azahar also finds what Citra left behind; a portable install wins over the profile
        let azahar = s.dir("Emu/Azahar");
        s.file("AppData/Roaming/Citra/config/qt-config.ini", &format!("[UI]\nPaths\\gamedirs\\1\\path=INSTALLED\nPaths\\gamedirs\\2\\path={}\n", at("Roms/3DS")));
        assert_eq!(names(&game_folders("azahar", &azahar, &places), &s.root), ["Roms/3DS"]);
        s.file("Emu/Azahar/user/config/qt-config.ini", "[UI]\n");
        assert!(game_folders("azahar", &azahar, &places).is_empty());

        // xemu: TOML, single-quoted
        let xemu = s.dir("Emu/xemu");
        s.file("Emu/xemu/xemu.toml", &format!("[general]\ngames_dir = '{}'\n[sys.files]\ndvd_path = 'x.iso'\n", at("Roms/Xbox")));
        assert_eq!(names(&game_folders("xemu", &xemu, &places), &s.root), ["Roms/Xbox"]);

        // Snes9x: a folder relative to the emulator
        let snes9x = s.dir("Emu/Snes9x");
        s.dir("Emu/Snes9x/Roms");
        s.file("Emu/Snes9x/snes9x.conf", "[Settings\\Win\\Files]\nDir:Roms = .\\Roms\nRom:RecentGame1 = x.sfc\n".replace(".\\Roms", "Roms").as_str());
        assert_eq!(names(&game_folders("snes9x", &snes9x, &places), &s.root), ["Emu/Snes9x/Roms"]);

        // Flycast: a list separated by semicolons
        let flycast = s.dir("Emu/Flycast");
        s.file("Emu/Flycast/emu.cfg", &format!("[config]\nDreamcast.ContentPath = {};{}\n", at("Roms/DC"), at("Roms/Naomi")));
        assert_eq!(names(&game_folders("flycast", &flycast, &places), &s.root), ["Roms/DC", "Roms/Naomi"]);

        // melonDS and mGBA have no list: the folder games were last opened from
        let melonds = s.dir("Emu/melonDS");
        s.dir("Roms/NDS");
        s.file("Emu/melonDS/melonDS.toml", &format!("[Instance0]\nLastROMFolder = \"{}\"\nRecentROM = []\n", at("Roms/NDS").replace('\\', "\\\\")));
        assert_eq!(names(&game_folders("melonds", &melonds, &places), &s.root), ["Roms/NDS"]);
        let mgba = s.dir("Emu/mGBA");
        s.dir("Roms/GBA");
        s.file("AppData/Roaming/mGBA/qt.ini", &format!("[mru]\n0={}/Golden Sun.gba\n1={}/Metroid Fusion.gba\n2={}/gone.gba\n[other]\n0=x\n", at("Roms/GBA"), at("Roms/GBA"), at("Roms/Gone")));
        assert_eq!(names(&game_folders("mgba", &mgba, &places), &s.root), ["Roms/GBA"]);

        // Emulators without a list, and ones Kanso does not know, give nothing
        assert!(game_folders("xenia", &s.root, &places).is_empty());
        assert!(game_folders("custom-thing", &s.root, &places).is_empty());
    }

    #[test]
    fn a_whole_drive_is_not_a_games_folder() {
        let s = Scratch::new("root");
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        s.file("Emu/Flycast/emu.cfg", &format!("[config]\nDreamcast.ContentPath = {root}\n"));
        assert!(game_folders("flycast", &s.root.join("Emu/Flycast"), &s.places()).is_empty());
    }

    #[test]
    fn a_mac_keeps_the_same_settings_in_its_own_folders() {
        let s = Scratch::new("mac-settings");
        let places = s.mac_places();
        for folder in ["GC", "PS2", "PSX", "PSP", "Wii U & more", "Switch", "Eden", "3DS", "Xbox", "DC", "Naomi", "NDS", "GBA", "PS4"] {
            s.dir(&format!("Roms/{folder}"));
        }
        let at = |name: &str| s.root.join("Roms").join(name).to_string_lossy().to_string();
        let list = |id: &str, app: &str| names(&game_folders(id, &s.root.join("Applications").join(app).join("Contents/MacOS"), &places), &s.root.join("Roms"));
        let support = "Home/Library/Application Support";

        s.file(&format!("{support}/Dolphin/Config/Dolphin.ini"), &format!("[General]\nISOPaths = 1\nISOPath0 = {}\n", at("GC")));
        assert_eq!(list("dolphin", "Dolphin.app"), ["GC"]);
        s.file(&format!("{support}/PCSX2/inis/PCSX2.ini"), &format!("[GameList]\nRecursivePaths = {}\n", at("PS2")));
        assert_eq!(list("pcsx2", "PCSX2-v2.8.2.app"), ["PS2"]);
        s.file(&format!("{support}/DuckStation/settings.ini"), &format!("[GameList]\nRecursivePaths = {}\n", at("PSX")));
        assert_eq!(list("duckstation", "DuckStation.app"), ["PSX"]);
        s.file(&format!("{support}/Cemu/settings.xml"), &format!("<content><GamePaths><Entry>{}</Entry></GamePaths></content>", at("Wii U &amp; more")));
        assert_eq!(list("cemu", "Cemu.app"), ["Wii U & more"]);
        s.file(&format!("{support}/Ryujinx/Config.json"), &serde_json::json!({"game_dirs": [at("Switch")]}).to_string());
        assert_eq!(list("ryujinx", "Ryujinx.app"), ["Switch"]);
        s.file(&format!("{support}/shadPS4/config.json"), &serde_json::json!({"General": {"install_dirs": [{"path": at("PS4"), "enabled": true}]}}).to_string());
        assert_eq!(list("shadps4", "shadPS4QtLauncher.app"), ["PS4"]);
        assert_eq!(names(&game_folders("shadps4", &s.dir("Applications/shadPS4"), &places), &s.root.join("Roms")), ["PS4"], "the emulator proper, with no app around it");
        s.file(&format!("{support}/xemu/xemu/xemu.toml"), &format!("[general]\ngames_dir = '{}'\n", at("Xbox")));
        assert_eq!(list("xemu", "xemu.app"), ["Xbox"]);
        s.file("Home/Library/Preferences/melonDS/melonDS.toml", &format!("LastROMFolder = \"{}\"\n", at("NDS").replace('\\', "\\\\")));
        assert_eq!(list("melonds", "melonDS.app"), ["NDS"]);

        // The ones born on Linux keep to `~/.config`, with no `config` folder in it
        let qt = |folder: &str| format!("[UI]\nPaths\\gamedirs\\1\\path=SDMC\nPaths\\gamedirs\\2\\path={}\n", at(folder).replace('\\', "\\\\"));
        s.file("Home/.config/eden/qt-config.ini", &qt("Eden"));
        s.file("Home/.config/mgba/qt.ini", &format!("[mru]\n0={}/Golden Sun.gba\n", at("GBA")));
        assert_eq!(list("eden", "eden.app"), ["Eden"]);
        assert!(list("yuzu", "yuzu.app").is_empty(), "each fork has its own folder");
        assert_eq!(list("mgba", "mGBA.app"), ["GBA"]);

        // Azahar has two places, and reads the one of Linux when it is there
        s.file(&format!("{support}/Citra/config/qt-config.ini"), &qt("GC"));
        assert_eq!(list("azahar", "Azahar.app"), ["GC"], "what Citra left behind");
        s.file(&format!("{support}/Azahar/config/qt-config.ini"), &qt("3DS"));
        assert_eq!(list("azahar", "Azahar.app"), ["3DS"]);
        s.file("Home/.config/azahar-emu/qt-config.ini", &qt("NDS"));
        assert_eq!(list("azahar", "Azahar.app"), ["NDS"]);
        assert_eq!(list("citra", "citra-qt.app"), ["GC"], "Citra knows nothing of who came after it");

        // Flycast's older folder wins while it exists
        s.file(&format!("{support}/Flycast/emu.cfg"), &format!("[config]\nDreamcast.ContentPath = {}\n", at("DC")));
        assert_eq!(list("flycast", "Flycast.app"), ["DC"]);
        s.file("Home/.flycast/emu.cfg", &format!("[config]\nDreamcast.ContentPath = {};{}\n", at("Naomi"), at("DC")));
        assert_eq!(list("flycast", "Flycast.app"), ["Naomi", "DC"]);

        // Neither keeps a list there
        assert!(list("snes9x", "Snes9x.app").is_empty() && list("mesen", "Mesen.app").is_empty());
    }

    #[test]
    fn a_portable_mac_emulator_keeps_its_settings_next_to_the_app() {
        let s = Scratch::new("mac-portable");
        let places = s.mac_places();
        let theirs = s.dir("Roms/Theirs").to_string_lossy().to_string();
        let own = s.dir("Roms/Own").to_string_lossy().to_string();
        let list = |id: &str| names(&game_folders(id, &s.root.join(format!("Applications/{id}/{id}.app/Contents/MacOS")), &places), &s.root.join("Roms"));
        let support = "Home/Library/Application Support";
        let ini = |folder: &str| format!("[GameList]\nPaths = {folder}\n");
        let dolphin = |folder: &str| format!("[General]\nISOPath0 = {folder}\n");
        let cemu = |folder: &str| format!("<GamePaths><Entry>{folder}</Entry></GamePaths>");
        let ryujinx = |folder: &str| serde_json::json!({"game_dirs": [folder]}).to_string();
        let shad = |folder: &str| serde_json::json!({"General": {"install_dirs": [folder]}}).to_string();
        let qt = |folder: &str| format!("[UI]\nPaths\\gamedirs\\1\\path={}\n", folder.replace('\\', "\\\\"));
        let melon = |folder: &str| format!("LastROMFolder = '{}'\n", folder.replace('\\', "\\\\"));
        let mgba = |folder: &str| format!("[mru]\n0={folder}/x.gba\n");
        let xemu = |folder: &str| format!("[general]\ngames_dir = '{folder}'\n");

        // Where each keeps its settings for the user, and where when it is portable
        type Settings<'a> = &'a dyn Fn(&str) -> String;
        let cases: [(&str, &str, &str, Settings); 10] = [
            ("dolphin", "Dolphin/Config/Dolphin.ini", "User/Config/Dolphin.ini", &dolphin),
            ("pcsx2", "PCSX2/inis/PCSX2.ini", "inis/PCSX2.ini", &ini),
            ("duckstation", "DuckStation/settings.ini", "duckstation.app/Contents/MacOS/settings.ini", &ini),
            ("cemu", "Cemu/settings.xml", "portable/settings.xml", &cemu),
            ("ryujinx", "Ryujinx/Config.json", "portable/Config.json", &ryujinx),
            ("shadps4", "shadPS4/config.json", "user/config.json", &shad),
            ("eden", "../../.config/eden/qt-config.ini", "user/config/qt-config.ini", &qt),
            ("azahar", "Azahar/config/qt-config.ini", "user/config/qt-config.ini", &qt),
            ("melonds", "../Preferences/melonDS/melonDS.toml", "portable/melonDS.toml", &melon),
            ("xemu", "xemu/xemu/xemu.toml", "xemu.toml", &xemu),
        ];
        s.dir(support);
        for (id, usual, portable, settings) in cases {
            s.dir(&format!("Applications/{id}/{id}.app/Contents/MacOS"));
            s.file(&format!("{support}/{usual}"), &settings(&theirs));
            assert_eq!(list(id), ["Theirs"], "{id}");
            s.file(&format!("Applications/{id}/{portable}"), &settings(&own));
            if ["dolphin", "pcsx2"].contains(&id) {
                assert_eq!(list(id), ["Theirs"], "{id}: a file must say that it is portable");
                s.file(&format!("Applications/{id}/portable.txt"), "");
            }
            assert_eq!(list(id), ["Own"], "{id}");
        }
        s.file("Home/.config/mgba/qt.ini", &mgba(&theirs));
        s.file("Applications/mgba/qt.ini", &mgba(&own));
        assert_eq!(list("mgba"), ["Theirs"]);
        s.file("Applications/mgba/portable.ini", "");
        assert_eq!(list("mgba"), ["Own"]);
        // Ryujinx looks inside the app first
        s.file("Applications/ryujinx/ryujinx.app/Contents/MacOS/portable/Config.json", &ryujinx(&theirs));
        assert_eq!(list("ryujinx"), ["Theirs"]);
    }

    #[test]
    fn the_folder_ppsspp_starts_browsing_from_is_not_a_games_folder() {
        let s = Scratch::new("mac-psp");
        let places = s.mac_places();
        let psp = s.dir("Home/Documents/PSP");
        let program_dir = s.dir("Applications/PPSSPPSDL.app/Contents/MacOS");
        let settings = |current: &Path| format!("[General]\nCurrentDirectory = {}\n[PinnedPaths]\nPath0 = {}\n", current.display(), psp.display());
        for wide in [s.root.join("Home"), s.root.clone(), PathBuf::from("/")] {
            s.file("Home/.config/ppsspp/PSP/SYSTEM/ppsspp.ini", &settings(&wide));
            assert_eq!(game_folders("ppsspp", &program_dir, &places), std::slice::from_ref(&psp), "{}", wide.display());
        }
        assert!(is_too_wide(Path::new("/Volumes/Games"), &places) && is_too_wide(Path::new("/Volumes"), &places), "a whole disk");
        assert!(!is_too_wide(Path::new("/Volumes/Games/PSP"), &places));
        assert!(!is_too_wide(Path::new("/Volumes/Games"), &s.places()), "the disks of a Mac only");

        // The memory stick moved elsewhere, as PPSSPP's preferences say
        let moved = s.dir("Roms/Moved");
        s.file("Stick/PSP/SYSTEM/ppsspp.ini", &settings(&moved));
        let mut preferences = plist::Dictionary::new();
        preferences.insert("UserPreferredMemoryStickDirectoryPath".into(), s.root.join("Stick").to_string_lossy().into_owned().into());
        s.dir("Home/Library/Preferences");
        plist::Value::Dictionary(preferences).to_file_binary(s.root.join("Home/Library/Preferences/org.ppsspp.ppsspp.plist")).unwrap();
        assert_eq!(game_folders("ppsspp", &program_dir, &places), [psp, moved]);
    }

    #[test]
    fn the_folders_of_a_mac_follow_from_the_user_s_own() {
        let places = Places::on_a_mac(Some("/Users/ada".into()), None);
        assert_eq!(places.os, Os::MacOs);
        assert_eq!(places.program_dirs, [Path::new("/Applications"), Path::new("/Users/ada/Applications")]);
        assert_eq!(places.profile_dirs, ["Desktop", "Documents", "Downloads"].map(|folder| Path::new("/Users/ada").join(folder)));
        assert_eq!(places.documents, [Path::new("/Users/ada/Documents")]);
        assert_eq!(places.config_home.as_deref(), Some(Path::new("/Users/ada/.config")));
        // Without the user's folder only the shared ones are left
        let nobody = Places::on_a_mac(None, None);
        assert_eq!(nobody.program_dirs, [Path::new("/Applications")]);
        assert!(nobody.profile_dirs.is_empty() && nobody.config_home.is_none() && nobody.app_support("Dolphin").is_none());
        #[cfg(unix)]
        for (given, used) in [("/cfg", "/cfg"), ("relative", "/Users/ada/.config")] {
            let places = Places::on_a_mac(Some("/Users/ada".into()), Some(given.into()));
            assert_eq!(places.config_home.as_deref(), Some(Path::new(used)));
        }
    }
}
