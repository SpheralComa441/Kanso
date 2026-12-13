//! Rockstar Games Launcher installed-game scanner.
//!
//! Reads Windows `SOFTWARE\WOW6432Node\Rockstar Games\*` / `SOFTWARE\Rockstar Games\*`
//! registry subkeys (`InstallFolder`) and Rockstar `Uninstall` entries cleanly without
//! running the Rockstar Games Launcher.

use super::exe_pick::{pick_main_executable, slugify};
use super::registry::{
    read_registry_subkeys, read_uninstall_entries, RegistryEntry, RegistryHive,
};
use crate::cleaner::clean_game_title;
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const ROCKSTAR_REGISTRY_KEYS: &[(RegistryHive, &str)] = &[
    (
        RegistryHive::LocalMachine,
        r"SOFTWARE\WOW6432Node\Rockstar Games",
    ),
    (RegistryHive::LocalMachine, r"SOFTWARE\Rockstar Games"),
];

const ROCKSTAR_CLIENT_NAMES: &[&str] = &[
    "rockstar games launcher",
    "rockstar games social club",
    "rockstar games sdk",
    "rockstar games patcher",
    "launcher",
    "social club",
];

pub fn scan_rockstar_installed() -> SourceScanOutput {
    let mut reg_entries = Vec::new();
    for (hive, path) in ROCKSTAR_REGISTRY_KEYS {
        reg_entries.extend(read_registry_subkeys(*hive, path));
    }
    let uninstall_entries = read_uninstall_entries();
    scan_rockstar_from_sources(&reg_entries, &uninstall_entries)
}

pub fn is_rockstar_client_or_helper(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    ROCKSTAR_CLIENT_NAMES.iter().any(|client| lower == *client)
        || lower.starts_with("rockstar games launcher")
        || lower.starts_with("rockstar games social club")
}

pub fn scan_rockstar_from_sources(
    rockstar_subkeys: &[RegistryEntry],
    uninstall_entries: &[RegistryEntry],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut versions_by_dir: HashMap<String, String> = HashMap::new();
    let mut seen_ids = HashSet::new();
    let mut seen_dirs = HashSet::new();

    for entry in uninstall_entries {
        let publisher_ok = entry
            .get("Publisher")
            .to_ascii_lowercase()
            .contains("rockstar games");
        if !publisher_ok && !is_rockstar_uninstall_entry(entry) {
            continue;
        }
        let dir = entry.get("InstallLocation");
        let ver = entry.get("DisplayVersion");
        if !dir.is_empty()
            && !ver.is_empty()
            && !crate::models::is_unc_path_str(dir)
            && !is_rockstar_client_or_helper(entry.get("DisplayName"))
        {
            versions_by_dir.insert(normalize_dir_key(dir), ver.to_string());
        }
    }

    for entry in rockstar_subkeys {
        let raw_name = entry.get("Name");
        let title = if raw_name.is_empty() {
            entry.subkey_name.trim()
        } else {
            raw_name
        };
        if title.is_empty() || is_rockstar_client_or_helper(title) {
            continue;
        }
        let install_dir = {
            let folder = entry.get("InstallFolder");
            if !folder.is_empty() {
                folder
            } else {
                entry.get("InstallLocation")
            }
        };
        if install_dir.is_empty() || crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let slug = slugify(title);
        if slug.is_empty() {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        let id = format!("rockstar:{slug}");
        if seen_ids.contains(&id) || seen_dirs.contains(&dir_key) {
            continue;
        }
        seen_ids.insert(id.clone());
        seen_dirs.insert(dir_key.clone());
        let exe = pick_main_executable(install_path, title)
            .map(|p| p.to_string_lossy().to_string());
        let mut game = DetectedGame::new_detected(
            id,
            title.to_string(),
            clean_game_title(title),
            GamePlatform::Rockstar,
            None,
            install_dir.to_string(),
            exe,
            None,
        );
        let ver = entry.get("Version");
        if !ver.is_empty() {
            game.version = Some(ver.to_string());
        } else if let Some(v) = versions_by_dir.get(&dir_key) {
            game.version = Some(v.clone());
        }
        output.games.push(game);
    }

    for entry in uninstall_entries {
        if !is_rockstar_uninstall_entry(entry) {
            continue;
        }
        let title = entry.get("DisplayName");
        let install_dir = entry.get("InstallLocation");
        if crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        if seen_dirs.contains(&dir_key) {
            continue;
        }
        let slug = slugify(title);
        if slug.is_empty() {
            continue;
        }
        let id = format!("rockstar:{slug}");
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        seen_dirs.insert(dir_key);
        let exe = pick_main_executable(install_path, title)
            .map(|p| p.to_string_lossy().to_string());
        let mut game = DetectedGame::new_detected(
            id,
            title.to_string(),
            clean_game_title(title),
            GamePlatform::Rockstar,
            None,
            install_dir.to_string(),
            exe,
            None,
        );
        let ver = entry.get("DisplayVersion");
        if !ver.is_empty() {
            game.version = Some(ver.to_string());
        }
        output.games.push(game);
    }

    output
}

pub fn is_rockstar_uninstall_entry(entry: &RegistryEntry) -> bool {
    let title = entry.get("DisplayName");
    let install_dir = entry.get("InstallLocation");
    if title.is_empty()
        || install_dir.is_empty()
        || crate::models::is_unc_path_str(install_dir)
        || is_rockstar_client_or_helper(title)
    {
        return false;
    }
    let publisher = entry.get("Publisher").to_ascii_lowercase();
    let uninstall = entry.get("UninstallString").to_ascii_lowercase();
    publisher.contains("rockstar games")
        && (uninstall.contains("rockstar") || uninstall.contains("uninstallr"))
}

fn normalize_dir_key(path: &str) -> String {
    path.trim()
        .trim_end_matches(['\\', '/'])
        .replace('\\', "/")
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn scans_rockstar_registry_and_skips_launcher_and_social_club() {
        let dir = tempdir().unwrap();
        let launcher_dir = dir.path().join("Launcher");
        let rdr_dir = dir.path().join("Red Dead Redemption 2");
        let max_dir = dir.path().join("Max Payne 3");
        fs::create_dir_all(&launcher_dir).unwrap();
        fs::create_dir_all(&rdr_dir).unwrap();
        fs::create_dir_all(&max_dir).unwrap();
        let rdr_exe = rdr_dir.join("RDR2.exe");
        let max_exe = max_dir.join("MaxPayne3.exe");
        std::fs::write(&rdr_exe, b"mz").unwrap();
        std::fs::write(&max_exe, b"mz").unwrap();

        let subkeys = vec![
            RegistryEntry::new(
                "Launcher",
                &[("InstallFolder", launcher_dir.to_str().unwrap())],
            ),
            RegistryEntry::new(
                "Rockstar Games Social Club",
                &[("InstallFolder", launcher_dir.to_str().unwrap())],
            ),
            RegistryEntry::new(
                "Red Dead Redemption 2",
                &[("InstallFolder", rdr_dir.to_str().unwrap())],
            ),
        ];

        let uninstall = vec![
            RegistryEntry::new(
                "RDR2",
                &[
                    ("DisplayName", "Red Dead Redemption 2"),
                    ("Publisher", "Rockstar Games"),
                    ("InstallLocation", rdr_dir.to_str().unwrap()),
                    ("DisplayVersion", "1.0.1491.50"),
                ],
            ),
            RegistryEntry::new(
                "Rockstar Games Launcher",
                &[
                    ("DisplayName", "Rockstar Games Launcher"),
                    ("Publisher", "Rockstar Games"),
                    ("InstallLocation", launcher_dir.to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "{11111-MAX}",
                &[
                    ("DisplayName", "Max Payne 3"),
                    ("Publisher", "Rockstar Games"),
                    ("InstallLocation", max_dir.to_str().unwrap()),
                    ("UninstallString", r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe -uninstall"),
                ],
            ),
        ];

        let out = scan_rockstar_from_sources(&subkeys, &uninstall);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 2);
        assert_eq!(out.games[0].id, "rockstar:red-dead-redemption-2");
        assert_eq!(out.games[0].platform, GamePlatform::Rockstar);
        assert_eq!(out.games[0].version.as_deref(), Some("1.0.1491.50"));
        assert_eq!(out.games[0].executable_path.as_deref(), rdr_exe.to_str());

        assert_eq!(out.games[1].id, "rockstar:max-payne-3");
        assert_eq!(out.games[1].executable_path.as_deref(), max_exe.to_str());
    }
}
