//! Mac apps, which are folders: `Celeste.app` holds a file that describes it
//! (`Contents/Info.plist`) and, among the rest, the program to run (`Contents/MacOS/Celeste`).
//!
//! In the library a Mac game's `executable_path` is the app itself, as the Finder shows it: it is
//! what the user picks and what macOS starts, while the program inside may change its name with an
//! update. The emulators are the exception: they are started directly, because they are handed a
//! game file, so for them Kanso keeps the program inside.
//!
//! Everything here only reads files, so it is built and tested on every system.

use crate::platform::Os;
use serde::de::{Deserialize, DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use std::cell::Cell;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Largest description of an app that is read: a real one is a few kilobytes.
const MAX_INFO_BYTES: u64 = 1024 * 1024;
/// How deep its lists may be one inside the other, and how much they may hold in all. In Apple's
/// binary form many lists can hold the same one: a file of two hundred bytes can stand for more
/// than fits in memory.
const MAX_INFO_DEPTH: u8 = 32;
const MAX_INFO_CONTENT: usize = 8 * MAX_INFO_BYTES as usize;

/// What an app says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    /// The app: the folder ending in `.app`.
    pub path: PathBuf,
    /// The program inside it, when the app names one that exists.
    pub executable: Option<PathBuf>,
    /// `CFBundleIdentifier`, such as `com.example.game`.
    pub id: Option<String>,
    /// The name it shows for itself. The Finder shows the one of the folder.
    pub name: Option<String>,
    /// `CFBundleShortVersionString`: the version people read.
    pub version: Option<String>,
    /// `CFBundleVersion`: the number of the build.
    pub build: Option<String>,
    /// `LSMinimumSystemVersion`: the oldest macOS it runs on.
    pub minimum_system: Option<String>,
    /// `LSApplicationCategoryType`, such as `public.app-category.action-games`.
    pub category: Option<String>,
    /// It asks for macOS's Game Mode, which only games do.
    pub game_mode: bool,
}

impl Bundle {
    /// Whether the app says that it is a game.
    pub fn is_game(&self) -> bool {
        self.game_mode || self.category.as_deref().is_some_and(is_game_category)
    }
}

/// `public.app-category.games`, or one of the kinds of game (`public.app-category.puzzle-games`).
fn is_game_category(category: &str) -> bool {
    category
        .to_ascii_lowercase()
        .strip_prefix("public.app-category.")
        .is_some_and(|kind| kind == "games" || kind.ends_with("-games"))
}

/// Whether `path` is named as an app is, on disk or not.
pub fn is_app_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
}

/// Whether `path` is an app on this disk.
pub fn is_app_bundle(path: &Path) -> bool {
    is_app_path(path) && path.is_dir()
}

/// The app `path` is, or is inside of. The outermost one: an app can hold others, its helpers.
pub fn enclosing_app(path: &Path) -> Option<PathBuf> {
    path.ancestors().filter(|folder| is_app_path(folder)).last().map(Path::to_path_buf)
}

/// Folders that hold the games of a store, or everyone's apps, wherever they are.
const SHARED_FOLDER_NAMES: [&str; 4] = ["applications", "games", "epic games", "gog games"];

/// Whether `folder` is where many apps live, so that it can be no game's own: the root of a disk,
/// the user's folder, `/Applications`. Play time and duplicates are told by a game's folder, and
/// one of these would claim everything in it.
pub fn is_shared_folder(folder: &Path) -> bool {
    let names: Vec<String> = folder
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect();
    match names.as_slice() {
        [] | [_] => true,
        [top, _] if top == "users" || top == "volumes" => true,
        [.., name] => SHARED_FOLDER_NAMES.contains(&name.as_str()),
    }
}

/// Where a game is, as its library entry says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePlace {
    /// What is started: the app, or a program that is in none.
    pub executable: PathBuf,
    /// The folder that is the game's own.
    pub install_dir: PathBuf,
}

/// Where a game is, from what its store recorded: the `folder` it installed the game in and the
/// `program` to start, written from there. That is `Game.app/Contents/MacOS/Game`, or
/// `Contents/MacOS/Game` when the folder is the app itself, or just `Game.app`.
///
/// `None` when nothing there can be started, or the program is said to be outside the folder.
pub fn game_place(folder: &Path, program: &str) -> Option<GamePlace> {
    if !folder.is_absolute() {
        return None;
    }
    let mut inside = PathBuf::new();
    for component in Path::new(&program.replace('\\', "/")).components() {
        match component {
            Component::Normal(name) => inside.push(name),
            // Some stores write the path from the folder with a slash in front
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) => return None,
        }
    }
    let first = inside.components().next()?;
    // Rebuilt from its parts, so that a slash at the end does not stay in the library
    let folder: PathBuf = folder.components().collect();
    let target = folder.join(&inside);
    let app = enclosing_app(&target);

    let starts = |app: &PathBuf| read(app).is_some_and(|app| app.executable.is_some());
    let is_program = !crate::scanner::standalone::is_exe_path(&target)
        && target.is_file()
        && is_marked_as_program(&target);
    let executable = match app.clone().filter(starts) {
        Some(app) => app,
        None if is_program => target.clone(),
        None => return None,
    };
    let install_dir = match app {
        Some(app) if folder.starts_with(&app) => app,
        _ if is_shared_folder(&folder) => Some(folder.join(first)).filter(|own| own.is_dir())?,
        _ => folder,
    };
    Some(GamePlace { executable, install_dir })
}

/// Reads what the app at `path` says about itself. `None` when it is not an app, or its
/// description is missing or unreadable.
pub fn read(path: &Path) -> Option<Bundle> {
    if !is_app_bundle(path) {
        return None;
    }
    // An iPhone or iPad game on a Mac is wrapped: the app the user sees points to the real one,
    // which keeps its description and its program at its top
    let (info_file, programs) = [
        (path.join("Contents/Info.plist"), path.join("Contents/MacOS")),
        (path.join("WrappedBundle/Info.plist"), path.join("WrappedBundle")),
    ]
    .into_iter()
    .find(|(info_file, _)| info_file.is_file())?;
    let info = read_info(&info_file)?;
    let text = |key: &str| {
        info.get(key)
            .and_then(plist::Value::as_string)
            .and_then(crate::scanner::plain_version)
    };
    let yes = |key: &str| info.get(key).and_then(plist::Value::as_boolean).unwrap_or(false);
    Some(Bundle {
        path: path.to_path_buf(),
        // Without a name, or with an empty one, macOS looks for a program called as the app
        executable: text_of(&info, "CFBundleExecutable")
            .or_else(|| path.file_stem()?.to_str().map(str::to_string))
            .and_then(|name| program_named(&programs, &name)),
        id: text_of(&info, "CFBundleIdentifier"),
        name: text_of(&info, "CFBundleDisplayName").or_else(|| text_of(&info, "CFBundleName")),
        version: text("CFBundleShortVersionString"),
        build: text("CFBundleVersion"),
        minimum_system: text("LSMinimumSystemVersion"),
        category: text_of(&info, "LSApplicationCategoryType"),
        game_mode: yes("LSSupportsGameMode") || yes("GCSupportsGameMode"),
    })
}

fn text_of(info: &plist::Dictionary, key: &str) -> Option<String> {
    let text: String = info.get(key)?.as_string()?.chars().filter(|c| !c.is_control()).take(200).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The program called `name` in the app's folder of programs. A name with a path in it is not
/// followed: an app must not send Kanso to a program outside itself.
fn program_named(programs: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return None;
    }
    Some(programs.join(name)).filter(|program| program.is_file())
}

/// Reads a property list, as text (XML) or in Apple's binary form.
pub(crate) fn read_info(file: &Path) -> Option<plist::Dictionary> {
    let mut bytes = Vec::new();
    File::open(file).ok()?.take(MAX_INFO_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_INFO_BYTES {
        return None;
    }
    plist::from_bytes::<Info>(&bytes).ok()?.0.into_dictionary()
}

/// A property list that keeps to the limits above. Dates are read as text.
struct Info(plist::Value);

impl<'de> Deserialize<'de> for Info {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let left = Cell::new(MAX_INFO_CONTENT);
        Limited { depth: MAX_INFO_DEPTH, left: &left }.deserialize(deserializer).map(Info)
    }
}

/// Reads one value, with what it holds.
#[derive(Clone, Copy)]
struct Limited<'a> {
    depth: u8,
    left: &'a Cell<usize>,
}

impl Limited<'_> {
    fn take<E: Error>(self, bytes: usize) -> Result<(), E> {
        let left = self.left.get().checked_sub(bytes).ok_or_else(|| E::custom("it holds too much"))?;
        self.left.set(left);
        Ok(())
    }

    fn inside<E: Error>(self) -> Result<Self, E> {
        let depth = self.depth.checked_sub(1).ok_or_else(|| E::custom("it is too deep"))?;
        Ok(Self { depth, ..self })
    }
}

impl<'de> DeserializeSeed<'de> for Limited<'_> {
    type Value = plist::Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<plist::Value, D::Error> {
        self.take(size_of::<plist::Value>())?;
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Limited<'_> {
    type Value = plist::Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a property list")
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<plist::Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<plist::Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<plist::Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<plist::Value, E> {
        Ok(value.into())
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<plist::Value, E> {
        self.take(value.len())?;
        Ok(value.into())
    }

    fn visit_bytes<E: Error>(self, value: &[u8]) -> Result<plist::Value, E> {
        self.take(value.len())?;
        Ok(plist::Value::Data(value.to_vec()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<plist::Value, A::Error> {
        let inside = self.inside()?;
        let mut values = Vec::new();
        while let Some(value) = list.next_element_seed(inside)? {
            values.push(value);
        }
        Ok(plist::Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<plist::Value, A::Error> {
        let inside = self.inside()?;
        let mut values = plist::Dictionary::new();
        while let Some(key) = map.next_key::<String>()? {
            self.take(key.len())?;
            values.insert(key, map.next_value_seed(inside)?);
        }
        Ok(plist::Value::Dictionary(values))
    }
}

/// Whether Kanso can start `path` on this system: a program, or on a Mac an app. On a Mac a file
/// must also be marked as a program, and one made for Windows (`.exe`) is refused.
pub fn is_launchable(path: &Path) -> bool {
    is_launchable_on(Os::HERE, path)
}

/// [`is_launchable`] by the rules of `os`.
pub fn is_launchable_on(os: Os, path: &Path) -> bool {
    match os {
        Os::MacOs if is_app_path(path) => read(path).is_some_and(|app| app.executable.is_some()),
        Os::MacOs => {
            !crate::scanner::standalone::is_exe_path(path) && path.is_file() && is_marked_as_program(path)
        }
        Os::Windows | Os::Other => path.is_file(),
    }
}

/// Whether the file may be run, by whoever.
#[cfg(unix)]
pub(crate) fn is_marked_as_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
pub(crate) fn is_marked_as_program(_path: &Path) -> bool {
    true
}

/// Apps for the tests of the other modules.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::{Path, PathBuf};

    /// Writes an app called `name` (without `.app`) in `folder`. `info` are its keys, as the lines
    /// of a property list; the program `CFBundleExecutable` names is written too, marked as one.
    pub(crate) fn app(folder: &Path, name: &str, info: &[(&str, &str)]) -> PathBuf {
        let app = folder.join(format!("{name}.app"));
        let programs = app.join("Contents/MacOS");
        std::fs::create_dir_all(&programs).unwrap();
        let mut keys = plist::Dictionary::new();
        for (key, value) in info {
            let value = match *value {
                "true" => plist::Value::Boolean(true),
                "false" => plist::Value::Boolean(false),
                text => plist::Value::String(text.to_string()),
            };
            keys.insert((*key).to_string(), value);
        }
        plist::Value::Dictionary(keys).to_file_xml(app.join("Contents/Info.plist")).unwrap();
        if let Some((_, program)) = info.iter().find(|(key, name)| *key == "CFBundleExecutable" && !name.is_empty()) {
            self::program(&programs.join(program));
        }
        app
    }

    /// Writes a small program, marked as one where the system has such a mark.
    pub(crate) fn program(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_tells_its_program_its_version_and_what_it_is() {
        let folder = tempfile::tempdir().unwrap();
        let path = testing::app(
            folder.path(),
            "Celeste",
            &[
                ("CFBundleExecutable", "Celeste"),
                ("CFBundleIdentifier", "com.example.celeste"),
                ("CFBundleName", "Celeste"),
                ("CFBundleShortVersionString", " 1.4.0 "),
                ("CFBundleVersion", "1400"),
                ("LSMinimumSystemVersion", "11.0"),
                ("LSApplicationCategoryType", "public.app-category.adventure-games"),
            ],
        );
        let app = read(&path).unwrap();
        assert_eq!(app.executable, Some(path.join("Contents/MacOS/Celeste")));
        assert_eq!(app.id.as_deref(), Some("com.example.celeste"));
        assert_eq!(app.name.as_deref(), Some("Celeste"));
        assert_eq!(app.version.as_deref(), Some("1.4.0"));
        assert_eq!(app.build.as_deref(), Some("1400"));
        assert_eq!(app.minimum_system.as_deref(), Some("11.0"));
        assert!(app.is_game());
    }

    #[test]
    fn apples_binary_form_is_read_too() {
        let folder = tempfile::tempdir().unwrap();
        let path = testing::app(folder.path(), "Hades", &[("CFBundleExecutable", "Hades")]);
        let info = path.join("Contents/Info.plist");
        let value = plist::Value::from_file(&info).unwrap();
        value.to_file_binary(&info).unwrap();
        assert!(std::fs::read(&info).unwrap().starts_with(b"bplist"));
        assert_eq!(read(&path).unwrap().executable, Some(path.join("Contents/MacOS/Hades")));
    }

    #[test]
    fn only_games_say_they_are_games() {
        let folder = tempfile::tempdir().unwrap();
        for (name, key, value, game) in [
            ("A", "LSApplicationCategoryType", "public.app-category.games", true),
            ("B", "LSApplicationCategoryType", "public.app-category.role-playing-games", true),
            ("C", "LSApplicationCategoryType", "public.app-category.utilities", false),
            ("D", "LSApplicationCategoryType", "games", false),
            ("E", "LSSupportsGameMode", "true", true),
            ("F", "GCSupportsGameMode", "true", true),
            ("G", "LSSupportsGameMode", "false", false),
        ] {
            let path = testing::app(folder.path(), name, &[(key, value)]);
            assert_eq!(read(&path).unwrap().is_game(), game, "{value}");
        }
    }

    #[test]
    fn a_program_outside_the_app_or_missing_is_not_followed() {
        let folder = tempfile::tempdir().unwrap();
        testing::program(&folder.path().join("Evil"));
        let path = testing::app(folder.path(), "Odd", &[("CFBundleName", "Odd")]);
        for name in ["../../../Evil", "/bin/sh", "..", ".", "", "Missing"] {
            assert_eq!(program_named(&path.join("Contents/MacOS"), name), None, "{name}");
        }
        assert_eq!(read(&path).unwrap().executable, None);
    }

    #[test]
    fn an_app_wrapped_for_the_ipad_is_read_through_its_wrapper() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Alto.app");
        // On a real Mac this is a link to `Wrapper/Alto.app`
        let inner = path.join("WrappedBundle");
        testing::program(&inner.join("Alto"));
        let mut keys = plist::Dictionary::new();
        keys.insert("CFBundleExecutable".to_string(), plist::Value::String("Alto".to_string()));
        plist::Value::Dictionary(keys).to_file_xml(inner.join("Info.plist")).unwrap();
        assert_eq!(read(&path).unwrap().executable, Some(inner.join("Alto")));
    }

    #[test]
    fn what_is_not_an_app_is_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let plain = folder.path().join("Folder");
        std::fs::create_dir_all(plain.join("Contents")).unwrap();
        assert_eq!(read(&plain), None);
        let empty = folder.path().join("Empty.app");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(read(&empty), None);
        let broken = testing::app(folder.path(), "Broken", &[]);
        std::fs::write(broken.join("Contents/Info.plist"), b"not a property list").unwrap();
        assert_eq!(read(&broken), None);
        let huge = testing::app(folder.path(), "Huge", &[]);
        std::fs::write(huge.join("Contents/Info.plist"), vec![b' '; MAX_INFO_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&huge), None);
        assert_eq!(read(&folder.path().join("Missing.app")), None);
    }

    #[test]
    fn a_description_made_to_fill_the_memory_or_the_stack_is_not_read() {
        let folder = tempfile::tempdir().unwrap();
        let deep = |lists: usize| {
            format!(
                "<plist version=\"1.0\"><dict><key>CFBundleName</key><string>Deep</string><key>a</key>{}{}</dict></plist>",
                "<array>".repeat(lists),
                "</array>".repeat(lists)
            )
        };
        let app = testing::app(folder.path(), "Deep", &[]);
        let info = app.join("Contents/Info.plist");
        std::fs::write(&info, deep(10)).unwrap();
        assert_eq!(read(&app).unwrap().name.as_deref(), Some("Deep"));
        std::fs::write(&info, deep(50_000)).unwrap();
        assert_eq!(read(&app), None);

        // Lists that each hold the next one twice: a dictionary, its key, the lists and a boolean
        let doubling = |lists: u8| {
            let mut file = b"bplist00".to_vec();
            let mut places = vec![8, 11];
            file.extend([0xD1, 1, 2, 0x51, b'a']);
            for next in 3..lists + 3 {
                places.push(file.len() as u8);
                file.extend([0xA2, next, next]);
            }
            places.push(file.len() as u8);
            file.push(0x09);
            let table = file.len() as u64;
            file.extend(&places);
            file.extend([0, 0, 0, 0, 0, 0, 1, 1]);
            for number in [places.len() as u64, 0, table] {
                file.extend(number.to_be_bytes());
            }
            file
        };
        std::fs::write(&info, doubling(4)).unwrap();
        assert!(read(&app).is_some());
        std::fs::write(&info, doubling(30)).unwrap();
        assert_eq!(read(&app), None);
    }

    #[test]
    fn the_app_around_a_file_is_the_outermost_one() {
        let app = |path: &str| enclosing_app(Path::new(path));
        assert_eq!(app("/Games/Hades.app/Contents/MacOS/Hades"), Some("/Games/Hades.app".into()));
        assert_eq!(app("/Games/Hades.app"), Some("/Games/Hades.app".into()));
        assert_eq!(
            app("/Games/Hades.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper"),
            Some("/Games/Hades.app".into())
        );
        assert_eq!(app("/Games/Hades/hades"), None);
    }

    #[test]
    fn a_folder_many_apps_live_in_is_no_games_own() {
        for shared in [
            "/",
            "/Applications",
            "/Applications/",
            "/Users/Shared",
            "/Users/player",
            "/Users/player/Applications",
            "/Users/Shared/Epic Games",
            "/Volumes/Disk",
            "/Volumes/Disk/Games",
        ] {
            assert!(is_shared_folder(Path::new(shared)), "{shared}");
        }
        for own in [
            "/Applications/Hades.app",
            "/Applications/Hades",
            "/Users/Shared/Epic Games/Hades",
            "/Volumes/Disk/Hades",
            "/Users/player/Games/Hades",
        ] {
            assert!(!is_shared_folder(Path::new(own)), "{own}");
        }
    }

    #[test]
    fn a_program_inside_an_app_is_brought_to_the_app_and_keeps_the_stores_folder() {
        let disk = tempfile::tempdir().unwrap();
        let folder = disk.path().join("Hades");
        let app = testing::app(&folder, "Hades", &[("CFBundleExecutable", "Hades")]);
        let expected = GamePlace { executable: app.clone(), install_dir: folder.clone() };
        for program in [
            "Hades.app/Contents/MacOS/Hades",
            "/Hades.app/Contents/MacOS/Hades",
            "./Hades.app/Contents/MacOS/Hades",
            r"Hades.app\Contents\MacOS\Hades",
            "Hades.app",
            // The app was updated and its program has another name now: the app is still there
            "Hades.app/Contents/MacOS/OldName",
        ] {
            assert_eq!(game_place(&folder, program), Some(expected.clone()), "{program}");
        }
        // The store installed the app itself: it is the game's folder too
        assert_eq!(
            game_place(&app, "Contents/MacOS/Hades"),
            Some(GamePlace { executable: app.clone(), install_dir: app.clone() })
        );
    }

    #[test]
    fn a_game_never_claims_the_folder_it_shares() {
        let disk = tempfile::tempdir().unwrap();
        let shared = disk.path().join("Applications");
        let app = testing::app(&shared, "Hades", &[("CFBundleExecutable", "Hades")]);
        assert_eq!(
            game_place(&shared, "Hades.app/Contents/MacOS/Hades"),
            Some(GamePlace { executable: app.clone(), install_dir: app })
        );
        let nested = testing::app(&shared.join("Celeste"), "Celeste", &[("CFBundleExecutable", "Celeste")]);
        assert_eq!(
            game_place(&shared, "Celeste/Celeste.app"),
            Some(GamePlace { executable: nested, install_dir: shared.join("Celeste") })
        );
        testing::program(&shared.join("loose"));
        assert_eq!(game_place(&shared, "loose"), None);
    }

    #[test]
    fn a_program_in_no_app_is_started_as_it_is_and_nothing_else_is() {
        let disk = tempfile::tempdir().unwrap();
        let folder = disk.path().join("Arcade");
        let program = folder.join("Contents/MacOS/Arcade");
        testing::program(&program);
        assert_eq!(
            game_place(&folder, "Contents/MacOS/Arcade"),
            Some(GamePlace { executable: program, install_dir: folder.clone() })
        );
        testing::program(&disk.path().join("outside"));
        testing::program(&folder.join("Arcade.exe"));
        for wrong in ["../outside", "Contents/../../outside", "missing", "Arcade.exe", "Contents", "", "/", "."] {
            assert_eq!(game_place(&folder, wrong), None, "{wrong}");
        }
        assert_eq!(game_place(Path::new("Arcade"), "Contents/MacOS/Arcade"), None, "a folder from nowhere");
    }

    #[test]
    fn an_app_that_does_not_name_its_program_has_one_called_as_itself() {
        let folder = tempfile::tempdir().unwrap();
        for (name, info) in [("Eden", vec![("CFBundleExecutable", "")]), ("Alba", vec![("CFBundleName", "Alba")])] {
            let path = testing::app(folder.path(), name, &info);
            testing::program(&path.join("Contents/MacOS").join(name));
            assert_eq!(read(&path).unwrap().executable, Some(path.join("Contents/MacOS").join(name)));
        }
    }

    #[test]
    fn a_mac_starts_apps_and_programs_but_nothing_made_for_windows() {
        let is_launchable = |path: &Path| is_launchable_on(Os::MacOs, path);
        let folder = tempfile::tempdir().unwrap();
        let hades = testing::app(folder.path(), "Hades", &[("CFBundleExecutable", "Hades")]);
        assert!(is_launchable(&hades));
        assert!(is_launchable(&hades.join("Contents/MacOS/Hades")));
        assert!(!is_launchable(&testing::app(folder.path(), "Hollow", &[])), "no program inside");
        let exe = folder.path().join("game.exe");
        testing::program(&exe);
        assert!(!is_launchable(&exe));
        assert!(is_launchable_on(Os::Windows, &exe) && !is_launchable_on(Os::Windows, &hades));
        assert!(!is_launchable(folder.path()));
        let text = folder.path().join("readme");
        std::fs::write(&text, b"hello").unwrap();
        // Windows has no such mark on its files
        assert_eq!(is_launchable(&text), cfg!(windows));
    }
}
