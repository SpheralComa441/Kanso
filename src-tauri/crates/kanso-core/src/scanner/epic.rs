use crate::cleaner::clean_game_title;
use crate::i18n::T;
use crate::mac_bundle;
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use crate::platform::Os;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Raw Epic Games Launcher `.item` manifest JSON schema.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicItemManifest {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    install_location: String,
    #[serde(default)]
    launch_executable: String,
    #[serde(default)]
    app_name: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    #[serde(rename = "bIsIncompleteInstall", default)]
    is_incomplete_install: bool,
    /// The version installed, as the publisher names it.
    #[serde(default)]
    app_version_string: String,
}

/// The folders the Epic Games Launcher keeps its manifests in, those that exist:
/// `C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests`, and on a Mac the same below
/// `~/Library/Application Support`.
pub fn epic_manifests_dirs() -> Vec<PathBuf> {
    epic_data_dirs()
        .into_iter()
        .map(|data| data.join("Manifests"))
        .filter(|dir| dir.is_dir())
        .collect()
}

/// `EpicGamesLauncher\Data`, where the launcher keeps what it knows, whether it is there or not.
pub(super) fn epic_data_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    let roots = vec![PathBuf::from(
        std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string()),
    )];
    // The user's, then the one every user of the Mac shares: Epic's own importer reads both
    #[cfg(target_os = "macos")]
    let roots: Vec<PathBuf> = super::application_support()
        .into_iter()
        .chain([PathBuf::from("/Library/Application Support")])
        .collect();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let roots: Vec<PathBuf> = Vec::new();

    roots.into_iter().map(|root| root.join("Epic").join("EpicGamesLauncher").join("Data")).collect()
}

/// Parses a single Epic Games `.item` JSON manifest into a [`DetectedGame`], by the rules of
/// `os`. Returns `Ok(None)` if the manifest represents an incomplete install or a non-launchable
/// DLC/add-on, and on a Mac also for what is no longer on disk, or is the Unreal Engine.
pub fn parse_epic_item_manifest(os: Os, content: &str) -> Result<Option<DetectedGame>, String> {
    let stripped = content.strip_prefix('\u{feff}').unwrap_or(content);
    let manifest: EpicItemManifest = serde_json::from_str(stripped)
        .map_err(|e| format!("{} (.item): {e}", T::InvalidManifest.s()))?;

    if manifest.is_incomplete_install {
        return Ok(None);
    }

    let app_name = manifest.app_name.trim();
    let main_game = manifest.main_game_app_name.trim();
    if !main_game.is_empty() && !app_name.is_empty() && !main_game.eq_ignore_ascii_case(app_name) {
        // Add-on / DLC attached to another base game
        return Ok(None);
    }
    if os.is_mac() && is_unreal_engine(app_name) {
        return Ok(None);
    }

    Ok(installed_epic_game(
        os,
        &EpicInstall {
            title: manifest.display_name.trim(),
            folder: manifest.install_location.trim(),
            program: manifest.launch_executable.trim(),
            app_name,
            namespace: manifest.catalog_namespace.trim(),
            item_id: manifest.catalog_item_id.trim(),
            version: &manifest.app_version_string,
        },
    ))
}

/// What either Epic launcher records about a game it installed.
pub(super) struct EpicInstall<'a> {
    pub title: &'a str,
    pub folder: &'a str,
    /// What the launcher starts, written from the folder.
    pub program: &'a str,
    pub app_name: &'a str,
    pub namespace: &'a str,
    pub item_id: &'a str,
    pub version: &'a str,
}

/// The engine's versions are installed as games are, under names such as `UE_5.4`.
pub(super) fn is_unreal_engine(app_name: &str) -> bool {
    app_name.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("UE_"))
}

/// The library entry of an installed game. `None` when it is nothing that can be started.
pub(super) fn installed_epic_game(os: Os, install: &EpicInstall) -> Option<DetectedGame> {
    // DLCs or non-executable content plugins lack LaunchExecutable
    if install.title.is_empty() || install.folder.is_empty() || install.program.is_empty() {
        return None;
    }

    let (install_dir, executable) = if os.is_mac() {
        locate_on_a_mac(install.folder, install.program)?
    } else {
        (install.folder.to_string(), Some(join_install_and_executable(install.folder, install.program)))
    };
    let id_suffix = if !install.app_name.is_empty() {
        install.app_name.to_string()
    } else {
        slugify_id(install.title)
    };

    let mut game = DetectedGame::new_detected(
        format!("epic:{id_suffix}"),
        install.title.to_string(),
        clean_game_title(install.title),
        GamePlatform::Epic,
        (!install.app_name.is_empty()).then(|| install.app_name.to_string()),
        install_dir,
        executable,
        build_epic_launch_uri(install.namespace, install.item_id, install.app_name),
    );
    game.version = super::plain_version(install.version);
    Some(game)
}

/// The game's own folder and its app (see [`mac_bundle::game_place`]). `None` when the folder is
/// gone or what is in it is for Windows. A game whose app is not where the launcher says is
/// listed without one: the launcher, which starts it, may know better.
fn locate_on_a_mac(folder: &str, program: &str) -> Option<(String, Option<String>)> {
    let text = |path: &Path| path.to_string_lossy().to_string();
    let path = Path::new(folder);
    if !path.is_absolute() || !path.is_dir() || super::standalone::is_exe_path(Path::new(program)) {
        return None;
    }
    match mac_bundle::game_place(path, program) {
        Some(place) => Some((text(&place.install_dir), Some(text(&place.executable)))),
        None if mac_bundle::is_shared_folder(path) => None,
        None => Some((folder.to_string(), None)),
    }
}

fn join_install_and_executable(install_location: &str, launch_executable: &str) -> String {
    let uses_backslash = install_location.contains('\\') && !install_location.contains('/');
    if uses_backslash {
        let base = install_location.trim_end_matches(['\\', '/']);
        let rel = launch_executable
            .trim_start_matches(['\\', '/'])
            .replace('/', r"\");
        format!(r"{base}\{rel}")
    } else {
        Path::new(install_location)
            .join(launch_executable)
            .to_string_lossy()
            .to_string()
    }
}

fn is_plain_epic_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub(crate) fn build_epic_launch_uri(namespace: &str, item_id: &str, app_name: &str) -> Option<String> {
    if !is_plain_epic_token(app_name) {
        return None;
    }
    if is_plain_epic_token(namespace) && is_plain_epic_token(item_id) {
        Some(format!(
            "com.epicgames.launcher://apps/{namespace}%3A{item_id}%3A{app_name}?action=launch&silent=true"
        ))
    } else if namespace.is_empty() && item_id.is_empty() {
        Some(format!(
            "com.epicgames.launcher://apps/{app_name}?action=launch&silent=true"
        ))
    } else {
        None
    }
}

fn slugify_id(name: &str) -> String {
    super::exe_pick::slugify(name)
}

/// Scans all `.item` manifests inside an Epic Games `Manifests` directory.
pub fn scan_epic_manifests_dir(os: Os, manifests_dir: &Path) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    if !manifests_dir.is_dir() {
        return output;
    }

    let entries = match fs::read_dir(manifests_dir) {
        Ok(entries) => entries,
        Err(err) => {
            output.warnings.push(format!(
                "{} {}: {err}",
                T::CannotRead.s(),
                manifests_dir.display()
            ));
            return output;
        }
    };

    let mut seen_ids = HashSet::new();

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_item = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("item"));
        if !is_item {
            continue;
        }

        match fs::read_to_string(&path) {
            Ok(content) => match parse_epic_item_manifest(os, &content) {
                Ok(Some(game)) => {
                    if seen_ids.insert(game.id.clone()) {
                        output.games.push(game);
                    }
                }
                Ok(None) => {}
                Err(err) => output
                    .warnings
                    .push(format!("Manifest Epic ({}): {err}", path.display())),
            },
            Err(err) => output
                .warnings
                .push(format!("{} {}: {err}", T::CannotRead.s(), path.display())),
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_mock_epic_item_manifest() {
        let mock_item = r#"{
            "FormatVersion": 0,
            "bIsIncompleteInstall": false,
            "LaunchCommand": "",
            "LaunchExecutable": "Binaries/Win64/AlanWake2.exe",
            "AppName": "dc9d2e595d0e4650b35d659f90d41059",
            "CatalogNamespace": "da155068a9034375839136b4697593c1",
            "CatalogItemId": "235b28b9c6e2469da792fbabbc2fd25e",
            "DisplayName": "Alan Wake 2 Deluxe Edition",
            "InstallLocation": "D:\\Epic Games\\AlanWake2",
            "MainGameAppName": "dc9d2e595d0e4650b35d659f90d41059"
        }"#;

        let game = parse_epic_item_manifest(Os::Windows, mock_item)
            .expect("valid json")
            .expect("should produce a game");

        assert_eq!(game.id, "epic:dc9d2e595d0e4650b35d659f90d41059");
        assert_eq!(game.title, "Alan Wake 2 Deluxe Edition");
        assert_eq!(game.clean_title, "Alan Wake 2");
        assert_eq!(game.platform, GamePlatform::Epic);
        assert_eq!(game.install_dir, r"D:\Epic Games\AlanWake2");
        assert_eq!(
            game.executable_path.as_deref(),
            Some(r"D:\Epic Games\AlanWake2\Binaries\Win64\AlanWake2.exe")
        );
        assert_eq!(
            game.launch_uri.as_deref(),
            Some("com.epicgames.launcher://apps/da155068a9034375839136b4697593c1%3A235b28b9c6e2469da792fbabbc2fd25e%3Adc9d2e595d0e4650b35d659f90d41059?action=launch&silent=true")
        );
    }

    /// A manifest as the launcher writes it, for the game `app_name` in `folder`.
    fn item(app_name: &str, folder: &Path, program: &str) -> String {
        serde_json::json!({
            "FormatVersion": 0, "bIsIncompleteInstall": false, "AppVersionString": "1.2",
            "DisplayName": "Hades", "InstallLocation": folder, "LaunchExecutable": program,
            "AppName": app_name, "MainGameAppName": app_name,
            "CatalogNamespace": "min", "CatalogItemId": "cat-min"
        })
        .to_string()
    }

    #[test]
    fn on_a_mac_the_game_is_the_app_and_keeps_the_folder_epic_gave_it() {
        let disk = tempdir().expect("tempdir");
        let folder = disk.path().join("Hades3tE1H");
        let app = mac_bundle::testing::app(&folder, "Hades", &[("CFBundleExecutable", "Hades")]);
        for program in ["Hades.app/Contents/MacOS/Hades", "/Hades.app/Contents/MacOS/Hades", "Hades.app"] {
            let game = parse_epic_item_manifest(Os::MacOs, &item("Min", &folder, program)).unwrap().expect(program);
            assert_eq!(game.id, "epic:Min");
            assert_eq!(game.executable_path.as_deref(), Some(app.to_string_lossy().as_ref()), "{program}");
            assert_eq!(game.install_dir, folder.to_string_lossy());
            assert_eq!(game.version.as_deref(), Some("1.2"));
            assert_eq!(
                game.launch_uri.as_deref(),
                Some("com.epicgames.launcher://apps/min%3Acat-min%3AMin?action=launch&silent=true")
            );
        }

        // Uploaded with the app itself as the root
        let game = parse_epic_item_manifest(Os::MacOs, &item("Min", &app, "Contents/MacOS/Hades")).unwrap().unwrap();
        assert_eq!(game.executable_path.as_deref(), Some(app.to_string_lossy().as_ref()));
        assert_eq!(game.install_dir, app.to_string_lossy());

        // Put by another launcher straight among the apps: the folder is everyone's
        let shared = disk.path().join("Applications");
        let app = mac_bundle::testing::app(&shared, "Hades", &[("CFBundleExecutable", "Hades")]);
        let manifest = item("Min", &shared, "Hades.app/Contents/MacOS/Hades");
        let game = parse_epic_item_manifest(Os::MacOs, &manifest).unwrap().unwrap();
        assert_eq!(game.install_dir, app.to_string_lossy());
    }

    #[test]
    fn a_mac_lists_no_engine_no_windows_game_and_nothing_that_is_gone() {
        let disk = tempdir().expect("tempdir");
        let folder = disk.path().join("Hades");
        mac_bundle::testing::app(&folder, "Hades", &[("CFBundleExecutable", "Hades")]);
        let program = "Hades.app/Contents/MacOS/Hades";
        let parse = |manifest: &str| parse_epic_item_manifest(Os::MacOs, manifest).unwrap();
        assert!(parse(&item("Min", &folder, program)).is_some());
        assert!(parse(&item("UE_5.4", &folder, program)).is_none());
        assert!(parse(&item("Min", &folder, "Binaries/Win64/Hades.exe")).is_none());
        assert!(parse(&item("Min", &disk.path().join("Gone"), program)).is_none());
        assert!(parse(&item("Min", Path::new("Hades"), program)).is_none());
        // Not where the launcher says: it starts the game, so the game stays
        let elsewhere = parse(&item("Min", &folder, "Other.app/Contents/MacOS/Other")).unwrap();
        assert_eq!((elsewhere.executable_path, elsewhere.install_dir), (None, folder.to_string_lossy().to_string()));
    }

    #[test]
    fn windows_goes_on_listing_what_it_listed() {
        // Not on this disk, and the engine: neither was ever looked into on Windows
        let gone = item("Min", Path::new("Z:/not/here"), "Hades.exe");
        let game = parse_epic_item_manifest(Os::Windows, &gone).unwrap().unwrap();
        assert_eq!(game.install_dir, "Z:/not/here");
        let engine = item("UE_5.4", Path::new("Z:/UE_5.4"), "Engine/Binaries/Win64/UnrealEditor.exe");
        assert_eq!(parse_epic_item_manifest(Os::Windows, &engine).unwrap().unwrap().id, "epic:UE_5.4");
    }

    #[test]
    fn skips_incomplete_or_dlc_epic_manifests() {
        let incomplete = r#"{
            "bIsIncompleteInstall": true,
            "DisplayName": "Control",
            "InstallLocation": "D:\\Epic\\Control",
            "LaunchExecutable": "Control.exe",
            "AppName": "Calluna"
        }"#;
        assert!(parse_epic_item_manifest(Os::Windows, incomplete).unwrap().is_none());

        let dlc = r#"{
            "bIsIncompleteInstall": false,
            "DisplayName": "Control Foundation DLC",
            "InstallLocation": "D:\\Epic\\Control",
            "LaunchExecutable": "Control.exe",
            "AppName": "CallunaDLC1",
            "MainGameAppName": "Calluna"
        }"#;
        assert!(parse_epic_item_manifest(Os::Windows, dlc).unwrap().is_none());
    }

    #[test]
    fn scans_epic_manifests_directory() {
        let dir = tempdir().expect("tempdir");
        fs::write(
            dir.path().join("Sifu.item"),
            r#"{
                "bIsIncompleteInstall": false,
                "DisplayName": "Sifu™",
                "InstallLocation": "D:\\Epic Games\\Sifu",
                "LaunchExecutable": "Sifu.exe",
                "AppName": "Turquoise"
            }"#,
        )
        .unwrap();
        // Non-.item files should be ignored silently
        fs::write(dir.path().join("notes.txt"), "not a manifest").unwrap();

        let out = scan_epic_manifests_dir(Os::Windows, dir.path());
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 1);
        assert_eq!(out.games[0].clean_title, "Sifu");
    }
}
