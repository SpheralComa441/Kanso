//! The emulators of this PC, for the interface: listing them, recognising an executable,
//! starting one, and starting a game with its emulator.

use crate::{load_config, resolve_app_data_dir, AppState};
use kanso_core::emulators::{self, Emulator, EmulatorIdentity, EmulatorInfo, LaunchCommand};
use kanso_core::playtime::path_key;
use kanso_core::{
    find_emulators, is_allowed_profile_env_key, is_unc_path_str, now_timestamp_ms, DetectedGame,
    LaunchProfile, T,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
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

/// What Kanso knows the executable as; `null` for a program it does not know.
#[tauri::command]
pub(crate) fn identify_emulator(exe_path: String) -> Option<EmulatorIdentity> {
    emulators::identify(Path::new(exe_path.trim())).map(EmulatorIdentity::of)
}

fn spawn(command: &LaunchCommand, profile: Option<&LaunchProfile>) -> Result<(), String> {
    if is_unc_path_str(&command.program.to_string_lossy()) || !command.program.is_file() {
        return Err(format!("{}: {}", T::ExeNotFound.s(), command.program.display()));
    }
    let mut process = Command::new(&command.program);
    process.args(&command.args);
    let profile_dir = profile
        .and_then(|p| p.working_dir.as_deref())
        .map(str::trim)
        .filter(|d| !d.is_empty());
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
    process
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{} \"{}\": {e}", T::LaunchFailed.s(), command.program.display()))
}

/// Opens the emulator itself, with no game.
#[tauri::command]
pub(crate) fn launch_emulator(app: AppHandle, state: State<'_, AppState>, emulator_id: String) -> Result<(), String> {
    let emulator = known_emulators(&app, &state)
        .into_iter()
        .find(|emulator| emulator.id == emulator_id)
        .ok_or_else(|| T::EmulatorNotFound.s().to_string())?;
    spawn(
        &LaunchCommand {
            working_dir: emulator.exe_path.parent().map(Path::to_path_buf).unwrap_or_default(),
            program: emulator.exe_path,
            args: Vec::new(),
        },
        None,
    )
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
    let mut cmd = emulators::launch_command(&emulator, file)?;
    if let Some(profile_exe) = profile
        .and_then(|p| p.executable_path.as_deref())
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let override_path = PathBuf::from(profile_exe);
        if is_unc_path_str(profile_exe) || !override_path.is_file() {
            return Err(format!("{}: {profile_exe}", T::ExeNotFound.s()));
        }
        cmd.program = override_path;
        if let Some(parent) = cmd.program.parent() {
            if !parent.as_os_str().is_empty() {
                cmd.working_dir = parent.to_path_buf();
            }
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
