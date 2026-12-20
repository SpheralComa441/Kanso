//! Library export (Markdown, CSV, JSON) and shareable Markdown game card formatting.

use crate::i18n::{Lang, T};
use crate::models::{is_unc_path_str, DetectedGame, GamePlatform, GameStatus};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

/// Supported catalog export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    #[default]
    Markdown,
    Csv,
    Json,
}

impl ExportFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "markdown",
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "markdown" | "md" => Some(Self::Markdown),
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            _ => None,
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        }
    }
}

/// Supported exportable game fields in canonical display order.
pub const EXPORT_COLUMNS: [&str; 12] = [
    "title",
    "platform",
    "status",
    "playtime",
    "genres",
    "tags",
    "lastPlayed",
    "playCount",
    "installed",
    "favorite",
    "version",
    "notes",
];

pub const DEFAULT_EXPORT_COLUMNS: [&str; 6] = [
    "title",
    "platform",
    "status",
    "playtime",
    "genres",
    "lastPlayed",
];

/// Options controlling how a library slice is exported.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportLibraryOptions {
    pub format: ExportFormat,
    pub columns: Vec<String>,
    pub installed_only: bool,
    pub include_hidden: bool,
    pub collection_name: Option<String>,
}

/// Normalizes a column list against [`EXPORT_COLUMNS`], deduplicating in request order
/// and falling back to [`DEFAULT_EXPORT_COLUMNS`] when empty.
pub fn normalize_export_columns(columns: &[String]) -> Vec<&'static str> {
    let mut out = Vec::new();
    for raw in columns {
        let trimmed = raw.trim();
        if let Some(&col) = EXPORT_COLUMNS
            .iter()
            .find(|&&known| known.eq_ignore_ascii_case(trimmed))
        {
            if !out.contains(&col) {
                out.push(col);
            }
        }
    }
    if out.is_empty() {
        out.extend_from_slice(&DEFAULT_EXPORT_COLUMNS);
    }
    out
}

pub fn platform_label(platform: &GamePlatform, plugin_id: Option<&str>) -> String {
    match platform {
        GamePlatform::Steam => "Steam".to_string(),
        GamePlatform::Epic => "Epic Games".to_string(),
        GamePlatform::Gog => "GOG".to_string(),
        GamePlatform::Ea => "EA App".to_string(),
        GamePlatform::Ubisoft => "Ubisoft Connect".to_string(),
        GamePlatform::Xbox => "Xbox".to_string(),
        GamePlatform::BattleNet => "Battle.net".to_string(),
        GamePlatform::Amazon => "Amazon Games".to_string(),
        GamePlatform::Rockstar => "Rockstar Games".to_string(),
        GamePlatform::Riot => "Riot Client".to_string(),
        GamePlatform::HoYoPlay => "HoYoPlay".to_string(),
        GamePlatform::Standalone => "PC".to_string(),
        GamePlatform::Emulator => "Emulator".to_string(),
        GamePlatform::Plugin => plugin_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|id| format!("Plugin ({id})"))
            .unwrap_or_else(|| "Plugin".to_string()),
    }
}

fn status_label(status: Option<GameStatus>, lang: Lang) -> &'static str {
    match (status, lang) {
        (None, _) => "—",
        (Some(GameStatus::Backlog), Lang::It) => "Da giocare",
        (Some(GameStatus::Backlog), Lang::Es) => "Pendiente",
        (Some(GameStatus::Backlog), Lang::Ru) => "В планах",
        (Some(GameStatus::Backlog), Lang::En) => "Backlog",
        (Some(GameStatus::Playing), Lang::It) => "In corso",
        (Some(GameStatus::Playing), Lang::Es) => "Jugando",
        (Some(GameStatus::Playing), Lang::Ru) => "Играю",
        (Some(GameStatus::Playing), Lang::En) => "Playing",
        (Some(GameStatus::Finished), Lang::It) => "Completato",
        (Some(GameStatus::Finished), Lang::Es) => "Completado",
        (Some(GameStatus::Finished), Lang::Ru) => "Пройдено",
        (Some(GameStatus::Finished), Lang::En) => "Finished",
        (Some(GameStatus::Abandoned), Lang::It) => "Abbandonato",
        (Some(GameStatus::Abandoned), Lang::Es) => "Abandonado",
        (Some(GameStatus::Abandoned), Lang::Ru) => "Брошено",
        (Some(GameStatus::Abandoned), Lang::En) => "Abandoned",
    }
}

fn column_header(col: &str, lang: Lang) -> &str {
    match (col, lang) {
        ("title", Lang::It) => "Titolo",
        ("title", Lang::Es) => "Título",
        ("title", Lang::Ru) => "Название",
        ("title", _) => "Title",
        ("platform", Lang::It) => "Piattaforma",
        ("platform", Lang::Es) => "Plataforma",
        ("platform", Lang::Ru) => "Платформа",
        ("platform", _) => "Platform",
        ("status", Lang::It) => "Stato",
        ("status", Lang::Es) => "Estado",
        ("status", Lang::Ru) => "Статус",
        ("status", _) => "Status",
        ("playtime", Lang::It) => "Ore giocate",
        ("playtime", Lang::Es) => "Tiempo jugado",
        ("playtime", Lang::Ru) => "Время в игре",
        ("playtime", _) => "Playtime",
        ("genres", Lang::It) => "Generi",
        ("genres", Lang::Es) => "Géneros",
        ("genres", Lang::Ru) => "Жанры",
        ("genres", _) => "Genres",
        ("tags", Lang::It) => "Tag",
        ("tags", Lang::Es) => "Etiquetas",
        ("tags", Lang::Ru) => "Теги",
        ("tags", _) => "Tags",
        ("lastPlayed", Lang::It) => "Ultima sessione",
        ("lastPlayed", Lang::Es) => "Última sesión",
        ("lastPlayed", Lang::Ru) => "Последний запуск",
        ("lastPlayed", _) => "Last played",
        ("playCount", Lang::It) => "Avvii",
        ("playCount", Lang::Es) => "Inicios",
        ("playCount", Lang::Ru) => "Запуски",
        ("playCount", _) => "Launches",
        ("installed", Lang::It) => "Installato",
        ("installed", Lang::Es) => "Instalado",
        ("installed", Lang::Ru) => "Установлена",
        ("installed", _) => "Installed",
        ("favorite", Lang::It) => "Preferito",
        ("favorite", Lang::Es) => "Favorito",
        ("favorite", Lang::Ru) => "Избранное",
        ("favorite", _) => "Favorite",
        ("version", Lang::It) => "Versione",
        ("version", Lang::Es) => "Versión",
        ("version", Lang::Ru) => "Версия",
        ("version", _) => "Version",
        ("notes", Lang::It) => "Note",
        ("notes", Lang::Es) => "Notas",
        ("notes", Lang::Ru) => "Заметки",
        ("notes", _) => "Notes",
        _ => col,
    }
}

pub fn format_duration_minutes(minutes: Option<u32>) -> String {
    let mins = minutes.unwrap_or(0);
    if mins == 0 {
        return "0m".to_string();
    }
    let hours = mins / 60;
    let rem = mins % 60;
    if hours > 0 && rem > 0 {
        format!("{hours}h {rem}m")
    } else if hours > 0 {
        format!("{hours}h")
    } else {
        format!("{rem}m")
    }
}

fn format_unix_ms_date(ts_ms: Option<u64>) -> String {
    let Some(ms) = ts_ms else {
        return "—".to_string();
    };
    let days = (ms / 86_400_000) as i64;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Howard Hinnant's civil-from-days algorithm (UTC calendar date from Unix days).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn yes_no(val: bool, lang: Lang) -> &'static str {
    match (val, lang) {
        (true, Lang::It) => "Sì",
        (true, Lang::Es) => "Sí",
        (true, Lang::Ru) => "Да",
        (true, Lang::En) => "Yes",
        (false, Lang::It | Lang::Es) => "No",
        (false, Lang::Ru) => "Нет",
        (false, Lang::En) => "No",
    }
}

fn all_genres(game: &DetectedGame) -> String {
    let combined: Vec<&str> = game
        .genres
        .iter()
        .chain(game.custom_genres.iter())
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .collect();
    if combined.is_empty() {
        "—".to_string()
    } else {
        combined.join(", ")
    }
}

fn cell_text(game: &DetectedGame, col: &str, lang: Lang) -> String {
    match col {
        "title" => game.title.clone(),
        "platform" => platform_label(&game.platform, game.platform_app_id.as_deref()),
        "status" => status_label(game.status, lang).to_string(),
        "playtime" => format_duration_minutes(game.playtime_minutes),
        "genres" => all_genres(game),
        "tags" => {
            if game.tags.is_empty() {
                "—".to_string()
            } else {
                game.tags.join(", ")
            }
        }
        "lastPlayed" => format_unix_ms_date(game.last_played_at),
        "playCount" => game.play_count.to_string(),
        "installed" => yes_no(game.is_installed, lang).to_string(),
        "favorite" => yes_no(game.is_favorite, lang).to_string(),
        "version" => game
            .version
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or("—")
            .to_string(),
        "notes" => game
            .notes
            .as_deref()
            .map(|n| n.replace(['\r', '\n'], " "))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Escapes a CSV cell safely against both RFC-4180 delimiters and spreadsheet formula injection
/// (`=`, `+`, `-`, `@`, `\t`, `\r`).
pub fn csv_escape_cell(raw: &str) -> String {
    let trimmed = raw.trim_start();
    let needs_prefix = trimmed.starts_with(['=', '+', '-', '@'])
        || raw.starts_with(['\t', '\r']);
    let neutralized = if needs_prefix {
        format!("'{raw}")
    } else {
        raw.to_string()
    };
    if neutralized.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", neutralized.replace('"', "\"\""))
    } else {
        neutralized
    }
}

fn md_escape_cell(raw: &str) -> String {
    raw.replace(['\r', '\n'], " ")
        .replace('|', r"\|")
}

fn filter_games<'a>(games: &'a [DetectedGame], opts: &ExportLibraryOptions) -> Vec<&'a DetectedGame> {
    games
        .iter()
        .filter(|g| opts.include_hidden || !g.is_hidden)
        .filter(|g| !opts.installed_only || g.is_installed)
        .collect()
}

/// Formats filtered `games` into Markdown, CSV, or JSON using the chosen columns and UI language.
pub fn format_library_export(
    games: &[DetectedGame],
    options: &ExportLibraryOptions,
    lang: Lang,
) -> (String, usize) {
    let filtered = filter_games(games, options);
    let cols = normalize_export_columns(&options.columns);
    let count = filtered.len();

    let body = match options.format {
        ExportFormat::Markdown => {
            let mut out = String::new();
            let heading = options
                .collection_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|name| format!("# {name} — Kanso"))
                .unwrap_or_else(|| match lang {
                    Lang::It => "# Libreria Kanso".to_string(),
                    Lang::Es => "# Biblioteca Kanso".to_string(),
                    Lang::Ru => "# Библиотека Kanso".to_string(),
                    Lang::En => "# Kanso Library".to_string(),
                });
            out.push_str(&heading);
            out.push_str("\n\n");
            let count_line = match lang {
                Lang::It => format!("Totale giochi: **{count}**\n\n"),
                Lang::Es => format!("Total de juegos: **{count}**\n\n"),
                Lang::Ru => format!("Всего игр: **{count}**\n\n"),
                Lang::En => format!("Total games: **{count}**\n\n"),
            };
            out.push_str(&count_line);

            out.push('|');
            for &col in &cols {
                out.push(' ');
                out.push_str(&md_escape_cell(column_header(col, lang)));
                out.push_str(" |");
            }
            out.push('\n');
            out.push('|');
            for _ in &cols {
                out.push_str(" --- |");
            }
            out.push('\n');

            for game in &filtered {
                out.push('|');
                for &col in &cols {
                    out.push(' ');
                    out.push_str(&md_escape_cell(&cell_text(game, col, lang)));
                    out.push_str(" |");
                }
                out.push('\n');
            }
            out
        }
        ExportFormat::Csv => {
            let mut out = String::new();
            let header_cells: Vec<String> = cols
                .iter()
                .map(|&c| match (c, lang) {
                    // The cell is a bare number of minutes here, and "Ore giocate" would call it hours
                    ("playtime", Lang::It) => csv_escape_cell("Minuti giocati"),
                    _ => csv_escape_cell(column_header(c, lang)),
                })
                .collect();
            out.push_str(&header_cells.join(","));
            out.push('\n');
            for game in &filtered {
                let row_cells: Vec<String> = cols
                    .iter()
                    .map(|&col| match col {
                        "playtime" => game.playtime_minutes.unwrap_or(0).to_string(),
                        _ => csv_escape_cell(&cell_text(game, col, lang)),
                    })
                    .collect();
                out.push_str(&row_cells.join(","));
                out.push('\n');
            }
            out
        }
        ExportFormat::Json => {
            let entries: Vec<Value> = filtered
                .iter()
                .map(|game| {
                    let mut map = Map::new();
                    map.insert("id".to_string(), Value::String(game.id.clone()));
                    for &col in &cols {
                        let val = match col {
                            "title" => Value::String(game.title.clone()),
                            "platform" => Value::String(game.platform.as_str().to_string()),
                            "status" => game
                                .status
                                .map(|s| Value::String(s.as_str().to_string()))
                                .unwrap_or(Value::Null),
                            "playtime" => Value::Number(game.playtime_minutes.unwrap_or(0).into()),
                            "genres" => {
                                let merged: Vec<Value> = game
                                    .genres
                                    .iter()
                                    .chain(game.custom_genres.iter())
                                    .cloned()
                                    .map(Value::String)
                                    .collect();
                                Value::Array(merged)
                            }
                            "tags" => {
                                Value::Array(game.tags.iter().cloned().map(Value::String).collect())
                            }
                            "lastPlayed" => game
                                .last_played_at
                                .map(|ms| Value::Number(ms.into()))
                                .unwrap_or(Value::Null),
                            "playCount" => Value::Number(game.play_count.into()),
                            "installed" => Value::Bool(game.is_installed),
                            "favorite" => Value::Bool(game.is_favorite),
                            "version" => game
                                .version
                                .clone()
                                .map(Value::String)
                                .unwrap_or(Value::Null),
                            "notes" => game
                                .notes
                                .clone()
                                .map(Value::String)
                                .unwrap_or(Value::Null),
                            _ => Value::Null,
                        };
                        map.insert(col.to_string(), val);
                    }
                    Value::Object(map)
                })
                .collect();
            serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".to_string()) + "\n"
        }
    };

    (body, count)
}

/// Atomically writes a library export file (`md`, `csv` with UTF-8 BOM, or `json`) to `dest`.
pub fn write_library_export(
    dest: &Path,
    games: &[DetectedGame],
    options: &ExportLibraryOptions,
    lang: Lang,
) -> Result<usize, String> {
    let raw_str = dest.to_string_lossy();
    let expected_ext = options.format.extension();
    let valid_ext = dest
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            e.eq_ignore_ascii_case(expected_ext)
                || (options.format == ExportFormat::Markdown && e.eq_ignore_ascii_case("markdown"))
        });
    if is_unc_path_str(&raw_str) || !valid_ext {
        return Err(format!("{} {}", T::CannotSave.s(), dest.display()));
    }

    let (content, count) = format_library_export(games, options, lang);
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| {
                format!("{} {}: {e}", T::CannotCreateFolder.s(), parent.display())
            })?;
        }
    }

    let bytes = match options.format {
        ExportFormat::Csv => format!("\u{FEFF}{content}"),
        _ => content,
    };
    crate::models::write_bytes_atomic(dest, bytes.as_bytes())
        .map_err(|e| format!("{} {}: {e}", T::CannotSave.s(), dest.display()))?;

    Ok(count)
}

/// Formats a single game as a clean shareable Markdown summary card for copying to clipboard.
pub fn format_game_share_card(game: &DetectedGame, include_notes: bool, lang: Lang) -> String {
    let platform = platform_label(&game.platform, game.platform_app_id.as_deref());
    let star = if game.is_favorite { " ★" } else { "" };
    let mut lines = vec![format!("### {}{} — {}", game.title, star, platform)];

    let mut meta_parts = Vec::new();
    if let Some(st) = game.status {
        meta_parts.push(format!("{}: {}", column_header("status", lang), status_label(Some(st), lang)));
    }
    if let Some(mins) = game.playtime_minutes.filter(|&m| m > 0) {
        meta_parts.push(format!(
            "{}: {}",
            column_header("playtime", lang),
            format_duration_minutes(Some(mins))
        ));
    }
    if game.play_count > 0 {
        meta_parts.push(format!("{}: {}", column_header("playCount", lang), game.play_count));
    }
    if let (Some(unlocked), Some(total)) = (game.achievements_unlocked, game.achievements_total) {
        if total > 0 {
            let label = match lang {
                Lang::It => "Obiettivi",
                Lang::Es => "Logros",
                Lang::Ru => "Достижения",
                Lang::En => "Achievements",
            };
            meta_parts.push(format!("{label}: {unlocked}/{total}"));
        }
    }
    if !meta_parts.is_empty() {
        lines.push(meta_parts.join(" · "));
    }

    let genres = all_genres(game);
    if genres != "—" {
        lines.push(format!("**{}:** {genres}", column_header("genres", lang)));
    }

    if include_notes {
        if let Some(notes) = game.notes.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            lines.push(String::new());
            lines.push(format!("> **{}:** {}", column_header("notes", lang), notes.replace('\n', "\n> ")));
        }
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GamePlatform;
    use tempfile::tempdir;

    fn sample_game(id: &str, title: &str) -> DetectedGame {
        let mut g = DetectedGame::new_detected(
            id.into(),
            title.into(),
            title.into(),
            GamePlatform::Steam,
            Some("620".into()),
            r"D:\Steam\Portal 2".into(),
            None,
            None,
        );
        g.genres = vec!["Puzzle".into(), "Azione".into()];
        g.status = Some(GameStatus::Finished);
        g.playtime_minutes = Some(540);
        g.play_count = 6;
        g.is_favorite = true;
        g.notes = Some("Co-op finale\nStanza 19".into());
        g
    }

    #[test]
    fn neutralizes_csv_formula_injection_and_pipes_in_markdown() {
        assert_eq!(csv_escape_cell("=CMD|' /C calc'!A0"), "'=CMD|' /C calc'!A0");
        assert_eq!(csv_escape_cell("=SUM(1,2)"), "\"'=SUM(1,2)\"");
        assert_eq!(csv_escape_cell("+1+1"), "'+1+1");
        assert_eq!(csv_escape_cell("-2+3"), "'-2+3");
        assert_eq!(csv_escape_cell("@SUM(A1:A2)"), "'@SUM(A1:A2)");

        let mut evil = sample_game("steam:1", "=HACK|Name");
        evil.tags = vec!["Co-op | Online".into()];
        let opts = ExportLibraryOptions {
            format: ExportFormat::Markdown,
            columns: vec!["title".into(), "tags".into()],
            ..Default::default()
        };
        let (md, count) = format_library_export(&[evil.clone()], &opts, Lang::En);
        assert_eq!(count, 1);
        assert!(md.contains(r"Co-op \| Online"));

        let csv_opts = ExportLibraryOptions {
            format: ExportFormat::Csv,
            columns: vec!["title".into(), "playtime".into()],
            ..Default::default()
        };
        let (csv, _) = format_library_export(&[evil], &csv_opts, Lang::En);
        assert!(csv.contains("'=HACK|Name,540"));
    }

    #[test]
    fn italian_csv_header_names_the_minutes_its_playtime_column_holds() {
        let game = sample_game("steam:620", "Portal 2");
        let mut opts = ExportLibraryOptions {
            format: ExportFormat::Csv,
            columns: vec!["title".into(), "playtime".into()],
            ..Default::default()
        };
        let (csv, _) = format_library_export(std::slice::from_ref(&game), &opts, Lang::It);
        assert_eq!(csv, "Titolo,Minuti giocati\nPortal 2,540\n");

        // Markdown writes the time out ("9h"), so there the label stays the general one
        opts.format = ExportFormat::Markdown;
        let (md, _) = format_library_export(&[game], &opts, Lang::It);
        assert!(md.contains("| Titolo | Ore giocate |"), "{md}");
        assert!(md.contains("| Portal 2 | 9h |"), "{md}");
    }

    #[test]
    fn writes_csv_with_bom_and_rejects_unc_or_wrong_extension() {
        let dir = tempdir().unwrap();
        let game = sample_game("steam:620", "Portal 2");
        let opts = ExportLibraryOptions {
            format: ExportFormat::Csv,
            ..Default::default()
        };
        let dest = dir.path().join("library.csv");
        let count = write_library_export(&dest, std::slice::from_ref(&game), &opts, Lang::It).unwrap();
        assert_eq!(count, 1);
        let raw = fs::read(&dest).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "CSV must include UTF-8 BOM");

        let unc = Path::new(r"\\server\share\library.csv");
        assert!(write_library_export(unc, std::slice::from_ref(&game), &opts, Lang::It).is_err());

        let bad_ext = dir.path().join("library.txt");
        assert!(write_library_export(&bad_ext, &[game], &opts, Lang::It).is_err());
    }

    #[test]
    fn share_card_respects_include_notes_flag() {
        let game = sample_game("steam:620", "Portal 2");
        let without_notes = format_game_share_card(&game, false, Lang::It);
        assert!(without_notes.contains("### Portal 2 ★ — Steam"));
        assert!(without_notes.contains("9h"));
        assert!(!without_notes.contains("Co-op finale"));

        let with_notes = format_game_share_card(&game, true, Lang::It);
        assert!(with_notes.contains("Co-op finale"));
    }
}
