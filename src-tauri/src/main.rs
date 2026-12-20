// Prevents an additional console window on Windows in release builds, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // A copy of Kanso started to run plugins in (see kanso_core::plugins::worker): nothing of
    // the app, no window, and no check for a running Kanso, which would bring its window back
    if let Some(code) = kanso_core::plugins::worker::serve_if_asked() {
        std::process::exit(code);
    }
    kanso_lib::run()
}
