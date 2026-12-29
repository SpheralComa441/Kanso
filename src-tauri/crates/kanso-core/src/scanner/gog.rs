//! GOG / GOG Galaxy: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<gameID>`.
//!
//! A Mac has no such list. There, what Galaxy installed is in Galaxy's own database, and a game
//! from one of GOG's installers is found by the file GOG puts in it,
//! `Contents/Resources/goggame-<gameID>.info`: a game's name, number and tasks, as JSON. Not
//! every installer is known to leave one, so its absence says nothing.

use super::gog_galaxy;
use super::read_small_file;
use super::registry::{read_registry_subkeys, RegistryEntry, RegistryHive};
use crate::cleaner::clean_game_title;
use crate::mac_bundle::{self, GamePlace};
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use crate::platform::Os;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const GOG_GAMES_KEYS: &[&str] = &[
    r"SOFTWARE\WOW6432Node\GOG.com\Games",
    r"SOFTWARE\GOG.com\Games",
];

/// A real one is a few kilobytes.
const MAX_INFO_BYTES: u64 = 1024 * 1024;

/// Scans the games GOG (Galaxy or the offline installers) registered on this PC.
pub fn scan_gog_installed() -> SourceScanOutput {
    if Os::HERE.is_mac() {
        let by_galaxy = gog_galaxy::detect_gog_galaxy_db()
            .map(|db| gog_galaxy::read_installed_gog_games(Os::HERE, &db))
            .unwrap_or_default();
        let mut app_folders = vec![PathBuf::from("/Applications")];
        app_folders.extend(std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications")));
        return scan_gog_on_a_mac(&by_galaxy, &app_folders);
    }
    let entries: Vec<RegistryEntry> = GOG_GAMES_KEYS
        .iter()
        .flat_map(|path| read_registry_subkeys(RegistryHive::LocalMachine, path))
        .collect();
    scan_gog_from_entries(&entries)
}

/// Each GOG game key carries `gameID`, `gameName`, `path` and the full `exe` path. DLC keys
/// have a non-empty `dependsOn` and are skipped; GOG games start by running their exe directly.
pub fn scan_gog_from_entries(entries: &[RegistryEntry]) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();

    for entry in entries {
        if !entry.get("dependsOn").is_empty() {
            continue;
        }

        let name = entry.get("gameName");
        let install_dir = entry.get("path");
        if name.is_empty() || install_dir.is_empty() || !Path::new(install_dir).is_dir() {
            continue;
        }

        let game_id = match entry.get("gameID") {
            "" => entry.subkey_name.trim(),
            id => id,
        };
        if game_id.is_empty() || !seen_ids.insert(game_id.to_string()) {
            continue;
        }

        let exe = match (entry.get("exe"), entry.get("exeFile")) {
            ("", "") => None,
            ("", file) => Some(
                Path::new(install_dir)
                    .join(file)
                    .to_string_lossy()
                    .to_string(),
            ),
            (full_path, _) => Some(full_path.to_string()),
        };

        let mut game = DetectedGame::new_detected(
            format!("gog:{game_id}"),
            name.to_string(),
            clean_game_title(name),
            GamePlatform::Gog,
            Some(game_id.to_string()),
            install_dir.to_string(),
            exe,
            None,
        );
        // GOG writes the version it installed next to the game's other values
        game.version = super::plain_version(entry.get("ver"));
        output.games.push(game);
    }

    output
}

/// The GOG games of a Mac: those Galaxy says it installed (`by_galaxy`, its number for each and
/// where), then those with GOG's file in them among the apps in `app_folders`, or one folder
/// deeper. A game is listed once, and only when there is something to start.
pub fn scan_gog_on_a_mac(by_galaxy: &[(u64, PathBuf)], app_folders: &[PathBuf]) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();
    let installed = by_galaxy
        .iter()
        .filter_map(|(id, folder)| mac_game(folder, read_infos(folder).into_iter().find(|info| info.id == *id), Some(*id)));
    let on_disk = app_folders.iter().flat_map(|folder| folders_to_look_in(folder)).filter_map(|folder| {
        // An add-on puts its own file beside the game's
        let info = read_infos(&folder).into_iter().find(|info| !info.is_add_on)?;
        mac_game(&folder, Some(info), None)
    });
    for game in installed.chain(on_disk) {
        if seen_ids.insert(game.id.clone()) {
            output.games.push(game);
        }
    }
    output
}

/// What is in a folder of apps, and in the plain folders inside it, in a stable order.
fn folders_to_look_in(app_folder: &Path) -> Vec<PathBuf> {
    let folders_in = |folder: &Path| -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
        folders.sort();
        folders
    };
    folders_in(app_folder)
        .into_iter()
        .flat_map(|folder| {
            let inside = if mac_bundle::is_app_path(&folder) { Vec::new() } else { folders_in(&folder) };
            std::iter::once(folder).chain(inside.into_iter().filter(|path| mac_bundle::is_app_path(path)))
        })
        .collect()
}

/// What GOG's file in a game says about it.
struct GogInfo {
    id: u64,
    /// It is about an add-on of the game it is in.
    is_add_on: bool,
    name: Option<String>,
    /// What the primary task starts, written from the game's folder.
    program: Option<String>,
}

/// The files of GOG in the game at `folder`: one for the game and one for each of its add-ons.
fn read_infos(folder: &Path) -> Vec<GogInfo> {
    let Ok(entries) = std::fs::read_dir(folder.join("Contents").join("Resources")) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            // Galaxy accepts a hidden one too
            let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
            name.trim_start_matches('.').starts_with("goggame-") && name.ends_with(".info")
        })
        .collect();
    files.sort();
    files.iter().filter_map(|file| parse_info(&read_small_file(file, MAX_INFO_BYTES)?)).collect()
}

fn parse_info(bytes: &[u8]) -> Option<GogInfo> {
    let info: Value = serde_json::from_slice(bytes).ok()?;
    let number = |key: &str| match info.get(key)? {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    };
    let id = number("gameId").filter(|id| *id > 0)?;
    let program = info.get("playTasks").and_then(Value::as_array).and_then(|tasks| {
        tasks
            .iter()
            .find(|task| task.get("isPrimary").and_then(Value::as_bool) == Some(true))?
            .get("path")?
            .as_str()
            .map(str::to_string)
    });
    Some(GogInfo {
        id,
        is_add_on: number("rootGameId").is_some_and(|root| root != id),
        name: info.get("name").and_then(Value::as_str).map(|name| name.trim().to_string()).filter(|name| !name.is_empty()),
        program,
    })
}

/// The library entry of the game GOG put in `folder`. `None` when it is an add-on, or there is
/// nothing to start: what is left of a game thrown in the Trash, a folder Galaxy remembers.
fn mac_game(folder: &Path, info: Option<GogInfo>, galaxy_id: Option<u64>) -> Option<DetectedGame> {
    if info.as_ref().is_some_and(|info| info.is_add_on) {
        return None;
    }
    let id = galaxy_id.or(info.as_ref().map(|info| info.id))?;
    let place = place_of(folder, info.as_ref().and_then(|info| info.program.as_deref()))?;
    let app = mac_bundle::read(&place.executable);

    // In a plain folder, GOG's file may be in the app instead
    let in_the_app = || read_infos(&place.executable).into_iter().find(|info| info.id == id);
    let name = info.or_else(in_the_app).and_then(|info| info.name);
    let is_named = name.is_some();
    let title = name
        .or_else(|| app.as_ref()?.name.clone())
        .or_else(|| Some(place.install_dir.file_stem()?.to_string_lossy().to_string()))?;
    let mut game = DetectedGame::new_detected(
        format!("gog:{id}"),
        title.clone(),
        clean_game_title(&title),
        GamePlatform::Gog,
        Some(id.to_string()),
        place.install_dir.to_string_lossy().to_string(),
        Some(place.executable.to_string_lossy().to_string()),
        None,
    );
    game.title_provisional = !is_named;
    // GOG's file gives the number of a build, the app the version people read
    game.version = app.and_then(|app| app.version);
    Some(game)
}

/// What to start of the game in `folder`, which is nearly always the app itself. When it is a
/// plain folder, the primary task says what, or it is the only app in there.
fn place_of(folder: &Path, program: Option<&str>) -> Option<GamePlace> {
    if !folder.is_absolute() {
        return None;
    }
    let folder: PathBuf = folder.components().collect();
    if mac_bundle::read(&folder).is_some_and(|app| app.executable.is_some()) {
        return Some(GamePlace { executable: folder.clone(), install_dir: folder });
    }
    if let Some(place) = program.and_then(|program| mac_bundle::game_place(&folder, program)) {
        return Some(place);
    }
    if mac_bundle::is_shared_folder(&folder) {
        return None;
    }
    let apps: Vec<PathBuf> = std::fs::read_dir(&folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| mac_bundle::is_app_bundle(path))
        .collect();
    match apps.as_slice() {
        [app] => mac_bundle::game_place(&folder, &app.file_name()?.to_string_lossy()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_gog_games_and_skips_dlc_and_leftover_keys() {
        let tmp = tempdir().unwrap();
        let witcher_dir = tmp.path().join("The Witcher 3");
        std::fs::create_dir_all(&witcher_dir).unwrap();
        let witcher = witcher_dir.to_string_lossy().to_string();
        let exe = witcher_dir.join("bin").join("x64").join("witcher3.exe");
        let exe = exe.to_string_lossy().to_string();

        let entries = vec![
            RegistryEntry::new(
                "1495134320",
                &[
                    ("gameID", "1495134320"),
                    ("gameName", "The Witcher 3: Wild Hunt - Game of the Year Edition"),
                    ("path", &witcher),
                    ("exe", &exe),
                    ("dependsOn", ""),
                ],
            ),
            // DLC of the game above
            RegistryEntry::new(
                "1495134321",
                &[
                    ("gameName", "The Witcher 3 - Blood and Wine"),
                    ("path", &witcher),
                    ("dependsOn", "1495134320"),
                ],
            ),
            // Uninstalled game whose key was left behind
            RegistryEntry::new(
                "1207658930",
                &[
                    ("gameName", "Gone Game"),
                    ("path", r"Z:\not\here"),
                    ("exe", r"Z:\not\here\gone.exe"),
                ],
            ),
            // Same game registered in both registry views
            RegistryEntry::new(
                "1495134320",
                &[("gameName", "The Witcher 3"), ("path", &witcher)],
            ),
        ];

        let out = scan_gog_from_entries(&entries);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 1);

        let game = &out.games[0];
        assert_eq!(game.id, "gog:1495134320");
        assert_eq!(game.platform, GamePlatform::Gog);
        assert_eq!(game.clean_title, "The Witcher 3: Wild Hunt");
        assert_eq!(game.executable_path.as_deref(), Some(exe.as_str()));
        assert_eq!(game.launch_uri, None);
        assert_eq!(game.install_dir, witcher);
    }

    /// Writes GOG's file about the game `id` in the app or folder of `game`.
    fn write_info(game: &Path, id: &str, root: &str, name: &str, task: &str) {
        let resources = game.join("Contents/Resources");
        std::fs::create_dir_all(&resources).unwrap();
        let info = serde_json::json!({
            "buildId": "51727259307363981", "clientId": "46899977096215655", "gameId": id, "rootGameId": root,
            "language": "English", "languages": ["en-US"], "name": name, "version": 1,
            "playTasks": [
                {"category": "document", "name": "Manual", "path": "Contents/Resources/manual.pdf", "type": "FileTask"},
                {"category": "game", "isPrimary": true, "name": name, "path": task, "type": "FileTask"}
            ]
        });
        std::fs::write(resources.join(format!("goggame-{id}.info")), info.to_string()).unwrap();
    }

    /// A GOG game installed as one app, the way GOG asks for.
    fn gog_app(folder: &Path, name: &str, id: &str, title: &str) -> PathBuf {
        let app = mac_bundle::testing::app(
            folder,
            name,
            &[("CFBundleExecutable", name), ("CFBundleName", name), ("CFBundleShortVersionString", "1.5")],
        );
        write_info(&app, id, id, title, &format!("Contents/MacOS/{name}"));
        app
    }

    #[test]
    fn a_mac_lists_what_galaxy_installed_as_the_app_it_is() {
        let disk = tempdir().unwrap();
        let app = gog_app(disk.path(), "Golden Idol", "2094481873", "The Case of the Golden Idol™");
        // The file of an add-on, which GOG puts beside the game's
        write_info(&app, "1111111111", "2094481873", "The Spider of Lanka", "Contents/MacOS/Golden Idol");
        let gone = disk.path().join("Gone.app");

        let out = scan_gog_on_a_mac(&[(2094481873, app.clone()), (1111111111, app.clone()), (99, gone)], &[]);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 1, "no add-on, nothing that is no longer there");
        let game = &out.games[0];
        assert_eq!(game.id, "gog:2094481873");
        assert_eq!(game.platform, GamePlatform::Gog);
        assert_eq!(game.platform_app_id.as_deref(), Some("2094481873"));
        assert_eq!(game.title, "The Case of the Golden Idol™");
        assert_eq!(game.clean_title, "The Case of the Golden Idol");
        assert_eq!(game.executable_path.as_deref(), Some(app.to_string_lossy().as_ref()));
        assert_eq!(game.install_dir, app.to_string_lossy(), "never the folder of all the apps");
        assert_eq!(game.version.as_deref(), Some("1.5"));
        assert_eq!(game.launch_uri, None);
        assert!(!game.title_provisional);
    }

    #[test]
    fn a_mac_finds_the_games_of_gogs_installers_by_the_file_in_them() {
        let disk = tempdir().unwrap();
        let (system, own) = (disk.path().join("Applications"), disk.path().join("player/Applications"));
        let hades = gog_app(&system, "Hades", "1", "Hades");
        gog_app(&system.join("Old Games"), "Loom", "2", "Loom");
        gog_app(&system.join("Old Games/Too Deep"), "Zak", "3", "Zak McKracken");
        gog_app(&own, "Celeste", "4", "Celeste");
        // The same game in both places, an app from elsewhere, an add-on alone, a broken file
        gog_app(&own, "Hades", "1", "Hades (copy)");
        mac_bundle::testing::app(&system, "Mail", &[("CFBundleExecutable", "Mail")]);
        let addon = mac_bundle::testing::app(&system, "Addon", &[("CFBundleExecutable", "Addon")]);
        write_info(&addon, "5", "1", "An add-on", "Contents/MacOS/Addon");
        let broken = gog_app(&system, "Broken", "6", "Broken");
        std::fs::write(broken.join("Contents/Resources/goggame-6.info"), "{ not json").unwrap();

        // Galaxy knows of one of them already
        let out = scan_gog_on_a_mac(&[(1, hades.clone())], &[system, own, disk.path().join("missing")]);
        assert!(out.warnings.is_empty());
        let mut titles: Vec<&str> = out.games.iter().map(|game| game.title.as_str()).collect();
        titles.sort();
        assert_eq!(titles, ["Celeste", "Hades", "Loom"]);
        let folders: HashSet<&str> = out.games.iter().map(|game| game.install_dir.as_str()).collect();
        assert_eq!(folders.len(), 3);
        assert!(folders.contains(hades.to_string_lossy().as_ref()), "the one Galaxy knows");
    }

    #[test]
    fn a_task_that_leaves_the_game_is_not_followed() {
        let disk = tempdir().unwrap();
        mac_bundle::testing::program(&disk.path().join("evil"));
        // An app that does not say what it starts, so that only the task can
        for (number, task) in ["../evil", "/../evil", "Contents/../../evil", "/bin/sh", "missing"].iter().enumerate() {
            let app = mac_bundle::testing::app(disk.path(), &format!("Game{number}"), &[("CFBundleName", "Game")]);
            write_info(&app, "7", "7", "Game", task);
            assert!(scan_gog_on_a_mac(&[(7, app)], &[]).games.is_empty(), "{task}");
        }
        let app = mac_bundle::testing::app(disk.path(), "Good", &[("CFBundleName", "Good")]);
        mac_bundle::testing::program(&app.join("Contents/MacOS/start"));
        write_info(&app, "7", "7", "Good", "Contents/MacOS/start");
        let out = scan_gog_on_a_mac(&[(7, app.clone())], &[]);
        assert_eq!(
            out.games[0].executable_path.as_deref().map(Path::new),
            Some(app.join("Contents/MacOS/start").as_path())
        );
        assert_eq!(out.games[0].install_dir, app.to_string_lossy());
    }

    #[test]
    fn a_game_galaxy_put_in_a_plain_folder_keeps_that_folder() {
        let disk = tempdir().unwrap();
        // With a task that says which of its apps is the game
        let two = disk.path().join("Two Apps");
        let game = mac_bundle::testing::app(&two, "Game", &[("CFBundleExecutable", "Game")]);
        mac_bundle::testing::app(&two, "Editor", &[("CFBundleExecutable", "Editor")]);
        write_info(&two, "8", "8", "Two Apps", "Game.app/Contents/MacOS/Game");
        // With no file of GOG's at all: the only app there is
        let one = disk.path().join("One App");
        let only = mac_bundle::testing::app(&one, "Sky", &[("CFBundleExecutable", "Sky"), ("CFBundleName", "Beneath a Sky")]);
        // The same, with GOG's file in the app
        let named = disk.path().join("Named");
        let loom = gog_app(&named, "Loom", "13", "Loom™");
        // Nothing says which of the two it is
        let unclear = disk.path().join("Unclear");
        mac_bundle::testing::app(&unclear, "A", &[("CFBundleExecutable", "A")]);
        mac_bundle::testing::app(&unclear, "B", &[("CFBundleExecutable", "B")]);
        // Everyone's folder is no game's, even with one app in it
        let shared = disk.path().join("Applications");
        mac_bundle::testing::app(&shared, "Mail", &[("CFBundleExecutable", "Mail")]);

        let installed = [(8, two.clone()), (9, one.clone()), (10, unclear), (11, shared), (12, PathBuf::from("Sky.app")), (13, named.clone())];
        let out = scan_gog_on_a_mac(&installed, &[]);
        let found: Vec<(&str, &str, &str, bool)> = out
            .games
            .iter()
            .map(|game| {
                let executable = game.executable_path.as_deref().unwrap();
                (game.title.as_str(), game.install_dir.as_str(), executable, game.title_provisional)
            })
            .collect();
        assert_eq!(
            found,
            [
                ("Two Apps", two.to_string_lossy().as_ref(), game.to_string_lossy().as_ref(), false),
                // Its own name, until something better is known
                ("Beneath a Sky", one.to_string_lossy().as_ref(), only.to_string_lossy().as_ref(), true),
                ("Loom™", named.to_string_lossy().as_ref(), loom.to_string_lossy().as_ref(), false),
            ]
        );
    }

    #[test]
    fn builds_exe_path_from_exefile_when_full_path_is_missing() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().to_string_lossy().to_string();
        let entries = vec![RegistryEntry::new(
            "42",
            &[("gameName", "Tiny"), ("path", &dir), ("exeFile", "tiny.exe")],
        )];
        let out = scan_gog_from_entries(&entries);
        assert_eq!(
            out.games[0].executable_path.as_deref(),
            Some(tmp.path().join("tiny.exe").to_string_lossy().as_ref())
        );
    }
}
