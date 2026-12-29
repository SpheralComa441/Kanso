use crate::cleaner::clean_game_title;
use crate::i18n::T;
use crate::mac_bundle::{self, enclosing_app, is_app_path, is_launchable_on, Bundle};
use crate::models::{
    is_absolute_local_path, is_from_another_system, is_native_local_path, DetectedGame, GamePlatform,
    SourceScanOutput,
};
use crate::platform::Os;
use crate::playtime::is_shared_folder;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

/// Case-insensitive substrings excluded when scanning standalone `.exe` files.
pub const EXCLUDED_EXE_SUBSTRINGS: &[&str] = &[
    "unins",
    "crash",
    "redist",
    "dxsetup",
    "vc_redist",
    "launcher",
    "setup",
    "prereq",
    "anticheat",
    "easyanticheat",
    "battleye",
    "updater",
    "cleanup",
    "touchup",
];

/// Generic binary subfolder names that should not be used as a game's display title.
const GENERIC_BIN_DIRS: &[&str] = &[
    "bin",
    "binaries",
    "win64",
    "win32",
    "x64",
    "x86",
    "release",
    "game",
    "retail",
];

/// Shared parent container directory names that should never be treated as a single game's
/// `install_dir` (which would broaden playtime process tracking and DLSS scans to unrelated apps).
const CONTAINER_DIRS: &[&str] = &[
    "desktop",
    "downloads",
    "documents",
    "games",
    "giochi",
    "juegos",
    "program files",
    "program files (x86)",
    "programs",
    "apps",
    "software",
    "portable",
    "indie",
    "users",
    "home",
    "public",
    "tmp",
    "temp",
    "roms",
];

/// The same for the folders macOS keeps its apps in.
const MAC_CONTAINER_DIRS: &[&str] = &["applications", "utilities"];

/// Whether a folder with this name holds the games, or the programs, of everybody.
fn is_container_dir(os: Os, name: &str) -> bool {
    let is_one = |dirs: &[&str]| dirs.iter().any(|dir| dir.eq_ignore_ascii_case(name.trim()));
    is_one(CONTAINER_DIRS) || (os.is_mac() && is_one(MAC_CONTAINER_DIRS))
}

/// How the identifiers of the Mac apps that are not games begin, in lower case: the apps of macOS,
/// Kanso, and the clients of the stores, which say that they are games. Epic's own are named one by
/// one: the example it gives for the games made with its engine begins with `com.epicgames.` too.
const NOT_GAME_APP_IDS: &[&str] = &[
    "com.apple.",
    "com.kanso.launcher",
    "com.valvesoftware.steam",
    "com.epicgames.epicgameslauncher",
    "com.epicgames.eglv2",
    "com.gog.galaxy",
    "net.battle.",
    "com.riotgames.",
    "com.ea.mac.eaapp",
    "io.itch.mac",
    "com.heroicgameslauncher.hgl",
    "com.codeweavers.crossover",
];

/// Folders that look like one thing in the Finder, or that are parts of a program: no game of its
/// own is inside. Apps are the other kind, and are looked for.
const MAC_PACKAGE_EXTENSIONS: &[&str] = &[".framework", ".bundle", ".plugin", ".appex", ".xpc"];

/// How the builds for the Mac may end their name, which is not part of the game's.
const MAC_BUILD_SUFFIXES: &[&str] = &["-mac-shipping", "-macos", "_macos", "-mac", "_mac", "-osx", "_osx"];

/// Generic executable stems that should fall back to the parent game directory name when present.
const GENERIC_EXE_STEMS: &[&str] = &[
    "game",
    "launcher",
    "play",
    "start",
    "run",
    "main",
    "client",
    "shipping",
    "application",
    "app",
    "bin",
    "win64",
    "win32",
];

/// Returns `true` if `path` looks like an `.exe` file path (without applying helper-binary exclusions).
pub fn is_exe_path(path: &Path) -> bool {
    let has_exe_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !has_exe_ext {
        return false;
    }
    let raw = path.to_string_lossy();
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    base.len() > 4 && base[..base.len() - 4].chars().any(|c| !c.is_whitespace())
}

/// Returns `true` if `path` has an `.exe` extension and its filename does NOT
/// contain any of the excluded substrings (`unins`, `crash`, `redist`, `dxsetup`,
/// `vc_redist`, `launcher`, etc.).
pub fn is_valid_game_executable(path: &Path) -> bool {
    if !is_exe_path(path) {
        return false;
    }

    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    !is_helper_name(file_name)
}

/// Whether a program is called as installers, crash handlers and the like are.
fn is_helper_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    EXCLUDED_EXE_SUBSTRINGS.iter().any(|pattern| lower.contains(pattern))
}

/// [`is_helper_name`] for a Mac app, which is called as the game itself is: `Crashlands.app` is one.
fn is_helper_app(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("crash") && !["handler", "report", "send"].iter().any(|what| lower.contains(what)) {
        return is_helper_name(&lower.replace("crash", ""));
    }
    is_helper_name(name)
}

/// Whether what a folder is called says that no game is in it: the redistributables that come
/// with games.
fn is_redist_dir(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "redist" | "_commonredist" | "__installer" | "directx")
}

/// Where `path` really is on a Mac, links followed and spelt as on the disk: an app has one id,
/// and is recognised when it runs, however the user came to it. Elsewhere the path is left alone.
fn real_path_on(os: Os, path: &str) -> PathBuf {
    // Off Unix there is a Mac in the tests only, and following links rewrites the whole path
    if os.is_mac() && cfg!(unix) {
        if let Ok(real) = std::fs::canonicalize(path) {
            return real;
        }
    }
    PathBuf::from(path)
}

/// The program a path chosen by the user stands for. On a Mac a path that leads inside an app
/// stands for the whole app.
fn program_at(os: Os, path: &str) -> PathBuf {
    let real = real_path_on(os, path);
    os.is_mac().then(|| enclosing_app(&real)).flatten().unwrap_or(real)
}

/// Whether the program at `path` can be a game added by hand: an `.exe`, or on a Mac an app or
/// any program made for it.
pub(crate) fn is_custom_executable(os: Os, path: &Path) -> bool {
    match os {
        Os::MacOs => is_launchable_on(os, path),
        Os::Windows | Os::Other => path.is_file() && is_exe_path(path),
    }
}

/// The program the user picked as a game, checked, by the path the library keeps for it.
pub fn picked_program(raw: &str) -> Result<PathBuf, String> {
    picked_program_on(Os::HERE, raw)
}

fn picked_program_on(os: Os, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > 520
        || trimmed.chars().any(char::is_control)
        || !is_absolute_local_path(trimmed)
        || (os.is_mac() && !is_native_local_path(os, trimmed))
    {
        return Err(T::NotAnExecutable.s().to_string());
    }
    let path = program_at(os, trimmed);
    if !path.exists() {
        return Err(format!("{}: {}", T::CustomExeMissing.s(), path.display()));
    }
    if !is_custom_executable(os, &path) {
        let why = if os.is_mac() { crate::launch::why_not_launchable(os, &path) } else { T::NotAnExecutable };
        return Err(format!("{}: {}", why.s(), path.display()));
    }
    Ok(path)
}

/// The key of a folder or program written in the settings, to compare with the paths of the
/// games the scans found there.
pub fn settings_path_key(path: &str) -> String {
    settings_path_key_on(Os::HERE, path)
}

fn settings_path_key_on(os: Os, path: &str) -> String {
    normalize_path_key(&program_at(os, path.trim()).to_string_lossy())
}

/// Scans user-provided custom folders for standalone games: `.exe` files on Windows, apps on a
/// Mac, excluding installers, crash handlers, redistributables, and secondary launchers.
pub fn scan_custom_folders(
    custom_folders: &[String],
    known_install_dirs: &[String],
) -> SourceScanOutput {
    scan_custom_folders_on(Os::HERE, custom_folders, known_install_dirs)
}

/// [`scan_custom_folders`] by the rules of `os`.
pub fn scan_custom_folders_on(
    os: Os,
    custom_folders: &[String],
    known_install_dirs: &[String],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let known_normalized: HashSet<String> = known_install_dirs
        .iter()
        .map(|p| normalize_path_key(&real_path_on(os, p).to_string_lossy()))
        .filter(|p| !p.is_empty())
        .collect();
    let is_known = |path_key: &str| {
        known_normalized.iter().any(|known| {
            path_key == *known
                || path_key
                    .strip_prefix(known.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };

    let mut seen_exe_keys = HashSet::new();

    for raw_folder in custom_folders {
        let trimmed = raw_folder.trim();
        if !is_absolute_local_path(trimmed) || is_from_another_system(os, trimmed) {
            continue;
        }
        let root = real_path_on(os, trimmed);
        if !root.exists() {
            output.warnings.push(format!(
                "{}: {}",
                T::CustomFolderMissing.s(),
                root.display()
            ));
            continue;
        }
        if !root.is_dir() {
            output
                .warnings
                .push(format!("{}: {}", T::NotAFolder.s(), root.display()));
            continue;
        }

        if os.is_mac() {
            // After a no to what macOS asks about Documents, Desktop, Downloads and other disks,
            // a folder looks like an empty one
            if std::fs::read_dir(&root).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied) {
                output.warnings.push(format!("{} ({})", T::FolderRefused.s(), root.display()));
                continue;
            }
            for app in game_apps_in(&root, &mac_application_folders()) {
                let key = normalize_path_key(&app.path.to_string_lossy());
                if !is_known(&key) && seen_exe_keys.insert(key) {
                    output.games.push(build_standalone_game_on(os, &app.path, None));
                }
            }
            continue;
        }

        let mut discovered_exes: Vec<PathBuf> = Vec::new();

        for entry in WalkDir::new(&root)
            .max_depth(5)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| entry.depth() == 0 || !is_redist_dir(&entry.file_name().to_string_lossy()))
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            if !is_valid_game_executable(path) {
                continue;
            }

            // Skip executables located inside an already discovered Steam/Epic install dir
            if is_known(&normalize_path_key(&path.to_string_lossy())) {
                continue;
            }

            discovered_exes.push(path.to_path_buf());
        }

        discovered_exes.sort();

        // Count how many valid executables exist per top-level child directory of `root`
        let mut group_counts: HashMap<Option<String>, usize> = HashMap::new();
        for exe in &discovered_exes {
            let top_group = first_subdir_under(&root, exe);
            *group_counts.entry(top_group).or_insert(0) += 1;
        }

        let total_in_root = discovered_exes.len();

        for exe in discovered_exes {
            let exe_str = exe.to_string_lossy().to_string();
            let exe_key = normalize_path_key(&exe_str);
            if !seen_exe_keys.insert(exe_key.clone()) {
                continue;
            }

            let top_group = first_subdir_under(&root, &exe);
            let group_count = group_counts.get(&top_group).copied().unwrap_or(0);

            let (title, install_dir) = derive_standalone_title_and_dir(
                &root,
                &exe,
                top_group.as_deref(),
                group_count,
                total_in_root,
            );

            let id = standalone_game_id(&exe_str);
            let clean = clean_game_title(&title);

            output.games.push(DetectedGame::new_detected(
                id,
                title,
                clean,
                GamePlatform::Standalone,
                None,
                install_dir.to_string_lossy().to_string(),
                Some(exe_str),
                None,
            ));
        }
    }

    output
}

/// The folders of a Mac that hold the apps of everything, not only games.
fn mac_application_folders() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    std::iter::once(PathBuf::from("/Applications"))
        .chain(home)
        .map(|folder| real_path_on(Os::MacOs, &folder.to_string_lossy()))
        .collect()
}

/// The apps below `root` that are games, sorted. In `application_folders` only an app that says it
/// is a game is taken for one; a folder of the user's own is taken at its word.
fn game_apps_in(root: &Path, application_folders: &[PathBuf]) -> Vec<Bundle> {
    let mut apps: Vec<Bundle> = WalkDir::new(root)
        .max_depth(5)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| entry.depth() == 0 || !is_left_alone(entry))
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_dir() && is_app_path(entry.path()))
        .filter(|entry| !is_helper_app(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| mac_bundle::read(entry.path()))
        .filter(|app| app.executable.is_some())
        .filter(|app| {
            let id = app.id.as_deref().unwrap_or_default().to_ascii_lowercase();
            !NOT_GAME_APP_IDS.iter().any(|known| id.starts_with(known))
        })
        .filter(|app| app.is_game() || !application_folders.iter().any(|folder| app.path.starts_with(folder)))
        .filter(|app| !is_steam_shortcut(app))
        .collect();
    apps.sort_by(|a, b| a.path.cmp(&b.path));
    apps
}

/// Whether the app is a shortcut Steam made for one of its games: a script that only asks Steam to
/// start it. The game is in the library already, as Steam's.
fn is_steam_shortcut(app: &Bundle) -> bool {
    let mut start = Vec::new();
    let read = app.executable.as_deref().and_then(|program| {
        std::fs::File::open(program).ok()?.take(4096).read_to_end(&mut start).ok()
    });
    read.is_some() && start.starts_with(b"#!") && String::from_utf8_lossy(&start).contains("steam://run")
}

/// Whether the search for apps passes over a folder: one the Finder does not show, a part of a
/// program, what macOS leaves behind in archives, and everything inside an app, which is one thing.
fn is_left_alone(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
    crate::plugins::registry::is_hidden_name(&name)
        || is_redist_dir(&name)
        || MAC_PACKAGE_EXTENSIONS.iter().any(|extension| name.ends_with(extension))
        || entry.path().parent().is_some_and(is_app_path)
        || (entry.file_type().is_dir() && has_hidden_mark(entry))
}

/// Whether the folder is marked as hidden, as `Library` is in every home folder.
#[cfg(target_os = "macos")]
fn has_hidden_mark(entry: &DirEntry) -> bool {
    use std::os::macos::fs::MetadataExt;
    entry.metadata().is_ok_and(|meta| meta.st_flags() & libc::UF_HIDDEN != 0)
}

#[cfg(not(target_os = "macos"))]
fn has_hidden_mark(_entry: &DirEntry) -> bool {
    false
}

/// Deterministic ID shared by standalone folder scans and individual `.exe` entries.
pub fn standalone_game_id(exe_path: &str) -> String {
    let exe_key = normalize_path_key(exe_path);
    format!("standalone:{:016x}", fnv1a_64(exe_key.as_bytes()))
}

fn derive_single_exe_title_and_dir(os: Os, exe: &Path) -> (String, String) {
    let mut dir = exe.parent();
    while let Some(d) = dir {
        let Some(name) = d.file_name().and_then(|n| n.to_str()) else {
            break;
        };
        if GENERIC_BIN_DIRS.iter().any(|g| g.eq_ignore_ascii_case(name)) {
            dir = d.parent();
        } else {
            break;
        }
    }

    let safe_dir = dir.filter(|d| is_a_games_own(os, d));

    let raw_stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let pretty_stem = prettify_exe_stem(raw_stem);
    let stem_is_generic = pretty_stem.is_empty()
        || GENERIC_EXE_STEMS
            .iter()
            .any(|g| g.eq_ignore_ascii_case(&pretty_stem));

    let title = if stem_is_generic {
        safe_dir
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
            .map(prettify_name)
            .filter(|s| !s.is_empty())
            .or_else(|| (!pretty_stem.is_empty()).then_some(pretty_stem.clone()))
            .unwrap_or_else(|| T::LocalGame.s().to_string())
    } else {
        pretty_stem
    };

    let install_dir = safe_dir
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();

    (title, install_dir)
}

/// Whether a folder can be one game's: it is not where many are kept.
fn is_a_games_own(os: Os, dir: &Path) -> bool {
    dir.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| !name.trim().is_empty() && !is_container_dir(os, name))
        && !is_shared_folder(os, &dir.to_string_lossy())
}

/// The title of a Mac app: its name in the Finder, or that of its folder when it is one that any
/// game may have (`Game.app`).
fn title_of_app(app: &Path) -> String {
    let stem = app.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let lower = stem.to_ascii_lowercase();
    let build = MAC_BUILD_SUFFIXES.iter().find(|suffix| lower.len() > suffix.len() && lower.ends_with(*suffix));
    let title = prettify_name(&stem[..stem.len() - build.map_or(0, |suffix| suffix.len())]);
    if !title.is_empty() && !GENERIC_EXE_STEMS.iter().any(|g| g.eq_ignore_ascii_case(&title)) {
        return title;
    }
    app.parent()
        .filter(|dir| is_a_games_own(Os::MacOs, dir))
        .and_then(|dir| dir.file_name()?.to_str())
        .map(prettify_name)
        .or_else(|| (!title.is_empty()).then_some(title))
        .unwrap_or_else(|| T::LocalGame.s().to_string())
}

/// Builds a `DetectedGame` for an individual user-picked `.exe` path, or Mac app.
pub fn build_standalone_game_from_exe(
    exe: &Path,
    explicit_title: Option<&str>,
) -> DetectedGame {
    build_standalone_game_on(Os::HERE, exe, explicit_title)
}

fn build_standalone_game_on(os: Os, exe: &Path, explicit_title: Option<&str>) -> DetectedGame {
    let exe_str = exe.to_string_lossy().to_string();
    let app = os.is_mac().then(|| mac_bundle::read(exe)).flatten();
    let (derived_title, install_dir) = match &app {
        // The app is all there is of the game, and the folder it is in is not the game's
        Some(app) => (title_of_app(&app.path), exe_str.clone()),
        None => derive_single_exe_title_and_dir(os, exe),
    };
    let explicit = explicit_title
        .map(|raw| {
            raw.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(160)
                .collect::<String>()
        })
        .filter(|t| !t.is_empty());
    let has_custom_title = explicit.as_deref().is_some_and(|t| t != derived_title);
    let title = explicit.unwrap_or(derived_title);
    let clean = clean_game_title(&title);
    let id = standalone_game_id(&exe_str);
    let mut game = DetectedGame::new_detected(
        id,
        title,
        clean,
        GamePlatform::Standalone,
        None,
        install_dir,
        Some(exe_str),
        None,
    );
    game.custom_override = has_custom_title;
    game.version = match app {
        Some(app) => app.version.or(app.build),
        None => crate::pe_version::file_version(exe).map(|v| v.short()),
    };
    game
}

/// Scans individual user-added programs, keeping explicitly chosen launchers/executables
/// and skipping entries already present in `existing_exe_keys` or `existing_ids`.
pub fn scan_custom_executables(
    custom_executables: &[String],
    existing_exe_keys: &HashSet<String>,
    existing_ids: &HashSet<String>,
) -> SourceScanOutput {
    scan_custom_executables_on(Os::HERE, custom_executables, existing_exe_keys, existing_ids)
}

/// [`scan_custom_executables`] by the rules of `os`.
pub fn scan_custom_executables_on(
    os: Os,
    custom_executables: &[String],
    existing_exe_keys: &HashSet<String>,
    existing_ids: &HashSet<String>,
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_exe_keys = HashSet::new();

    for raw_exe in custom_executables {
        let trimmed = raw_exe.trim();
        if !is_absolute_local_path(trimmed) || is_from_another_system(os, trimmed) {
            continue;
        }
        let exe_path = program_at(os, trimmed);
        if !exe_path.exists() {
            output.warnings.push(format!(
                "{}: {}",
                T::CustomExeMissing.s(),
                exe_path.display()
            ));
            continue;
        }
        if !is_custom_executable(os, &exe_path) {
            output.warnings.push(format!(
                "{}: {}",
                T::NotAnExecutable.s(),
                exe_path.display()
            ));
            continue;
        }

        let exe_str = exe_path.to_string_lossy();
        let exe_key = normalize_path_key(&exe_str);
        if existing_exe_keys.contains(&exe_key) || !seen_exe_keys.insert(exe_key) {
            continue;
        }
        let id = standalone_game_id(&exe_str);
        if existing_ids.contains(&id) {
            continue;
        }

        output.games.push(build_standalone_game_on(os, &exe_path, None));
    }

    output
}

fn first_subdir_under(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let mut comps = rel.components();
    let first = comps.next()?;
    // Ensure there is at least one more component (the filename itself), meaning `first` is a directory
    comps.next()?;
    if let Component::Normal(os) = first {
        os.to_str().map(|s| s.to_string())
    } else {
        None
    }
}

fn derive_standalone_title_and_dir(
    root: &Path,
    exe: &Path,
    top_group: Option<&str>,
    group_count: usize,
    total_in_root: usize,
) -> (String, PathBuf) {
    // An executable lying straight in a shared container (Games, Downloads, ...) has no folder
    // of its own: the rule `derive_single_exe_title_and_dir` applies
    let root_is_container = root
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| CONTAINER_DIRS.iter().any(|c| c.eq_ignore_ascii_case(name.trim())));
    let parent_dir = if top_group.is_none() && root_is_container {
        PathBuf::new()
    } else {
        exe.parent().unwrap_or(root).to_path_buf()
    };

    if let Some(sub) = top_group {
        let is_generic = GENERIC_BIN_DIRS
            .iter()
            .any(|g| g.eq_ignore_ascii_case(sub));

        if !is_generic && group_count == 1 {
            // E.g. D:\Games\Hollow Knight\hollow_knight.exe -> "Hollow Knight"
            return (prettify_name(sub), root.join(sub));
        }

        if is_generic && total_in_root == 1 {
            // User added the game folder directly, e.g. D:\Games\Witcher 3\bin\x64\witcher3.exe
            if let Some(root_name) = root.file_name().and_then(|n| n.to_str()) {
                return (prettify_name(root_name), root.to_path_buf());
            }
        }
    } else if total_in_root == 1 {
        // Single exe directly inside `root`: if stem matches a generic shipping name, fallback to root name
        if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
            let pretty = prettify_exe_stem(stem);
            if !pretty.is_empty() {
                return (pretty, parent_dir);
            }
        }
    }

    let fallback_title = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .map(prettify_exe_stem)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| T::LocalGame.s().to_string());

    (fallback_title, parent_dir)
}

fn prettify_exe_stem(stem: &str) -> String {
    let mut working = stem.to_string();
    for unreal_suffix in ["-Win64-Shipping", "-Win32-Shipping", "_Win64_Shipping"] {
        if working.len() > unreal_suffix.len()
            && working
                .to_ascii_lowercase()
                .ends_with(&unreal_suffix.to_ascii_lowercase())
        {
            working.truncate(working.len() - unreal_suffix.len());
            break;
        }
    }
    prettify_name(&working)
}

fn prettify_name(name: &str) -> String {
    let replaced = if !name.contains(' ') && name.contains('_') {
        name.replace('_', " ")
    } else {
        name.to_string()
    };
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn normalize_path_key(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn filters_all_excluded_executable_patterns() {
        assert!(is_valid_game_executable(Path::new("HollowKnight.exe")));
        assert!(is_valid_game_executable(Path::new("Celeste.EXE")));

        // Excluded substrings (case-insensitive)
        assert!(!is_valid_game_executable(Path::new("unins000.exe")));
        assert!(!is_valid_game_executable(Path::new(
            "UnityCrashHandler64.exe"
        )));
        assert!(!is_valid_game_executable(Path::new("UEPrereqSetup_redist.exe")));
        assert!(!is_valid_game_executable(Path::new("DXSETUP.exe")));
        assert!(!is_valid_game_executable(Path::new("VC_redist.x64.exe")));
        assert!(!is_valid_game_executable(Path::new("GameLauncher.exe")));

        // Non-executables
        assert!(!is_valid_game_executable(Path::new("readme.txt")));
        assert!(!is_valid_game_executable(Path::new("steam_api64.dll")));
    }

    #[test]
    fn scans_custom_folder_and_excludes_helper_binaries() {
        let tmp = tempdir().expect("tempdir");
        let games_dir = tmp.path().join("StandaloneGames");

        let hk_dir = games_dir.join("Hollow Knight");
        fs::create_dir_all(&hk_dir).unwrap();
        fs::write(hk_dir.join("hollow_knight.exe"), b"mock").unwrap();
        fs::write(hk_dir.join("UnityCrashHandler64.exe"), b"mock").unwrap();
        fs::write(hk_dir.join("unins000.exe"), b"mock").unwrap();

        let celeste_dir = games_dir.join("Celeste");
        fs::create_dir_all(celeste_dir.join("_CommonRedist")).unwrap();
        fs::write(celeste_dir.join("Celeste.exe"), b"mock").unwrap();
        fs::write(
            celeste_dir.join("_CommonRedist").join("vc_redist.x64.exe"),
            b"mock",
        )
        .unwrap();
        fs::write(
            celeste_dir.join("_CommonRedist").join("DXSETUP.exe"),
            b"mock",
        )
        .unwrap();
        fs::write(celeste_dir.join("Launcher.exe"), b"mock").unwrap();

        let out = scan_custom_folders_on(Os::Windows, &[games_dir.to_string_lossy().to_string()], &[]);
        assert!(out.warnings.is_empty(), "warnings: {:?}", out.warnings);
        assert_eq!(out.games.len(), 2);

        let titles: Vec<&str> = out.games.iter().map(|g| g.title.as_str()).collect();
        assert!(titles.contains(&"Hollow Knight"));
        assert!(titles.contains(&"Celeste"));
        assert!(out
            .games
            .iter()
            .all(|g| g.platform == GamePlatform::Standalone));
    }

    #[test]
    fn known_dir_prefix_does_not_hide_sibling_folder_with_longer_name() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("Games");
        let portal = root.join("Portal");
        let portal2 = root.join("Portal 2");
        fs::create_dir_all(&portal).unwrap();
        fs::create_dir_all(&portal2).unwrap();
        fs::write(portal.join("hl2.exe"), b"mock").unwrap();
        fs::write(portal2.join("portal2.exe"), b"mock").unwrap();

        let out = scan_custom_folders_on(
            Os::Windows,
            &[root.to_string_lossy().to_string()],
            &[portal.to_string_lossy().to_string()],
        );
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].title, "Portal 2");
    }

    #[test]
    fn an_executable_lying_straight_in_a_shared_folder_has_no_folder_of_its_own() {
        let tmp = tempdir().expect("tempdir");
        let scan = |folder: &Path| scan_custom_folders_on(Os::Windows, &[folder.to_string_lossy().to_string()], &[]).games;

        let games_dir = tmp.path().join("Games");
        let hk_dir = games_dir.join("Hollow Knight");
        fs::create_dir_all(&hk_dir).unwrap();
        fs::write(games_dir.join("Loose.exe"), b"mock").unwrap();
        fs::write(hk_dir.join("hollow_knight.exe"), b"mock").unwrap();
        let found = scan(&games_dir);
        let dir_of = |title: &str| found.iter().find(|g| g.title == title).unwrap().install_dir.clone();
        assert_eq!(dir_of("Loose"), "", "the shared Games folder is not one game's");
        assert_eq!(Path::new(&dir_of("Hollow Knight")), hk_dir);

        // The only executable of a shared folder too: what else runs from below that folder
        // (a store's library kept there) is not this game
        let downloads_dir = tmp.path().join("Downloads");
        fs::create_dir_all(&downloads_dir).unwrap();
        let solo_exe = downloads_dir.join("Solo.exe");
        fs::write(&solo_exe, b"mock").unwrap();
        let found = scan(&downloads_dir);
        assert_eq!(found[0].install_dir, "");
        let matcher = crate::playtime::ProcessMatcher::new(&found);
        let steam_exe = downloads_dir.join("SteamLibrary").join("steamapps").join("common").join("Portal").join("portal.exe");
        assert!(matcher.running_games([steam_exe.to_string_lossy()]).is_empty());
        let as_the_system_tells_it = crate::playtime::real_path_key(&solo_exe.to_string_lossy());
        assert_eq!(matcher.running_games([as_the_system_tells_it]).len(), 1, "still known by its executable");

        // A folder with any other name is the game's own
        let celeste_dir = tmp.path().join("Celeste");
        fs::create_dir_all(&celeste_dir).unwrap();
        fs::write(celeste_dir.join("Celeste.exe"), b"mock").unwrap();
        assert_eq!(Path::new(&scan(&celeste_dir)[0].install_dir), celeste_dir);
    }

    #[test]
    fn builds_and_scans_individual_custom_executables_with_safe_dirs_and_no_launcher_filter() {
        let tmp = tempdir().expect("tempdir");

        let desktop_dir = tmp.path().join("Desktop");
        fs::create_dir_all(&desktop_dir).unwrap();
        let desktop_exe = desktop_dir.join("Celeste.exe");
        fs::write(&desktop_exe, b"mock").unwrap();

        let desktop_game = build_standalone_game_on(Os::Windows, &desktop_exe, None);
        assert_eq!(desktop_game.title, "Celeste");
        assert!(!desktop_game.custom_override);
        assert!(
            desktop_game.install_dir.is_empty(),
            "shared Desktop dir must not become install_dir"
        );
        assert_eq!(
            desktop_game.executable_path.as_deref(),
            Some(desktop_exe.to_string_lossy().as_ref())
        );

        let shipping_dir = tmp
            .path()
            .join("Games")
            .join("AwesomeIndie")
            .join("Binaries")
            .join("Win64");
        fs::create_dir_all(&shipping_dir).unwrap();
        let shipping_exe = shipping_dir.join("Game-Win64-Shipping.exe");
        fs::write(&shipping_exe, b"mock").unwrap();
        let shipping_game = build_standalone_game_on(Os::Windows, &shipping_exe, None);
        assert_eq!(shipping_game.title, "AwesomeIndie");
        assert!(!shipping_game.custom_override);
        assert_eq!(
            Path::new(&shipping_game.install_dir),
            tmp.path().join("Games").join("AwesomeIndie")
        );

        let custom_titled =
            build_standalone_game_on(Os::Windows, &shipping_exe, Some("  My\n  Custom Title  "));
        assert_eq!(custom_titled.title, "My Custom Title");
        assert!(custom_titled.custom_override);

        // Rescanning preserves the explicit user-provided title via custom_override.
        let mut store = crate::store::LibraryStore {
            games: vec![custom_titled.clone()],
        };
        let mut rescan_report = crate::models::ScanReport {
            games: vec![build_standalone_game_on(Os::Windows, &shipping_exe, None)],
            warnings: Vec::new(),
        };
        rescan_report = store.merge_with_scan(rescan_report);
        assert_eq!(rescan_report.games[0].title, "My Custom Title");

        // Explicit *launcher*.exe is kept when user picks it individually, missing/non-exe warn.
        let folder_dir = tmp.path().join("MyGame");
        fs::create_dir_all(&folder_dir).unwrap();
        let launcher_exe = folder_dir.join("GameLauncher.exe");
        let text_file = folder_dir.join("readme.txt");
        fs::write(&launcher_exe, b"mock").unwrap();
        fs::write(&text_file, b"hello").unwrap();

        let existing_keys: HashSet<String> =
            [normalize_path_key(&desktop_exe.to_string_lossy())]
                .into_iter()
                .collect();
        let existing_ids: HashSet<String> = HashSet::new();
        let out = scan_custom_executables_on(
            Os::Windows,
            &[
                desktop_exe.to_string_lossy().to_string(),
                launcher_exe.to_string_lossy().to_string(),
                launcher_exe.to_string_lossy().to_string(),
                text_file.to_string_lossy().to_string(),
                // Written as on Windows: on a PC, the missing path of a Mac raises no warning
                r"C:\Kanso tests\MyGame\Missing.exe".to_string(),
            ],
            &existing_keys,
            &existing_ids,
        );
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].title, "GameLauncher");
        assert_eq!(out.warnings.len(), 2);
    }

    /// Writes an app that says who it is and whether it is a game.
    fn app(folder: &Path, name: &str, id: &str, category: &str) -> PathBuf {
        let info = [
            ("CFBundleExecutable", "program"),
            ("CFBundleIdentifier", id),
            ("CFBundleShortVersionString", "1.4.2"),
            ("LSApplicationCategoryType", category),
        ];
        mac_bundle::testing::app(folder, name, &info)
    }

    const GAME: &str = "public.app-category.role-playing-games";
    const TOOL: &str = "public.app-category.utilities";

    #[test]
    fn a_mac_lists_the_apps_of_a_folder_and_never_what_is_inside_them() {
        let tmp = tempdir().unwrap();
        let root = real_path_on(Os::MacOs, &tmp.path().to_string_lossy()).join("Games");
        let hades = app(&root.join("Supergiant"), "Hades", "com.supergiant.hades", "");
        app(&hades.join("Contents/Resources"), "Bonus", "com.supergiant.bonus", GAME);
        let alba = app(&root, "Alba-Mac-Shipping", "com.epicgames.Alba", GAME);
        // Programs of Windows, loose programs, parts of programs, what archives leave, what is hidden
        fs::write(root.join("Setup.exe"), b"mz").unwrap();
        fs::write(root.join("Portal.exe"), b"mz").unwrap();
        mac_bundle::testing::program(&root.join("server"));
        for inside in ["__MACOSX", ".Trash", "Engine.framework", "Audio.bundle", "_CommonRedist"] {
            app(&root.join(inside), "Hidden", "com.example.hidden", GAME);
        }
        // Helpers by name, and apps known not to be games by identifier
        for (name, id) in [
            ("UnityCrashHandler", "com.unity.crash"),
            ("Uninstall Hades", "com.supergiant.uninstall"),
            ("Steam", "com.valvesoftware.steam"),
            ("Epic Games Launcher", "com.epicgames.EpicGamesLauncher"),
            ("Chess", "com.apple.Chess"),
            ("Kanso", "com.kanso.launcher"),
        ] {
            app(&root, name, id, GAME);
        }

        let folders = [root.to_string_lossy().into_owned()];
        let found = scan_custom_folders_on(Os::MacOs, &folders, &[]);
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
        let titles: Vec<&str> = found.games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Alba", "Hades"]);
        for (game, path) in found.games.iter().zip([&alba, &hades]) {
            assert_eq!(Path::new(game.executable_path.as_deref().unwrap()), path);
            assert_eq!(Path::new(&game.install_dir), path, "the app is the whole game");
            assert_eq!(game.version.as_deref(), Some("1.4.2"));
        }

        // What a store already told of is not listed twice
        let known = [hades.to_string_lossy().into_owned()];
        assert_eq!(scan_custom_folders_on(Os::MacOs, &folders, &known).games.len(), 1);
        // The same folder on a PC holds two programs, and no app
        let on_a_pc = scan_custom_folders_on(Os::Windows, &folders, &[]).games;
        assert!(on_a_pc.iter().all(|g| g.executable_path.as_deref().is_some_and(|exe| exe.ends_with(".exe"))));
        assert!(!on_a_pc.is_empty());
    }

    #[test]
    fn the_shortcut_steam_leaves_on_a_mac_is_not_a_second_game() {
        let tmp = tempdir().unwrap();
        let shortcut = app(tmp.path(), "Hollow Knight", "", GAME);
        fs::write(shortcut.join("Contents/MacOS/program"), "#!/bin/bash\nopen steam://run/367520\n").unwrap();
        // A game may well start with a script of its own
        let celeste = app(tmp.path(), "Celeste", "com.example.celeste", GAME);
        fs::write(celeste.join("Contents/MacOS/program"), "#!/bin/bash\n./Celeste.bin.osx\n").unwrap();
        let folders = [tmp.path().to_string_lossy().into_owned()];
        let found = scan_custom_folders_on(Os::MacOs, &folders, &[]);
        let titles: Vec<&str> = found.games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Celeste"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_title_is_written_as_people_type_it_however_macos_wrote_the_name_of_the_file() {
        let tmp = tempdir().unwrap();
        let apart = app(tmp.path(), "Poke\u{301}mon Uranium", "com.example.pokemon", GAME);
        let game = build_standalone_game_on(Os::MacOs, &apart, None);
        assert_eq!((game.title.as_str(), game.clean_title.as_str()), ("Pok\u{e9}mon Uranium", "Pok\u{e9}mon Uranium"));
        assert_eq!(game.executable_path.as_deref().map(Path::new), Some(apart.as_path()), "the path stays as it is");
        // What searches online go by
        assert_eq!(crate::metadata::title_key(&game.clean_title), crate::metadata::title_key("Pok\u{e9}mon Uranium"));
    }

    #[test]
    fn a_mac_game_with_crash_in_its_name_is_not_a_crash_handler() {
        let tmp = tempdir().unwrap();
        for name in ["Crashlands", "Crash Drive 3", "CrashReportClient", "Unity Crash Handler", "Crash Launcher"] {
            app(tmp.path(), name, "com.example.app", GAME);
        }
        let folders = [tmp.path().to_string_lossy().into_owned()];
        let found = scan_custom_folders_on(Os::MacOs, &folders, &[]);
        let titles: Vec<&str> = found.games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Crash Drive 3", "Crashlands"]);
        assert!(!is_valid_game_executable(Path::new("Crashlands.exe")), "Windows goes on as it was");
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_macos_does_not_open_is_told_not_taken_for_an_empty_one() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempdir().unwrap();
        let games = fs::canonicalize(tmp.path()).unwrap().join("Games");
        app(&games, "Hades", "com.supergiant.hades", GAME);
        let folders = [games.to_string_lossy().into_owned()];
        let allow = |mode: u32| fs::set_permissions(&games, fs::Permissions::from_mode(mode)).unwrap();
        allow(0o000);
        let refused = fs::read_dir(&games).is_err();
        let found = scan_custom_folders_on(Os::MacOs, &folders, &[]);
        allow(0o755);
        // Root opens everything: nothing to see then
        if refused {
            assert!(found.games.is_empty());
            assert_eq!(found.warnings, [format!("{} ({})", T::FolderRefused.s(), games.display())]);
        }
        assert!(scan_custom_folders_on(Os::MacOs, &folders, &[]).warnings.is_empty());
    }

    #[test]
    fn where_a_mac_keeps_every_app_only_those_that_say_they_are_games_are_listed() {
        let tmp = tempdir().unwrap();
        let applications = tmp.path().join("Applications");
        let hades = app(&applications, "Hades", "com.supergiant.hades", GAME);
        let celeste = app(&applications.join("Itch"), "Celeste", "com.example.celeste", GAME);
        app(&applications, "Notes Plus", "com.example.notes", TOOL);
        app(&applications.join("Utilities"), "Meter", "com.example.meter", "");
        let list = |root: &Path, shared: &[PathBuf]| -> Vec<PathBuf> {
            game_apps_in(root, shared).into_iter().map(|app| app.path).collect()
        };
        let shared = [applications.clone()];
        assert_eq!(list(&applications, &shared), [hades, celeste.clone()]);
        assert_eq!(list(&applications.join("Itch"), &shared), [celeste]);
        assert!(list(&applications.join("Utilities"), &shared).is_empty());
        // A folder the user keeps games in is taken at its word
        assert_eq!(list(&applications, &[]).len(), 4);
    }

    #[test]
    fn a_mac_app_with_a_name_any_game_may_have_is_called_as_its_folder() {
        for (path, title) in [
            ("/Games/Night in the Woods/Game.app", "Night in the Woods"),
            ("/Games/Alba/Alba-macOS.app", "Alba"),
            ("/Applications/Hollow Knight.app", "Hollow Knight"),
        ] {
            assert_eq!(title_of_app(Path::new(path)), title, "{path}");
        }
        // The folder of everybody's apps gives no name to a game
        assert_ne!(title_of_app(Path::new("/Applications/Game.app")), "Applications");
    }

    #[test]
    fn a_folder_brought_from_the_other_system_is_passed_over_in_silence() {
        let windows = [r"C:\Kanso tests\Games".to_string()];
        let mac = ["/Kanso tests/Games".to_string()];
        let none = HashSet::new();
        for (os, foreign, own) in [(Os::MacOs, &windows, &mac), (Os::Windows, &mac, &windows)] {
            assert!(scan_custom_folders_on(os, foreign, &[]).warnings.is_empty(), "{os:?}");
            assert_eq!(scan_custom_folders_on(os, own, &[]).warnings.len(), 1, "{os:?}");
            assert!(scan_custom_executables_on(os, foreign, &none, &none).warnings.is_empty(), "{os:?}");
            assert_eq!(scan_custom_executables_on(os, own, &none, &none).warnings.len(), 1, "{os:?}");
        }
    }

    // A path of a Mac begins with a slash: a temporary folder of Windows is refused, as it must be
    #[cfg(unix)]
    #[test]
    fn a_program_picked_on_a_mac_is_the_same_game_however_its_path_is_spelt() {
        let tmp = tempdir().unwrap();
        let root = fs::canonicalize(tmp.path()).unwrap();
        let hades = app(&root.join("Games"), "Hades", "com.supergiant.hades", "");
        std::os::unix::fs::symlink(root.join("Games"), root.join("Link")).unwrap();
        let spelt = [
            hades.to_string_lossy().into_owned(),
            format!(" {}/ ", hades.display()),
            hades.join("Contents/MacOS/program").to_string_lossy().into_owned(),
            root.join("Link/Hades.app").to_string_lossy().into_owned(),
        ];
        for path in &spelt {
            assert_eq!(picked_program_on(Os::MacOs, path).as_deref(), Ok(hades.as_path()), "{path}");
        }
        let key = normalize_path_key(&hades.to_string_lossy());
        assert!(spelt.iter().all(|path| settings_path_key_on(Os::MacOs, path) == key));
        // Listed once, although the settings have it four times
        let none = HashSet::new();
        let found = scan_custom_executables_on(Os::MacOs, &spelt, &none, &none);
        assert_eq!(found.games.len(), 1);
        assert_eq!(found.games[0].id, standalone_game_id(&hades.to_string_lossy()));
        assert_eq!(found.games[0].title, "Hades");

        // A program that is not an app can be a game too: its folder is its own
        let doom = root.join("Doom/doom");
        mac_bundle::testing::program(&doom);
        assert_eq!(picked_program_on(Os::MacOs, &doom.to_string_lossy()).as_deref(), Ok(doom.as_path()));
        assert_eq!(Path::new(&build_standalone_game_on(Os::MacOs, &doom, None).install_dir), root.join("Doom"));
    }

    #[test]
    fn a_program_among_those_of_a_whole_mac_has_no_folder_of_its_own() {
        // What runs from the game's folder is the game: for play time, and when it is told to quit
        for program in ["/usr/local/bin/doom", "/opt/homebrew/bin/doom", "/opt/local/bin/doom", "/Users/ada/.local/bin/doom"] {
            let game = build_standalone_game_on(Os::MacOs, Path::new(program), None);
            assert_eq!((game.title.as_str(), game.install_dir.as_str()), ("doom", ""), "{program}");
        }
        let alone = "/opt/homebrew/Cellar/doom/2.8/bin/doom";
        let game = build_standalone_game_on(Os::MacOs, Path::new(alone), None);
        assert_eq!(Path::new(&game.install_dir), Path::new("/opt/homebrew/Cellar/doom/2.8"));
    }

    #[cfg(unix)]
    #[test]
    fn what_a_mac_cannot_start_is_refused_when_it_is_picked() {
        let tmp = tempdir().unwrap();
        let exe = tmp.path().join("Setup.exe");
        mac_bundle::testing::program(&exe);
        let text = tmp.path().join("readme.txt");
        fs::write(&text, b"hello").unwrap();
        let why = |path: &str| picked_program_on(Os::MacOs, path).unwrap_err();
        assert!(why(&exe.to_string_lossy()).starts_with(T::MadeForWindows.s()));
        assert!(why(&text.to_string_lossy()).starts_with(T::NotAnExecutable.s()));
        assert!(why(&tmp.path().join("Gone.app").to_string_lossy()).starts_with(T::CustomExeMissing.s()));
        for path in [r"C:\Games\Hades.exe", "Hades.app", r"\\nas\Hades.app", ""] {
            assert_eq!(why(path), T::NotAnExecutable.s(), "{path}");
        }
        // The same choice on a PC
        assert_eq!(picked_program_on(Os::Windows, &exe.to_string_lossy()).as_deref(), Ok(exe.as_path()));
        assert!(picked_program_on(Os::Windows, &text.to_string_lossy()).is_err());
    }
}
