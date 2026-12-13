//! Amazon Games installed-game scanner.
//!
//! Reads the Amazon Games Launcher's read-only SQLite database (`GameInstallInfo.sqlite` under
//! `%LOCALAPPDATA%\Amazon Games\Data\Games\Sql`), enriches each entry with `fuel.json` when
//! present, and falls back to Windows `Uninstall` registry keys.

use super::exe_pick::{is_candidate_game_exe, pick_main_executable, slugify};
use super::registry::{read_uninstall_entries, RegistryEntry};
use crate::cleaner::clean_game_title;
use crate::models::{DetectedGame, GamePlatform, SourceScanOutput};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const AMAZON_CLIENT_NAMES: &[&str] = &[
    "amazon games",
    "amazon games app",
    "amazon games launcher",
];

pub fn scan_amazon_installed() -> SourceScanOutput {
    let db_path = default_sqlite_path();
    let entries = read_uninstall_entries();
    scan_amazon_from_sources(db_path.as_deref(), &entries)
}

pub fn scan_amazon_from_sources(
    sqlite_path: Option<&Path>,
    uninstall_entries: &[RegistryEntry],
) -> SourceScanOutput {
    let mut output = SourceScanOutput::default();
    let mut seen_ids = HashSet::new();
    let mut seen_dirs = HashSet::new();

    if let Some(path) = sqlite_path {
        if !crate::models::is_unc_path_str(&path.to_string_lossy()) && path.is_file() {
            match read_sqlite_games(path) {
                Ok(rows) => {
                    for row in rows {
                        if crate::models::is_unc_path_str(&row.install_directory) {
                            continue;
                        }
                        let install_path = Path::new(&row.install_directory);
                        if !install_path.is_dir() {
                            continue;
                        }
                        let id_slug = if row.product_id.trim().is_empty() {
                            slugify(&row.title)
                        } else {
                            slugify(&row.product_id)
                        };
                        if id_slug.is_empty() {
                            continue;
                        }
                        let id = format!("amazon:{id_slug}");
                        let dir_key = normalize_dir_key(&row.install_directory);
                        if seen_ids.contains(&id) || seen_dirs.contains(&dir_key) {
                            continue;
                        }
                        seen_ids.insert(id.clone());
                        seen_dirs.insert(dir_key);
                        let exe = exe_from_fuel_json(install_path)
                            .or_else(|| pick_main_executable(install_path, &row.title))
                            .map(|p| p.to_string_lossy().to_string());
                        let mut game = DetectedGame::new_detected(
                            id,
                            row.title.clone(),
                            clean_game_title(&row.title),
                            GamePlatform::Amazon,
                            Some(row.product_id).filter(|p| !p.is_empty()),
                            row.install_directory,
                            exe,
                            None,
                        );
                        game.version = row.version.filter(|v| !v.is_empty());
                        output.games.push(game);
                    }
                }
                Err(err) => {
                    output.warnings.push(format!("Amazon Games DB: {err}"));
                }
            }
        }
    }

    for entry in uninstall_entries {
        if !is_amazon_uninstall_entry(entry) {
            continue;
        }
        let title = entry.get("DisplayName");
        let install_dir = entry.get("InstallLocation");
        if crate::models::is_unc_path_str(install_dir) {
            continue;
        }
        let install_path = Path::new(install_dir);
        if !install_path.is_dir() {
            continue;
        }
        let dir_key = normalize_dir_key(install_dir);
        if seen_dirs.contains(&dir_key) {
            continue;
        }
        let slug = slugify(title);
        if slug.is_empty() {
            continue;
        }
        let id = format!("amazon:{slug}");
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        seen_dirs.insert(dir_key);
        let exe = exe_from_fuel_json(install_path)
            .or_else(|| pick_main_executable(install_path, title))
            .map(|p| p.to_string_lossy().to_string());
        let mut game = DetectedGame::new_detected(
            id,
            title.to_string(),
            clean_game_title(title),
            GamePlatform::Amazon,
            None,
            install_dir.to_string(),
            exe,
            None,
        );
        let ver = entry.get("DisplayVersion");
        if !ver.is_empty() {
            game.version = Some(ver.to_string());
        }
        output.games.push(game);
    }

    output
}

fn default_sqlite_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(base)
            .join("Amazon Games")
            .join("Data")
            .join("Games")
            .join("Sql")
            .join("GameInstallInfo.sqlite"),
    )
}

fn normalize_dir_key(path: &str) -> String {
    path.trim()
        .trim_end_matches(['\\', '/'])
        .replace('\\', "/")
        .to_ascii_lowercase()
}

pub fn is_amazon_uninstall_entry(entry: &RegistryEntry) -> bool {
    let name = entry.get("DisplayName").to_ascii_lowercase();
    let install_dir = entry.get("InstallLocation");
    if name.is_empty()
        || install_dir.is_empty()
        || crate::models::is_unc_path_str(install_dir)
    {
        return false;
    }
    if AMAZON_CLIENT_NAMES.contains(&name.as_str()) {
        return false;
    }
    let publisher = entry.get("Publisher").to_ascii_lowercase();
    let uninstall = entry.get("UninstallString").to_ascii_lowercase();
    let subkey = entry.subkey_name.to_ascii_lowercase();
    uninstall.contains("amazon games")
        || subkey.starts_with("amazon ")
        || (publisher.contains("amazon games") && !name.contains("launcher"))
}

#[derive(Debug)]
struct SqliteAmazonGame {
    product_id: String,
    title: String,
    install_directory: String,
    version: Option<String>,
}

fn query_sqlite_connection(conn: &Connection) -> Result<Vec<SqliteAmazonGame>, String> {
    let _ = conn.busy_timeout(std::time::Duration::from_millis(250));
    let mut cols_stmt = conn
        .prepare("PRAGMA table_info(DbSet)")
        .map_err(|e| e.to_string())?;
    let cols: Vec<String> = cols_stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if cols.is_empty() {
        return Ok(Vec::new());
    }

    let find_col = |candidates: &[&str]| -> Option<usize> {
        candidates.iter().find_map(|cand| {
            cols.iter()
                .position(|c| c.eq_ignore_ascii_case(cand))
        })
    };
    let Some(idx_title) = find_col(&["ProductTitle", "Title", "Name"]) else {
        return Ok(Vec::new());
    };
    let Some(idx_dir) = find_col(&["InstallDirectory", "InstallDir", "Path"]) else {
        return Ok(Vec::new());
    };
    let idx_id = find_col(&["Id", "ProductId", "Asin"]);
    let idx_installed = find_col(&["Installed", "IsInstalled"]);
    let idx_version = find_col(&["ProductVersion", "Version"]);

    let mut stmt = conn
        .prepare("SELECT * FROM DbSet")
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut games = Vec::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        if let Some(installed_i) = idx_installed {
            let installed = row
                .get::<_, i64>(installed_i)
                .map(|v| v != 0)
                .or_else(|_| row.get::<_, bool>(installed_i))
                .unwrap_or(true);
            if !installed {
                continue;
            }
        }
        let title: String = row.get::<_, String>(idx_title).unwrap_or_default().trim().to_string();
        let install_directory: String = row
            .get::<_, String>(idx_dir)
            .unwrap_or_default()
            .trim()
            .to_string();
        if title.is_empty() || install_directory.is_empty() {
            continue;
        }
        let product_id = idx_id
            .and_then(|i| row.get::<_, String>(i).ok())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let version = idx_version
            .and_then(|i| row.get::<_, String>(i).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        games.push(SqliteAmazonGame {
            product_id,
            title,
            install_directory,
            version,
        });
    }
    Ok(games)
}

fn read_sqlite_games(path: &Path) -> Result<Vec<SqliteAmazonGame>, String> {
    let direct_attempt = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())
    .and_then(|conn| query_sqlite_connection(&conn));
    if direct_attempt.is_ok() {
        return direct_attempt;
    }

    // Fallback when Amazon Games holds an exclusive/WAL lock on the database: copy to temp dir.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_dir = std::env::temp_dir().join(format!("kanso-amazon-{}-{nanos}", std::process::id()));
    if fs::create_dir_all(&tmp_dir).is_err() {
        return direct_attempt;
    }
    let tmp_db = tmp_dir.join("GameInstallInfo.sqlite");
    let copy_res = fs::copy(path, &tmp_db);
    if copy_res.is_ok() {
        for suffix in ["-wal", "-shm"] {
            let sidecar = PathBuf::from(format!("{}{suffix}", path.to_string_lossy()));
            if sidecar.is_file() {
                let _ = fs::copy(
                    &sidecar,
                    tmp_dir.join(format!("GameInstallInfo.sqlite{suffix}")),
                );
            }
        }
        if let Ok(conn) = Connection::open_with_flags(
            &tmp_db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            let res = query_sqlite_connection(&conn);
            drop(conn);
            let _ = fs::remove_dir_all(&tmp_dir);
            if res.is_ok() {
                return res;
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);
    direct_attempt
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FuelJson {
    main: Option<FuelMain>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FuelMain {
    command: Option<String>,
}

fn exe_from_fuel_json(install_dir: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(install_dir.join("fuel.json")).ok()?;
    let parsed: FuelJson = serde_json::from_str(&raw).ok()?;
    let cmd = parsed.main?.command?;
    let trimmed = cmd.trim().trim_matches('"');
    if trimmed.is_empty() || crate::models::is_unc_path_str(trimmed) {
        return None;
    }
    let rel_str = trimmed.replace('\\', "/");
    let rel_path = Path::new(&rel_str);
    if rel_path.is_absolute()
        || !rel_path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
    {
        return None;
    }
    let candidate = install_dir.join(rel_path);
    if candidate.is_file() && is_candidate_game_exe(&candidate) {
        Some(candidate)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn reads_installed_games_from_sqlite_and_fuel_json_without_client_bloat() {
        let dir = tempdir().unwrap();
        let game_dir = dir.path().join("Fallout 2");
        fs::create_dir_all(&game_dir).unwrap();
        let exe_path = game_dir.join("fallout2HR.exe");
        fs::write(&exe_path, b"mz").unwrap();
        fs::write(
            game_dir.join("fuel.json"),
            r#"{"Main":{"Command":"fallout2HR.exe","Args":["-windowed"]}}"#,
        )
        .unwrap();

        let uninstalled_dir = dir.path().join("Not Installed");
        fs::create_dir_all(&uninstalled_dir).unwrap();

        let db_path = dir.path().join("GameInstallInfo.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE DbSet (
                Id TEXT PRIMARY KEY,
                ProductTitle TEXT,
                InstallDirectory TEXT,
                Installed INTEGER,
                ProductVersion TEXT
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "amzn1.adg.product.fallout2",
                "Fallout 2",
                game_dir.to_string_lossy().to_string(),
                1,
                "1.0.4",
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                "amzn1.adg.product.removed",
                "Removed Game",
                uninstalled_dir.to_string_lossy().to_string(),
                0,
                "1.0",
            ],
        )
        .unwrap();
        drop(conn);

        let extra_dir = dir.path().join("Deponia");
        fs::create_dir_all(&extra_dir).unwrap();
        let deponia_exe = extra_dir.join("Deponia.exe");
        fs::write(&deponia_exe, b"mz").unwrap();

        let uninstall = vec![
            RegistryEntry::new(
                "Amazon Games",
                &[
                    ("DisplayName", "Amazon Games"),
                    ("Publisher", "Amazon Games"),
                    ("InstallLocation", dir.path().to_str().unwrap()),
                ],
            ),
            RegistryEntry::new(
                "Amazon Deponia",
                &[
                    ("DisplayName", "Deponia"),
                    ("Publisher", "Amazon Games"),
                    ("InstallLocation", extra_dir.to_str().unwrap()),
                    ("UninstallString", r"C:\Users\x\AppData\Local\Amazon Games\App\Amazon Games.exe --uninstall"),
                ],
            ),
        ];

        let out = scan_amazon_from_sources(Some(&db_path), &uninstall);
        assert!(out.warnings.is_empty());
        assert_eq!(out.games.len(), 2);

        assert_eq!(out.games[0].id, "amazon:amzn1-adg-product-fallout2");
        assert_eq!(out.games[0].platform, GamePlatform::Amazon);
        assert_eq!(out.games[0].title, "Fallout 2");
        assert_eq!(out.games[0].version.as_deref(), Some("1.0.4"));
        assert_eq!(out.games[0].executable_path.as_deref(), exe_path.to_str());

        assert_eq!(out.games[1].id, "amazon:deponia");
        assert_eq!(out.games[1].executable_path.as_deref(), deponia_exe.to_str());
    }

    #[test]
    fn fuel_json_rejects_traversal_and_absolute_paths_but_accepts_nested_relative() {
        let dir = tempdir().unwrap();
        let nested_dir = dir.path().join("bin");
        fs::create_dir_all(&nested_dir).unwrap();
        let nested_exe = nested_dir.join("Game.exe");
        fs::write(&nested_exe, b"mz").unwrap();
        let parent_exe = dir.path().parent().unwrap().join("escape.exe");
        let _ = fs::write(&parent_exe, b"mz");

        fs::write(
            dir.path().join("fuel.json"),
            r#"{"Main":{"Command":"../escape.exe"}}"#,
        )
        .unwrap();
        assert_eq!(exe_from_fuel_json(dir.path()), None);

        fs::write(
            dir.path().join("fuel.json"),
            r#"{"Main":{"Command":"/abs/evil.exe"}}"#,
        )
        .unwrap();
        assert_eq!(exe_from_fuel_json(dir.path()), None);

        fs::write(
            dir.path().join("fuel.json"),
            r#"{"Main":{"Command":"\\\\unc\\share\\evil.exe"}}"#,
        )
        .unwrap();
        assert_eq!(exe_from_fuel_json(dir.path()), None);

        fs::write(
            dir.path().join("fuel.json"),
            r#"{"Main":{"Command":"bin\\Game.exe"}}"#,
        )
        .unwrap();
        assert_eq!(exe_from_fuel_json(dir.path()), Some(nested_exe));
    }
}
