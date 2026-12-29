//! GOG Galaxy's local database: the GOG games of the account, installed or not.
//!
//! Galaxy 2.0 keeps the user's library in an SQLite file,
//! `%PROGRAMDATA%\GOG.com\Galaxy\storage\galaxy-2.0.db`, on a Mac
//! `/Users/Shared/GOG.com/Galaxy/Storage/galaxy-2.0.db`. Kanso opens it read-only and reads
//! a handful of tables, the ones the widely used "GOG Galaxy Export Script" reads:
//! - `ProductPurchaseDates`: one row per game bought or added (`gameReleaseKey`);
//! - `GamePieces`: for each release key, pieces of description as JSON (`title`,
//!   `originalTitle`, `originalImages`, `dlcs`, ...), named through `GamePieceTypes`;
//! - `UserReleaseProperties` (`isHidden`), `GameTimes` (`minutesInGame`) and
//!   `LastPlayedDates` (`lastPlayedDate`);
//! - `InstalledBaseProducts` (`installationPath`), on a Mac, where there is no registry to say
//!   what is installed (see [`super::gog`]).
//!
//! A release key is `<platform>_<id>`: only `gog_` keys are read here. Nothing else of the
//! database is touched, and no table of it is ever written.

use crate::cleaner::clean_game_title;
use crate::models::GamePlatform;
use crate::owned::OwnedGame;
use crate::platform::Os;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Environment variable that points Kanso at a specific database file, for development and
/// end-to-end tests.
pub const GOG_GALAXY_DB_OVERRIDE_ENV: &str = "KANSO_GOG_GALAXY_DB";

const GOG_KEY_PREFIX: &str = "gog_";
/// SQL pattern for [`GOG_KEY_PREFIX`] (`_` is a wildcard in LIKE and has to be escaped).
const GOG_KEY_PATTERN: &str = r"gog\_%";

/// The database of the GOG Galaxy client on this PC, if there is one.
pub fn detect_gog_galaxy_db() -> Option<PathBuf> {
    if let Some(overridden) = std::env::var_os(GOG_GALAXY_DB_OVERRIDE_ENV) {
        let candidate = PathBuf::from(overridden);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    #[cfg(target_os = "windows")]
    {
        let program_data =
            std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        let path = PathBuf::from(program_data)
            .join("GOG.com")
            .join("Galaxy")
            .join("storage")
            .join("galaxy-2.0.db");
        path.is_file().then_some(path)
    }

    #[cfg(target_os = "macos")]
    {
        // One for all the users of the Mac. The capital counts on a disk that tells them apart
        let path = PathBuf::from("/Users/Shared/GOG.com/Galaxy/Storage/galaxy-2.0.db");
        path.is_file().then_some(path)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Opens Galaxy's database to read it, while Galaxy may be using it.
fn open_to_read(os: Os, path: &Path) -> rusqlite::Result<Connection> {
    let read_only = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let db = if os.is_mac() {
        let address = address_that_leaves_no_trace(path).ok_or(rusqlite::Error::InvalidPath(path.to_path_buf()))?;
        Connection::open_with_flags(address, read_only | OpenFlags::SQLITE_OPEN_URI)?
    } else {
        Connection::open_with_flags(path, read_only)?
    };
    // Galaxy may be writing: wait a moment rather than fail, never longer
    db.busy_timeout(Duration::from_millis(1500))?;
    Ok(db)
}

/// Galaxy keeps what it wrote last in a second file (`-wal`), with an index to it (`-shm`), and
/// removes both when it closes. SQLite makes them again for whoever opens the database, even
/// only to read it. On a Mac the folder is shared by all the users: files made there by Kanso
/// would belong to one of them, and could keep Galaxy from opening its own database for another.
/// So the two are read when they are there, and the database is read alone when they are not.
fn address_that_leaves_no_trace(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut header = [0u8; 20];
    std::fs::File::open(path).ok()?.read_exact(&mut header).ok()?;
    // The two "file format" bytes of the header: 2 is for a database that has a `-wal`
    let has_wal = header[18] == 2 || header[19] == 2;

    let mut wal = path.as_os_str().to_os_string();
    wal.push("-wal");
    let mut address = url::Url::from_file_path(path).ok()?;
    address.set_query(Some(if !has_wal {
        "mode=ro"
    } else if std::fs::metadata(wal).is_ok_and(|wal| wal.len() > 0) {
        // Fails when there is no index to read, after Galaxy crashed: it puts that right itself
        "mode=ro&readonly_shm=1"
    } else {
        "mode=ro&immutable=1"
    }));
    Some(address.to_string())
}

/// The games Galaxy has installed: GOG's number for each, and where it is. Add-ons are not in
/// this table. Like [`read_owned_gog_games`], anything unexpected gives no games.
pub fn read_installed_gog_games(os: Os, path: &Path) -> Vec<(u64, PathBuf)> {
    let read = || -> rusqlite::Result<Vec<(u64, PathBuf)>> {
        // The other columns change with the version of Galaxy
        Ok(open_to_read(os, path)?
            .prepare("SELECT productId, installationPath FROM InstalledBaseProducts ORDER BY productId")?
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))?
            .filter_map(Result::ok)
            .filter_map(|(id, folder)| Some((u64::try_from(id).ok()?, PathBuf::from(folder))))
            .collect())
    };
    read().unwrap_or_default()
}

/// The GOG games for `os` in the Galaxy database at `path`. A database that cannot be opened,
/// is busy or does not look as expected simply gives no games: it is read again at the next sync.
pub fn read_owned_gog_games(os: Os, path: &Path) -> Vec<OwnedGame> {
    read_database(os, path).unwrap_or_default()
}

fn read_database(os: Os, path: &Path) -> rusqlite::Result<Vec<OwnedGame>> {
    let db = open_to_read(os, path)?;

    let piece_types: HashMap<i64, String> = db
        .prepare("SELECT id, type FROM GamePieceTypes")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;

    let owned_keys: Vec<String> = db
        .prepare(
            "SELECT DISTINCT gameReleaseKey FROM ProductPurchaseDates
             WHERE gameReleaseKey LIKE ?1 ESCAPE '\\' ORDER BY gameReleaseKey",
        )?
        .query_map([GOG_KEY_PATTERN], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;

    // The pieces of every GOG release: (release key, piece type) -> JSON value
    let mut pieces: HashMap<(String, String), Value> = HashMap::new();
    let mut statement = db.prepare(
        "SELECT releaseKey, gamePieceTypeId, value FROM GamePieces
         WHERE releaseKey LIKE ?1 ESCAPE '\\'",
    )?;
    let mut rows = statement.query([GOG_KEY_PATTERN])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        let Some(kind) = piece_types.get(&row.get::<_, i64>(1)?) else {
            continue;
        };
        let text: Option<String> = row.get(2)?;
        if let Some(value) = text.and_then(|text| serde_json::from_str::<Value>(&text).ok()) {
            pieces.insert((key, kind.clone()), value);
        }
    }
    let piece = |key: &str, kind: &str| pieces.get(&(key.to_string(), kind.to_string()));

    // Downloadable content is listed by the game it belongs to
    let dlc_keys: HashSet<&str> = pieces
        .iter()
        .filter(|((_, kind), _)| kind == "dlcs")
        .filter_map(|(_, value)| value.get("dlcs")?.as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect();

    // The three tables below are extras: a Galaxy without them still gives its games
    let hidden: HashSet<String> = column_pairs(
        &db,
        "SELECT releaseKey, isHidden FROM UserReleaseProperties WHERE isHidden = 1",
    )
    .into_iter()
    .map(|(key, _)| key)
    .collect();
    let mut minutes: HashMap<String, u64> = HashMap::new();
    for (key, value) in column_pairs(&db, "SELECT releaseKey, minutesInGame FROM GameTimes") {
        *minutes.entry(key).or_default() += value.as_u64().unwrap_or(0);
    }
    let mut last_played: HashMap<String, u64> = HashMap::new();
    for (key, value) in column_pairs(
        &db,
        "SELECT gameReleaseKey, lastPlayedDate FROM LastPlayedDates",
    ) {
        if let Some(ts) = value.as_str().and_then(parse_timestamp_ms) {
            last_played
                .entry(key)
                .and_modify(|existing| *existing = (*existing).max(ts))
                .or_insert(ts);
        }
    }

    let mut games = Vec::new();
    for key in &owned_keys {
        let Some(product_id) = key
            .strip_prefix(GOG_KEY_PREFIX)
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        if dlc_keys.contains(key.as_str()) || hidden.contains(key) {
            continue;
        }
        if os.is_mac() {
            // What does not say which systems it runs on is listed, as on Windows
            let systems = ["osCompatibility", "storeOsCompatibility"].map(|kind| runs_on_a_mac(piece(key, kind)));
            if systems.contains(&Some(false)) && !systems.contains(&Some(true)) {
                continue;
            }
        }
        // "title" is what the user may have renamed the game to, "originalTitle" GOG's own
        let Some(title) = ["title", "originalTitle"].into_iter().find_map(|kind| {
            let title = piece(key, kind)?.get("title")?.as_str()?.trim();
            (!title.is_empty()).then(|| title.to_string())
        }) else {
            continue;
        };
        let cover = ["images", "originalImages"].into_iter().find_map(|kind| {
            let url = piece(key, kind)?.get("verticalCover")?.as_str()?.trim();
            url.starts_with("https://").then(|| url.to_string())
        });

        let mut owned = OwnedGame::new(
            GamePlatform::Gog,
            format!("gog:{product_id}"),
            &title,
            clean_game_title(&title),
            product_id.to_string(),
            None,
            cover,
        );
        owned.game.playtime_minutes = minutes
            .get(key)
            .filter(|total| **total > 0)
            .map(|total| u32::try_from(*total).unwrap_or(u32::MAX));
        owned.game.last_played_at = last_played.get(key).copied();
        games.push(owned);
    }
    Ok(games)
}

/// Whether a list of systems (`{"supported":[{"slug":"osx","name":"macOS"}, ...]}`) has the Mac
/// in it. `None`: there is no list, or it is empty.
fn runs_on_a_mac(systems: Option<&Value>) -> Option<bool> {
    let supported = systems?.get("supported")?.as_array().filter(|list| !list.is_empty())?;
    let is_mac = |name: &str| ["macos", "osx", "mac"].iter().any(|mac| name.trim().eq_ignore_ascii_case(mac));
    Some(supported.iter().any(|system| {
        system.as_object().is_some_and(|system| system.values().filter_map(Value::as_str).any(is_mac))
    }))
}

/// The rows of a two-column query as (text, JSON value); nothing when the table or one of
/// its columns is not there.
fn column_pairs(db: &Connection, sql: &str) -> Vec<(String, Value)> {
    let read = || -> rusqlite::Result<Vec<(String, Value)>> {
        db.prepare(sql)?
            .query_map([], |row| {
                let value = match row.get_ref(1)? {
                    rusqlite::types::ValueRef::Integer(number) => Value::from(number),
                    rusqlite::types::ValueRef::Real(number) => Value::from(number),
                    rusqlite::types::ValueRef::Text(text) => {
                        Value::from(String::from_utf8_lossy(text).into_owned())
                    }
                    _ => Value::Null,
                };
                Ok((row.get::<_, String>(0)?, value))
            })?
            .collect()
    };
    read().unwrap_or_default()
}

/// Milliseconds since the Unix epoch of a `YYYY-MM-DD HH:MM:SS` text (UTC), which is how
/// Galaxy writes the moment a game was last played. Anything else is not guessed at.
fn parse_timestamp_ms(text: &str) -> Option<u64> {
    let bytes = text.trim().as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<u64> {
        std::str::from_utf8(&bytes[from..to]).ok()?.parse().ok()
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Days from 1970-01-01 to the given date (proleptic Gregorian calendar)
    let (shifted_year, shifted_month) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = shifted_year / 400;
    let year_of_era = shifted_year % 400;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = (era * 146_097 + day_of_era).checked_sub(719_468)?;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A database with the tables and the kinds of rows Galaxy writes.
    pub(crate) fn sample_galaxy_db(path: &Path) {
        let db = Connection::open(path).unwrap();
        db.execute_batch(
            r#"
            CREATE TABLE GamePieceTypes (id INTEGER PRIMARY KEY, type TEXT NOT NULL);
            CREATE TABLE GamePieces (id INTEGER PRIMARY KEY, releaseKey TEXT NOT NULL,
                gamePieceTypeId INTEGER NOT NULL, userId INTEGER NOT NULL, value TEXT);
            CREATE TABLE ProductPurchaseDates (gameReleaseKey TEXT NOT NULL, userId INTEGER NOT NULL,
                purchaseDate TEXT);
            CREATE TABLE UserReleaseProperties (releaseKey TEXT NOT NULL, userId INTEGER NOT NULL,
                isHidden INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE GameTimes (releaseKey TEXT NOT NULL, userId INTEGER NOT NULL, minutesInGame INTEGER);
            CREATE TABLE LastPlayedDates (gameReleaseKey TEXT NOT NULL, userId INTEGER NOT NULL, lastPlayedDate TEXT);

            INSERT INTO GamePieceTypes (id, type) VALUES
                (11, 'originalTitle'), (12, 'title'), (13, 'originalImages'), (14, 'images'),
                (15, 'dlcs'), (16, 'meta'), (17, 'allGameReleases');

            INSERT INTO ProductPurchaseDates (gameReleaseKey, userId, purchaseDate) VALUES
                ('gog_1207664643', 1, '2020-01-01 10:00:00'),
                ('gog_1207664643', 1, '2020-01-01 10:00:00'),
                ('gog_1495134320', 1, '2021-05-05 10:00:00'),
                ('gog_1207666883', 1, '2021-05-05 10:00:00'),
                ('gog_2093619782', 1, '2022-02-02 10:00:00'),
                ('gog_1444444444', 1, '2022-02-02 10:00:00'),
                ('gog_notanumber', 1, '2022-02-02 10:00:00'),
                ('gog_1555555555', 1, '2022-02-02 10:00:00'),
                ('steam_620', 1, '2019-01-01 10:00:00'),
                ('epic_Fortnite', 1, '2019-01-01 10:00:00');

            INSERT INTO GamePieces (releaseKey, gamePieceTypeId, userId, value) VALUES
                ('gog_1207664643', 11, 1, '{"title":"The Witcher 3: Wild Hunt - Game of the Year Edition"}'),
                ('gog_1207664643', 12, 1, '{"title":null}'),
                ('gog_1207664643', 13, 1, '{"background":"https://images.gog.com/bg.webp","squareIcon":"https://images.gog.com/icon.webp","verticalCover":"https://images.gog.com/witcher3_glx_vertical_cover.webp?namespace=gamesdb"}'),
                ('gog_1207664643', 15, 1, '{"dlcs":["gog_1207666883"]}'),
                ('gog_1207664643', 16, 1, '{"genres":["Role-playing (RPG)","Adventure"],"themes":["Fantasy"],"releaseDate":1431993600}'),
                ('gog_1495134320', 11, 1, '{"title":"The Witcher 3: Wild Hunt"}'),
                ('gog_1495134320', 12, 1, '{"title":"Witcher 3 (my copy)"}'),
                ('gog_1495134320', 13, 1, '{"verticalCover":"https://images.gog.com/original.webp"}'),
                ('gog_1495134320', 14, 1, '{"verticalCover":"https://images.gog.com/chosen-by-the-user.webp"}'),
                ('gog_1495134320', 15, 1, '{"dlcs":null}'),
                ('gog_1207666883', 11, 1, '{"title":"The Witcher 3: Wild Hunt - Blood and Wine"}'),
                ('gog_2093619782', 11, 1, '{"title":"Cyberpunk 2077"}'),
                ('gog_2093619782', 13, 1, '{"verticalCover":"http://not-secure.example/cover.jpg"}'),
                ('gog_1444444444', 11, 1, '{"title":"Hidden By The User"}'),
                ('gog_1555555555', 11, 1, 'not json at all'),
                ('steam_620', 11, 1, '{"title":"Portal 2"}');

            INSERT INTO UserReleaseProperties (releaseKey, userId, isHidden) VALUES
                ('gog_1444444444', 1, 1), ('gog_2093619782', 1, 0);
            INSERT INTO GameTimes (releaseKey, userId, minutesInGame) VALUES
                ('gog_1207664643', 1, 6000), ('gog_1207664643', 2, 30), ('gog_2093619782', 1, 0);
            INSERT INTO LastPlayedDates (gameReleaseKey, userId, lastPlayedDate) VALUES
                ('gog_1207664643', 1, '2023-11-14 22:13:20'), ('gog_2093619782', 1, NULL),
                ('gog_1495134320', 1, 'yesterday');
            "#,
        )
        .unwrap();
    }

    #[test]
    fn lists_the_gog_games_of_a_galaxy_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("galaxy-2.0.db");
        sample_galaxy_db(&path);

        let games = read_owned_gog_games(Os::Windows, &path);
        let titles: Vec<&str> = games.iter().map(|owned| owned.game.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "The Witcher 3: Wild Hunt - Game of the Year Edition",
                "Witcher 3 (my copy)",
                "Cyberpunk 2077",
            ],
            "no DLC, nothing hidden, nothing nameless, no other store's games"
        );

        let witcher = &games[0].game;
        assert_eq!(witcher.id, "gog:1207664643");
        assert_eq!(witcher.clean_title, "The Witcher 3: Wild Hunt");
        assert_eq!(witcher.platform, GamePlatform::Gog);
        assert_eq!(witcher.platform_app_id.as_deref(), Some("1207664643"));
        assert!(!witcher.is_installed);
        assert_eq!(witcher.install_uri().as_deref(), Some("goggalaxy://openGameView/1207664643"));
        assert_eq!(
            witcher.cover_path.as_deref(),
            Some("https://images.gog.com/witcher3_glx_vertical_cover.webp?namespace=gamesdb")
        );
        assert_eq!(witcher.playtime_minutes, Some(6030), "every account's minutes on this PC");
        assert_eq!(witcher.last_played_at, Some(1_700_000_000_000));

        // The user's own name and artwork for the game win over GOG's
        assert_eq!(games[1].game.cover_path.as_deref(), Some("https://images.gog.com/chosen-by-the-user.webp"));
        assert_eq!(games[1].game.last_played_at, None, "an unknown date format is not guessed at");

        // Only secure addresses become covers; zero minutes is "never played"
        assert_eq!(games[2].game.cover_path, None);
        assert_eq!(games[2].game.playtime_minutes, None);
    }

    #[test]
    fn a_database_that_is_missing_or_something_else_gives_no_games() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_owned_gog_games(Os::Windows, &dir.path().join("nothing-here.db")).is_empty());

        let not_a_database = dir.path().join("text.db");
        std::fs::write(&not_a_database, "hello").unwrap();
        assert!(read_owned_gog_games(Os::Windows, &not_a_database).is_empty());

        // Another program's database: none of Galaxy's tables
        let other = dir.path().join("other.db");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE notes (text TEXT);").unwrap();
        assert!(read_owned_gog_games(Os::Windows, &other).is_empty());

        // A Galaxy without the optional tables still gives its games
        let bare = dir.path().join("bare.db");
        Connection::open(&bare)
            .unwrap()
            .execute_batch(
                r#"CREATE TABLE GamePieceTypes (id INTEGER PRIMARY KEY, type TEXT);
                   CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, value TEXT);
                   CREATE TABLE ProductPurchaseDates (gameReleaseKey TEXT);
                   INSERT INTO GamePieceTypes VALUES (1, 'originalTitle');
                   INSERT INTO ProductPurchaseDates VALUES ('gog_42');
                   INSERT INTO GamePieces VALUES ('gog_42', 1, '{"title":"Beneath a Steel Sky"}');"#,
            )
            .unwrap();
        let games = read_owned_gog_games(Os::Windows, &bare);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].game.id, "gog:42");
    }

    #[test]
    fn the_database_is_only_ever_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("galaxy-2.0.db");
        sample_galaxy_db(&path);
        let before = std::fs::read(&path).unwrap();
        read_owned_gog_games(Os::Windows, &path);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_mac_leaves_out_the_games_that_only_run_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("galaxy-2.0.db");
        sample_galaxy_db(&path);
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                r#"INSERT INTO GamePieceTypes (id, type) VALUES (18, 'osCompatibility'), (19, 'storeOsCompatibility');
                   INSERT INTO GamePieces (releaseKey, gamePieceTypeId, userId, value) VALUES
                    ('gog_1207664643', 18, 1, '{"supported":[{"slug":"windows","name":"Windows"}]}'),
                    ('gog_1207664643', 19, 1, '{"supported":[]}'),
                    ('gog_1495134320', 18, 1, '{"supported":[{"slug":"windows","name":"Windows"},{"slug":"osx","name":"macOS"}]}'),
                    ('gog_2093619782', 18, 1, '{"supported":null}');"#,
            )
            .unwrap();
        let titles = |os: Os| -> Vec<String> {
            read_owned_gog_games(os, &path).into_iter().map(|owned| owned.game.title).collect()
        };
        assert_eq!(titles(Os::MacOs), ["Witcher 3 (my copy)", "Cyberpunk 2077"], "the last says nothing about it");
        assert_eq!(titles(Os::Windows).len(), 3);
    }

    #[test]
    fn galaxy_says_what_it_installed_and_where() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("galaxy-2.0.db");
        sample_galaxy_db(&path);
        for os in [Os::MacOs, Os::Windows] {
            assert!(read_installed_gog_games(os, &path).is_empty(), "a Galaxy without the table");
        }
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE InstalledBaseProducts (productId INTEGER, generation INTEGER, installationPath TEXT);
                 INSERT INTO InstalledBaseProducts VALUES
                    (1423049311, 2, '/Applications/Cyberpunk 2077.app'), (7, 2, NULL), (-1, 2, '/Applications/Odd.app'),
                    (1207658930, 2, '/Applications/The Witcher.app');",
            )
            .unwrap();
        for os in [Os::MacOs, Os::Windows] {
            assert_eq!(
                read_installed_gog_games(os, &path),
                [
                    (1207658930, PathBuf::from("/Applications/The Witcher.app")),
                    (1423049311, PathBuf::from("/Applications/Cyberpunk 2077.app")),
                ]
            );
        }
        assert!(read_installed_gog_games(Os::MacOs, &dir.path().join("nothing-here.db")).is_empty());
        assert!(!dir.path().join("nothing-here.db").exists());
    }

    /// The names and the contents of the files in a folder. The index of a database that is open
    /// is only named: in a test, Galaxy and Kanso are one program, and SQLite shares it.
    #[cfg(unix)]
    fn files_in(folder: &Path) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                let contents = if name.ends_with("-shm") { Vec::new() } else { std::fs::read(entry.path()).unwrap() };
                (name, contents)
            })
            .collect();
        files.sort();
        files
    }

    #[cfg(unix)]
    #[test]
    fn a_mac_reads_the_database_of_a_running_galaxy_and_leaves_no_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        // Characters that mean something in an address
        let folder = dir.path().join("100% GOG? #1");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("galaxy-2.0.db");
        sample_galaxy_db(&path);
        let installed = |path: &Path| read_installed_gog_games(Os::MacOs, path).len();

        // Galaxy is open, and what it has just written is not in the database file yet
        let galaxy = Connection::open(&path).unwrap();
        galaxy.pragma_update(None, "journal_mode", "WAL").unwrap();
        galaxy
            .execute_batch(
                "CREATE TABLE InstalledBaseProducts (productId INTEGER, installationPath TEXT);
                 INSERT INTO InstalledBaseProducts VALUES (42, '/Applications/Sky.app');",
            )
            .unwrap();
        let names = |files: &[(String, Vec<u8>)]| files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        let before = files_in(&folder);
        assert_eq!(names(&before), ["galaxy-2.0.db", "galaxy-2.0.db-shm", "galaxy-2.0.db-wal"]);
        assert_eq!(installed(&path), 1);
        assert_eq!(read_owned_gog_games(Os::MacOs, &path).len(), 3);
        assert!(files_in(&folder) == before, "read, not touched");

        // Galaxy crashed and somebody tidied up: the rest of what it wrote cannot be read
        // without making a file, so nothing is said
        let crashed = dir.path().join("crashed");
        std::fs::create_dir_all(&crashed).unwrap();
        for name in ["galaxy-2.0.db", "galaxy-2.0.db-wal"] {
            std::fs::copy(folder.join(name), crashed.join(name)).unwrap();
        }
        let left = files_in(&crashed);
        assert_eq!(installed(&crashed.join("galaxy-2.0.db")), 0);
        assert!(files_in(&crashed) == left);
        // With the index still there it can
        std::fs::copy(folder.join("galaxy-2.0.db-shm"), crashed.join("galaxy-2.0.db-shm")).unwrap();
        let left = files_in(&crashed);
        assert_eq!(installed(&crashed.join("galaxy-2.0.db")), 1);
        assert!(files_in(&crashed) == left);

        // Galaxy goes on writing, then closes
        galaxy.execute_batch("INSERT INTO InstalledBaseProducts VALUES (43, '/Applications/Ice.app');").unwrap();
        assert_eq!(installed(&path), 2);
        drop(galaxy);
        let before = files_in(&folder);
        assert_eq!(names(&before), ["galaxy-2.0.db"]);
        assert_eq!(installed(&path), 2);
        assert!(files_in(&folder) == before, "no file made beside it");

        // A journal of the older kind, left there by who knows what, changes nothing
        std::fs::write(folder.join("galaxy-2.0.db-journal"), b"").unwrap();
        let before = files_in(&folder);
        assert_eq!(installed(&path), 2);
        assert!(files_in(&folder) == before);
    }

    #[cfg(unix)]
    #[test]
    fn a_mac_reads_a_galaxy_that_keeps_a_journal_instead() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("galaxy-2.0.db");
        sample_galaxy_db(&path);
        let galaxy = Connection::open(&path).unwrap();
        // In the middle of writing: what is not finished is not seen
        galaxy.execute_batch("BEGIN IMMEDIATE; DELETE FROM ProductPurchaseDates;").unwrap();
        let before = files_in(dir.path());
        assert_eq!(before.len(), 2, "the database and its journal");
        assert_eq!(read_owned_gog_games(Os::MacOs, &path).len(), 3);
        assert!(files_in(dir.path()) == before);
        galaxy.execute_batch("COMMIT;").unwrap();
        assert!(read_owned_gog_games(Os::MacOs, &path).is_empty());
        assert_eq!(files_in(dir.path()).len(), 1);
    }

    #[test]
    fn reads_galaxys_timestamps() {
        assert_eq!(parse_timestamp_ms("1970-01-01 00:00:00"), Some(0));
        assert_eq!(parse_timestamp_ms("2023-11-14 22:13:20"), Some(1_700_000_000_000));
        assert_eq!(parse_timestamp_ms("2024-02-29 12:00:00.123"), Some(1_709_208_000_000));
        assert_eq!(parse_timestamp_ms("2024-13-01 00:00:00"), None);
        assert_eq!(parse_timestamp_ms("14/11/2023"), None);
        assert_eq!(parse_timestamp_ms(""), None);
    }

    /// Run by hand against a real database:
    /// `KANSO_GOG_GALAXY_DB=/path/galaxy-2.0.db cargo test -p kanso-core real_galaxy_db -- --nocapture`
    #[test]
    fn real_galaxy_db_when_one_is_provided() {
        let Some(path) = std::env::var_os(GOG_GALAXY_DB_OVERRIDE_ENV) else {
            return;
        };
        let games = read_database(Os::HERE, Path::new(&path)).expect("a real database reads");
        println!("{} GOG games", games.len());
        for owned in games.iter().take(12) {
            let game = &owned.game;
            println!("  {} | {} | {:?} | {:?} min", game.id, game.title, game.cover_path, game.playtime_minutes);
        }
        assert!(!games.is_empty());
    }
}
