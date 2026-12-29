//! The new Epic Games Launcher (`com.epicgames.eglv2`, a preview since the end of 2026): the
//! games it installed.
//!
//! It keeps none of the `.item` manifests of the launcher before it (see [`super::epic`]). Its
//! installs are in `installations.jsonl`, in `%LOCALAPPDATA%\com.epicgames.eglv2` or
//! `~/Library/Application Support/com.epicgames.eglv2`: a header, then one JSON object per line,
//! added to and never edited. The last line about an `installationId` is what is true now, and
//! one with `deleted` says that it is gone. The launcher may be writing while Kanso reads, so
//! the last line can be cut short: it is left for the next scan.
//!
//! The file names no game. The names are in the launcher's copy of the catalog
//! (`cache/prod/catalog-cache.json`) and, for what it took over from the launcher before it, in
//! the manifests it put away in `import-scan/v1-items`.
//!
//! Epic documents none of this. What is not as described here gives no games, never an error.

use super::epic::{installed_epic_game, is_unreal_engine, EpicInstall};
use super::read_small_file;
use crate::cleaner::clean_game_title;
use crate::mac_bundle;
use crate::models::DetectedGame;
use crate::platform::Os;
use serde::{de::IgnoredAny, Deserialize};
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Environment variable that points Kanso at a specific data folder of the launcher, for
/// development and end-to-end tests.
pub const EPIC_V2_OVERRIDE_ENV: &str = "KANSO_EPIC_V2_DIR";

/// A line is a few hundred bytes, and the launcher rewrites the file when it has grown.
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;
/// A library of 700 items takes 1.5 MB.
const MAX_CATALOG_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ITEM_BYTES: u64 = 1024 * 1024;
const MAX_ARCHIVED_ITEMS: usize = 5000;

/// The data folder of the new launcher on this computer, if it has ever run.
pub fn detect_epic_v2_dir() -> Option<PathBuf> {
    if let Some(overridden) = std::env::var_os(EPIC_V2_OVERRIDE_ENV) {
        let candidate = PathBuf::from(overridden);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }

    #[cfg(target_os = "windows")]
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let root = super::application_support();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let root: Option<PathBuf> = None;

    root.map(|root| root.join("com.epicgames.eglv2")).filter(|dir| dir.is_dir())
}

/// The games the new launcher has installed, by the rules of `os`, from its data folder.
pub fn scan_epic_v2_dir(os: Os, data_dir: &Path) -> Vec<DetectedGame> {
    let Some(log) = read_small_file(&data_dir.join("installations.jsonl"), MAX_LOG_BYTES) else {
        return Vec::new();
    };
    let names = Names { data_dir, catalog: OnceCell::new(), archived: OnceCell::new() };
    let mut seen = HashSet::new();
    current_installs(&log)
        .iter()
        .filter_map(|record| game_of(os, record, &names))
        // The same game installed twice: the last one is the one the launcher starts
        .filter(|game| seen.insert(game.id.to_ascii_lowercase()))
        .collect()
}

fn text<'a>(record: &'a Value, key: &str) -> &'a str {
    record.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default()
}

/// What the log says is installed now, the last written first.
fn current_installs(log: &[u8]) -> Vec<Value> {
    let mut installs: HashMap<String, (usize, Value)> = HashMap::new();
    for (line_number, line) in log.split(|byte| *byte == b'\n').enumerate() {
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let id = text(&record, "installationId").to_string();
        if id.is_empty() {
            continue;
        }
        if record.get("deleted").is_some_and(|deleted| !matches!(deleted, Value::Null | Value::Bool(false))) {
            installs.remove(&id);
        } else if !text(&record, "dir").is_empty() {
            // One without a folder is damaged, for the launcher too: what was known stands
            installs.insert(id, (line_number, record));
        }
    }
    let mut installs: Vec<(usize, Value)> = installs.into_values().collect();
    installs.sort_by_key(|(line_number, _)| std::cmp::Reverse(*line_number));
    installs.into_iter().map(|(_, record)| record).collect()
}

/// The library entry of an install, if it is a game that is here and can be started.
fn game_of(os: Os, record: &Value, names: &Names) -> Option<DetectedGame> {
    let flag = |key: &str| record.get(key).and_then(Value::as_bool).unwrap_or(false);
    let app_name = text(record, "artifactId");
    let folder = Path::new(text(record, "dir"));
    // An add-on names the install it belongs to; Fab is Epic's shop of assets for developers
    if app_name.is_empty()
        || !text(record, "parentInstallationId").is_empty()
        || flag("isFab")
        || is_unreal_engine(app_name)
        || text(record, "namespace").eq_ignore_ascii_case("ue")
        || is_for_another_system(os, text(record, "platform"))
        || !folder.is_absolute()
        || !folder.is_dir()
    {
        return None;
    }

    let item_id = text(record, "itemId");
    let name = names.of(item_id);
    let folder_name = folder.file_stem().filter(|_| mac_bundle::is_app_path(folder)).or(folder.file_name())?;
    let mut game = installed_epic_game(
        os,
        &EpicInstall {
            title: &name.clone().unwrap_or_else(|| folder_name.to_string_lossy().to_string()),
            folder: text(record, "dir"),
            program: text(record, "launchExecutable"),
            app_name,
            namespace: text(record, "namespace"),
            item_id,
            version: text(record, "version"),
        },
    )?;
    // Ids that cannot go in an address are not Epic's
    game.launch_uri.as_ref()?;

    // While a game is downloaded it is not complete, and neither is it while it is updated: the
    // second has a version already, and its files are there
    let is_there = || game.executable_path.as_deref().is_some_and(|path| Path::new(path).exists());
    if !flag("complete") && (game.version.is_none() || !is_there()) {
        return None;
    }

    if name.is_none() {
        // The folder has the name of a build ("ClashArtifactsofChaoSNMwu"). A Mac app says its own
        let own_name = game.executable_path.as_deref().and_then(|path| mac_bundle::read(Path::new(path))?.name);
        if let Some(own_name) = own_name {
            game.clean_title = clean_game_title(&own_name);
            game.title = own_name;
        }
        game.title_provisional = true;
    }
    Some(game)
}

/// Whether an install is of a build for another system. What says nothing is taken as fit: the
/// launcher installed it here.
fn is_for_another_system(os: Os, platform: &str) -> bool {
    let named = |systems: &[&str]| systems.iter().any(|system| platform.eq_ignore_ascii_case(system));
    match os {
        Os::MacOs => named(&["Windows", "Win32", "Linux"]),
        Os::Windows | Os::Other => named(&["Mac", "Linux"]),
    }
}

/// The names of the catalog items, each file read when the first game asks for it.
struct Names<'a> {
    data_dir: &'a Path,
    catalog: OnceCell<HashMap<String, String>>,
    archived: OnceCell<HashMap<String, String>>,
}

impl Names<'_> {
    fn of(&self, item_id: &str) -> Option<String> {
        if item_id.is_empty() {
            return None;
        }
        self.catalog
            .get_or_init(|| read_catalog_names(&self.data_dir.join("cache").join("prod").join("catalog-cache.json")))
            .get(item_id)
            .or_else(|| {
                self.archived
                    .get_or_init(|| read_archived_names(&self.data_dir.join("import-scan").join("v1-items")))
                    .get(item_id)
            })
            .cloned()
    }
}

/// An item of the launcher's copy of the catalog, reduced to its name.
#[derive(Deserialize)]
#[serde(untagged)]
enum CatalogEntry {
    Named { item: NamedItem },
    Other(IgnoredAny),
}

#[derive(Deserialize)]
struct NamedItem {
    title: String,
}

fn read_catalog_names(path: &Path) -> HashMap<String, String> {
    #[derive(Deserialize)]
    struct Catalog {
        items: HashMap<String, CatalogEntry>,
    }
    /// As the first versions of the launcher wrote it.
    #[derive(Deserialize)]
    struct OlderCatalog {
        entries: HashMap<String, CatalogEntry>,
    }

    let Some(bytes) = read_small_file(path, MAX_CATALOG_BYTES) else {
        return HashMap::new();
    };
    let entries = serde_json::from_slice::<Catalog>(&bytes)
        .map(|catalog| catalog.items)
        .or_else(|_| serde_json::from_slice::<OlderCatalog>(&bytes).map(|catalog| catalog.entries))
        .unwrap_or_default();
    entries
        .into_iter()
        .filter_map(|(item_id, entry)| match entry {
            CatalogEntry::Named { item } => Some((item_id, item.title.trim().to_string())),
            CatalogEntry::Other(_) => None,
        })
        .filter(|(_, title)| !title.is_empty())
        .collect()
}

fn read_archived_names(folder: &Path) -> HashMap<String, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct ArchivedItem {
        display_name: String,
        catalog_item_id: String,
    }

    let Ok(entries) = std::fs::read_dir(folder) else {
        return HashMap::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("item")))
        .take(MAX_ARCHIVED_ITEMS)
        .filter_map(|path| serde_json::from_slice::<ArchivedItem>(&read_small_file(&path, MAX_ITEM_BYTES)?).ok())
        .map(|item| (item.catalog_item_id.trim().to_string(), item.display_name.trim().to_string()))
        .filter(|(_, title)| !title.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mac_bundle::testing;
    use crate::models::GamePlatform;
    use serde_json::json;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    const HEADER: &str = r#"{"version":1,"writtenAt":"2026-10-14T22:52:11Z","entries":7}"#;

    /// A record as the launcher writes it, for the game `app` installed in `dir`.
    fn record(id: &str, app: &str, dir: &Path, program: &str) -> Value {
        json!({
            "installationId": id, "complete": true, "dir": dir, "platform": "Windows",
            "namespace": "ns", "itemId": format!("item-{app}"), "artifactId": app,
            "version": "1.1", "tags": [""], "launchCommand": "", "launchExecutable": program,
            "writtenAt": "2026-10-14T15:22:55Z"
        })
    }

    fn with(mut record: Value, changes: Value) -> Value {
        for (key, value) in changes.as_object().unwrap() {
            record[key] = value.clone();
        }
        record
    }

    fn write_log(data_dir: &Path, lines: &[String]) {
        fs::write(data_dir.join("installations.jsonl"), lines.join("\n")).unwrap();
    }

    /// The launcher's data folder with these records in its log, and a disk with a folder for
    /// each of `games`, holding `<game>.exe`.
    struct Launcher {
        data: TempDir,
        disk: TempDir,
    }

    impl Launcher {
        fn new(games: &[&str]) -> Self {
            let launcher = Self { data: tempdir().unwrap(), disk: tempdir().unwrap() };
            for game in games {
                fs::create_dir_all(launcher.folder(game)).unwrap();
                fs::write(launcher.folder(game).join(format!("{game}.exe")), b"mock").unwrap();
            }
            launcher
        }

        fn folder(&self, game: &str) -> PathBuf {
            self.disk.path().join(game)
        }

        fn record(&self, id: &str, game: &str) -> Value {
            record(id, game, &self.folder(game), &format!("{game}.exe"))
        }

        fn log(&self, records: &[Value]) {
            let lines: Vec<String> =
                std::iter::once(HEADER.to_string()).chain(records.iter().map(Value::to_string)).collect();
            write_log(self.data.path(), &lines);
        }

        fn ids(&self, os: Os) -> Vec<String> {
            let mut ids: Vec<String> = scan_epic_v2_dir(os, self.data.path()).into_iter().map(|game| game.id).collect();
            ids.sort();
            ids
        }
    }

    #[test]
    fn a_game_of_the_new_launcher_is_the_one_the_old_launcher_would_list() {
        let launcher = Launcher::new(&["Sugar"]);
        launcher.log(&[launcher.record("A", "Sugar")]);
        let games = scan_epic_v2_dir(Os::Windows, launcher.data.path());
        assert_eq!(games.len(), 1);
        let game = &games[0];
        assert_eq!(game.id, "epic:Sugar");
        assert_eq!(game.platform, GamePlatform::Epic);
        assert_eq!(game.platform_app_id.as_deref(), Some("Sugar"));
        assert_eq!(Path::new(&game.install_dir), launcher.folder("Sugar"));
        assert_eq!(
            game.executable_path.as_deref().map(Path::new),
            Some(launcher.folder("Sugar").join("Sugar.exe").as_path())
        );
        assert_eq!(game.version.as_deref(), Some("1.1"));
        assert_eq!(
            game.launch_uri.as_deref(),
            Some("com.epicgames.launcher://apps/ns%3Aitem-Sugar%3ASugar?action=launch&silent=true")
        );
    }

    #[test]
    fn the_last_line_about_an_install_is_what_is_true() {
        let launcher = Launcher::new(&["Moved", "MovedHere", "Removed", "Back", "Kept"]);
        let moved = with(launcher.record("A", "Moved"), json!({"dir": launcher.folder("MovedHere")}));
        launcher.log(&[
            launcher.record("A", "Moved"),
            launcher.record("B", "Removed"),
            launcher.record("C", "Back"),
            json!({"installationId": "B", "writtenAt": "2026-10-15T10:00:00Z", "deleted": true}),
            json!({"installationId": "C", "writtenAt": "2026-10-15T10:00:00Z", "deleted": true}),
            moved,
            launcher.record("C", "Back"),
            launcher.record("D", "Kept"),
            // Damaged: the launcher itself goes by the record before it
            json!({"installationId": "D", "complete": false}),
        ]);
        assert_eq!(launcher.ids(Os::Windows), ["epic:Back", "epic:Kept", "epic:Moved"]);
        let games = scan_epic_v2_dir(Os::Windows, launcher.data.path());
        let moved = games.iter().find(|game| game.id == "epic:Moved").unwrap();
        assert_eq!(Path::new(&moved.install_dir), launcher.folder("MovedHere"));
    }

    #[test]
    fn a_line_cut_short_or_damaged_costs_only_itself() {
        let launcher = Launcher::new(&["First", "Second", "Third"]);
        let whole = |id: &str, game: &str| launcher.record(id, game).to_string();
        let third = whole("C", "Third");
        // Cut in the middle of a character, as a write caught halfway can be
        let mut log = [HEADER, "", "not json", "[1, 2]", "null", &whole("A", "First"), "\u{0}\u{0}", &whole("B", "Second")]
            .join("\r\n")
            .into_bytes();
        log.extend_from_slice(b"\n");
        log.extend_from_slice(&third.as_bytes()[..third.len() / 2]);
        log.push(0xC3);
        fs::write(launcher.data.path().join("installations.jsonl"), &log).unwrap();
        assert_eq!(launcher.ids(Os::Windows), ["epic:First", "epic:Second"]);

        // Cut while it was writing that the first one changed: what was known stands
        log.truncate(log.len() - 1 - third.len() / 2);
        log.extend_from_slice(br#"{"installationId":"A","complete":fal"#);
        fs::write(launcher.data.path().join("installations.jsonl"), &log).unwrap();
        assert_eq!(launcher.ids(Os::Windows), ["epic:First", "epic:Second"]);
    }

    #[test]
    fn what_is_not_a_game_installed_here_is_not_listed() {
        let launcher = Launcher::new(&["Game", "Addon", "Asset", "UE_5.8", "Plugin", "Tool", "Mac", "Linux", "Odd id"]);
        launcher.log(&[
            launcher.record("A", "Game"),
            with(launcher.record("B", "Addon"), json!({"parentInstallationId": "A"})),
            with(launcher.record("C", "Asset"), json!({"isFab": true})),
            launcher.record("D", "UE_5.8"),
            with(launcher.record("E", "Plugin"), json!({"namespace": "ue"})),
            with(launcher.record("F", "Tool"), json!({"launchExecutable": ""})),
            with(launcher.record("G", "Mac"), json!({"platform": "Mac"})),
            with(launcher.record("H", "Linux"), json!({"platform": "Linux"})),
            launcher.record("I", "Odd id"),
            launcher.record("J", "NotOnDisk"),
            with(launcher.record("K", "Nameless"), json!({"artifactId": null, "dir": launcher.folder("Game")})),
            with(launcher.record("L", "Relative"), json!({"dir": "Game"})),
        ]);
        assert_eq!(launcher.ids(Os::Windows), ["epic:Game"]);
        assert!(launcher.ids(Os::MacOs).is_empty(), "nothing made for Windows on a Mac");
    }

    #[test]
    fn a_game_being_updated_stays_and_one_being_downloaded_waits() {
        let launcher = Launcher::new(&["Updated", "Downloading"]);
        fs::create_dir_all(launcher.folder("Emptied")).unwrap();
        launcher.log(&[
            with(launcher.record("A", "Updated"), json!({"complete": false, "pendingVersion": "1.2"})),
            with(
                launcher.record("B", "Downloading"),
                json!({"complete": false, "version": "", "pendingVersion": "1.0"}),
            ),
            with(launcher.record("C", "Emptied"), json!({"complete": false, "pendingVersion": "2.0"})),
        ]);
        assert_eq!(launcher.ids(Os::Windows), ["epic:Updated"]);
    }

    #[test]
    fn a_game_installed_twice_is_the_last_one() {
        let launcher = Launcher::new(&["Sugar", "SugarAgain"]);
        launcher.log(&[
            launcher.record("A", "Sugar"),
            with(launcher.record("B", "Sugar"), json!({"dir": launcher.folder("SugarAgain"), "launchExecutable": "SugarAgain.exe"})),
        ]);
        let games = scan_epic_v2_dir(Os::Windows, launcher.data.path());
        assert_eq!(games.len(), 1);
        assert_eq!(Path::new(&games[0].install_dir), launcher.folder("SugarAgain"));
    }

    #[test]
    fn the_name_comes_from_the_catalog_then_from_the_old_manifests_then_from_the_folder() {
        let launcher = Launcher::new(&["InCatalog", "Imported", "ClashSNMwu"]);
        launcher.log(&[
            launcher.record("A", "InCatalog"),
            launcher.record("B", "Imported"),
            launcher.record("C", "ClashSNMwu"),
        ]);
        let titles = || {
            let mut titles: Vec<(String, String, bool)> = scan_epic_v2_dir(Os::Windows, launcher.data.path())
                .into_iter()
                .map(|game| (game.title, game.clean_title, game.title_provisional))
                .collect();
            titles.sort();
            titles
        };
        let provisional = |name: &str| (name.to_string(), name.to_string(), true);
        assert_eq!(titles(), [provisional("ClashSNMwu"), provisional("Imported"), provisional("InCatalog")]);

        let cache = launcher.data.path().join("cache/prod");
        let archive = launcher.data.path().join("import-scan/v1-items");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&archive).unwrap();
        fs::write(archive.join("0A.item"), r#"{"DisplayName":"Imported Game™","CatalogItemId":"item-Imported"}"#).unwrap();
        fs::write(archive.join("0B.item"), r#"{"DisplayName":"Old Name","CatalogItemId":"item-InCatalog"}"#).unwrap();
        fs::write(archive.join("0C.item"), "not a manifest").unwrap();
        fs::write(archive.join("notes.txt"), r#"{"DisplayName":"Notes","CatalogItemId":"item-ClashSNMwu"}"#).unwrap();
        let entries = json!({
            "item-InCatalog": {"item": {"title": "In the Catalog: Deluxe Edition", "namespace": "ns"}, "cachedAt": 1},
            "item-ClashSNMwu": {"item": {"title": null}},
            "item-Imported": "not an entry"
        });
        let expected = [
            provisional("ClashSNMwu"),
            ("Imported Game™".to_string(), "Imported Game".to_string(), false),
            ("In the Catalog: Deluxe Edition".to_string(), "In the Catalog".to_string(), false),
        ];
        // As the launcher writes it now, and as its first versions did
        for key in ["items", "entries"] {
            let catalog = json!({"schemaVersion": 3, "locale": "en", key: entries});
            fs::write(cache.join("catalog-cache.json"), catalog.to_string()).unwrap();
            assert_eq!(titles(), expected, "{key}");
        }
        // Something else altogether: the other names are still found
        fs::write(cache.join("catalog-cache.json"), r#"{"items": [1, 2]}"#).unwrap();
        assert_eq!(titles()[1..], [("Imported Game™".into(), "Imported Game".into(), false), ("Old Name".into(), "Old Name".into(), false)]);
    }

    #[test]
    fn on_a_mac_the_game_is_its_app_and_says_its_own_name() {
        let launcher = Launcher::new(&[]);
        let folder = launcher.folder("Hades3tE1H");
        let app = testing::app(&folder, "Hades", &[("CFBundleExecutable", "Hades"), ("CFBundleName", "HADES")]);
        let hades = with(
            record("A", "Min", &folder, "Hades.app/Contents/MacOS/Hades"),
            json!({"platform": "Mac"}),
        );
        launcher.log(std::slice::from_ref(&hades));
        let games = scan_epic_v2_dir(Os::MacOs, launcher.data.path());
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "epic:Min");
        assert_eq!(games[0].executable_path.as_deref(), Some(app.to_string_lossy().as_ref()));
        assert_eq!(games[0].install_dir, folder.to_string_lossy());
        assert_eq!((games[0].title.as_str(), games[0].title_provisional), ("HADES", true));
        assert!(launcher.ids(Os::Windows).is_empty());

        // Nobody has seen what the launcher calls the Mac here: saying nothing is as good
        launcher.log(&[with(hades.clone(), json!({"platform": null}))]);
        assert_eq!(launcher.ids(Os::MacOs), ["epic:Min"]);
        // Being updated, with its app taken away for the moment
        launcher.log(&[with(hades, json!({"complete": false, "launchExecutable": "Gone.app"}))]);
        assert!(launcher.ids(Os::MacOs).is_empty());
    }

    #[test]
    fn without_the_new_launcher_nothing_happens() {
        let data = tempdir().unwrap();
        for os in [Os::Windows, Os::MacOs, Os::Other] {
            assert!(scan_epic_v2_dir(os, &data.path().join("missing")).is_empty());
            assert!(scan_epic_v2_dir(os, data.path()).is_empty());
        }
        write_log(data.path(), &[HEADER.to_string()]);
        assert!(scan_epic_v2_dir(Os::Windows, data.path()).is_empty());
        assert_eq!(fs::read_dir(data.path()).unwrap().count(), 1, "nothing is written there");
    }

    /// Run by hand against the data folder of a real launcher:
    /// `KANSO_EPIC_V2_DIR=/path/com.epicgames.eglv2 cargo test -p kanso-core real_epic_v2 -- --nocapture`
    #[test]
    fn real_epic_v2_folder_when_one_is_provided() {
        let Some(path) = std::env::var_os(EPIC_V2_OVERRIDE_ENV) else {
            return;
        };
        let games = scan_epic_v2_dir(Os::HERE, Path::new(&path));
        println!("{} games", games.len());
        for game in &games {
            println!("  {} | {} | {} | {:?}", game.id, game.title, game.install_dir, game.executable_path);
        }
        assert!(!games.is_empty());
    }
}
