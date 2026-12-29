//! Battle.net on a Mac, where there is no registry to read: the list its background program,
//! the Agent, keeps of what is installed.
//!
//! `/Users/Shared/Battle.net/Agent/product.db` is a protocol-buffers message with one entry per
//! product: its code, its folder and how far its installation got. The names and the apps are not
//! in it, so they are in [`PRODUCTS`], as Blizzard's own product configurations give them
//! (`http://us.patch.battle.net:1119/<code>/versions`, December 2026). Reading needs no sign-in
//! and changes nothing. An entry that is not what it should be is left out, never guessed at.
//!
//! Only a Mac keeps the list there; the code that reads it is built and tested everywhere.

use super::battlenet::{slugify_key, version_in_build_info};
use super::proto::{fields, ProtoReader, ProtoValue};
use crate::cleaner::clean_game_title;
use crate::mac_bundle;
use crate::models::{is_unc_path_str, DetectedGame, GamePlatform, SourceScanOutput};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Environment variable that points Kanso at a specific list, for development and end-to-end
/// tests.
pub const BATTLENET_DB_OVERRIDE_ENV: &str = "KANSO_BATTLENET_DB";
const AGENT_LIST: &str = "/Users/Shared/Battle.net/Agent/product.db";
/// A real one is a few kilobytes.
const MAX_LIST_BYTES: u64 = 16 * 1024 * 1024;

/// What the list also names and is no game: the Agent, the Battle.net app, the games' launchers.
const NOT_GAMES: [&str; 3] = ["agent", "bna", "bts"];

/// A product of Battle.net that is made for the Mac too.
struct Product {
    /// What the Agent calls it.
    code: &'static str,
    /// Its name among the installed programs of Windows (the `Uninstall` key), which the id of
    /// the game comes from there: the same game has one id on both systems.
    key: &'static str,
    title: &'static str,
    /// What the Battle.net app opens its page by: `battlenet://<page>`.
    page: &'static str,
    /// The folder of an edition, for the games whose editions are installed side by side.
    edition: Option<&'static str>,
    /// The app Blizzard's own shortcut opens, at the top of the folder of installation.
    launcher: Option<&'static str>,
    /// The app of the game, from the folder of the game (or of the edition).
    app: &'static str,
}

/// A game with a folder of installation of its own.
const fn game(
    code: &'static str,
    page: &'static str,
    key: &'static str,
    launcher: Option<&'static str>,
    app: &'static str,
) -> Product {
    Product { code, key, title: key, page, edition: None, launcher, app }
}

/// An edition of World of Warcraft. They share a folder and one launcher, which does not say
/// which edition it opens: only the main one goes through it, the others start from their app.
const fn wow(code: &'static str, key: &'static str, edition: &'static str, app: &'static str) -> Product {
    Product { code, key, title: key, page: "WoW", edition: Some(edition), launcher: None, app }
}

const PRODUCTS: &[Product] = &[
    Product {
        launcher: Some("World of Warcraft Launcher.app"),
        ..wow("wow", "World of Warcraft", "_retail_", "World of Warcraft.app")
    },
    // Named after an expansion it has left behind
    Product {
        title: "World of Warcraft Classic",
        ..wow("wow_classic", "Cataclysm Classic", "_classic_", "World of Warcraft Classic.app")
    },
    wow("wow_classic_era", "World of Warcraft Classic Era", "_classic_era_", "World of Warcraft Classic.app"),
    wow("wow_anniversary", "World of Warcraft Classic Anniversary", "_anniversary_", "World of Warcraft Classic.app"),
    wow("wow_classic_titan", "World of Warcraft Classic Titan", "_classic_titan_", "World of Warcraft Classic.app"),
    wow("wowt", "World of Warcraft Public Test", "_ptr_", "World of Warcraft Test.app"),
    wow("wowxptr", "World of Warcraft Public Test 3", "_xptr_", "World of Warcraft Test.app"),
    wow("wow_beta", "World of Warcraft Beta", "_beta_", "World of Warcraft Beta.app"),
    wow("wow_classic_ptr", "World of Warcraft Classic PTR", "_classic_ptr_", "World of Warcraft Classic Test.app"),
    wow("wow_classic_era_ptr", "World of Warcraft Classic Era PTR", "_classic_era_ptr_", "World of Warcraft Classic Test.app"),
    wow("wow_classic_beta", "World of Warcraft Classic Beta", "_classic_beta_", "World of Warcraft Test.app"),
    game("s1", "S1", "StarCraft", Some("StarCraft Launcher.app"), "x86_64/StarCraft.app"),
    game("s1t", "S1", "StarCraft Public Test", Some("StarCraft Public Test Launcher.app"), "x86_64/StarCraft.app"),
    game("s2", "S2", "StarCraft II", Some("StarCraft II.app"), "Support/SC2Switcher.app"),
    game("s2t", "S2", "StarCraft II Public Test", Some("StarCraft II Public Test.app"), "Support/SC2Switcher.app"),
    game("d3", "D3", "Diablo III", Some("Diablo III Launcher.app"), "Diablo III.app"),
    Product {
        title: "Diablo III",
        ..game("d3cn", "D3CN", "Diablo III China", Some("Diablo III Launcher.app"), "Diablo III.app")
    },
    game("d3t", "D3", "Diablo III Public Test", Some("Diablo III Public Test Launcher.app"), "Diablo III.app"),
    game("hsb", "WTCG", "Hearthstone", Some("Hearthstone Beta Launcher.app"), "Hearthstone.app"),
    game("hero", "Hero", "Heroes of the Storm", Some("Heroes of the Storm.app"), "Support/HeroesSwitcher.app"),
    game("herot", "Hero", "Heroes of the Storm Public Test", Some("Heroes of the Storm Public Test.app"), "Support/HeroesSwitcher.app"),
    // The account calls it by its full name
    Product {
        title: "Warcraft III: Reforged",
        ..game("w3", "W3", "Warcraft III", Some("Warcraft III Launcher.app"), "_retail_/x86_64/Warcraft III.app")
    },
    Product {
        edition: Some("_ptr_"),
        ..game("w3t", "W3", "Warcraft III Public Test", None, "x86_64/Warcraft III.app")
    },
];

/// Whether the game the Battle.net app calls `page` ("WoW", "D3", "Fen"...) is made for the Mac.
pub fn has_mac_build(page: &str) -> bool {
    PRODUCTS.iter().any(|product| product.page == page)
}

/// An entry of the list.
#[derive(Debug, Default, PartialEq, Eq)]
struct Installed {
    code: String,
    /// The folder of installation, which editions of a game share.
    folder: String,
    /// The folder of the edition in it, when there is one.
    edition: String,
    version: String,
    /// Whether there is something to start yet. `None`: the list does not say.
    ready: Option<bool>,
    hidden: bool,
}

/// The games Battle.net has installed on this Mac.
pub fn scan_battlenet_products_of_this_mac() -> SourceScanOutput {
    let list = std::env::var_os(BATTLENET_DB_OVERRIDE_ENV).map_or_else(|| PathBuf::from(AGENT_LIST), PathBuf::from);
    scan_battlenet_products(&list)
}

/// The games in the list at `path`. One that is missing, or is no such list, has none: where
/// Battle.net is not installed there is nothing to say.
pub fn scan_battlenet_products(path: &Path) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let small_enough = std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_LIST_BYTES);
    let Some(bytes) = small_enough.then(|| std::fs::read(path).ok()).flatten() else {
        return output;
    };
    let mut seen = HashSet::new();
    for game in installed_products(&bytes).iter().filter_map(game_of) {
        if seen.insert(game.id.clone()) {
            output.games.push(game);
        }
    }
    output
}

/// The entries of the list: field 1 of the message, repeated. A list cut short (the Agent was
/// writing it) still gives the ones before the cut.
fn installed_products(bytes: &[u8]) -> Vec<Installed> {
    let mut products = Vec::new();
    let mut list = ProtoReader::new(bytes);
    while let Some(Some((number, value))) = list.next_field() {
        if let (1, ProtoValue::Bytes(entry)) = (number, value) {
            products.extend(read_entry(entry));
        }
    }
    products
}

/// An entry: the code (2), the settings (3) with the folder (1) and the edition's own (13), the
/// state (4, and 1 inside it) with installed (1), playable (2) and the version (7), and whether
/// Battle.net itself hides it (7).
fn read_entry(entry: &[u8]) -> Option<Installed> {
    let text = |bytes: &[u8]| std::str::from_utf8(bytes).ok().map(|text| text.trim().to_string());
    let mut product = Installed::default();
    for field in fields(entry)? {
        match field {
            (2, ProtoValue::Bytes(code)) => product.code = text(code)?,
            (3, ProtoValue::Bytes(settings)) => {
                for setting in fields(settings)? {
                    match setting {
                        (1, ProtoValue::Bytes(folder)) => product.folder = text(folder)?,
                        (13, ProtoValue::Bytes(edition)) => product.edition = text(edition)?,
                        _ => {}
                    }
                }
            }
            (4, ProtoValue::Bytes(cached)) => {
                for part in fields(cached)? {
                    let (1, ProtoValue::Bytes(state)) = part else {
                        continue;
                    };
                    let mut ready = false;
                    for value in fields(state)? {
                        match value {
                            (1 | 2, ProtoValue::Number(yes)) => ready |= yes != 0,
                            (7, ProtoValue::Bytes(version)) => product.version = text(version)?,
                            _ => {}
                        }
                    }
                    product.ready = Some(ready);
                }
            }
            (7, ProtoValue::Number(hidden)) => product.hidden = hidden != 0,
            _ => {}
        }
    }
    Some(product)
}

/// The library entry of an installed product. `None`: it is no game, it is not (or no longer)
/// installed, or what the list says of it is not what is on the disk.
fn game_of(installed: &Installed) -> Option<DetectedGame> {
    if installed.hidden || installed.ready == Some(false) || NOT_GAMES.contains(&installed.code.as_str()) {
        return None;
    }
    // Written the plain way, without a slash at the end
    let root: PathBuf = Path::new(&installed.folder).components().collect();
    if is_unc_path_str(&installed.folder) || !root.is_absolute() || is_shared_folder(&root) || !root.is_dir() {
        return None;
    }

    let known = PRODUCTS.iter().find(|product| product.code == installed.code);
    let (key, title, folder, app) = match known {
        Some(product) => {
            let folder = match product.edition {
                Some(usual) => edition_folder(&root, &installed.edition, usual)?,
                None => root.clone(),
            };
            let launcher = product.launcher.map(|launcher| root.join(launcher)).filter(|app| opens(app));
            let app = launcher.or_else(|| Some(folder.join(product.app)).filter(|app| opens(app)))?;
            (product.key, product.title, folder, app)
        }
        // A game Kanso does not know is taken for what its folder says, if an app of that same
        // name confirms it. An edition is not: the folder has the name of all of them
        None if installed.edition.is_empty() => {
            let name = Path::new(&installed.folder).file_name()?.to_str()?;
            let app = [format!("{name} Launcher.app"), format!("{name}.app")]
                .into_iter()
                .map(|app| root.join(app))
                .find(|app| opens(app))?;
            (name, name, root.clone(), app)
        }
        None => return None,
    };

    let mut game = DetectedGame::new_detected(
        format!("battlenet:{}", slugify_key(key)),
        title.to_string(),
        clean_game_title(title),
        GamePlatform::BattleNet,
        Some(key.to_string()),
        folder.to_string_lossy().to_string(),
        Some(app.to_string_lossy().to_string()),
        known.map(|product| format!("battlenet://{}", product.page)),
    );
    game.version = super::plain_version(&installed.version).or_else(|| {
        // The editions that share a folder share this file too: it does not say whose it is
        let of_one_game = known.is_none_or(|product| product.edition.is_none());
        let info = of_one_game.then(|| super::read_small_file(&root.join(".build.info"), MAX_LIST_BYTES))??;
        version_in_build_info(std::str::from_utf8(&info).ok()?)
    });
    Some(game)
}

/// The folder of an edition inside the one it shares: by the name the list gives, or by the
/// usual one.
fn edition_folder(root: &Path, listed: &str, usual: &str) -> Option<PathBuf> {
    let plain = |name: &&str| !name.is_empty() && *name != "." && *name != ".." && !name.contains(['/', '\\', ':']);
    [listed, usual].into_iter().filter(plain).map(|name| root.join(name)).find(|folder| folder.is_dir())
}

/// A folder that many programs share, and that cannot stand for one game: one of apps, a whole
/// disk, a user's own folder, `/Users/Shared`.
fn is_shared_folder(folder: &Path) -> bool {
    folder.file_name().is_none_or(|name| name.eq_ignore_ascii_case("Applications"))
        || folder.parent().is_none_or(|parent| ["/", "/Volumes", "/Users"].iter().any(|top| parent == Path::new(top)))
}

/// Whether macOS can open the app: its program is there and marked as one. A launcher left
/// behind by half an installation must not take the place of a game that works.
fn opens(app: &Path) -> bool {
    mac_bundle::read(app)
        .and_then(|app| app.executable)
        .is_some_and(|program| mac_bundle::is_marked_as_program(&program))
}

#[cfg(test)]
mod tests {
    use super::super::battlenet::{scan_battlenet_from_entries, RawUninstallEntry};
    use super::super::proto::testing::{field, number};
    use super::*;
    use crate::mac_bundle::testing;
    use tempfile::{tempdir, TempDir};

    /// An entry as the Agent writes it, among the fields Kanso does not read.
    fn entry(code: &str, folder: &Path, edition: &str, state: Option<&[u8]>) -> Vec<u8> {
        let mut settings = field(1, folder.to_str().unwrap().as_bytes());
        settings.extend(field(2, b"eu"));
        settings.extend(number(3, 2));
        settings.extend(field(6, b"enUS"));
        if !edition.is_empty() {
            settings.extend(field(13, edition.as_bytes()));
        }
        let mut entry = field(1, b"an_install");
        entry.extend(field(2, code.as_bytes()));
        entry.extend(field(3, &settings));
        if let Some(state) = state {
            entry.extend(field(4, &field(1, state)));
        }
        entry.extend(field(6, b"family"));
        entry
    }

    fn state(installed: bool, playable: bool, version: &str) -> Vec<u8> {
        let mut state = Vec::new();
        // What is false is not written at all
        if installed {
            state.extend(number(1, 1));
        }
        if playable {
            state.extend(number(2, 1));
        }
        state.extend(field(7, version.as_bytes()));
        state
    }

    fn installed(code: &str, folder: &Path, version: &str) -> Vec<u8> {
        entry(code, folder, "", Some(&state(true, true, version)))
    }

    /// Writes a list with these entries, and what else the Agent keeps in it.
    fn list(dir: &TempDir, entries: &[Vec<u8>]) -> PathBuf {
        let mut bytes: Vec<u8> = entries.iter().flat_map(|entry| field(1, entry)).collect();
        bytes.extend(field(5, b""));
        bytes.extend(number(6, 4_057_155));
        bytes.extend(field(7, b"hs_beta"));
        let path = dir.path().join("product.db");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// An app that can be opened, at a path relative to `root`.
    fn app(root: &Path, path: &str) -> PathBuf {
        let path = root.join(path);
        let name = path.file_stem().unwrap().to_str().unwrap();
        testing::app(path.parent().unwrap(), name, &[("CFBundleExecutable", name)])
    }

    fn path_of(game: &DetectedGame) -> &Path {
        Path::new(game.executable_path.as_deref().unwrap())
    }

    #[test]
    fn the_games_of_the_list_are_found_with_the_app_that_opens_them() {
        let dir = tempdir().unwrap();
        let hearthstone = dir.path().join("Hearthstone");
        let launcher = app(&hearthstone, "Hearthstone Beta Launcher.app");
        app(&hearthstone, "Hearthstone.app");
        let starcraft = dir.path().join("StarCraft II");
        let switcher = app(&starcraft, "Support/SC2Switcher.app");
        app(&starcraft, "StarCraft II Editor.app");
        let agent = dir.path().join("Agent");
        app(&agent, "Agent.app");
        let client = app(dir.path(), "Battle.net.app");

        let path = list(
            &dir,
            &[
                installed("agent", &agent, "2.42.2.9922"),
                installed("bna", &client, "2.54.2.18141"),
                installed("hsb", &hearthstone, "37.2.2.260747.258741"),
                installed("s2", &starcraft, ""),
            ],
        );
        let output = scan_battlenet_products(&path);
        assert!(output.warnings.is_empty());
        let titles: Vec<&str> = output.games.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["Hearthstone", "StarCraft II"], "the client and its Agent are no games");

        let game = &output.games[0];
        assert_eq!(game.id, "battlenet:hearthstone");
        assert_eq!(game.platform, GamePlatform::BattleNet);
        assert_eq!(Path::new(&game.install_dir), hearthstone);
        assert_eq!(path_of(game), launcher, "the launcher comes first");
        assert_eq!(game.version.as_deref(), Some("37.2.2.260747.258741"));
        assert_eq!(game.launch_uri.as_deref(), Some("battlenet://WTCG"));
        assert!(game.is_installed);
        // No launcher: the game's own app, never the editor beside it
        assert_eq!(path_of(&output.games[1]), switcher);
        assert_eq!(output.games[1].version, None);
    }

    #[test]
    fn a_game_has_the_same_id_on_a_mac_and_on_windows() {
        let dir = tempdir().unwrap();
        let mut ids = HashSet::new();
        for product in PRODUCTS {
            let root = dir.path().join(product.code);
            let folder = product.edition.map_or(root.clone(), |edition| root.join(edition));
            let main_app = app(&folder, product.app);
            let on_mac = scan_battlenet_products(&list(&dir, &[installed(product.code, &root, "1.0")])).games;
            let on_windows = scan_battlenet_from_entries(&[RawUninstallEntry {
                subkey_name: product.key.to_string(),
                display_name: product.key.to_string(),
                install_location: root.to_string_lossy().to_string(),
                publisher: "Blizzard Entertainment".to_string(),
                ..Default::default()
            }])
            .games;
            assert_eq!(on_mac.len(), 1, "{}", product.code);
            assert_eq!(on_mac[0].id, on_windows[0].id);
            assert_eq!(on_mac[0].platform_app_id, on_windows[0].platform_app_id);
            assert_eq!(path_of(&on_mac[0]), main_app);
            assert!(on_mac[0].install_uri().is_some_and(|uri| uri.starts_with("battlenet://")));
            assert!(ids.insert(on_mac[0].id.clone()), "{} is there twice", on_mac[0].id);
        }
        for id in ["battlenet:world-of-warcraft", "battlenet:diablo-iii", "battlenet:warcraft-iii", "battlenet:starcraft"] {
            assert!(ids.contains(id), "{id}");
        }
    }

    #[test]
    fn the_editions_of_world_of_warcraft_are_games_of_their_own_in_one_folder() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("World of Warcraft");
        let launcher = app(&root, "World of Warcraft Launcher.app");
        app(&root, "_retail_/World of Warcraft.app");
        let classic = app(&root, "_classic_/World of Warcraft Classic.app");
        let era = app(&root, "_classic_era_/World of Warcraft Classic.app");
        let state = state(true, true, "5.5.4.71317");
        // A folder shared by several versions: the file does not say whose this one is
        std::fs::write(root.join(".build.info"), "Branch!STRING:0|Version!STRING:0|Product!STRING:0\neu|12.1.7.71586|wow\n").unwrap();

        let path = list(
            &dir,
            &[
                entry("wow", &root, "_retail_", None),
                entry("wow_classic", &root, "_classic_", Some(&state)),
                // The folder is known even where the list does not name it
                entry("wow_classic_era", &root, "", Some(&state)),
                // Listed, but its folder is gone
                entry("wow_anniversary", &root, "_anniversary_", Some(&state)),
                // An edition Kanso does not know has nothing that names it
                entry("wow_future", &root, "_future_", Some(&state)),
            ],
        );
        let games = scan_battlenet_products(&path).games;
        let found: Vec<(&str, &str, &Path, &Path)> = games
            .iter()
            .map(|game| (game.id.as_str(), game.title.as_str(), Path::new(&game.install_dir), path_of(game)))
            .collect();
        assert_eq!(
            found,
            [
                ("battlenet:world-of-warcraft", "World of Warcraft", root.join("_retail_").as_path(), launcher.as_path()),
                ("battlenet:cataclysm-classic", "World of Warcraft Classic", root.join("_classic_").as_path(), classic.as_path()),
                ("battlenet:world-of-warcraft-classic-era", "World of Warcraft Classic Era", root.join("_classic_era_").as_path(), era.as_path()),
            ]
        );
        assert_eq!(games[0].version, None);
        assert_eq!(games[1].version.as_deref(), Some("5.5.4.71317"));
        assert!(games.iter().all(|game| game.launch_uri.as_deref() == Some("battlenet://WoW")));

        // Each is told apart by what runs in its folder, which a Mac reports with links followed
        let matcher = crate::playtime::ProcessMatcher::new(&games);
        let program = era.join("Contents/MacOS/World of Warcraft Classic");
        let running = matcher.running_games([crate::playtime::real_path_key(&program.to_string_lossy())]);
        assert_eq!(running.into_iter().collect::<Vec<_>>(), ["battlenet:world-of-warcraft-classic-era"]);
    }

    #[test]
    fn a_launcher_that_cannot_be_opened_gives_way_to_the_game() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Warcraft III");
        let game_app = app(&root, "_retail_/x86_64/Warcraft III.app");
        testing::app(&root, "Warcraft III Launcher", &[]);
        let path = list(&dir, &[installed("w3", &root, "3.0.1.24371")]);
        let game = scan_battlenet_products(&path).games.remove(0);
        assert_eq!(path_of(&game), game_app, "a launcher with no program inside");
        assert_eq!(Path::new(&game.install_dir), root);
        assert_eq!(game.title, "Warcraft III: Reforged");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let launcher = app(&root, "Warcraft III Launcher.app");
            let program = launcher.join("Contents/MacOS/Warcraft III Launcher");
            assert_eq!(path_of(&scan_battlenet_products(&path).games[0]), launcher);
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(path_of(&scan_battlenet_products(&path).games[0]), game_app, "one no longer marked as a program");
        }
    }

    #[test]
    fn entries_that_are_not_what_they_should_be_are_left_out() {
        let dir = tempdir().unwrap();
        let diablo = dir.path().join("Diablo III");
        app(&diablo, "Diablo III.app");
        let empty = dir.path().join("Heroes of the Storm");
        std::fs::create_dir_all(&empty).unwrap();
        // The very app is there, in a folder that is everybody's
        let applications = dir.path().join("Applications");
        app(&applications, "Hearthstone.app");

        let mut hidden = installed("d3", &diablo, "2.8");
        hidden.extend(number(7, 1));
        let mut not_text = field(2, b"d3");
        not_text.extend(field(3, &field(1, &[0xff, 0xfe])));
        let mut broken_settings = field(2, b"d3");
        broken_settings.extend(field(3, &[0x0a, 0x7f]));
        for (entry, why) in [
            (hidden, "Battle.net hides it"),
            (entry("d3", &diablo, "", Some(&state(false, false, "2.8"))), "neither installed nor playable"),
            (installed("d3", &dir.path().join("Gone"), "2.8"), "its folder is gone"),
            (installed("d3", Path::new(""), "2.8"), "no folder"),
            (installed("d3", Path::new("Diablo III"), "2.8"), "a folder from nowhere"),
            (installed("d3", Path::new("/"), "2.8"), "the whole disk"),
            (installed("d3", Path::new("//server/share/Diablo III"), "2.8"), "another computer"),
            (installed("hero", &empty, "2.55"), "no app in its folder"),
            (installed("hsb", &applications, "37.2"), "the folder of all the apps"),
            (installed("hsb", Path::new("/Users/Shared"), "37.2"), "everybody's folder"),
            (field(2, b"d3"), "no settings at all"),
            (not_text, "a folder that is not text"),
            (broken_settings, "settings cut short"),
        ] {
            assert!(scan_battlenet_products(&list(&dir, &[entry])).games.is_empty(), "{why}");
        }
        // Playable while the rest is still being downloaded
        let playable = entry("d3", &diablo, "", Some(&state(false, true, "2.8")));
        assert_eq!(scan_battlenet_products(&list(&dir, &[playable.clone(), playable])).games.len(), 1, "and once");
    }

    #[test]
    fn a_game_kanso_does_not_know_is_taken_only_if_its_app_has_the_name_of_its_folder() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("New Game");
        app(&root, "Uninstaller.app");
        let path = list(&dir, &[installed("newg", &root, "1.0")]);
        assert!(scan_battlenet_products(&path).games.is_empty(), "another app proves nothing");

        let new_game = app(&root, "New Game.app");
        let game = scan_battlenet_products(&path).games.remove(0);
        assert_eq!((game.id.as_str(), game.title.as_str()), ("battlenet:new-game", "New Game"));
        assert_eq!(path_of(&game), new_game);
        assert_eq!(game.launch_uri, None, "the address of its page is not known");
    }

    #[test]
    fn the_version_of_a_game_alone_in_its_folder_can_come_from_its_build() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("Diablo III");
        app(&root, "Diablo III.app");
        std::fs::write(root.join(".build.info"), "Branch!STRING:0|Version!STRING:0\neu|2.8.1.101167\n").unwrap();
        let games = scan_battlenet_products(&list(&dir, &[installed("d3", &root, "")])).games;
        assert_eq!(games[0].version.as_deref(), Some("2.8.1.101167"));
    }

    #[test]
    fn a_list_that_is_missing_cut_or_something_else_gives_what_it_can() {
        let dir = tempdir().unwrap();
        assert!(scan_battlenet_products(&dir.path().join("missing.db")).games.is_empty());
        assert!(scan_battlenet_products(dir.path()).games.is_empty(), "a folder");

        let diablo = dir.path().join("Diablo III");
        app(&diablo, "Diablo III.app");
        let hearthstone = dir.path().join("Hearthstone");
        app(&hearthstone, "Hearthstone.app");
        let path = list(&dir, &[installed("d3", &diablo, "2.8"), installed("hsb", &hearthstone, "37.2")]);
        assert_eq!(scan_battlenet_products(&path).games.len(), 2);
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() - 40]).unwrap();
        let games = scan_battlenet_products(&path).games;
        assert_eq!(games.iter().map(|game| game.title.as_str()).collect::<Vec<_>>(), ["Diablo III"]);

        std::fs::write(&path, b"SQLite format 3\0 and so on").unwrap();
        assert!(scan_battlenet_products(&path).games.is_empty());
        std::fs::File::create(&path).unwrap().set_len(MAX_LIST_BYTES + 1).unwrap();
        assert!(scan_battlenet_products(&path).games.is_empty());
    }

    #[test]
    fn the_games_made_for_the_mac_are_known_by_the_code_of_their_page() {
        for page in ["WoW", "S1", "S2", "D3", "WTCG", "Hero", "W3"] {
            assert!(has_mac_build(page), "{page}");
        }
        for page in ["Fen", "Pro", "OSI", "AUKS", "ANBS", "wow", ""] {
            assert!(!has_mac_build(page), "{page}");
        }
    }

    /// Run by hand on a Mac with Battle.net:
    /// `KANSO_BATTLENET_DB=/Users/Shared/Battle.net/Agent/product.db cargo test -p kanso-core real_battlenet_list -- --nocapture`
    #[test]
    fn real_battlenet_list_when_one_is_provided() {
        let Some(path) = std::env::var_os(BATTLENET_DB_OVERRIDE_ENV) else {
            return;
        };
        let entries = installed_products(&std::fs::read(&path).unwrap());
        for entry in &entries {
            let game = game_of(entry).map(|game| (game.id, game.title, game.install_dir, game.executable_path, game.version));
            println!("{entry:?}\n  -> {game:?}");
        }
        assert!(!entries.is_empty());
    }
}
