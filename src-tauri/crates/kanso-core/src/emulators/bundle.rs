//! Emulators on a Mac, where they are apps.
//!
//! An emulator is started directly, with a game file as its argument, so what Kanso keeps of it
//! is the program inside its app (`Dolphin.app/Contents/MacOS/Dolphin`): the file it starts and
//! the one macOS lists while it runs. That program is also what tells which emulator it is. The
//! name of the app says little (`PCSX2-v2.8.2.app`), and its identifier can be another
//! emulator's: Eden still carries yuzu's.
//!
//! The functions that take an [`Os`] change nothing on Windows.

use super::{identify_on, EmulatorDef, KNOWN};
use crate::mac_bundle::{self, enclosing_app, is_app_path};
use crate::platform::Os;
use std::fs;
use std::path::{Path, PathBuf};

/// The program of the app at `app`: the one its description names or, where it names none (Eden),
/// the one called as an emulator is. Being next to it is not enough: some keep libraries or a
/// licence there.
pub fn program_in(app: &Path) -> Option<PathBuf> {
    mac_bundle::read(app)
        .and_then(|app| app.executable)
        .or_else(|| called_as_an_emulator(app))
}

/// The program of the app at `app`, if it is an emulator Kanso knows. An app that holds nothing
/// called as one is left at that: its description is not opened.
pub fn emulator_in(app: &Path) -> Option<PathBuf> {
    called_as_an_emulator(app)?;
    program_in(app).filter(|program| identify_on(Os::MacOs, program).is_some())
}

fn called_as_an_emulator(app: &Path) -> Option<PathBuf> {
    fs::read_dir(app.join("Contents/MacOS"))
        .ok()?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            name.to_str().is_some_and(|name| KNOWN.iter().any(|def| def.runs(name, Os::MacOs)))
        })
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .min()
}

/// The program to start for `path`, an app or a program, by its real path on the disk: the one
/// running programs are listed with, whatever link or letter case led to it. Play time and
/// Big Picture compare the two.
pub fn program_to_start(os: Os, path: &Path) -> PathBuf {
    if !os.is_mac() {
        return path.to_path_buf();
    }
    let program = Some(path)
        .filter(|path| is_app_path(path))
        .and_then(program_in)
        .unwrap_or_else(|| path.to_path_buf());
    if cfg!(unix) {
        fs::canonicalize(&program).unwrap_or(program)
    } else {
        program
    }
}

/// The folder an emulator is in, given the one of its program: on a Mac, the folder that holds
/// the app. It is where nearly all of them look for portable settings.
pub fn folder_of(os: Os, program_dir: &Path) -> PathBuf {
    let app = if os.is_mac() { enclosing_app(program_dir) } else { None };
    app.as_deref().and_then(Path::parent).unwrap_or(program_dir).to_path_buf()
}

/// Whether `program` only shares its name with the emulator: CEmu, a calculator, is installed as
/// `CEmu.app`, which to a Mac is the same name as `Cemu.app`.
pub(super) fn is_a_namesake(def: &EmulatorDef, program: &Path) -> bool {
    def.id == "cemu"
        && enclosing_app(program)
            .and_then(|app| mac_bundle::read(&app)?.id)
            .is_some_and(|id| !id.eq_ignore_ascii_case("info.cemu.Cemu"))
}

/// The version the app of `program` gives, for the emulator `id`.
pub(super) fn version(id: &str, program: &Path) -> Option<String> {
    let app = mac_bundle::read(&enclosing_app(program)?)?;
    let version = match id {
        // Version 1.4.0 calls itself 1.3, and is right only in the number of the build
        "ryujinx" => app.build,
        // Every version calls itself 1.0
        "mesen" => None,
        _ => app.version,
    }?;
    // "v2.8.2"
    let bare = version.strip_prefix(['v', 'V']).filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    Some(bare.unwrap_or(&version).to_string())
}

/// The app to have macOS open, for an emulator that must not be started directly. Since version
/// 2125 Azahar asks who started it: when it was another program it shows a warning, and the game
/// waits behind it until someone answers.
pub(super) fn app_to_open(os: Os, id: &str, program: &Path) -> Option<PathBuf> {
    (os.is_mac() && id == "azahar").then(|| enclosing_app(program)).flatten()
}

#[cfg(test)]
mod tests {
    use super::super::own_settings::tests::Scratch;
    use super::*;
    use crate::mac_bundle::testing;

    /// An app as the emulators are: its program, and the identifier it gives itself.
    fn app(s: &Scratch, name: &str, program: &str, id: &str) -> PathBuf {
        testing::app(&s.dir("Applications"), name, &[("CFBundleExecutable", program), ("CFBundleIdentifier", id)])
    }

    #[test]
    fn a_mac_app_is_recognised_by_the_program_inside_it() {
        let s = Scratch::new("bundle-names");
        for (name, program, bundle_id, emulator) in [
            ("Dolphin", "Dolphin", "org.dolphin-emu.dolphin", Some("dolphin")),
            // The version is in the name of the app
            ("PCSX2-v2.8.2", "PCSX2", "net.pcsx2.pcsx2", Some("pcsx2")),
            ("RetroArch Nightly", "RetroArch", "com.libretro.dist.RetroArch", Some("retroarch")),
            ("PPSSPPSDL", "PPSSPPSDL", "org.ppsspp.ppsspp", Some("ppsspp")),
            ("Azahar", "azahar", "org.azahar-emu.azahar", Some("azahar")),
            ("shadPS4QtLauncher", "shadPS4QtLauncher", "com.shadps4-emu.shadps4-qtlauncher", Some("shadps4")),
            ("Cemu", "Cemu", "info.cemu.Cemu", Some("cemu")),
            // The calculator Homebrew calls `cemu`
            ("CEmu calculator", "CEmu", "com.yourcompany.CEmu", None),
            ("Safari", "Safari", "com.apple.Safari", None),
            // An app is not an emulator for being called as one
            ("Eden", "Garden", "com.example.garden", None),
        ] {
            let app = app(&s, name, program, bundle_id);
            let program = app.join("Contents/MacOS").join(program);
            assert_eq!(identify_on(Os::MacOs, &app).map(|def| def.id), emulator, "{name}");
            assert_eq!(identify_on(Os::MacOs, &program).map(|def| def.id), emulator, "{name}");
            assert_eq!(emulator_in(&app), emulator.map(|_| program.clone()), "{name}");
            assert_eq!(identify_on(Os::Windows, &program).map(|def| def.id), None, "{name}: a Mac's name means nothing on Windows");
        }
    }

    #[test]
    fn an_app_that_does_not_name_its_program_is_still_eden() {
        let s = Scratch::new("bundle-eden");
        let eden = testing::app(
            &s.dir("Applications"),
            "eden",
            &[("CFBundleIdentifier", "com.yuzu-emu.yuzu"), ("CFBundleShortVersionString", "")],
        );
        testing::program(&eden.join("Contents/MacOS/eden"));
        s.file("Applications/eden.app/Contents/MacOS/LICENSE.txt", "x");
        let program = eden.join("Contents/MacOS/eden");
        assert_eq!(program_in(&eden), Some(program.clone()));
        assert_eq!(identify_on(Os::MacOs, &eden).map(|def| def.id), Some("eden"), "not yuzu, whose identifier it carries");
        assert_eq!(version("eden", &program), None);

        // Nothing in it is called as an emulator: there is no program to guess
        let hollow = testing::app(&s.dir("Applications"), "Hollow", &[]);
        s.file("Applications/Hollow.app/Contents/MacOS/something", "x");
        assert_eq!(program_in(&hollow), None);
        assert_eq!(identify_on(Os::MacOs, &hollow).map(|def| def.id), None);
        // The name alone is not a program
        s.dir("Applications/Empty.app/Contents/MacOS/dolphin");
        assert_eq!(program_in(&s.root.join("Applications/Empty.app")), None);
    }

    #[test]
    fn the_folder_of_an_emulator_is_the_one_that_holds_its_app() {
        let inside = Path::new("/Applications/Emu/Dolphin.app/Contents/MacOS");
        assert_eq!(folder_of(Os::MacOs, inside), Path::new("/Applications/Emu"));
        assert_eq!(folder_of(Os::MacOs, Path::new("/Applications/shadPS4")), Path::new("/Applications/shadPS4"), "a program of its own");
        assert_eq!(folder_of(Os::Windows, inside), inside, "only a Mac has apps");
    }

    #[test]
    fn the_version_is_the_one_people_know() {
        let s = Scratch::new("bundle-version");
        for (id, short, build, expected) in [
            ("dolphin", "2612", "2612.0", Some("2612")),
            ("pcsx2", "v2.8.2", "v2.8.2", Some("2.8.2")),
            ("flycast", "v2.7", "44e4c7b50", Some("2.7")),
            ("ryujinx", "1.3", "1.4.0", Some("1.4.0")),
            ("mesen", "1.0", "1.0.0", None),
            ("eden", "", "", None),
            ("citra", "vanilla", "", Some("vanilla")),
        ] {
            let app = testing::app(
                &s.dir("Applications"),
                id,
                &[("CFBundleExecutable", id), ("CFBundleShortVersionString", short), ("CFBundleVersion", build)],
            );
            assert_eq!(version(id, &app.join("Contents/MacOS").join(id)).as_deref(), expected, "{id}");
        }
        assert_eq!(version("shadps4", &s.file("Applications/shadps4", "x")), None, "a program of its own carries none");
    }

    #[test]
    fn what_was_picked_becomes_the_program_to_start() {
        let s = Scratch::new("bundle-picked");
        let dolphin = app(&s, "Dolphin", "Dolphin", "org.dolphin-emu.dolphin");
        let program = dolphin.join("Contents/MacOS/Dolphin");
        assert_eq!(program_to_start(Os::MacOs, &dolphin), program);
        assert_eq!(program_to_start(Os::MacOs, &program), program);
        // What is not there stays as it was written
        let gone = s.root.join("Applications/Gone.app");
        assert_eq!(program_to_start(Os::MacOs, &gone), gone);
        assert_eq!(program_to_start(Os::Windows, &dolphin), dolphin);
    }

    /// The list of running programs gives real paths: the one kept must be the same, letter by
    /// letter.
    #[cfg(target_os = "macos")]
    #[test]
    fn links_and_letter_case_lead_to_the_path_on_the_disk() {
        let s = Scratch::new("bundle-links");
        let dolphin = app(&s, "Dolphin", "Dolphin", "org.dolphin-emu.dolphin");
        let program = dolphin.join("Contents/MacOS/Dolphin");
        let link = s.root.join("Link.app");
        std::os::unix::fs::symlink(&dolphin, &link).unwrap();
        assert_eq!(program_to_start(Os::MacOs, &link), program);
        let shouted = s.root.join("applications/DOLPHIN.APP");
        // A disk may tell the two apart, as a Mac's does only when it was formatted so
        if shouted.exists() {
            assert_eq!(program_to_start(Os::MacOs, &shouted), program);
            assert_eq!(program_to_start(Os::MacOs, &shouted.join("contents/macos/dolphin")), program);
        }
    }

    #[test]
    fn only_azahar_is_opened_by_macos() {
        let azahar = Path::new("/Applications/Azahar.app/Contents/MacOS/azahar");
        assert_eq!(app_to_open(Os::MacOs, "azahar", azahar), Some("/Applications/Azahar.app".into()));
        assert_eq!(app_to_open(Os::MacOs, "azahar", Path::new("/opt/bin/azahar")), None, "no app to open");
        assert_eq!(app_to_open(Os::MacOs, "dolphin", Path::new("/Applications/Dolphin.app/Contents/MacOS/Dolphin")), None);
        assert_eq!(app_to_open(Os::Windows, "azahar", Path::new("C:/Azahar/azahar.exe")), None);
    }
}
