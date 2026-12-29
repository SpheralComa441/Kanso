//! What Big Picture does as a console would: how the PC is connected and how loud it is, going
//! back to the game that is open, closing it.

use crate::big_picture::{only_in_big_picture, Sign};
use crate::AppState;
use kanso_core::battery::{self, Battery};
use kanso_core::network::{self, Network};
use kanso_core::open_game;
use kanso_core::playtime::{ProcessLister, RunningProcess};
use kanso_core::volume::{self, Volume};
use kanso_core::T;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

/// How long a game that was asked to close is waited for. Many save before they go; one still
/// there after this is asking something, or does not listen.
const CLOSING: Duration = Duration::from_secs(8);
/// Between two looks at whether it has closed.
const LOOK: Duration = Duration::from_millis(250);

/// What the bar at the top shows. Each is missing where it cannot be told.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PcStatus {
    volume: Option<Volume>,
    network: Option<Network>,
    /// Told on a Mac alone: elsewhere the interface asks the web view.
    battery: Option<Battery>,
}

/// Runs what may take a moment away from the threads that answer the interface.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())
}

fn failed(reason: String) -> String {
    format!("{}: {reason}", T::OperationFailed.s())
}

#[tauri::command]
pub(crate) async fn pc_status() -> Result<PcStatus, String> {
    aside(|| PcStatus {
        volume: volume::volume(),
        network: network::network(),
        battery: battery::battery(),
    })
    .await
}

/// Sets the volume of the PC, from Big Picture, and answers with what it became.
#[tauri::command]
pub(crate) async fn set_pc_volume(state: State<'_, AppState>, percent: u8, muted: bool) -> Result<Volume, String> {
    only_in_big_picture(&state)?;
    aside(move || volume::set_volume(Volume { percent, muted })).await?.map_err(failed)
}

/// The processes of `game_id` that are running now.
fn processes_of(app: &AppHandle, game_id: &str) -> Vec<RunningProcess> {
    let Some(sign) = app.try_state::<AppState>().and_then(|state| Sign::of_open(&state, game_id)) else {
        return Vec::new();
    };
    let mut processes = ProcessLister::new().processes();
    processes.retain(|process| sign.is_in(game_id, &process.executable));
    processes
}

/// Whether the game has a window to go back to at this moment: the lists of the games that are
/// running are some seconds behind, and a game that just closed is still in them.
#[tauri::command]
pub(crate) async fn is_game_open(app: AppHandle, game_id: String) -> Result<bool, String> {
    aside(move || open_game::has_window(&processes_of(&app, &game_id))).await
}

/// Puts the game back in front of Kanso.
#[tauri::command]
pub(crate) async fn return_to_game(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    only_in_big_picture(&state)?;
    aside(move || open_game::bring_forward(&processes_of(&app, &game_id))).await?.map_err(failed)
}

/// Closes the game, and answers whether it has closed. It is asked to, as by the cross of its
/// window; only `by_force`, which the user is asked about apart, ends it without asking.
#[tauri::command]
pub(crate) async fn close_game(
    app: AppHandle,
    state: State<'_, AppState>,
    game_id: String,
    by_force: bool,
) -> Result<bool, String> {
    only_in_big_picture(&state)?;
    aside(move || {
        let game = processes_of(&app, &game_id);
        if game.is_empty() {
            return Ok(true);
        }
        if by_force {
            open_game::end(&game)?;
            // What it had started may have gone on without it
            return Ok(processes_of(&app, &game_id).is_empty());
        }
        if !open_game::ask_to_close(&game)? {
            return Ok(false);
        }
        let start = Instant::now();
        while open_game::has_window(&game) {
            if start.elapsed() > CLOSING {
                return Ok(false);
            }
            std::thread::sleep(LOOK);
        }
        Ok(true)
    })
    .await?
    .map_err(failed)
}
