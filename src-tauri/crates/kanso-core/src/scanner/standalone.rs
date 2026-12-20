use crate::cleaner::clean_game_title;
use crate::i18n::T;
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use walkdir::WalkDir;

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
    let lower = file_name.to_ascii_lowercase();
    !EXCLUDED_EXE_SUBSTRINGS
        .iter()
        .any(|pattern| lower.contains(pattern))
}

/// Scans user-provided custom folders for standalone `.exe` games, excluding installers,
/// crash handlers, redistributables, and secondary launchers.
pub fn scan_custom_folders(
    custom_folders: &[String],
    known_install_dirs: &[String],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let known_normalized: HashSet<String> = known_install_dirs
        .iter()
        .map(|p| normalize_path_key(p))
        .filter(|p| !p.is_empty())
        .collect();

    let mut seen_exe_keys = HashSet::new();

    for raw_folder in custom_folders {
        let trimmed = raw_folder.trim();
        if !crate::models::is_absolute_local_path(trimmed) {
            continue;
        }
        let root = PathBuf::from(trimmed);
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

        let mut discovered_exes: Vec<PathBuf> = Vec::new();

        for entry in WalkDir::new(&root)
            .max_depth(5)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                entry.depth() == 0
                    || !matches!(
                        entry.file_name().to_string_lossy().to_ascii_lowercase().as_str(),
                        "redist" | "_commonredist" | "__installer" | "directx"
                    )
            })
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
            let path_key = normalize_path_key(&path.to_string_lossy());
            if known_normalized.iter().any(|known| {
                path_key == *known
                    || path_key
                        .strip_prefix(known.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }) {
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

/// Deterministic ID shared by standalone folder scans and individual `.exe` entries.
pub fn standalone_game_id(exe_path: &str) -> String {
    let exe_key = normalize_path_key(exe_path);
    format!("standalone:{:016x}", fnv1a_64(exe_key.as_bytes()))
}

fn derive_single_exe_title_and_dir(exe: &Path) -> (String, String) {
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

    let safe_dir = dir.filter(|d| {
        d.file_name().and_then(|n| n.to_str()).is_some_and(|name| {
            let trimmed = name.trim();
            !trimmed.is_empty()
                && !CONTAINER_DIRS.iter().any(|c| c.eq_ignore_ascii_case(trimmed))
        })
    });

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

/// Builds a `DetectedGame` for an individual user-picked `.exe` path.
pub fn build_standalone_game_from_exe(
    exe: &Path,
    explicit_title: Option<&str>,
) -> DetectedGame {
    let exe_str = exe.to_string_lossy().to_string();
    let (derived_title, install_dir) = derive_single_exe_title_and_dir(exe);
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
    game.version = crate::pe_version::file_version(exe).map(|v| v.short());
    game
}

/// Scans individual user-added `.exe` paths, keeping explicitly chosen launchers/executables
/// and skipping entries already present in `existing_exe_keys` or `existing_ids`.
pub fn scan_custom_executables(
    custom_executables: &[String],
    existing_exe_keys: &HashSet<String>,
    existing_ids: &HashSet<String>,
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_exe_keys = HashSet::new();

    for raw_exe in custom_executables {
        let trimmed = raw_exe.trim();
        if !crate::models::is_absolute_local_path(trimmed) {
            continue;
        }
        let exe_path = PathBuf::from(trimmed);
        if !exe_path.exists() {
            output.warnings.push(format!(
                "{}: {}",
                T::CustomExeMissing.s(),
                exe_path.display()
            ));
            continue;
        }
        if !exe_path.is_file() || !is_exe_path(&exe_path) {
            output.warnings.push(format!(
                "{}: {}",
                T::NotAnExecutable.s(),
                exe_path.display()
            ));
            continue;
        }

        let exe_key = normalize_path_key(trimmed);
        if existing_exe_keys.contains(&exe_key) || !seen_exe_keys.insert(exe_key) {
            continue;
        }
        let id = standalone_game_id(trimmed);
        if existing_ids.contains(&id) {
            continue;
        }

        output.games.push(build_standalone_game_from_exe(&exe_path, None));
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

        let out = scan_custom_folders(&[games_dir.to_string_lossy().to_string()], &[]);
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

        let out = scan_custom_folders(
            &[root.to_string_lossy().to_string()],
            &[portal.to_string_lossy().to_string()],
        );
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].title, "Portal 2");
    }

    #[test]
    fn an_executable_lying_straight_in_a_shared_folder_has_no_folder_of_its_own() {
        let tmp = tempdir().expect("tempdir");
        let scan = |folder: &Path| scan_custom_folders(&[folder.to_string_lossy().to_string()], &[]).games;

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
        assert_eq!(matcher.running_games([solo_exe.to_string_lossy()]).len(), 1, "still known by its executable");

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

        let desktop_game = build_standalone_game_from_exe(&desktop_exe, None);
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
        let shipping_game = build_standalone_game_from_exe(&shipping_exe, None);
        assert_eq!(shipping_game.title, "AwesomeIndie");
        assert!(!shipping_game.custom_override);
        assert_eq!(
            Path::new(&shipping_game.install_dir),
            tmp.path().join("Games").join("AwesomeIndie")
        );

        let custom_titled =
            build_standalone_game_from_exe(&shipping_exe, Some("  My\n  Custom Title  "));
        assert_eq!(custom_titled.title, "My Custom Title");
        assert!(custom_titled.custom_override);

        // Rescanning preserves the explicit user-provided title via custom_override.
        let mut store = crate::store::LibraryStore {
            games: vec![custom_titled.clone()],
        };
        let mut rescan_report = crate::models::ScanReport {
            games: vec![build_standalone_game_from_exe(&shipping_exe, None)],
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
        let out = scan_custom_executables(
            &[
                desktop_exe.to_string_lossy().to_string(),
                launcher_exe.to_string_lossy().to_string(),
                launcher_exe.to_string_lossy().to_string(),
                text_file.to_string_lossy().to_string(),
                folder_dir
                    .join("Missing.exe")
                    .to_string_lossy()
                    .to_string(),
            ],
            &existing_keys,
            &existing_ids,
        );
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].title, "GameLauncher");
        assert_eq!(out.warnings.len(), 2);
    }
}
