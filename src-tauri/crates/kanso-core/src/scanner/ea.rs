//! EA app (and legacy Origin) games, found among the Windows `Uninstall` keys.
//!
//! On a Mac there are no such keys, and where the EA app writes down what it installed is not
//! known. An app says who made it, though, in its identifier: the games are the apps of EA's in
//! the folders where the EA app puts them, and the ones macOS itself knows by that identifier,
//! wherever they were moved. What does not say so itself is not listed.

use super::exe_pick::{pick_main_executable, slugify};
use super::registry::{read_uninstall_entries, RegistryEntry};
use crate::cleaner::clean_game_title;
use crate::mac_bundle::{self, Bundle};
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use crate::platform::Os;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Entries published by Electronic Arts that are the client or its services, not games.
const EA_CLIENT_NAMES: &[&str] = &[
    "ea app",
    "ea desktop",
    "ea anticheat",
    "ea background service",
    "origin",
    "ea play",
];

/// The games of its own EA sells for the Mac, by the identifier of the app one opens. The Sims 3 is opened
/// through its launcher, which has the game inside.
const EA_MAC_GAMES: [(&str, &str); 2] =
    [("com.ea.mac.thesims4", "The Sims 4"), ("com.ea.mac.thesims3.launcher", "The Sims 3")];

const EA_APP_ON_MAC: &str = "com.ea.mac.eaapp";

pub fn scan_ea_installed() -> SourceScanOutput {
    if Os::HERE.is_mac() {
        let mut apps = apps_in_folders(&mac_game_folders());
        apps.extend(apps_macos_knows());
        return scan_ea_mac_apps(&apps);
    }
    scan_ea_from_entries(&read_uninstall_entries())
}

/// Where the EA app puts its games: its own folder first, then the ones people choose instead.
fn mac_game_folders() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("/Applications/EA Games"), PathBuf::from("/Applications")];
    folders.extend(std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications")));
    folders
}

/// The apps lying in `folders`, not in the folders inside them, in a stable order.
fn apps_in_folders(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut apps = Vec::new();
    for folder in folders {
        let mut found: Vec<PathBuf> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| mac_bundle::is_app_path(path))
            .collect();
        found.sort();
        apps.extend(found);
    }
    apps
}

/// Where macOS says the games of [`EA_MAC_GAMES`] are: in a folder of the user's choice, on
/// another disk.
#[cfg(target_os = "macos")]
fn apps_macos_knows() -> Vec<PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    objc2::rc::autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        EA_MAC_GAMES
            .iter()
            .flat_map(|(id, _)| workspace.URLsForApplicationsWithBundleIdentifier(&NSString::from_str(id)).to_vec())
            .filter_map(|url| Some(PathBuf::from(url.path()?.to_string())))
            .filter(|path| !is_not_eas_copy(path))
            .collect()
    })
}

#[cfg(not(target_os = "macos"))]
fn apps_macos_knows() -> Vec<PathBuf> {
    Vec::new()
}

/// Whether the copy at `path` is not one the EA app installed: it is in the Trash, in a Time
/// Machine backup, or in a library of Steam, which sells the same game and lists it itself.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_not_eas_copy(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy();
        matches!(name.as_ref(), ".Trash" | ".Trashes" | "Backups.backupdb" | ".timemachine" | "steamapps")
            || name.ends_with(".backup")
    })
}

/// The games of EA among `apps`, each once: the first place it is found in.
fn scan_ea_mac_apps(apps: &[PathBuf]) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();
    for app in apps.iter().filter_map(|path| mac_bundle::read(path)) {
        let Some(title) = ea_mac_title(&app) else {
            continue;
        };
        let id = format!("ea:{}", slugify(&title));
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let path = app.path.to_string_lossy().to_string();
        let mut game = DetectedGame::new_detected(
            id,
            title.clone(),
            clean_game_title(&title),
            GamePlatform::Ea,
            None,
            path.clone(),
            Some(path),
            None,
        );
        game.version = app.version;
        output.games.push(game);
    }
    output
}

/// The name of the game `app` is. `None` when it is not one of EA's: it must say so by its
/// identifier, and either be one Kanso knows or say that it is a game, the EA app aside. One
/// without its program, half installed or half removed, cannot be opened and is not listed.
fn ea_mac_title(app: &Bundle) -> Option<String> {
    app.executable.as_ref()?;
    let id = app.id.as_deref()?.to_ascii_lowercase();
    if let Some((_, title)) = EA_MAC_GAMES.iter().find(|(known, _)| *known == id) {
        return Some(title.to_string());
    }
    if !id.starts_with("com.ea.mac.") || id == EA_APP_ON_MAC || !app.is_game() {
        return None;
    }
    let name = app.name.clone().or_else(|| Some(app.path.file_stem()?.to_str()?.to_string()))?;
    (!slugify(&name).is_empty() && !EA_CLIENT_NAMES.contains(&name.to_ascii_lowercase().as_str())).then_some(name)
}

/// An `Uninstall` entry is an EA game when Electronic Arts is its publisher and it was laid
/// down by the EA installer: either the game folder contains the installer's `__Installer`
/// metadata folder, or its uninstaller lives under `Common Files\EAInstaller`.
pub fn is_ea_game_entry(entry: &RegistryEntry) -> bool {
    let display_name = entry.get("DisplayName").to_ascii_lowercase();
    let install_dir = entry.get("InstallLocation");
    if display_name.is_empty() || install_dir.is_empty() {
        return false;
    }
    if !entry
        .get("Publisher")
        .to_ascii_lowercase()
        .contains("electronic arts")
    {
        return false;
    }
    if EA_CLIENT_NAMES.contains(&display_name.as_str()) {
        return false;
    }

    entry
        .get("UninstallString")
        .to_ascii_lowercase()
        .contains("eainstaller")
        || Path::new(install_dir).join("__Installer").is_dir()
}

pub fn scan_ea_from_entries(uninstall_entries: &[RegistryEntry]) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();

    for entry in uninstall_entries {
        if !is_ea_game_entry(entry) {
            continue;
        }
        let display_name = entry.get("DisplayName");
        let install_dir = entry.get("InstallLocation");
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }

        let id = format!("ea:{}", slugify(display_name));
        if !seen_ids.insert(id.clone()) {
            continue;
        }

        let exe = launcher_from_installer_data(install_path)
            .or_else(|| pick_main_executable(install_path, display_name))
            .map(|p| p.to_string_lossy().to_string());

        let mut game = DetectedGame::new_detected(
            id,
            display_name.to_string(),
            clean_game_title(display_name),
            GamePlatform::Ea,
            None,
            install_dir.to_string(),
            exe,
            None,
        );
        game.version = installed_version(Path::new(install_dir));
        output.games.push(game);
    }

    output
}

fn read_installer_xml_text(install_dir: &Path) -> Option<String> {
    let bytes = fs::read(install_dir.join("__Installer").join("installerdata.xml")).ok()?;
    if let Some(utf16) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = utf16
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        return String::from_utf16(&units).ok();
    }
    let text = String::from_utf8_lossy(&bytes);
    Some(text.trim_start_matches('\u{feff}').to_string())
}

/// Reads the game's real launcher from `__Installer\installerdata.xml`, where the EA installer
/// records it as `<filePath>[HKEY_LOCAL_MACHINE\...\Install Dir]Game.exe</filePath>`.
/// Trial launchers are ignored. Returns `None` when the file is missing or names no existing exe.
fn launcher_from_installer_data(install_dir: &Path) -> Option<PathBuf> {
    let xml = read_installer_xml_text(install_dir)?;
    parse_installer_data_launchers(&xml)
        .into_iter()
        .map(|relative| install_dir.join(relative))
        .find(|candidate| candidate.is_file())
}

/// Relative paths of the non-trial `<launcher>` executables listed in `installerdata.xml`.
pub fn parse_installer_data_launchers(xml: &str) -> Vec<String> {
    let mut launchers = Vec::new();
    for block in xml.split("<launcher").skip(1) {
        let block = block.split("</launcher>").next().unwrap_or(block);
        if text_between(block, "<trial>", "</trial>").is_some_and(|t| t.trim() == "1") {
            continue;
        }
        let Some(file_path) = text_between(block, "<filePath>", "</filePath>") else {
            continue;
        };
        // Drop the `[registry key]` placeholder that stands for the install folder
        let relative = file_path
            .rsplit(']')
            .next()
            .unwrap_or(file_path)
            .trim()
            .trim_start_matches(['\\', '/'])
            .replace('\\', std::path::MAIN_SEPARATOR_STR);
        if !relative.is_empty() && relative.to_ascii_lowercase().ends_with(".exe") {
            launchers.push(relative);
        }
    }
    launchers
}

fn text_between<'a>(haystack: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = haystack.find(open)? + open.len();
    let end = haystack[start..].find(close)? + start;
    Some(&haystack[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    const INSTALLER_DATA: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<DiPManifest version="4.0">
  <runtime>
    <launcher uid="1">
      <name locale="en_US">Trial</name>
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Sports\EA SPORTS FC 24\Install Dir]FC24_Trial.exe</filePath>
      <trial>1</trial>
    </launcher>
    <launcher uid="2">
      <name locale="en_US">EA SPORTS FC 24</name>
      <filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Sports\EA SPORTS FC 24\Install Dir]FC24.exe</filePath>
      <trial>0</trial>
    </launcher>
  </runtime>
</DiPManifest>"#;

    #[test]
    fn parses_non_trial_launchers_from_installer_data() {
        assert_eq!(parse_installer_data_launchers(INSTALLER_DATA), vec!["FC24.exe"]);
        assert!(parse_installer_data_launchers("<DiPManifest/>").is_empty());
    }

    #[test]
    fn on_a_mac_the_games_are_the_apps_that_say_they_are_eas() {
        use crate::mac_bundle::testing::app;

        let tmp = tempdir().unwrap();
        let (ea_games, applications) = (tmp.path().join("Applications/EA Games"), tmp.path().join("Applications"));
        let action = ("LSApplicationCategoryType", "public.app-category.action-games");
        let sims4 = app(
            &ea_games,
            "The Sims 4",
            &[("CFBundleExecutable", "The Sims 4"), ("CFBundleIdentifier", "com.ea.mac.thesims4"), ("CFBundleShortVersionString", "1.119.109")],
        );
        // The same game twice: the one where the EA app puts it counts
        app(&applications, "The Sims 4", &[("CFBundleExecutable", "The Sims 4"), ("CFBundleIdentifier", "com.ea.mac.thesims4")]);
        // Known by what it says it is, whatever its name
        let sims3 = app(
            &applications,
            "Sims3Launcher",
            &[("CFBundleExecutable", "Sims3Launcher"), ("CFBundleIdentifier", "com.ea.mac.thesims3.launcher")],
        );
        app(&applications, "Sims3 Half Removed", &[("CFBundleIdentifier", "com.ea.mac.thesims3.launcher")]);
        let new_game = app(
            &applications,
            "Another",
            &[("CFBundleExecutable", "Another"), ("CFBundleIdentifier", "com.ea.mac.another"), ("CFBundleName", "Another EA Game"), action],
        );
        // The client, somebody else's app with the name of a game, a game of somebody else's
        app(&applications, "EA app", &[("CFBundleExecutable", "EADesktop"), ("CFBundleIdentifier", "com.ea.mac.eaapp"), action]);
        app(&applications, "Origin", &[("CFBundleExecutable", "Origin"), ("CFBundleIdentifier", "com.ea.mac.old"), action]);
        app(&applications, "The Sims 2", &[("CFBundleExecutable", "Sims"), ("CFBundleIdentifier", "org.example.sims"), action]);
        app(&applications, "Easel", &[("CFBundleExecutable", "Easel"), ("CFBundleIdentifier", "com.easel.mac.easel"), action]);
        app(&applications, "Nameless", &[("CFBundleExecutable", "Nameless"), action]);
        fs::create_dir_all(applications.join("Empty.app")).unwrap();

        let found = apps_in_folders(&[ea_games, applications.clone(), tmp.path().join("Missing")]);
        let out = scan_ea_mac_apps(&found);
        let games: Vec<(&str, &str, &Path)> = out
            .games
            .iter()
            .map(|game| (game.id.as_str(), game.title.as_str(), Path::new(game.executable_path.as_deref().unwrap())))
            .collect();
        assert_eq!(
            games,
            [
                ("ea:the-sims-4", "The Sims 4", sims4.as_path()),
                ("ea:another-ea-game", "Another EA Game", new_game.as_path()),
                ("ea:the-sims-3", "The Sims 3", sims3.as_path()),
            ]
        );
        assert!(out.games.iter().all(|game| Some(&game.install_dir) == game.executable_path.as_ref()), "the app, not the folder of all the apps");
        assert_eq!(out.games[0].version.as_deref(), Some("1.119.109"));
        assert_eq!(out.games[0].platform, GamePlatform::Ea);
    }

    #[test]
    fn a_game_of_ea_has_the_same_id_on_a_mac_and_on_windows() {
        // How the EA app names them on Windows
        for (on_windows, (_, on_mac)) in ["The Sims™ 4", "The Sims™ 3"].into_iter().zip(EA_MAC_GAMES) {
            assert_eq!(slugify(on_windows), slugify(on_mac));
        }
    }

    #[test]
    fn a_copy_in_the_trash_in_a_backup_or_of_steam_is_not_a_game_of_the_ea_app() {
        for path in [
            "/Users/someone/.Trash/The Sims 4.app",
            "/Volumes/Games/.Trashes/501/The Sims 4.app",
            "/Volumes/Copy/Backups.backupdb/Mac/Latest/Data/Applications/The Sims 4.app",
            "/Volumes/.timemachine/1234/2026-12-01-101010.backup/Data/Applications/The Sims 4.app",
            "/Volumes/Games/SteamLibrary/steamapps/common/The Sims 4/The Sims 4.app",
        ] {
            assert!(is_not_eas_copy(Path::new(path)), "{path}");
        }
        for path in ["/Volumes/Games/The Sims 4.app", "/Users/someone/Desktop/Sims3Launcher.app"] {
            assert!(!is_not_eas_copy(Path::new(path)), "{path}");
        }
    }

    /// Asks macOS itself. It answers with nothing where the games are not installed.
    #[cfg(target_os = "macos")]
    #[test]
    fn what_macos_knows_of_eas_games_are_apps_on_this_disk() {
        for app in apps_macos_knows() {
            assert!(mac_bundle::is_app_bundle(&app));
        }
    }

    #[test]
    fn scans_ea_games_and_excludes_client_and_other_publishers() {
        let tmp = tempdir().unwrap();

        // Game with installer metadata: launcher comes from installerdata.xml
        let fc_dir = tmp.path().join("EA SPORTS FC 24");
        fs::create_dir_all(fc_dir.join("__Installer")).unwrap();
        fs::write(fc_dir.join("__Installer").join("installerdata.xml"), INSTALLER_DATA).unwrap();
        fs::write(fc_dir.join("FC24.exe"), b"game").unwrap();
        fs::write(fc_dir.join("FC24_Trial.exe"), vec![0u8; 5000]).unwrap();
        let fc = fc_dir.to_string_lossy().to_string();

        // Game recognised by its EAInstaller uninstaller: exe picked heuristically
        let apex_dir = tmp.path().join("Apex");
        fs::create_dir_all(&apex_dir).unwrap();
        fs::write(apex_dir.join("r5apex.exe"), vec![0u8; 300]).unwrap();
        fs::write(apex_dir.join("EasyAntiCheat_launcher.exe"), vec![0u8; 900]).unwrap();
        let apex = apex_dir.to_string_lossy().to_string();

        let entries = vec![
            RegistryEntry::new(
                "{FC24-GUID}",
                &[
                    ("DisplayName", "EA SPORTS FC™ 24"),
                    ("Publisher", "Electronic Arts"),
                    ("InstallLocation", &fc),
                    ("UninstallString", r#""C:\Program Files\Common Files\EAInstaller\EA SPORTS FC 24\Cleanup.exe" uninstall_game -autologging"#),
                ],
            ),
            RegistryEntry::new(
                "{APEX-GUID}",
                &[
                    ("DisplayName", "Apex Legends"),
                    ("Publisher", "Electronic Arts, Inc."),
                    ("InstallLocation", &apex),
                    ("UninstallString", r#""C:\Program Files\Common Files\EAInstaller\Apex\Cleanup.exe" uninstall_game"#),
                ],
            ),
            // The client itself
            RegistryEntry::new(
                "{EA-APP}",
                &[
                    ("DisplayName", "EA app"),
                    ("Publisher", "Electronic Arts"),
                    ("InstallLocation", &apex),
                    ("UninstallString", r#""C:\ProgramData\Package Cache\{x}\EAappInstaller.exe" /uninstall"#),
                ],
            ),
            // Another publisher's program sitting in a folder with an exe
            RegistryEntry::new(
                "{OTHER}",
                &[
                    ("DisplayName", "Some Tool"),
                    ("Publisher", "Someone Else"),
                    ("InstallLocation", &apex),
                    ("UninstallString", "uninstall.exe"),
                ],
            ),
            // EA entry with neither installer marker
            RegistryEntry::new(
                "{EA-MISC}",
                &[
                    ("DisplayName", "EA Something"),
                    ("Publisher", "Electronic Arts"),
                    ("InstallLocation", &apex),
                    ("UninstallString", "msiexec /x {EA-MISC}"),
                ],
            ),
        ];

        let out = scan_ea_from_entries(&entries);
        let ids: Vec<&str> = out.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, vec!["ea:ea-sports-fc-24", "ea:apex-legends"]);

        let fc_game = &out.games[0];
        assert_eq!(fc_game.platform, GamePlatform::Ea);
        assert_eq!(fc_game.clean_title, "EA SPORTS FC 24");
        assert_eq!(
            fc_game.executable_path.as_deref(),
            Some(fc_dir.join("FC24.exe").to_string_lossy().as_ref()),
            "the non-trial launcher from installerdata.xml wins over the bigger trial exe"
        );
        assert_eq!(
            out.games[1].executable_path.as_deref(),
            Some(apex_dir.join("r5apex.exe").to_string_lossy().as_ref())
        );
    }
}

/// The version of an EA game, from the installer data EA leaves in the game's folder
/// (`__Installer/installerdata.xml`, `<gameVersion version="…"/>`).
fn installed_version(install_dir: &Path) -> Option<String> {
    let xml = read_installer_xml_text(install_dir)?;
    version_in_installer_data(&xml)
}

fn version_in_installer_data(xml: &str) -> Option<String> {
    let tag = &xml[xml.find("<gameVersion")?..];
    let tag = &tag[..tag.find('>')?];
    let value = &tag[tag.find("version=\"")? + "version=\"".len()..];
    super::plain_version(&value[..value.find('"')?])
}

#[cfg(test)]
mod version_tests {
    use super::version_in_installer_data;

    #[test]
    fn reads_the_version_ea_writes_in_its_installer_data() {
        let xml = r#"<?xml version="1.0"?><DiPManifest version="4.0"><buildMetaData><gameVersion version="1.0.0.3"/></buildMetaData></DiPManifest>"#;
        assert_eq!(version_in_installer_data(xml).as_deref(), Some("1.0.0.3"));
        assert_eq!(version_in_installer_data(r#"<game gameVersion="2.1"><x/></game>"#), None, "an attribute of another element is not it");
        assert_eq!(version_in_installer_data(r#"<gameVersion version=""/>"#), None);
        assert_eq!(version_in_installer_data("<gameVersion version=\"1.2"), None, "cut short");
        assert_eq!(version_in_installer_data("not xml"), None);
    }
}
