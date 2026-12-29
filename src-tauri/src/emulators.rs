//! The emulators of this PC, for the interface: listing them, recognising an executable,
//! starting one, and starting a game with its emulator.

use crate::{load_config, resolve_app_data_dir, AppState};
use kanso_core::emulators::own_settings::Places;
use kanso_core::emulators::{self, bundle, Emulator, EmulatorIdentity, EmulatorInfo, LaunchCommand};
use kanso_core::mac_bundle::enclosing_app;
use kanso_core::playtime::path_key;
use kanso_core::{
    find_emulators, is_allowed_profile_env_key, is_unc_path_str, now_timestamp_ms, DetectedGame,
    LaunchProfile, Os, T,
};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};

/// The emulators the last scan found (`None` until the first scan or check of this run).
pub(crate) type SharedEmulators = Arc<Mutex<Option<Vec<Emulator>>>>;

/// Emulated games started from Kanso: executable of the emulator -> run state. The play
/// time tracker credits the game for as long as that emulator keeps running.
#[derive(Debug, Clone)]
pub(crate) struct EmulatedRun {
    pub(crate) game_id: String,
    pub(crate) started_at: u64,
    pub(crate) seen_running: bool,
    pub(crate) missed_polls: u8,
}

pub(crate) type EmulatedSessions = Arc<Mutex<HashMap<String, EmulatedRun>>>;

/// Where the emulators found by the scans are remembered: a list of paths in Kanso's own
/// data folder.
pub(crate) fn remembered_file(app: &AppHandle) -> Option<PathBuf> {
    resolve_app_data_dir(app).ok().map(|dir| dir.join("emulators.json"))
}

/// What the last scan found, or, before any scan, what can be told without one.
fn known_emulators(app: &AppHandle, state: &AppState) -> Vec<Emulator> {
    if let Some(cached) = state.emulators.lock().ok().and_then(|slot| slot.clone()) {
        return cached;
    }
    let found = find_emulators(&load_config(app), remembered_file(app).as_deref());
    if let Ok(mut slot) = state.emulators.lock() {
        if slot.is_none() {
            *slot = Some(found.clone());
        }
    }
    found
}

#[tauri::command]
pub(crate) async fn list_emulators(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<EmulatorInfo>, String> {
    if let Some(cached) = state.emulators.lock().ok().and_then(|slot| slot.clone()) {
        return Ok(cached.iter().map(Emulator::info).collect());
    }
    let shared = Arc::clone(&state.emulators);
    let config = load_config(&app);
    let file = remembered_file(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let found = find_emulators(&config, file.as_deref());
        if let Ok(mut slot) = shared.lock() {
            if slot.is_none() {
                *slot = Some(found.clone());
            }
        }
        found.iter().map(Emulator::info).collect::<Vec<EmulatorInfo>>()
    })
    .await
    .map_err(|e| format!("{}: {e}", T::OperationFailed.s()))
}

/// What Kanso knows the executable as; `null` for a program it does not know. On a Mac an app
/// can be asked about too, and the answer names the program inside it.
#[tauri::command]
pub(crate) fn identify_emulator(exe_path: String) -> Option<EmulatorIdentity> {
    EmulatorIdentity::of(Path::new(exe_path.trim()))
}

/// How long `open` is waited for before a start is taken as good: it answers in a tenth of a
/// second, unless macOS is checking an app it has never opened.
const OPEN_ANSWER: std::time::Duration = std::time::Duration::from_millis(1500);

/// `bad CPU type in executable`: on a Mac with Apple silicon, a program for Intel without Rosetta.
const BAD_CPU_TYPE: i32 = 86;

/// The process to start for `command`, and whether it is macOS's `open` in place of the emulator.
fn prepare(command: &LaunchCommand, profile: Option<&LaunchProfile>) -> Result<(Command, bool), String> {
    if is_unc_path_str(&command.program.to_string_lossy()) || !command.program.is_file() {
        return Err(format!("{}: {}", T::ExeNotFound.s(), command.program.display()));
    }
    let profile_dir = profile
        .and_then(|p| p.working_dir.as_deref())
        .map(str::trim)
        .filter(|d| !d.is_empty());
    // `open` cannot be told the folder to start in: when the profile names one, the emulator is
    // started directly, whatever it has to say about that
    let app = command.app.as_ref().filter(|_| profile_dir.is_none());
    let mut process = match app {
        Some(app) => {
            let mut open = Command::new("/usr/bin/open");
            // A new copy: one already open would not be told about the game
            open.arg("-n").arg("-a").arg(app);
            if !command.args.is_empty() {
                open.arg("--args");
            }
            open
        }
        None => Command::new(&command.program),
    };
    process.args(&command.args);
    let working_dir = if let Some(raw_dir) = profile_dir {
        let candidate = Path::new(raw_dir);
        if is_unc_path_str(raw_dir) || !candidate.is_dir() {
            return Err(format!("{} \"{}\"", T::LaunchFailed.s(), raw_dir));
        }
        Some(candidate)
    } else if !command.working_dir.as_os_str().is_empty() {
        Some(command.working_dir.as_path())
    } else {
        None
    };
    if let Some(dir) = working_dir {
        process.current_dir(dir);
    }
    if let Some(p) = profile {
        for (key, val) in &p.env {
            if is_allowed_profile_env_key(key) {
                process.env(key.trim(), val);
            }
        }
    }
    Ok((process, app.is_some()))
}

fn spawn(command: &LaunchCommand, profile: Option<&LaunchProfile>) -> Result<(), String> {
    let (mut process, through_open) = prepare(command, profile)?;
    if through_open {
        run_open(process)
    } else {
        process.spawn().map(wait_for)
    }
    .map_err(|e| not_started(Os::HERE, &command.program, &e))
}

/// Why `program` did not start. On a Mac it is named by its app, the name people know.
fn not_started(os: Os, program: &Path, error: &io::Error) -> String {
    let app = if os.is_mac() { enclosing_app(program) } else { None };
    let named = format!("{} \"{}\"", T::LaunchFailed.s(), app.as_deref().unwrap_or(program).display());
    match error.raw_os_error() {
        Some(BAD_CPU_TYPE) if os.is_mac() => format!("{named}: {}", T::NeedsRosetta.s()),
        _ => format!("{named}: {error}"),
    }
}

/// Lets an emulator that was started go its own way. Outside Windows, one that has ended stays in
/// the list of processes until whoever started it asks how it went.
fn wait_for(child: Child) {
    #[cfg(unix)]
    std::thread::spawn(move || {
        let mut child = child;
        let _ = child.wait();
    });
    #[cfg(not(unix))]
    drop(child);
}

/// Runs macOS's `open` and gives back what it complains about, if it does so at once.
fn run_open(mut open: Command) -> io::Result<()> {
    open.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = answer.send(open.output());
    });
    match answered.recv_timeout(OPEN_ANSWER) {
        Ok(Err(e)) => Err(e),
        Ok(Ok(done)) if !done.status.success() => {
            let said = String::from_utf8_lossy(&done.stderr);
            Err(io::Error::other(said.lines().next().unwrap_or_default().trim().to_string()))
        }
        _ => Ok(()),
    }
}

/// Opens the emulator itself, with no game. On a Mac off the main thread, as `launch_game`.
#[cfg_attr(target_os = "macos", tauri::command(async))]
#[cfg_attr(not(target_os = "macos"), tauri::command)]
pub(crate) fn launch_emulator(app: AppHandle, state: State<'_, AppState>, emulator_id: String) -> Result<(), String> {
    let emulator = known_emulators(&app, &state)
        .into_iter()
        .find(|emulator| emulator.id == emulator_id)
        .ok_or_else(|| T::EmulatorNotFound.s().to_string())?;
    spawn(&emulators::start_command(Os::HERE, &emulator.id, &emulator.exe_path, Vec::new()), None)
}

/// Starts an emulated game: its emulator, with the game file as an argument. Which emulator
/// and which file come from the library, not from the webview. Returns the executable started.
pub(crate) fn launch_emulated_game(
    app: &AppHandle,
    state: &AppState,
    game: &DetectedGame,
    profile: Option<&LaunchProfile>,
) -> Result<String, String> {
    let emulator_id = game.platform_app_id.as_deref().unwrap_or_default();
    let emulator = known_emulators(app, state)
        .into_iter()
        .find(|emulator| emulator.id == emulator_id)
        .ok_or_else(|| T::EmulatorNotFound.s().to_string())?;
    let file = game
        .executable_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .ok_or_else(|| format!("{} \"{}\".", T::NoLaunchTarget.s(), game.title))?;
    let disk_path = if Path::new(file).exists() {
        file
    } else if let Some((archive, _)) = file.rsplit_once('#') {
        archive
    } else {
        file
    };
    if !Path::new(disk_path).exists() {
        return Err(format!("{}: {disk_path}", T::ExeNotFound.s()));
    }
    let mut cmd = emulators::launch_command(&emulator, file, &Places::of_this_pc())?;
    if let Some(profile_exe) = profile
        .and_then(|p| p.executable_path.as_deref())
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let override_path = bundle::program_to_start(Os::HERE, Path::new(profile_exe));
        if is_unc_path_str(profile_exe) || !override_path.is_file() {
            return Err(format!("{}: {profile_exe}", T::ExeNotFound.s()));
        }
        let own = emulators::start_command(Os::HERE, &emulator.id, &override_path, Vec::new());
        cmd.program = own.program;
        cmd.app = own.app;
        if !own.working_dir.as_os_str().is_empty() {
            cmd.working_dir = own.working_dir;
        }
    }
    let raw_args = profile
        .and_then(|p| p.args.as_deref())
        .or(game.launch_args.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(raw_args) = raw_args {
        let extra = kanso_core::split_launch_args(raw_args);
        if !extra.is_empty() {
            let rom_pos = cmd
                .args
                .iter()
                .rposition(|arg| arg.contains(file))
                .unwrap_or(cmd.args.len());
            let mut splice_pos = cmd.args[..rom_pos]
                .iter()
                .position(|arg| arg == "--")
                .unwrap_or(rom_pos);
            // Never split a flag that takes the ROM path as its argument (e.g. `-e {rom}`,
            // `-g {rom}`, `-dvd_path {rom}`).
            if splice_pos == rom_pos
                && splice_pos > 0
                && cmd.args[splice_pos - 1].starts_with('-')
                && !cmd.args[splice_pos - 1].contains('=')
            {
                splice_pos -= 1;
            }
            cmd.args.splice(splice_pos..splice_pos, extra);
        }
    }
    spawn(&cmd, profile)?;

    let program = cmd.program.to_string_lossy().to_string();
    if let Ok(mut sessions) = state.emulated_sessions.lock() {
        sessions.insert(
            path_key(&program),
            EmulatedRun {
                game_id: game.id.clone(),
                started_at: now_timestamp_ms(),
                seen_running: false,
                missed_polls: 0,
            },
        );
    }
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(process: &Command) -> Vec<String> {
        std::iter::once(process.get_program())
            .chain(process.get_args())
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    /// A folder of its own for a test, with a program in it.
    fn program(name: &str) -> (PathBuf, PathBuf) {
        let folder = std::env::temp_dir().join(format!("kanso-shell-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("azahar");
        std::fs::write(&program, "x").unwrap();
        (folder, program)
    }

    #[test]
    fn an_emulator_macos_has_to_open_goes_through_open() {
        let (folder, program) = program("open");
        let game = "/Roms/A & B \"special\" (USA).3ds".to_string();
        let direct = LaunchCommand {
            program: program.clone(),
            app: None,
            args: vec![game.clone()],
            working_dir: folder.clone(),
        };
        let through_open = LaunchCommand { app: Some("/Applications/Azahar.app".into()), ..direct.clone() };
        let program = program.to_string_lossy().into_owned();
        let profile = |working_dir: Option<&Path>| LaunchProfile {
            working_dir: working_dir.map(|dir| dir.to_string_lossy().into_owned()),
            env: [("MTL_HUD_ENABLED".to_string(), "1".to_string()), ("PATH".to_string(), "/evil".to_string())].into(),
            ..LaunchProfile::default()
        };

        let (process, opened) = prepare(&direct, None).unwrap();
        assert_eq!((words(&process), opened), (vec![program.clone(), game.clone()], false));
        assert_eq!(process.get_current_dir(), Some(folder.as_path()));

        // The variables of the profile are given to `open`, which hands them on
        let (process, opened) = prepare(&through_open, Some(&profile(None))).unwrap();
        assert!(opened);
        assert_eq!(words(&process), ["/usr/bin/open", "-n", "-a", "/Applications/Azahar.app", "--args", &game]);
        let env: Vec<_> = process.get_envs().collect();
        assert_eq!(env, [("MTL_HUD_ENABLED".as_ref(), Some("1".as_ref()))]);
        let (process, _) = prepare(&LaunchCommand { args: Vec::new(), ..through_open.clone() }, None).unwrap();
        assert_eq!(words(&process), ["/usr/bin/open", "-n", "-a", "/Applications/Azahar.app"]);

        // A folder to start in is something `open` cannot be told
        let elsewhere = folder.join("Elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let (process, opened) = prepare(&through_open, Some(&profile(Some(&elsewhere)))).unwrap();
        assert_eq!((words(&process), opened), (vec![program, game], false));
        assert_eq!(process.get_current_dir(), Some(elsewhere.as_path()));

        std::fs::remove_dir_all(&folder).unwrap();
        assert!(prepare(&through_open, None).unwrap_err().starts_with(T::ExeNotFound.s()));
    }

    #[test]
    fn a_missing_rosetta_is_explained_on_a_mac() {
        let program = Path::new("/Applications/PCSX2.app/Contents/MacOS/PCSX2");
        let intel_only = io::Error::from_raw_os_error(BAD_CPU_TYPE);
        let told = not_started(Os::MacOs, program, &intel_only);
        assert!(told.ends_with(T::NeedsRosetta.s()) && told.contains("\"/Applications/PCSX2.app\""), "{told}");
        // To Windows the same number is another error, and a program has no app around it
        let told = not_started(Os::Windows, program, &intel_only);
        assert_eq!(told, format!("{} \"{}\": {intel_only}", T::LaunchFailed.s(), program.display()));
        let gone = io::Error::from(io::ErrorKind::NotFound);
        assert!(not_started(Os::MacOs, program, &gone).ends_with(&gone.to_string()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_open_complains_about_is_told() {
        let mut open = Command::new("/usr/bin/open");
        open.arg("-n").arg("-a").arg("/nowhere/Azahar.app");
        let told = run_open(open).unwrap_err().to_string();
        assert!(told.contains("/nowhere/Azahar.app") && !told.contains('\n'), "{told}");
    }

    #[cfg(unix)]
    #[test]
    fn an_emulator_that_ended_does_not_stay_among_the_processes() {
        let child = Command::new("/bin/sh").args(["-c", "exit 0"]).spawn().unwrap();
        let id = child.id().to_string();
        wait_for(child);
        let listed = || !Command::new("ps").args(["-o", "stat=", "-p", &id]).output().unwrap().stdout.is_empty();
        let gone = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            !listed()
        });
        assert!(gone);
    }
}
