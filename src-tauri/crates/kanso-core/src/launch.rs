//! What starting a game comes down to: a program, with all it is given, or an address for the
//! client of the game's store.
//!
//! Deciding is kept apart from doing, so that the rules of Windows and those of macOS are tested
//! without starting anything: [`launch_of`] decides, [`Start::run`] starts.

use crate::i18n::T;
use crate::mac_bundle::{self, enclosing_app, is_app_path, is_launchable_on};
use crate::models::{
    is_allowed_profile_env_key, is_from_another_system, is_unc_path_str, sanitize_launch_uri, split_launch_args,
    DetectedGame, GamePlatform, LaunchProfile,
};
use crate::platform::Os;
use crate::scanner::standalone::is_exe_path;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The program of macOS that starts an app as the Finder does.
const OPEN: &str = "/usr/bin/open";
/// How long `open` is waited for. It answers at once, unless macOS has something to check, or to
/// ask the user, about an app it sees for the first time: Kanso does not stand still meanwhile.
const OPEN_LIMIT: Duration = Duration::from_secs(8);

/// A program ready to be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// What the library calls the program: on a Mac it can be an app, which is a folder.
    pub target: PathBuf,
    /// What is really run: the target, the program inside it, or `open`.
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub working_dir: Option<PathBuf>,
    /// `program` is `open`, which hands the app over to macOS and ends.
    opens_app: bool,
}

/// How a game is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Launch {
    Program(Start),
    /// An address of the store's client, and the program to start when nobody takes it.
    Address { uri: String, otherwise: Option<Start> },
}

/// Splits the id Riot's games are known by into the two words its client is given.
fn parse_riot_product_and_patchline(app_id: Option<&str>) -> Option<(&str, &str)> {
    let raw = app_id?.trim();
    let (product, patchline) = raw.split_once(':')?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.len() <= 64
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    if valid(product) && valid(patchline) {
        Some((product, patchline))
    } else {
        None
    }
}

fn filled(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|text| !text.is_empty())
}

/// How `game` is started on `os`, with `profile` when one is chosen. `riot_client` finds the
/// client of Riot's games, the only thing asked of the system.
///
/// A library travels between a PC and a Mac: what a profile says for the other system (its
/// program, its folder) is passed over here, and must not keep a store's game from starting.
pub fn launch_of(
    os: Os,
    game: &DetectedGame,
    profile: Option<&LaunchProfile>,
    riot_client: impl FnOnce() -> Option<PathBuf>,
) -> Result<Launch, String> {
    let profile_exe = profile.and_then(|p| filled(p.executable_path.as_deref()));
    if let Some(elsewhere) = profile_exe.filter(|exe| is_from_another_system(os, exe)) {
        return launch_of(os, game, None, riot_client).map_err(|_| format!("{}: {elsewhere}", T::ExeNotFound.s()));
    }
    let working_dir = profile
        .and_then(|p| filled(p.working_dir.as_deref()))
        .filter(|dir| !is_from_another_system(os, dir));
    let env = profile.map(|p| &p.env).filter(|env| !env.is_empty());
    let args = profile
        .and_then(|p| p.args.as_deref())
        .or(game.launch_args.as_deref())
        .map(split_launch_args)
        .unwrap_or_default();
    let start = |path: &str| Start::of(os, path, &args, env, working_dir);

    if let Some(exe) = profile_exe {
        return start(exe).map(Launch::Program);
    }

    if game.platform == GamePlatform::Riot && !game.custom_launch {
        if let Some((product, patchline)) = parse_riot_product_and_patchline(game.platform_app_id.as_deref()) {
            if let Some(client) = riot_client() {
                let mut riot_args =
                    vec![format!("--launch-product={product}"), format!("--launch-patchline={patchline}")];
                riot_args.extend(args.iter().cloned());
                return Start::of(os, &client.to_string_lossy(), &riot_args, env, working_dir).map(Launch::Program);
            }
        }
    }

    let exe = filled(game.executable_path.as_deref());
    let exe_here = exe.filter(|path| !is_unc_path_str(path) && is_launchable_on(os, Path::new(path)));
    let address = filled(game.launch_uri.as_deref());
    let has_overrides = env.is_some() || working_dir.is_some() || profile.is_some_and(|p| filled(p.args.as_deref()).is_some());

    // Honor a custom program chosen by the user, active launch profile overrides, custom launch
    // arguments when an executable is known, and direct-executable stores (`Xbox`, `BattleNet`,
    // `Amazon`, `Rockstar`, `HoYoPlay`).
    let prefer_exe = has_overrides
        || game.custom_launch
        || !args.is_empty()
        || matches!(
            game.platform,
            GamePlatform::Xbox
                | GamePlatform::BattleNet
                | GamePlatform::Amazon
                | GamePlatform::Rockstar
                | GamePlatform::HoYoPlay
        );
    if prefer_exe {
        if let Some(path) = exe_here {
            return start(path).map(Launch::Program);
        }
        // On a Mac the stores rarely say which program a game is: what a profile adds cannot be
        // given to it then, and the store starts the game without
        let store_can = address.is_some()
            && (exe.is_some_and(|path| is_from_another_system(os, path)) || (os.is_mac() && !game.custom_launch));
        if (game.custom_launch || has_overrides) && !store_can {
            return Err(match exe {
                Some(path) => format!("{}: {path}", why_not_launchable(os, Path::new(path)).s()),
                None => format!("{}: {}", T::ExeNotFound.s(), game.title),
            });
        }
    }

    // Prefer protocol URI when available (Steam `steam://rungameid/{appid}`, Epic launcher URI)
    if let Some(raw_uri) = address {
        return match (sanitize_launch_uri(&game.platform, Some(raw_uri)), exe_here) {
            (Some(uri), exe) => Ok(Launch::Address { uri, otherwise: exe.and_then(|path| start(path).ok()) }),
            (None, Some(path)) => start(path).map(Launch::Program),
            (None, None) => Err(no_target(game)),
        };
    }
    exe.map_or_else(|| Err(no_target(game)), |path| start(path).map(Launch::Program))
}

fn no_target(game: &DetectedGame) -> String {
    format!("{} \"{}\".", T::NoLaunchTarget.s(), game.title)
}

impl Start {
    /// How the program at `path` is started on `os`. The variables are those of a launch profile:
    /// the ones a profile may not set are left out.
    ///
    /// A Mac app is started by macOS (`open`), which makes the game answer for itself when it asks
    /// for the microphone or for a folder. `open` cannot choose the folder an app starts in: when a
    /// profile asks for one, the program inside the app is run directly.
    pub fn of(
        os: Os,
        path: &str,
        args: &[String],
        env: Option<&BTreeMap<String, String>>,
        working_dir: Option<&str>,
    ) -> Result<Self, String> {
        let target = PathBuf::from(path);
        if is_unc_path_str(path) || !is_launchable_on(os, &target) {
            return Err(format!("{}: {path}", why_not_launchable(os, &target).s()));
        }
        let working_dir = filled(working_dir);
        if let Some(raw_dir) = working_dir {
            if is_unc_path_str(raw_dir) || !Path::new(raw_dir).is_dir() {
                return Err(format!("{} \"{raw_dir}\"", T::LaunchFailed.s()));
            }
        }
        let working_dir = working_dir.map(PathBuf::from);
        let args = args.to_vec();
        // Set on `open` itself they reach the app too, and macOS takes away the dangerous ones on
        // the way, which it does not do with those of `open --env`
        let env = env
            .into_iter()
            .flatten()
            .filter(|(key, _)| is_allowed_profile_env_key(key))
            .map(|(key, value)| (key.trim().to_string(), value.clone()))
            .collect();

        let is_app = os.is_mac() && is_app_path(&target);
        let inside = is_app.then(|| mac_bundle::read(&target)?.executable).flatten();
        Ok(match (inside, working_dir) {
            (Some(program), Some(dir)) => {
                Self { target, program, args, env, working_dir: Some(dir), opens_app: false }
            }
            (Some(_), None) => {
                let mut open_args = vec!["-a".to_string(), path.to_string()];
                if !args.is_empty() {
                    open_args.push("--args".to_string());
                    open_args.extend(args);
                }
                Self { target, program: OPEN.into(), args: open_args, env, working_dir: None, opens_app: true }
            }
            (None, dir) => {
                let beside = || target.parent().filter(|dir| !dir.as_os_str().is_empty()).map(Path::to_path_buf);
                let working_dir = dir.or_else(beside);
                Self { program: target.clone(), target, args, env, working_dir, opens_app: false }
            }
        })
    }

    /// Opens an app of this Mac by its identifier, wherever it is.
    pub fn of_app(id: &str) -> Self {
        Self {
            target: id.into(),
            program: OPEN.into(),
            args: vec!["-b".to_string(), id.to_string()],
            env: BTreeMap::new(),
            working_dir: None,
            opens_app: true,
        }
    }

    /// Starts the program and leaves it on its own.
    pub fn run(&self) -> Result<(), String> {
        let mut command = Command::new(&self.program);
        command.args(&self.args).envs(&self.env);
        if let Some(dir) = &self.working_dir {
            command.current_dir(dir);
        }
        let failed = |why: &dyn std::fmt::Display| format!("{} {}: {why}", T::LaunchFailed.s(), self.target.display());
        if self.opens_app {
            return wait_for_open(command).map_err(|why| failed(&why));
        }
        match command.spawn() {
            Ok(child) => {
                leave_running(child);
                Ok(())
            }
            // A program that requires administrator rights fails here with error 740
            // (`ERROR_ELEVATION_REQUIRED`): only the Windows shell can ask the user for them. The
            // shell gets a full path only (it would look a relative one up its own way), and it
            // cannot hand a profile's environment to the program: a launch that sets one keeps
            // the error.
            #[cfg(target_os = "windows")]
            Err(e) if e.raw_os_error() == Some(740) && self.program.is_absolute() && self.env.is_empty() => {
                crate::models::shell_open_executable(&self.program, &self.args, self.working_dir.as_deref())
                    .map_err(|code| failed(&format!("{e} (code {code})")))
            }
            #[cfg(target_os = "macos")]
            Err(e) if e.raw_os_error() == Some(libc::EBADARCH) => {
                Err(format!("{} \"{}\": {}", T::LaunchFailed.s(), self.target.display(), T::NeedsRosetta.s()))
            }
            Err(e) => Err(failed(&e)),
        }
    }
}

/// What to say of a program that cannot be started.
pub(crate) fn why_not_launchable(os: Os, path: &Path) -> T {
    match os {
        Os::MacOs if path.exists() && is_exe_path(path) => T::MadeForWindows,
        Os::MacOs if path.exists() => T::NotAnExecutable,
        Os::Windows | Os::MacOs | Os::Other => T::ExeNotFound,
    }
}

/// Lets go of a program that was started. On Unix one that ends stays in the system's list until
/// whoever started it asks how it ended: a thread waits to do so.
pub fn leave_running(child: Child) {
    #[cfg(unix)]
    {
        let mut child = child;
        let waiting = std::thread::Builder::new().name("kanso-started".to_string()).spawn(move || child.wait());
        if let Err(err) = waiting {
            eprintln!("Kanso: a program that was started will not be waited for: {err}");
        }
    }
    #[cfg(not(unix))]
    drop(child);
}

/// Runs `open` and gives back what it says when it could not start the app.
fn wait_for_open(mut command: Command) -> Result<(), String> {
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (tell, told) = mpsc::channel();
    std::thread::Builder::new()
        .name("kanso-open".to_string())
        .spawn(move || tell.send(child.wait_with_output()))
        .map_err(|e| e.to_string())?;
    match told.recv_timeout(OPEN_LIMIT) {
        Ok(Ok(output)) if output.status.success() => Ok(()),
        Ok(Ok(output)) => {
            let said = String::from_utf8_lossy(&output.stderr);
            let said: String = said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect();
            Err(if said.is_empty() { output.status.to_string() } else { said })
        }
        Ok(Err(e)) => Err(e.to_string()),
        // Still asking the user, or checking the app
        Err(_) => Ok(()),
    }
}

/// The client an address is for, by the name people know it by; the scheme of one Kanso does not
/// know.
fn client_of(address: &str) -> &str {
    let scheme = address.split(':').next().unwrap_or_default();
    match scheme.to_ascii_lowercase().as_str() {
        "steam" => "Steam",
        "com.epicgames.launcher" => "Epic Games Launcher",
        "goggalaxy" => "GOG Galaxy",
        "origin" | "origin2" | "link2ea" => "EA app",
        "uplay" => "Ubisoft Connect",
        "msxbox" => "Xbox",
        "ms-windows-store" => "Microsoft Store",
        "battlenet" => "Battle.net",
        "itch" => "itch",
        "heroic" => "Heroic Games Launcher",
        "amazon-games" => "Amazon Games",
        _ => scheme,
    }
}

/// What to say when nobody here answers to `address`.
pub fn missing_client(address: &str) -> String {
    T::ClientMissing.s().replace("{client}", client_of(address))
}

/// An app that must have been opened once before anybody answers to `scheme`: on a Mac the EA app
/// puts itself down for its addresses the first time it runs, not when it is installed.
pub fn client_to_open_first(scheme: &str) -> Option<Start> {
    matches!(scheme.to_ascii_lowercase().as_str(), "origin" | "origin2" | "link2ea")
        .then(|| Start::of_app("com.ea.mac.eaapp"))
}

/// What to show in the file manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// What this folder holds.
    Folder(PathBuf),
    /// This item, selected in the folder it is in. A Mac app is shown so: it is a folder, but
    /// opening it would start the game.
    Item(PathBuf),
}

/// Where a game is: the folder of its executable (or of its game file), else its install folder.
/// `None` when it is no longer on disk.
pub fn place_of(os: Os, game: &DetectedGame) -> Option<Shown> {
    let app_at = |path: &str| {
        let app = os.is_mac().then(|| enclosing_app(Path::new(path))).flatten()?;
        app.is_dir().then_some(Shown::Item(app))
    };
    let executable = game.executable_path.as_deref().map(|path| {
        // A RetroArch game can be a file inside an archive: "archive.zip#game.sfc"
        if game.platform == GamePlatform::Emulator && !Path::new(path).exists() {
            path.rsplit_once('#').map_or(path, |(archive, _)| archive)
        } else {
            path
        }
    });
    let install_dir = filled(Some(&game.install_dir)).map(|_| game.install_dir.as_str());
    let folder = |path: &Path| path.is_dir().then(|| Shown::Folder(path.to_path_buf()));
    executable
        .and_then(|path| app_at(path).or_else(|| Path::new(path).parent().and_then(folder)))
        .or_else(|| install_dir.and_then(|path| app_at(path).or_else(|| folder(Path::new(path)))))
}

/// How the user is taken to where a game is uninstalled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uninstall {
    /// An address of the store's client.
    Address(String),
    /// The game itself, to be put in the Trash by hand.
    Show(Shown),
}

/// How `game` is uninstalled on `os`; `is_handled` tells whether some app answers to the
/// addresses of a scheme.
pub fn uninstall_of(os: Os, game: &DetectedGame, is_handled: impl Fn(&str) -> bool) -> Result<Uninstall, String> {
    let uri = game.uninstall_uri_on(os).ok_or_else(|| T::NoUninstallTarget.s().to_string())?;
    if os.is_mac() && game.platform == GamePlatform::Gog && !is_handled("goggalaxy") {
        // GOG's games are bought and installed without Galaxy too, and are apps like any other
        if let Some(place) = place_of(os, game) {
            return Ok(Uninstall::Show(place));
        }
    }
    let launcher = os.is_mac().then(|| mac_bundle::read(Path::new("/Applications/Epic Games Launcher.app"))).flatten();
    Ok(Uninstall::Address(epic_uninstall_address(game, launcher.and_then(|app| app.id).as_deref()).unwrap_or(uri)))
}

/// The address that has Epic's launcher ask whether to uninstall this very game. Only the one
/// rewritten for the Mac, which has an identifier of its own, takes the request.
fn epic_uninstall_address(game: &DetectedGame, launcher_id: Option<&str>) -> Option<String> {
    launcher_id
        .filter(|id| id.eq_ignore_ascii_case("com.epicgames.eglv2"))
        .and_then(|_| game.epic_address("uninstall"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mac_bundle::testing;
    use tempfile::{tempdir, TempDir};

    fn game(platform: GamePlatform, exe: Option<&str>, uri: Option<&str>) -> DetectedGame {
        DetectedGame::new_detected(
            "x:1".to_string(),
            "Hades".to_string(),
            "Hades".to_string(),
            platform,
            Some("1207664643".to_string()),
            String::new(),
            exe.map(str::to_string),
            uri.map(str::to_string),
        )
    }

    /// A Mac app and a program of Windows, both on disk.
    fn programs() -> (TempDir, String, String) {
        let folder = tempdir().unwrap();
        let app = testing::app(folder.path(), "Hades", &[("CFBundleExecutable", "Hades")]);
        let exe = folder.path().join("Hades.exe");
        testing::program(&exe);
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let (app, exe) = (text(&app), text(&exe));
        (folder, app, exe)
    }

    fn launch(os: Os, game: &DetectedGame, profile: Option<&LaunchProfile>) -> Result<Launch, String> {
        launch_of(os, game, profile, || None)
    }

    fn program(launch: Result<Launch, String>) -> Start {
        match launch {
            Ok(Launch::Program(start)) => start,
            other => panic!("not a program: {other:?}"),
        }
    }

    fn address(launch: Result<Launch, String>) -> String {
        match launch {
            Ok(Launch::Address { uri, .. }) => uri,
            other => panic!("not an address: {other:?}"),
        }
    }

    const STEAM: &str = "steam://rungameid/1145360";

    #[test]
    fn a_mac_app_is_handed_to_macos_with_what_its_profile_asks() {
        let (_folder, app, _) = programs();
        let plain = program(launch(Os::MacOs, &game(GamePlatform::Standalone, Some(&app), None), None));
        assert_eq!(plain.program, Path::new("/usr/bin/open"));
        assert_eq!(plain.args, ["-a", app.as_str()]);
        assert!(plain.env.is_empty() && plain.working_dir.is_none());

        let profile = LaunchProfile {
            args: Some("--windowed \"--save dir\"".into()),
            env: BTreeMap::from([
                (" MTL_HUD_ENABLED ".to_string(), "1".to_string()),
                ("DYLD_INSERT_LIBRARIES".to_string(), "/tmp/x.dylib".to_string()),
            ]),
            ..Default::default()
        };
        let dressed = program(launch(Os::MacOs, &game(GamePlatform::Standalone, Some(&app), None), Some(&profile)));
        assert_eq!(dressed.args, ["-a", app.as_str(), "--args", "--windowed", "--save dir"]);
        assert_eq!(dressed.env, BTreeMap::from([("MTL_HUD_ENABLED".to_string(), "1".to_string())]));
    }

    #[test]
    fn a_mac_app_that_must_start_in_a_folder_is_run_from_inside() {
        let (folder, app, _) = programs();
        let dir = folder.path().to_string_lossy().into_owned();
        let profile = LaunchProfile { working_dir: Some(dir), args: Some("-x".into()), ..Default::default() };
        let start = program(launch(Os::MacOs, &game(GamePlatform::Standalone, Some(&app), None), Some(&profile)));
        assert_eq!(start.program, Path::new(&app).join("Contents/MacOS/Hades"));
        assert_eq!(start.args, ["-x"]);
        assert_eq!(start.working_dir.as_deref(), Some(folder.path()));

        // A folder that is not there stops the launch, on every system
        let gone = folder.path().join("gone").to_string_lossy().into_owned();
        assert!(Start::of(Os::MacOs, &app, &[], None, Some(&gone)).unwrap_err().contains(&gone));
    }

    #[test]
    fn a_program_of_windows_starts_on_windows_and_is_refused_on_a_mac() {
        let (folder, app, exe) = programs();
        let start = Start::of(Os::Windows, &exe, &["-x".to_string()], None, None).unwrap();
        assert_eq!((start.program.as_path(), start.args.as_slice()), (Path::new(&exe), &["-x".to_string()][..]));
        assert_eq!(start.working_dir.as_deref(), Some(folder.path()), "beside the program");

        assert_eq!(Start::of(Os::MacOs, &exe, &[], None, None), Err(format!("{}: {exe}", T::MadeForWindows.s())));
        for (os, path) in [(Os::Windows, app.as_str()), (Os::Windows, r"\\nas\x.exe"), (Os::MacOs, "//nas/x.app")] {
            assert_eq!(Start::of(os, path, &[], None, None), Err(format!("{}: {path}", T::ExeNotFound.s())));
        }
    }

    #[test]
    fn a_profile_made_on_a_pc_does_not_keep_a_stores_game_from_starting_on_a_mac() {
        let (_folder, app, _) = programs();
        let from_a_pc = LaunchProfile {
            executable_path: Some(r"C:\Games\Hades\HadesMods.exe".into()),
            working_dir: Some(r"C:\Games\Hades".into()),
            args: Some("-mods".into()),
            ..Default::default()
        };
        let steam = game(GamePlatform::Steam, None, Some(STEAM));
        assert_eq!(address(launch(Os::MacOs, &steam, Some(&from_a_pc))), STEAM);
        // Its arguments were for the program that is not here
        let local = program(launch(Os::MacOs, &game(GamePlatform::Standalone, Some(&app), None), Some(&from_a_pc)));
        assert_eq!(local.args, ["-a", app.as_str()]);
        // With nothing else to start, the user is told what is missing
        let nothing = launch(Os::MacOs, &game(GamePlatform::Standalone, None, None), Some(&from_a_pc)).unwrap_err();
        assert!(nothing.contains("HadesMods.exe"), "{nothing}");
        // The other way round
        let from_a_mac = LaunchProfile { executable_path: Some("/Kanso tests/Hades.app".into()), ..Default::default() };
        assert_eq!(address(launch(Os::Windows, &steam, Some(&from_a_mac))), STEAM);
        // On its own system a program that is gone is still an error
        assert!(launch(Os::Windows, &steam, Some(&from_a_pc)).unwrap_err().starts_with(T::ExeNotFound.s()));
        assert!(launch(Os::MacOs, &steam, Some(&from_a_mac)).unwrap_err().starts_with(T::ExeNotFound.s()));
    }

    #[test]
    fn what_a_profile_adds_waits_for_a_known_program_on_windows_and_is_left_out_on_a_mac() {
        let profile = LaunchProfile { args: Some("-novid".into()), ..Default::default() };
        let steam = game(GamePlatform::Steam, None, Some(STEAM));
        assert_eq!(address(launch(Os::MacOs, &steam, Some(&profile))), STEAM);
        assert_eq!(launch(Os::Windows, &steam, Some(&profile)), Err(format!("{}: Hades", T::ExeNotFound.s())));

        // The program the user chose is another matter: another one must not start in its place
        let mut chosen = game(GamePlatform::Steam, Some("/Kanso tests/Mine.app"), Some(STEAM));
        chosen.custom_launch = true;
        assert!(launch(Os::MacOs, &chosen, None).unwrap_err().contains("Mine.app"));
        chosen.executable_path = Some(r"C:\Games\Mine.exe".into());
        assert_eq!(address(launch(Os::MacOs, &chosen, None)), STEAM);
        assert!(launch(Os::Windows, &chosen, None).is_err());
    }

    #[test]
    fn a_store_starts_its_games_and_the_program_is_kept_for_when_it_cannot() {
        let (_folder, app, exe) = programs();
        for (os, path) in [(Os::MacOs, &app), (Os::Windows, &exe)] {
            let steam = game(GamePlatform::Steam, Some(path), Some(STEAM));
            let Ok(Launch::Address { uri, otherwise }) = launch(os, &steam, None) else { panic!("{os:?}") };
            assert_eq!(uri, STEAM);
            assert_eq!(otherwise.unwrap().target, Path::new(path));
            // Arguments, and the stores that start no game by address, go to the program
            let mut with_args = steam.clone();
            with_args.launch_args = Some("-novid".into());
            assert_eq!(program(launch(os, &with_args, None)).target, Path::new(path));
            let battlenet = game(GamePlatform::BattleNet, Some(path), Some("battlenet://WTCG"));
            assert_eq!(program(launch(os, &battlenet, None)).target, Path::new(path));
            // An address that is not the store's is never opened
            let odd = game(GamePlatform::Steam, None, Some("https://example.org"));
            assert_eq!(launch(os, &odd, None), Err(no_target(&odd)));
        }
    }

    #[test]
    fn riots_games_are_asked_of_riots_client() {
        let (_folder, app, exe) = programs();
        let mut valorant = game(GamePlatform::Riot, None, None);
        valorant.platform_app_id = Some("valorant:live".into());
        let words = ["--launch-product=valorant", "--launch-patchline=live"];
        let on_a_pc = program(launch_of(Os::Windows, &valorant, None, || Some(PathBuf::from(&exe))));
        assert_eq!((on_a_pc.program.as_path(), on_a_pc.args), (Path::new(&exe), words.map(String::from).to_vec()));
        let on_a_mac = program(launch_of(Os::MacOs, &valorant, None, || Some(PathBuf::from(&app))));
        assert_eq!(on_a_mac.args, ["-a", app.as_str(), "--args", words[0], words[1]]);
        assert_eq!(launch(Os::MacOs, &valorant, None), Err(no_target(&valorant)), "no client, nothing to start");
    }

    #[test]
    fn a_missing_client_is_named() {
        for (address, name) in [
            (STEAM, "Steam"),
            ("com.epicgames.launcher://apps/x", "Epic Games Launcher"),
            ("goggalaxy://openGameView/1", "GOG Galaxy"),
            ("origin2://library/open", "EA app"),
            ("battlenet://WTCG", "Battle.net"),
            ("heroic://launch/x", "Heroic Games Launcher"),
        ] {
            let said = missing_client(address);
            assert!(said.contains(name) && !said.contains('{'), "{said}");
        }
    }

    #[test]
    fn a_mac_shows_an_app_beside_the_others_and_never_opens_it() {
        let (folder, app, exe) = programs();
        let on_a_mac = place_of(Os::MacOs, &game(GamePlatform::Standalone, Some(&app), None));
        assert_eq!(on_a_mac, Some(Shown::Item(PathBuf::from(&app))));
        // The store says only where the app is
        let mut placed = game(GamePlatform::Epic, None, None);
        placed.install_dir = app.clone();
        assert_eq!(place_of(Os::MacOs, &placed), Some(Shown::Item(PathBuf::from(&app))));
        let on_a_pc = place_of(Os::Windows, &game(GamePlatform::Standalone, Some(&exe), None));
        assert_eq!(on_a_pc, Some(Shown::Folder(folder.path().to_path_buf())));
        assert_eq!(place_of(Os::MacOs, &game(GamePlatform::Steam, None, None)), None);

        // A game file inside an archive is where the archive is
        let archive = folder.path().join("games.zip");
        std::fs::write(&archive, b"zip").unwrap();
        let rom = format!("{}#zelda.sfc", archive.display());
        for os in [Os::Windows, Os::MacOs] {
            let place = place_of(os, &game(GamePlatform::Emulator, Some(&rom), None));
            assert_eq!(place, Some(Shown::Folder(folder.path().to_path_buf())), "{os:?}");
        }
    }

    #[test]
    fn a_gog_game_without_galaxy_is_shown_to_be_thrown_away_on_a_mac() {
        let (_folder, app, _) = programs();
        let witcher = game(GamePlatform::Gog, Some(&app), None);
        let galaxy = Uninstall::Address("goggalaxy://openGameView/1207664643".into());
        assert_eq!(uninstall_of(Os::MacOs, &witcher, |_| false), Ok(Uninstall::Show(Shown::Item(app.into()))));
        assert_eq!(uninstall_of(Os::MacOs, &witcher, |_| true).as_ref(), Ok(&galaxy));
        assert_eq!(uninstall_of(Os::Windows, &witcher, |_| false).as_ref(), Ok(&galaxy));
        let loose = game(GamePlatform::Standalone, None, None);
        assert_eq!(uninstall_of(Os::MacOs, &loose, |_| true), Err(T::NoUninstallTarget.s().to_string()));
    }

    #[test]
    fn only_epics_new_launcher_is_asked_to_uninstall_a_game_by_its_name() {
        let uri = "com.epicgames.launcher://apps/ns%3Aitem%3AAlba?action=launch&silent=true";
        let alba = game(GamePlatform::Epic, None, Some(uri));
        assert_eq!(
            epic_uninstall_address(&alba, Some("com.epicgames.eglv2")).as_deref(),
            Some("com.epicgames.launcher://apps/ns%3Aitem%3AAlba?action=uninstall")
        );
        assert_eq!(epic_uninstall_address(&alba, Some("com.epicgames.EpicGamesLauncher")), None);
        assert_eq!(epic_uninstall_address(&alba, None), None);
    }

    /// Waits for what a started program writes.
    #[cfg(target_os = "macos")]
    fn wait_for(path: &Path) -> String {
        for _ in 0..100 {
            match std::fs::read_to_string(path) {
                Ok(text) if text.ends_with("end\n") => return text,
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        panic!("nothing was written to {}", path.display());
    }

    /// An app without windows nor icon in the Dock, that writes what it was given.
    #[cfg(target_os = "macos")]
    fn telling_app(folder: &Path) -> (PathBuf, PathBuf) {
        let info = [
            ("CFBundleExecutable", "Teller"),
            ("CFBundleIdentifier", "test.kanso.teller"),
            ("LSBackgroundOnly", "true"),
        ];
        let app = testing::app(folder, "Teller", &info);
        let told = folder.join("told.txt");
        let script = format!("#!/bin/sh\n{{ echo \"$PWD\"; echo \"$KANSO_TEST\"; echo \"$*\"; echo end; }} > '{}'\n", told.display());
        std::fs::write(app.join("Contents/MacOS/Teller"), script).unwrap();
        (app, told)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_program_run_from_inside_its_app_gets_its_folder_its_words_and_its_variables() {
        let folder = tempdir().unwrap();
        let root = std::fs::canonicalize(folder.path()).unwrap();
        let (app, told) = telling_app(&root);
        let env = BTreeMap::from([("KANSO_TEST".to_string(), "yes".to_string())]);
        let dir = root.to_string_lossy();
        Start::of(Os::MacOs, &app.to_string_lossy(), &["a b".into(), "c".into()], Some(&env), Some(&dir))
            .and_then(|start| start.run())
            .unwrap();
        assert_eq!(wait_for(&told), format!("{dir}\nyes\na b c\nend\n"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_open_refuses_is_reported() {
        let missing = Start {
            args: vec!["-a".into(), "/Kanso tests/Nothing.app".into()],
            ..Start::of_app("test.kanso.nothing")
        };
        for start in [missing, Start::of_app("test.kanso.nothing")] {
            let why = start.run().unwrap_err();
            assert!(why.starts_with(T::LaunchFailed.s()) && why.len() > T::LaunchFailed.s().len() + 30, "{why}");
        }
    }

    /// Has macOS open an app, which it then remembers for a while: not for every run of the tests.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "opens an app (without windows): run it by hand on a Mac"]
    fn an_app_opened_by_macos_gets_its_words_and_its_variables() {
        let folder = tempdir().unwrap();
        let (app, told) = telling_app(folder.path());
        let env = BTreeMap::from([("KANSO_TEST".to_string(), "yes".to_string())]);
        let start = Start::of(Os::MacOs, &app.to_string_lossy(), &["a b".into(), "c".into()], Some(&env), None).unwrap();
        start.run().unwrap();
        assert_eq!(wait_for(&told), "/\nyes\na b c\nend\n");
    }
}
