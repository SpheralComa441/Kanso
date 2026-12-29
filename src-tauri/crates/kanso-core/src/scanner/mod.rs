pub mod amazon;
pub mod battlenet;
pub mod battlenet_products;
pub mod ea;
pub mod epic;
pub mod epic_catalog;
pub mod epic_v2;
pub mod exe_pick;
pub mod gog;
pub mod gog_galaxy;
pub mod hoyo_riot;
mod proto;
pub mod registry;
pub mod rockstar;
pub mod standalone;
pub mod steam;
pub mod steam_licenses;
pub mod steam_packages;
pub mod ubisoft;
pub mod ubisoft_cache;
pub mod xbox;

use crate::config::AppConfig;
use crate::db::sort_games_by_title;
use crate::emulators::{self, own_settings::Places, Emulator};
use crate::models::{DetectedGame, ScanReport, SourceScanOutput};
use crate::platform::{has_scanner, Os};
use exe_pick::normalize_dir_key;
use std::path::Path;

/// Runs the complete game auto-discovery pipeline on the host machine:
/// 1. Steam (Registry + `libraryfolders.vdf` + `appmanifest_*.acf`)
/// 2. Epic Games (`C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests\*.item`, and what its
///    new launcher installed, see [`epic_v2`])
/// 3. GOG (`HKLM\SOFTWARE\WOW6432Node\GOG.com\Games`, on a Mac see [`gog`])
/// 4. Ubisoft Connect (`Uninstall\Uplay Install <id>` + `Ubisoft\Launcher\Installs`)
/// 5. EA app (`Uninstall` entries laid down by the EA installer)
/// 6. Battle.net (`HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`)
/// 7. Xbox app / PC Game Pass (`<drive>:\XboxGames\*\Content\MicrosoftGame.config`)
/// 8. User-configured Standalone / Custom folders (`*.exe`, or apps on a Mac, with exclusion rules)
/// 9. Emulators and the game files they run (see [`crate::emulators`])
///
/// A game is listed once: when a later source reports an install folder an earlier one already
/// claimed (e.g. an EA or Ubisoft title bought and installed through Steam), the later entry
/// is dropped. A store with no client on this system is not looked for (see [`has_scanner`]).
pub fn scan_all_installed_games(config: &AppConfig) -> ScanReport {
    scan_library(config, None, false).0
}

/// A version as a store's files give it, made fit to show: one short line of plain text.
/// `None` when there is nothing to show.
pub(crate) fn plain_version(raw: &str) -> Option<String> {
    let version: String = raw.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    let version = version.trim().to_string();
    (!version.is_empty()).then_some(version)
}

/// The contents of a file another program writes, without the byte-order mark some put first.
/// `None` when it cannot be read, or is larger than anything sensible. Nor is anything but a file
/// opened: a pipe with nobody at its other end would keep the scan waiting for ever.
pub(crate) fn read_small_file(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max_bytes {
        return None;
    }
    if bytes.starts_with(b"\xef\xbb\xbf") {
        bytes.drain(..3);
    }
    Some(bytes)
}

/// `~/Library/Application Support`, where the programs of a Mac keep their data.
#[cfg(target_os = "macos")]
pub(crate) fn application_support() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute())?;
    Some(home.join("Library").join("Application Support"))
}

/// What the search for emulators draws on from this PC (see [`emulators::find`]):
/// `remembered_file` is where discoveries are kept between scans, `thorough` asks for the
/// disks to be searched as well.
pub fn emulator_search(remembered_file: Option<&std::path::Path>, thorough: bool) -> emulators::find::Search {
    emulators::find::Search {
        remembered_file: remembered_file.map(std::path::Path::to_path_buf),
        thorough,
        drives: xbox::fixed_drive_roots(),
        run_programs: emulators::find::RUN_PROGRAM_KEYS
            .iter()
            .flat_map(|key| registry::read_registry_value_names(registry::RegistryHive::CurrentUser, key))
            .collect(),
        uninstall_entries: registry::read_uninstall_entries(),
        steam_libraries: if Os::HERE.is_mac() { steam_libraries() } else { Vec::new() },
    }
}

/// The folders Steam keeps its games in: its own, and those the user added.
fn steam_libraries() -> Vec<std::path::PathBuf> {
    let Some(root) = steam::detect_steam_root() else {
        return Vec::new();
    };
    let added = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        .ok()
        .and_then(|list| steam::parse_library_folders_vdf(&list).ok())
        .unwrap_or_default();
    std::iter::once(root).chain(added).collect()
}

/// [`scan_all_installed_games`], together with the emulators found on the way: the interface
/// lists them, and starting an emulated game needs to know its emulator.
pub fn scan_library(
    config: &AppConfig,
    emulators_file: Option<&std::path::Path>,
    thorough: bool,
) -> (ScanReport, Vec<Emulator>) {
    scan_library_on(Os::HERE, config, emulators_file, thorough)
}

/// Whether the source `id` is read: it can find something on `os`, and the user left it on.
fn is_scanned(os: Os, config: &AppConfig, id: &str) -> bool {
    has_scanner(os, id) && !config.is_scanner_disabled(id)
}

fn scan_library_on(
    os: Os,
    config: &AppConfig,
    emulators_file: Option<&std::path::Path>,
    thorough: bool,
) -> (ScanReport, Vec<Emulator>) {
    let is_scanned = |id: &str| is_scanned(os, config, id);
    // What was a link to a game's folder may lead elsewhere by now
    crate::playtime::forget_real_paths();
    let mut sources: Vec<SourceScanOutput> = Vec::new();
    let mut new_epic_games: Vec<DetectedGame> = Vec::new();

    if is_scanned("steam") {
        if let Some(steam_root) = steam::detect_steam_root() {
            sources.push(steam::scan_steam_from_root(&steam_root));
        }
    }
    if is_scanned("epic") {
        let mut manifests =
            epic::epic_manifests_dirs().into_iter().map(|dir| epic::scan_epic_manifests_dir(os, &dir));
        let mut epic = manifests.next().unwrap_or_default();
        // Only a Mac can have a second folder, the one its users share
        for shared in manifests {
            epic.warnings.extend(shared.warnings);
            add_games_not_there_yet(&mut epic.games, shared.games);
        }
        if let Some(dir) = epic_v2::detect_epic_v2_dir() {
            new_epic_games = epic_v2::scan_epic_v2_dir(os, &dir);
        }
        if os.is_mac() {
            add_games_not_there_yet(&mut epic.games, std::mem::take(&mut new_epic_games));
        }
        sources.push(epic);
    }
    if is_scanned("gog") {
        sources.push(gog::scan_gog_installed());
    }
    if is_scanned("ubisoft") {
        sources.push(ubisoft::scan_ubisoft_installed());
    }
    if is_scanned("ea") {
        sources.push(ea::scan_ea_installed());
    }
    if is_scanned("Battle.net") {
        sources.push(battlenet::scan_battlenet_installed());
    }
    if is_scanned("xbox") {
        sources.push(xbox::scan_xbox_installed());
    }
    if is_scanned("amazon") {
        sources.push(amazon::scan_amazon_installed());
    }
    if is_scanned("rockstar") {
        sources.push(rockstar::scan_rockstar_installed());
    }
    if is_scanned("riot") {
        sources.push(hoyo_riot::scan_riot_installed());
    }
    if is_scanned("hoyoplay") {
        sources.push(hoyo_riot::scan_hoyoplay_installed());
    }

    let mut report = merge_scan_sources(sources);

    // Custom folders come last so they never duplicate what a store already reported
    let mut emulator_exes = Vec::new();
    if is_scanned("customFolders") {
        let known_dirs: Vec<String> = report.games.iter().map(|g| g.install_dir.clone()).collect();
        let mut standalone_out =
            standalone::scan_custom_folders_on(os, &config.custom_folders, &known_dirs);
        // An emulator kept in a games folder is an emulator, not a game
        let (found_emulators, loose_games) =
            split_off_emulators(os, std::mem::take(&mut standalone_out.games));
        emulator_exes = found_emulators;
        // A loose program says its own version; a store's game is given one by its store
        let mut loose_games = loose_games;
        for game in loose_games.iter_mut().filter(|game| game.version.is_none()) {
            game.version = game
                .executable_path
                .as_deref()
                .and_then(|exe| crate::pe_version::file_version(std::path::Path::new(exe)))
                .map(|version| version.short());
        }
        report.games.extend(loose_games);
        report.warnings.extend(standalone_out.warnings);
    }

    if is_scanned("customExecutables") && !config.custom_executables.is_empty() {
        let existing_exe_keys: std::collections::HashSet<String> = report
            .games
            .iter()
            .filter_map(|g| g.executable_path.as_deref())
            .map(standalone::normalize_path_key)
            .collect();
        let existing_ids: std::collections::HashSet<String> =
            report.games.iter().map(|g| g.id.clone()).collect();
        let exe_out = standalone::scan_custom_executables_on(
            os,
            &config.custom_executables,
            &existing_exe_keys,
            &existing_ids,
        );
        report.games.extend(exe_out.games);
        report.warnings.extend(exe_out.warnings);
    }

    // Kanso for Windows had users before it could read Epic's new launcher. A game they already
    // have in the library, found another way, stays the one they know: only the others are added
    add_games_not_there_yet(&mut report.games, new_epic_games);

    let emulators = if is_scanned("emulators") {
        let places = Places::of_this_pc();
        let mut found = emulator_exes;
        found.extend(emulators::find::find(
            &places,
            &emulator_search(emulators_file, thorough),
        ));
        let emulators = emulators::resolve(&config.emulators, &found, &places);
        let emulated = emulators::scan_games(&emulators, &places);
        report.games.extend(emulated.games);
        report.warnings.extend(emulated.warnings);
        emulators
    } else {
        Vec::new()
    };

    sort_games_by_title(&mut report.games);
    (report, emulators)
}

/// The emulators of this PC without scanning for games: those added in Settings, those
/// installed or run, and those earlier scans found. The disks are not searched.
pub fn find_emulators(config: &AppConfig, emulators_file: Option<&std::path::Path>) -> Vec<Emulator> {
    let places = Places::of_this_pc();
    let mut search = emulator_search(emulators_file, false);
    // Listing is not searching: with nothing remembered yet the disks are left to the scan
    if !emulators_file.is_some_and(std::path::Path::is_file) {
        search.remembered_file = None;
    }
    let found = emulators::find::find(&places, &search);
    emulators::resolve(&config.emulators, &found, &places)
}

/// Separates the executables of known emulators from the loose games of the custom folders. On a
/// Mac a game is its app, and an emulator the program inside it.
fn split_off_emulators(os: Os, games: Vec<DetectedGame>) -> (Vec<std::path::PathBuf>, Vec<DetectedGame>) {
    let mut exes = Vec::new();
    let mut kept = Vec::new();
    for game in games {
        match game.executable_path.as_deref().map(std::path::PathBuf::from) {
            Some(exe) if emulators::identify_on(os, &exe).is_some() => {
                exes.push(emulators::bundle::program_to_start(os, &exe));
            }
            _ => kept.push(game),
        }
    }
    (exes, kept)
}

/// The games the store clients on this PC list for the account, installed or not, read from
/// the clients' own local records: no sign-in, no network. Steam is not here: its records
/// give ids only, and [`crate::owned::sync_steam_library`] asks the store for the rest.
pub fn read_owned_games_from_clients() -> Vec<crate::owned::OwnedGame> {
    read_owned_games_from_clients_for(&AppConfig::default())
}

/// Same as [`read_owned_games_from_clients`], skipping stores in `config.disabled_scanners`.
pub fn read_owned_games_from_clients_for(config: &AppConfig) -> Vec<crate::owned::OwnedGame> {
    let mut owned = Vec::new();
    if is_scanned(Os::HERE, config, "epic") {
        if let Some(path) = epic_catalog::detect_epic_catalog_cache() {
            owned.extend(epic_catalog::read_owned_epic_games(Os::HERE, &path));
        }
    }
    if is_scanned(Os::HERE, config, "gog") {
        if let Some(path) = gog_galaxy::detect_gog_galaxy_db() {
            owned.extend(gog_galaxy::read_owned_gog_games(Os::HERE, &path));
        }
    }
    if is_scanned(Os::HERE, config, "ubisoft") {
        owned.extend(ubisoft_cache::read_owned_ubisoft_games_of_this_pc());
    }
    owned
}

/// Concatenates store scan results in priority order, dropping games whose install folder was
/// already claimed by an earlier source.
pub fn merge_scan_sources(sources: Vec<SourceScanOutput>) -> ScanReport {
    let mut games: Vec<DetectedGame> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut claimed_dirs: Vec<String> = Vec::new();

    for source in sources {
        warnings.extend(source.warnings);
        // Folders claimed by this same source do not exclude each other
        let mut claimed_by_this_source = Vec::new();
        for game in source.games {
            let dir_key = normalize_dir_key(&game.install_dir);
            let duplicate = !dir_key.is_empty()
                && claimed_dirs
                    .iter()
                    .any(|claimed| is_same_or_nested_dir(&dir_key, claimed));
            if duplicate {
                continue;
            }
            if !dir_key.is_empty() {
                claimed_by_this_source.push(dir_key);
            }
            games.push(game);
        }
        claimed_dirs.extend(claimed_by_this_source);
    }

    ScanReport { games, warnings }
}

/// Adds to `found` the games of `more` that are not in it: under the same id, or as something
/// that is, or runs, inside the folder of the game to add.
fn add_games_not_there_yet(found: &mut Vec<DetectedGame>, more: Vec<DetectedGame>) {
    for game in more {
        let folder = normalize_dir_key(&game.install_dir);
        let inside = |path: &str| {
            let path = normalize_dir_key(path);
            !folder.is_empty() && path.strip_prefix(&folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let is_there = found.iter().any(|known| {
            known.id.eq_ignore_ascii_case(&game.id)
                || inside(&known.install_dir)
                || known.executable_path.as_deref().is_some_and(inside)
        });
        if !is_there {
            found.push(game);
        }
    }
}

/// `true` when the two normalized folders are the same or one contains the other.
fn is_same_or_nested_dir(a: &str, b: &str) -> bool {
    let nested = |inner: &str, outer: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    a == b || nested(a, b) || nested(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GamePlatform;

    fn game(id: &str, platform: GamePlatform, install_dir: &str) -> DetectedGame {
        DetectedGame::new_detected(
            id.to_string(),
            id.to_string(),
            id.to_string(),
            platform,
            None,
            install_dir.to_string(),
            None,
            None,
        )
    }

    fn source(games: Vec<DetectedGame>) -> SourceScanOutput {
        SourceScanOutput {
            games,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn later_sources_do_not_duplicate_games_already_claimed_by_install_folder() {
        let steam = source(vec![
            game("steam:1", GamePlatform::Steam, r"D:\Steam\steamapps\common\Apex Legends"),
            game("steam:2", GamePlatform::Steam, r"D:\Steam\steamapps\common\Anno 1800"),
        ]);
        let ubisoft = source(vec![
            // Same game, bought on Steam: only path casing and trailing slash differ
            game("ubisoft:4553", GamePlatform::Ubisoft, r"d:\steam\steamapps\common\anno 1800\"),
            game("ubisoft:635", GamePlatform::Ubisoft, r"E:\Ubisoft\Far Cry 6"),
        ]);
        let ea = source(vec![
            game("ea:apex-legends", GamePlatform::Ea, r"D:\Steam\steamapps\common\Apex Legends"),
            // A different game whose folder merely shares a name prefix
            game("ea:apex-legends-2", GamePlatform::Ea, r"D:\Steam\steamapps\common\Apex Legends 2"),
        ]);
        let battlenet = SourceScanOutput {
            // Reported from inside a folder Ubisoft already claimed
            games: vec![game("battlenet:x", GamePlatform::BattleNet, r"E:\Ubisoft\Far Cry 6\bin")],
            warnings: vec!["avviso".to_string()],
        };

        let report = merge_scan_sources(vec![steam, ubisoft, ea, battlenet]);
        let ids: Vec<&str> = report.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, vec!["steam:1", "steam:2", "ubisoft:635", "ea:apex-legends-2"]);
        assert_eq!(report.warnings, vec!["avviso"]);
    }

    #[test]
    fn the_new_epic_launcher_only_adds_games_nobody_has_listed() {
        let mut standalone = game("standalone:a", GamePlatform::Standalone, r"D:\Epic\Sifu\Binaries");
        standalone.executable_path = Some(r"D:\Epic\Sifu\Binaries\Sifu.exe".to_string());
        // Loose in the folder that holds all the others
        let mut loose = game("standalone:b", GamePlatform::Standalone, r"D:\Epic");
        loose.executable_path = Some(r"D:\Epic\loose.exe".to_string());
        let mut found = vec![
            game("epic:Sugar", GamePlatform::Epic, r"D:\Old\rocketleague"),
            game("ea:jedi", GamePlatform::Ea, r"d:/epic/jedi/"),
            standalone,
            loose,
            game("plugin:x", GamePlatform::Plugin, ""),
        ];
        let before = found.clone();
        add_games_not_there_yet(
            &mut found,
            vec![
                game("epic:sugar", GamePlatform::Epic, r"D:\Epic\rocketleague"),
                game("epic:jedi", GamePlatform::Epic, r"D:\Epic\Jedi"),
                game("epic:sifu", GamePlatform::Epic, r"D:\Epic\Sifu"),
                game("epic:sifu2", GamePlatform::Epic, r"D:\Epic\Sifu 2"),
            ],
        );
        assert_eq!(found[..before.len()], before[..], "what was there stays as it was");
        let added: Vec<&str> = found[before.len()..].iter().map(|game| game.id.as_str()).collect();
        assert_eq!(added, ["epic:sifu2"], "not the ones known by their id, their folder or their program");
    }

    #[test]
    fn a_file_is_read_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        assert_eq!(read_small_file(&path, 10), None);
        std::fs::write(&path, b"\xef\xbb\xbf1234567").unwrap();
        assert_eq!(read_small_file(&path, 10).as_deref(), Some(b"1234567".as_slice()));
        assert_eq!(read_small_file(&path, 9), None, "larger than it may be");
        assert_eq!(read_small_file(dir.path(), 10), None);
    }

    /// The list of Riot's clients is in `/Users/Shared`, where every user of the Mac can leave one.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_pipe_in_place_of_a_file_does_not_keep_a_scan_waiting() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pipe");
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a text ended by a zero, alive for the whole call.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = (read_small_file(&path, 10), hoyo_riot::find_riot_client_exe_from_file(&path));
            let _ = tell.send(found);
        });
        let found = told.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(found, Ok((None, None)), "still waiting for somebody to write");
    }

    #[test]
    fn an_emulator_in_a_games_folder_is_not_listed_as_a_game() {
        let mut dolphin = game("standalone:a", GamePlatform::Standalone, "D:/Games/Dolphin");
        dolphin.executable_path = Some("D:/Games/Dolphin/Dolphin.exe".to_string());
        let mut celeste = game("standalone:b", GamePlatform::Standalone, "D:/Games/Celeste");
        celeste.executable_path = Some("D:/Games/Celeste/Celeste.exe".to_string());
        let nameless = game("standalone:c", GamePlatform::Standalone, "D:/Games/Odd");

        let (exes, games) = split_off_emulators(Os::Windows, vec![dolphin, celeste, nameless]);
        assert_eq!(exes, [std::path::PathBuf::from("D:/Games/Dolphin/Dolphin.exe")]);
        let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["standalone:b", "standalone:c"]);
    }

    #[test]
    fn games_of_the_same_source_sharing_a_folder_are_all_kept() {
        // Two Steam manifests can legitimately point at the same folder (game + its tool)
        let steam = source(vec![
            game("steam:1", GamePlatform::Steam, r"D:\Steam\steamapps\common\Shared"),
            game("steam:2", GamePlatform::Steam, r"D:\Steam\steamapps\common\Shared"),
        ]);
        assert_eq!(merge_scan_sources(vec![steam]).games.len(), 2);
    }

    #[test]
    fn a_mac_does_not_look_for_stores_that_have_no_client_there() {
        let all_on = AppConfig { disabled_scanners: Vec::new(), ..Default::default() };
        for id in ["ubisoft", "xbox", "amazon", "rockstar", "hoyoplay"] {
            assert!(!is_scanned(Os::MacOs, &all_on, id), "{id}");
            assert!(is_scanned(Os::Windows, &all_on, id), "{id}");
        }
        for id in ["steam", "epic", "gog", "Battle.net", "customFolders", "customExecutables"] {
            assert!(is_scanned(Os::MacOs, &all_on, id), "{id}");
        }
        // What the user turned off stays off
        let steam_off = AppConfig { disabled_scanners: vec!["steam".into()], ..Default::default() };
        assert!(!is_scanned(Os::MacOs, &steam_off, "steam") && !is_scanned(Os::Windows, &steam_off, "steam"));
    }

    #[test]
    fn a_mac_app_found_in_a_folder_and_added_by_hand_is_one_game() {
        let tmp = tempfile::tempdir().unwrap();
        let info = [("CFBundleExecutable", "Hades"), ("CFBundleShortVersionString", "1.4")];
        let app = crate::mac_bundle::testing::app(&tmp.path().join("Games"), "Hades", &info);
        let stores = crate::config::SCANNABLE_PLATFORMS.iter().filter(|id| !id.starts_with("custom"));
        let cfg = AppConfig {
            disabled_scanners: stores.map(|id| id.to_string()).collect(),
            custom_folders: vec![tmp.path().join("Games").to_string_lossy().into_owned()],
            custom_executables: vec![app.to_string_lossy().into_owned()],
            ..Default::default()
        };
        let (report, _) = scan_library_on(Os::MacOs, &cfg, None, false);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        assert_eq!(report.games.len(), 1);
        assert_eq!(report.games[0].version.as_deref(), Some("1.4"), "the app says it, not a file inside");
    }

    #[test]
    fn scan_library_deduplicates_custom_executables_and_respects_toggle() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let folder = tmp.path().join("Games");
        let game_dir = folder.join("Hades");
        std::fs::create_dir_all(&game_dir).unwrap();
        let hades_exe = game_dir.join("Hades.exe");
        let launcher_exe = game_dir.join("HadesLauncher.exe");
        std::fs::write(&hades_exe, b"mock").unwrap();
        std::fs::write(&launcher_exe, b"mock").unwrap();

        let other_dir = tmp.path().join("Desktop");
        std::fs::create_dir_all(&other_dir).unwrap();
        let solo_exe = other_dir.join("SoloGame.exe");
        std::fs::write(&solo_exe, b"mock").unwrap();

        let all_stores_disabled = vec![
            "steam", "epic", "gog", "ubisoft", "ea", "Battle.net", "xbox",
            "amazon", "rockstar", "riot", "hoyoplay", "emulators",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();

        let cfg = AppConfig {
            custom_folders: vec![folder.to_string_lossy().to_string()],
            custom_executables: vec![
                hades_exe.to_string_lossy().to_string(),
                launcher_exe.to_string_lossy().to_string(),
                solo_exe.to_string_lossy().to_string(),
            ],
            disabled_scanners: all_stores_disabled.clone(),
            ..Default::default()
        };

        let (report, _) = scan_library_on(Os::Windows, &cfg, None, false);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        // Hades (from folder, deduped against custom_executables), HadesLauncher (explicitly kept), SoloGame
        assert_eq!(report.games.len(), 3);

        let mut disabled_exes = all_stores_disabled;
        disabled_exes.push("customExecutables".to_string());
        let (report_no_exe, _) = scan_library_on(
            Os::Windows,
            &AppConfig {
                disabled_scanners: disabled_exes,
                ..cfg
            },
            None,
            false,
        );
        assert_eq!(report_no_exe.games.len(), 1);
        assert_eq!(report_no_exe.games[0].title, "Hades");
    }

    #[test]
    fn on_a_mac_an_emulator_in_a_games_folder_is_the_program_inside_its_app() {
        use crate::mac_bundle::testing;
        let folder = tempfile::tempdir().unwrap();
        // Real paths come back, and the temporary folder of a Mac is reached through a link
        let root = if cfg!(unix) { std::fs::canonicalize(folder.path()).unwrap() } else { folder.path().to_path_buf() };
        let loose = |id: &str, app: &std::path::Path| {
            let mut game = game(id, GamePlatform::Standalone, &app.to_string_lossy());
            game.executable_path = Some(app.to_string_lossy().into_owned());
            game
        };
        let dolphin = testing::app(&root, "Dolphin 2612", &[("CFBundleExecutable", "Dolphin")]);
        let celeste = testing::app(&root, "Celeste", &[("CFBundleExecutable", "Celeste")]);
        let shadps4 = root.join("shadps4");
        testing::program(&shadps4);
        let games = vec![loose("a", &dolphin), loose("b", &celeste), loose("c", &shadps4)];

        let (exes, kept) = split_off_emulators(Os::MacOs, games.clone());
        assert_eq!(exes, [dolphin.join("Contents/MacOS/Dolphin"), shadps4]);
        assert_eq!(kept.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(split_off_emulators(Os::Windows, games).1.len(), 3, "none of these is a program of Windows");
    }
}
