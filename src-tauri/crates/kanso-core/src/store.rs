use crate::cleaner::{clean_game_title, is_placeholder_title};
use crate::db::{sort_games_by_title, LibraryDb};
use crate::gamepass::is_catalog_entry;
use crate::i18n::{Lang, T};
use crate::metadata::{
    canonical_genre_key, dedup_custom_genres_against, remove_existing_cover_variants,
    sanitize_filename_id, title_key, translate_genre, translate_known_genres,
};
use crate::models::{
    now_timestamp_ms, sanitize_game_notes, sanitize_launch_args, sanitize_launch_profiles,
    DetectedGame, GameManualUpdate, GamePlatform, GameStatus, PlaySession, ScanReport,
};
use crate::playtime::measured_minutes;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

/// In-memory view of the library with the rules for merging scans, manual edits and
/// automatic metadata. Persistence lives in [`LibraryDb`].
#[derive(Debug, Clone, Default)]
pub struct LibraryStore {
    pub games: Vec<DetectedGame>,
}

/// Something the user did with the game, which outlives its installation.
/// Most genres a user adds to one game, and the longest a genre's name gets.
const MAX_CUSTOM_GENRES: usize = 24;
const MAX_GENRE_CHARS: usize = 40;

fn clean_genre_label(raw: &str, max_chars: Option<usize>) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let iter = collapsed.chars().filter(|c| !c.is_control());
    match max_chars {
        Some(limit) => iter.take(limit).collect(),
        None => iter.collect(),
    }
}

fn has_user_data(game: &DetectedGame) -> bool {
    game.is_favorite
        || game.status.is_some()
        || !game.custom_genres.is_empty()
        || game.notes.is_some()
        || game.launch_args.is_some()
        || !game.launch_profiles.is_empty()
        || game.custom_override
        || game.play_count > 0
        || game.playtime_minutes.is_some_and(|minutes| minutes > 0)
}

fn path_is_inside_folder(candidate_key: &str, folder_key: &str) -> bool {
    !folder_key.is_empty()
        && (candidate_key == folder_key
            || candidate_key
                .strip_prefix(folder_key)
                .is_some_and(|rest| rest.starts_with('/')))
}

/// Returns IDs of `Standalone` games that belonged to custom folders or custom `.exe` paths
/// removed between `(previous_folders, previous_executables)` and `(next_folders, next_executables)`
/// and are no longer covered by any remaining custom folder or executable entry.
pub fn standalone_ids_orphaned_by_config_change(
    games: &[DetectedGame],
    previous_folders: &[String],
    previous_executables: &[String],
    next_folders: &[String],
    next_executables: &[String],
) -> Vec<String> {
    use crate::scanner::standalone::{normalize_path_key, settings_path_key};

    let next_folder_keys: Vec<String> = next_folders
        .iter()
        .map(|p| settings_path_key(p))
        .filter(|k| !k.is_empty())
        .collect();
    let next_exe_keys: HashSet<String> = next_executables
        .iter()
        .map(|p| settings_path_key(p))
        .filter(|k| !k.is_empty())
        .collect();

    let removed_folder_keys: Vec<String> = previous_folders
        .iter()
        .map(|p| settings_path_key(p))
        .filter(|k| !k.is_empty() && !next_folder_keys.contains(k))
        .collect();
    let removed_exe_keys: HashSet<String> = previous_executables
        .iter()
        .map(|p| settings_path_key(p))
        .filter(|k| !k.is_empty() && !next_exe_keys.contains(k))
        .collect();

    if removed_folder_keys.is_empty() && removed_exe_keys.is_empty() {
        return Vec::new();
    }

    let mut orphaned = Vec::new();
    for game in games {
        if game.platform != GamePlatform::Standalone {
            continue;
        }
        let exe_key = game
            .executable_path
            .as_deref()
            .map(normalize_path_key)
            .filter(|k| !k.is_empty());
        let dir_key = normalize_path_key(&game.install_dir);

        let still_covered = exe_key.as_ref().is_some_and(|ek| {
            next_exe_keys.contains(ek)
                || next_folder_keys
                    .iter()
                    .any(|fk| path_is_inside_folder(ek, fk))
        }) || (!dir_key.is_empty()
            && next_folder_keys
                .iter()
                .any(|fk| path_is_inside_folder(&dir_key, fk)));
        if still_covered {
            continue;
        }

        let belonged_to_removed = exe_key.as_ref().is_some_and(|ek| {
            removed_exe_keys.contains(ek)
                || removed_folder_keys
                    .iter()
                    .any(|fk| path_is_inside_folder(ek, fk))
        }) || (!dir_key.is_empty()
            && removed_folder_keys
                .iter()
                .any(|fk| path_is_inside_folder(&dir_key, fk)));
        if belonged_to_removed {
            orphaned.push(game.id.clone());
        }
    }
    orphaned
}

fn is_kept_cover(path: &str) -> bool {
    path.starts_with("https://") || Path::new(path).is_file()
}

fn is_numeric_app_id(raw: Option<&str>) -> bool {
    raw.map(str::trim)
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

fn normalized_rom_key(path: Option<&str>) -> Option<String> {
    let raw = path?.trim();
    if raw.is_empty() {
        return None;
    }
    Some(raw.replace('\\', "/").to_lowercase())
}

/// What two entries of the same platform share when they are one game under two ids: the file of an
/// emulated game, the title of any other. A store account or a client's records can know a game by
/// a different id than the scanner does, and an emulated game's id moves when a custom emulator
/// becomes a built-in one. `None` for a game that only its id tells: Steam's, a loose executable, a
/// plugin's.
fn key_beyond_id(game: &DetectedGame) -> Option<String> {
    match game.platform {
        GamePlatform::Standalone | GamePlatform::Steam | GamePlatform::Plugin => None,
        GamePlatform::Emulator => normalized_rom_key(game.executable_path.as_deref()),
        _ => Some(title_key(&game.clean_title)).filter(|title| !title.is_empty()),
    }
}

/// Whether the game was played, or written about: what no one could take apart again if it went to
/// another game.
fn has_a_past(game: &DetectedGame) -> bool {
    game.notes.is_some() || game.playtime_minutes.is_some_and(|minutes| minutes > 0)
}

/// The minutes of a game that no session of `measured` accounts for: those of before Kanso kept the
/// sessions. Playing on this PC does not change them.
fn minutes_without_sessions(game: &DetectedGame, measured: &HashMap<&str, u32>) -> u32 {
    let measured = measured.get(game.id.as_str()).copied().unwrap_or(0);
    game.playtime_minutes.unwrap_or(0).saturating_sub(measured)
}

/// The games each play session is of, by its start and its source. They are more than one when Kanso
/// found them running at the same look, which gives them the same start.
fn games_by_session(sessions: &[PlaySession]) -> HashMap<(u64, &str), BTreeSet<&str>> {
    let mut games: HashMap<(u64, &str), BTreeSet<&str>> = HashMap::new();
    for session in sessions {
        games.entry((session.started_at, session.source.trim())).or_default().insert(session.game_id.trim());
    }
    games
}

/// Whether the store numbers the two games, and differently: they are two games then, whatever their
/// titles say ("BioShock Remastered" and "BioShock" share a `clean_title`).
fn are_numbered_apart(a: &DetectedGame, b: &DetectedGame) -> bool {
    is_numeric_app_id(a.platform_app_id.as_deref())
        && is_numeric_app_id(b.platform_app_id.as_deref())
        && a.platform_app_id != b.platform_app_id
}

fn is_unc_path(path: &str) -> bool {
    crate::models::is_unc_path_str(path)
}

const MAX_LOCAL_COVER_BYTES: u64 = 20 * 1024 * 1024;

fn sniff_image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

impl LibraryStore {
    /// Reads the whole library from the database.
    pub fn load(db: &LibraryDb) -> Result<Self, String> {
        Ok(Self {
            games: db.load_games()?,
        })
    }

    /// Atomically makes the database match this store (used after a scan, which can both add
    /// and remove games). Single-game changes go through [`LibraryDb::upsert_game`] instead.
    pub fn save_all(&self, db: &mut LibraryDb) -> Result<(), String> {
        db.replace_all_games(&self.games)
    }

    /// Merges freshly scanned games with cached metadata, covers, favorites, and user overrides.
    pub fn merge_with_scan(&mut self, report: ScanReport) -> ScanReport {
        self.merge_with_scan_tracking_renames(report).0
    }

    /// Same as [`Self::merge_with_scan`], also returning `(old_id, new_id)` pairs whenever an
    /// installed game took over a previously uninstalled entry so play sessions and plugin cache
    /// can move with it.
    pub fn merge_with_scan_tracking_renames(
        &mut self,
        mut report: ScanReport,
    ) -> (ScanReport, Vec<(String, String)>) {
        let mut seen_incoming_ids: HashSet<String> = HashSet::new();
        report
            .games
            .retain(|g| seen_incoming_ids.insert(g.id.clone()));

        let existing_by_id: HashMap<String, DetectedGame> = self
            .games
            .iter()
            .cloned()
            .map(|g| (g.id.clone(), g))
            .collect();

        for scanned in &mut report.games {
            if let Some(cached) = existing_by_id.get(&scanned.id) {
                scanned.steamgriddb_id = cached.steamgriddb_id;
                scanned.cover_path = cached
                    .cover_path
                    .clone()
                    .filter(|p| is_kept_cover(p));
                if scanned.launch_uri.is_none() {
                    scanned.launch_uri = cached.launch_uri.clone();
                }
                scanned.short_description = cached.short_description.clone();
                scanned.genres = cached.genres.clone();
                scanned.app_type = cached.app_type.clone();
                scanned.is_favorite = cached.is_favorite;
                scanned.is_hidden = cached.is_hidden;
                scanned.metadata_synced = cached.metadata_synced;
                scanned.metadata_attempted_at = cached.metadata_attempted_at;
                // The scan brings what the game's client recorded (Steam); a launch from
                // Kanso may be more recent than that, and a secondary account with 0 minutes
                // must never wipe hours already recorded.
                scanned.last_played_at = scanned.last_played_at.max(cached.last_played_at);
                scanned.playtime_minutes = scanned.playtime_minutes.max(cached.playtime_minutes);
                scanned.status = cached.status;
                scanned.custom_genres = cached.custom_genres.clone();
                scanned.notes = cached.notes.clone();
                scanned.launch_args = cached.launch_args.clone();
                scanned.launch_profiles = cached.launch_profiles.clone();
                scanned.active_launch_profile = cached.active_launch_profile.clone();
                // Counts come from the Steam client's cache, which may be missing for a while
                if scanned.achievements_total.is_none() {
                    scanned.achievements_unlocked = cached.achievements_unlocked;
                    scanned.achievements_total = cached.achievements_total;
                }
                scanned.steam_store_appid = cached.steam_store_appid.clone();
                scanned.play_count = cached.play_count;
                scanned.metadata_lang = cached.metadata_lang.clone();
                scanned.tags = cached.tags.clone();
                scanned.tags_lang = cached.tags_lang.clone();
                scanned.custom_override = cached.custom_override;
                scanned.custom_launch = cached.custom_launch;
                scanned.updated_at = cached.updated_at;

                // A cached `appid_<id>` (written by versions that trusted Steam's placeholder
                // name) is never worth keeping: the freshly scanned title always beats it.
                let cached_title_usable = !is_placeholder_title(&cached.title);

                if cached.custom_override {
                    if cached_title_usable {
                        scanned.title = cached.title.clone();
                        scanned.clean_title = cached.clean_title.clone();
                        scanned.title_provisional = cached.title_provisional;
                    }
                } else if scanned.title_provisional
                    && cached_title_usable
                    && !cached.title_provisional
                {
                    // The official name was already resolved online by a previous sync:
                    // keep it instead of falling back to the install-folder guess again.
                    scanned.title = cached.title.clone();
                    scanned.clean_title = cached.clean_title.clone();
                    scanned.title_provisional = false;
                }
                if (cached.custom_launch && cached.executable_path.is_some())
                    || (!cached.custom_launch
                        && scanned.launch_uri.is_none()
                        && scanned.executable_path.is_none())
                {
                    scanned.executable_path = cached.executable_path.clone();
                }

                // An emulated game is known by the name the scan reads from its files. When
                // that name changes (Kanso learnt to read the game's title file, the file was
                // renamed) the cover and description found under the old name belonged to
                // another game: they are looked up again. A game the user edited is theirs.
                if scanned.platform == GamePlatform::Emulator
                    && !cached.custom_override
                    && cached.title != scanned.title
                {
                    scanned.steamgriddb_id = None;
                    scanned.cover_path = None;
                    scanned.short_description = None;
                    scanned.genres = Vec::new();
                    scanned.tags = Vec::new();
                    scanned.tags_lang = None;
                    scanned.steam_store_appid = None;
                    scanned.metadata_synced = false;
                    scanned.metadata_attempted_at = 0;
                }
            }
        }

        // Games that were in the library and are no longer on disk stay, marked as not
        // installed: their status, hours and place in the statistics are the user's, and a
        // store game can be installed again. A loose executable from a custom folder with
        // nothing attached to it is simply gone.
        let on_disk: HashSet<&str> = report.games.iter().map(|g| g.id.as_str()).collect();
        let gone: Vec<DetectedGame> = self
            .games
            .iter()
            .filter(|game| !on_disk.contains(game.id.as_str()))
            .filter(|game| {
                // A loose executable, or a game file of an emulator, that is no longer there
                // and that the user never touched is simply gone
                !matches!(game.platform, GamePlatform::Standalone | GamePlatform::Emulator)
                    || has_user_data(game)
            })
            .cloned()
            .map(|mut game| {
                // A plugin's game was never looked for on disk: whether it can be started
                // is what its plugin says, and the scan leaves it as it is
                if game.platform != GamePlatform::Plugin {
                    game.is_installed = false;
                    // Nothing on disk says a version any more
                    game.version = None;
                }
                game
            })
            .collect();

        // A game found on disk may already be in the library as not installed under another id
        let mut taken_over: HashSet<String> = HashSet::new();
        let mut renames: Vec<(String, String)> = Vec::new();
        for scanned in &mut report.games {
            if existing_by_id.contains_key(&scanned.id) {
                continue;
            }
            let Some(key) = key_beyond_id(scanned) else {
                continue;
            };
            let twin = gone.iter().find(|absent| {
                absent.platform == scanned.platform
                    && !are_numbered_apart(absent, scanned)
                    && !taken_over.contains(&absent.id)
                    && key_beyond_id(absent).as_ref() == Some(&key)
            });
            if let Some(twin) = twin {
                scanned.status = twin.status;
                scanned.custom_genres = twin.custom_genres.clone();
                scanned.notes = twin.notes.clone();
                scanned.launch_args = twin.launch_args.clone();
                scanned.launch_profiles = twin.launch_profiles.clone();
                scanned.active_launch_profile = twin.active_launch_profile.clone();
                scanned.is_favorite = twin.is_favorite;
                scanned.is_hidden = twin.is_hidden;
                scanned.playtime_minutes = scanned.playtime_minutes.max(twin.playtime_minutes);
                scanned.last_played_at = scanned.last_played_at.max(twin.last_played_at);
                scanned.play_count = twin.play_count;
                if scanned.cover_path.is_none() {
                    scanned.cover_path = twin.cover_path.clone().filter(|p| is_kept_cover(p));
                }
                if scanned.launch_uri.is_none() {
                    scanned.launch_uri = twin.launch_uri.clone();
                }
                if twin.custom_launch && twin.executable_path.is_some() {
                    scanned.custom_launch = true;
                    scanned.executable_path = twin.executable_path.clone();
                } else if scanned.executable_path.is_none() {
                    scanned.executable_path = twin.executable_path.clone();
                }
                if scanned.achievements_total.is_none() {
                    scanned.achievements_unlocked = twin.achievements_unlocked;
                    scanned.achievements_total = twin.achievements_total;
                }
                scanned.short_description = twin.short_description.clone();
                scanned.genres = twin.genres.clone();
                scanned.metadata_lang = twin.metadata_lang.clone();
                scanned.tags = twin.tags.clone();
                scanned.tags_lang = twin.tags_lang.clone();
                scanned.steam_store_appid = twin.steam_store_appid.clone();
                scanned.steamgriddb_id = twin.steamgriddb_id;
                scanned.app_type = twin.app_type.clone();
                scanned.metadata_synced = twin.metadata_synced;
                scanned.metadata_attempted_at = twin.metadata_attempted_at;
                scanned.custom_override = twin.custom_override;
                if twin.custom_override && !is_placeholder_title(&twin.title) {
                    scanned.title = twin.title.clone();
                    scanned.clean_title = twin.clean_title.clone();
                    scanned.title_provisional = twin.title_provisional;
                }
                taken_over.insert(twin.id.clone());
                renames.push((twin.id.clone(), scanned.id.clone()));
            }
        }
        let gone = gone.into_iter().filter(|absent| !taken_over.contains(&absent.id));
        report.games.extend(gone);

        sort_games_by_title(&mut report.games);

        self.games = report.games.clone();
        (report, renames)
    }

    /// The games of a backup, `games`, that the library has under another id: from the id in the
    /// backup to the one here. A scan may have moved them since, or this PC may have known them by
    /// that id from the start. `history` has the play sessions here, `sessions` those of the backup.
    ///
    /// Only a game whose id is not here is looked for, and only among those whose id is not in the
    /// backup: two entries that were already apart on one side stay apart. Going to the wrong game
    /// is worse than coming back twice, so an edition ("Remastered") goes to another one only if
    /// nothing says that they are two, or if they have the same past.
    pub fn ids_of_moved_games(
        &self,
        history: &[PlaySession],
        games: &[DetectedGame],
        sessions: &[PlaySession],
    ) -> HashMap<String, String> {
        let here: HashSet<&str> = self.games.iter().map(|game| game.id.as_str()).collect();
        let there: HashSet<&str> = games.iter().map(|game| game.id.as_str()).collect();
        let mut by_id: HashMap<&str, &DetectedGame> = HashMap::new();
        let mut by_key: HashMap<(&str, String), Vec<&DetectedGame>> = HashMap::new();
        for game in self.games.iter().filter(|game| !there.contains(game.id.as_str())) {
            if let Some(key) = key_beyond_id(game) {
                by_id.insert(&game.id, game);
                by_key.entry((game.platform.as_str(), key)).or_default().push(game);
            }
        }
        let mut unknown: Vec<(&DetectedGame, String)> = games
            .iter()
            .filter(|game| !here.contains(game.id.as_str()))
            .filter_map(|game| Some((game, key_beyond_id(game)?)))
            .collect();
        if by_id.is_empty() || unknown.is_empty() {
            return HashMap::new();
        }

        // A hidden entry may be the double of another one: the one in sight chooses first
        unknown.sort_by_key(|(game, _)| game.is_hidden);

        // Kanso dates a session to the millisecond: one that both sides have is of the same game,
        // if it is of one game alone. If it is of two, the title has to say which is which
        let (played_here, played_there) = (games_by_session(history), games_by_session(sessions));
        type Played<'a> = HashMap<&'a str, Vec<&'a DetectedGame>>;
        let (mut by_session, mut by_lone_session) = (Played::new(), Played::new());
        for session in sessions {
            let start = (session.started_at, session.source.trim());
            let Some(ids) = played_here.get(&start) else {
                continue;
            };
            let entries = ids.iter().filter_map(|id| by_id.get(id).copied());
            if ids.len() == 1 && played_there[&start].len() == 1 {
                by_lone_session.entry(session.game_id.trim()).or_default().extend(entries.clone());
            }
            by_session.entry(session.game_id.trim()).or_default().extend(entries);
        }

        // What the Game Pass catalog brought leaves with it: no place for the hours of a game
        let may_be_one = |game: &DetectedGame, entry: &DetectedGame| {
            !are_numbered_apart(game, entry) && (is_catalog_entry(game) || !is_catalog_entry(entry))
        };
        let same_key = |game: &DetectedGame, entry: &DetectedGame| key_beyond_id(game) == key_beyond_id(entry);
        let same_name = |game: &DetectedGame, entry: &DetectedGame| match game.platform {
            GamePlatform::Emulator => same_key(game, entry),
            _ => may_be_one(game, entry) && title_key(&game.title) == title_key(&entry.title),
        };
        // A scan or an earlier restore may have given what one has to the other
        let (measured_here, measured_there) = (measured_minutes(history), measured_minutes(sessions));
        let have_the_same_past = |game: &DetectedGame, entry: &DetectedGame| match (&game.notes, &entry.notes) {
            (Some(notes), Some(notes_here)) => notes == notes_here,
            _ => {
                let minutes = minutes_without_sessions(game, &measured_there);
                minutes > 0 && minutes == minutes_without_sessions(entry, &measured_here)
            }
        };
        let same_but_for_the_edition = |game: &DetectedGame, entry: &DetectedGame| {
            may_be_one(game, entry)
                && (have_the_same_past(game, entry)
                    || !(game.is_installed && entry.is_installed)
                        && !(has_a_past(game) && has_a_past(entry))
                        && game.is_hidden == entry.is_hidden)
        };
        // The surest first, so that each entry goes to the game it suits best. Each rule has the
        // entries it looks among: those with a session in common, or else those with the same key
        type Rule<'a> = &'a dyn Fn(&DetectedGame, &DetectedGame) -> bool;
        let rules: [(Option<&Played>, Rule); 5] = [
            (Some(&by_session), &same_name),
            (Some(&by_session), &same_key),
            (Some(&by_lone_session), &|_, _| true),
            (None, &same_name),
            (None, &same_but_for_the_edition),
        ];

        let mut moved: HashMap<String, String> = HashMap::new();
        let mut taken: HashSet<&str> = HashSet::new();
        for (played, is_same) in rules {
            for (game, key) in &unknown {
                if moved.contains_key(&game.id) {
                    continue;
                }
                let entries = match played {
                    Some(played) => played.get(game.id.as_str()),
                    None => by_key.get(&(game.platform.as_str(), key.clone())),
                };
                let suitable = entries.into_iter().flatten().filter(|entry| {
                    entry.platform == game.platform
                        && !taken.contains(entry.id.as_str())
                        && is_same(game, entry)
                });
                if let Some(entry) = suitable.min_by_key(|entry| entry.is_hidden != game.is_hidden) {
                    taken.insert(&entry.id);
                    moved.insert(game.id.clone(), entry.id.clone());
                }
            }
        }
        moved
    }

    pub fn get_game_mut(&mut self, game_id: &str) -> Option<&mut DetectedGame> {
        self.games.iter_mut().find(|g| g.id == game_id)
    }

    pub fn upsert_game(&mut self, updated: DetectedGame) {
        if let Some(slot) = self.games.iter_mut().find(|g| g.id == updated.id) {
            *slot = updated;
        } else {
            self.games.push(updated);
        }
        sort_games_by_title(&mut self.games);
    }

    /// Writes back a game whose metadata was refreshed outside the store lock (slow HTTP work),
    /// keeping whatever the user changed in the meantime. Returns the game as stored, or `None`
    /// when the write is dropped: the game left the library, or the user saved a manual
    /// override while an automatic sync was still in flight.
    ///
    /// `auto_hide` is set when this very lookup classified the app as a non-game (soundtrack,
    /// DLC, ...): that is the only way a sync may change a game's visibility.
    pub fn commit_enriched_game(
        &mut self,
        enriched: DetectedGame,
        auto_hide: bool,
    ) -> Option<DetectedGame> {
        let base_updated_at = enriched.updated_at;
        self.commit_enriched_game_from(enriched, base_updated_at, auto_hide)
    }

    /// Same as [`Self::commit_enriched_game`], comparing `existing.updated_at` against the
    /// `base_updated_at` snapshot taken *before* `enrich_game_automatically` ran (since
    /// enrichment advances `enriched.updated_at` when metadata changes).
    pub fn commit_enriched_game_from(
        &mut self,
        mut enriched: DetectedGame,
        base_updated_at: u64,
        auto_hide: bool,
    ) -> Option<DetectedGame> {
        let existing = self.games.iter().find(|g| g.id == enriched.id)?;
        if existing.updated_at > base_updated_at
            || (existing.custom_override && !enriched.custom_override)
        {
            return None;
        }
        // User-owned state may have changed while the HTTP requests were in flight
        enriched.is_favorite = existing.is_favorite;
        enriched.last_played_at = existing.last_played_at;
        enriched.playtime_minutes = existing.playtime_minutes;
        enriched.status = existing.status;
        enriched.notes = existing.notes.clone();
        enriched.launch_args = existing.launch_args.clone();
        enriched.launch_profiles = existing.launch_profiles.clone();
        enriched.active_launch_profile = existing.active_launch_profile.clone();
        enriched.custom_genres =
            dedup_custom_genres_against(&existing.custom_genres, &enriched.genres);
        // What the scan read from disk, not something a lookup online knows
        enriched.is_installed = existing.is_installed;
        enriched.install_dir = existing.install_dir.clone();
        enriched.platform_app_id = existing.platform_app_id.clone();
        enriched.launch_uri = existing.launch_uri.clone();
        enriched.executable_path = existing.executable_path.clone();
        enriched.custom_launch = existing.custom_launch;
        enriched.version = existing.version.clone();
        enriched.is_family_shared = existing.is_family_shared;
        enriched.achievements_unlocked = existing.achievements_unlocked;
        enriched.achievements_total = existing.achievements_total;
        enriched.play_count = existing.play_count;
        enriched.is_hidden = existing.is_hidden || auto_hide;
        self.upsert_game(enriched.clone());
        Some(enriched)
    }

    /// Marks or unmarks a game as favorite. Unlike [`Self::apply_manual_update`] this is not a
    /// metadata override: automatic sync keeps managing the game.
    pub fn set_favorite(&mut self, game_id: &str, is_favorite: bool) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.is_favorite = is_favorite;
        Ok(game.clone())
    }

    /// Hides a game from the library (or shows it again). Like a favorite, not an override.
    pub fn set_hidden(&mut self, game_id: &str, is_hidden: bool) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.is_hidden = is_hidden;
        Ok(game.clone())
    }

    /// Sets or clears where the user stands with a game.
    pub fn set_status(
        &mut self,
        game_id: &str,
        status: Option<GameStatus>,
    ) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.status = status;
        Ok(game.clone())
    }

    /// Sets or clears personal notes written on a game's sheet without freezing automatic
    /// metadata synchronization.
    pub fn set_notes(&mut self, game_id: &str, notes: Option<&str>) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.notes = sanitize_game_notes(notes);
        Ok(game.clone())
    }

    /// Selects or clears the active launch profile for `game_id` (`None` reverts to the game's
    /// default launch configuration) without freezing automatic metadata synchronization.
    pub fn set_active_launch_profile(
        &mut self,
        game_id: &str,
        profile_id: Option<&str>,
    ) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.active_launch_profile = profile_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .and_then(|id| {
                game.launch_profiles
                    .iter()
                    .find(|p| p.id.eq_ignore_ascii_case(id))
                    .map(|p| p.id.clone())
            });
        Ok(game.clone())
    }

    /// Sets the genres the user gives a game besides its store's own: plain names, each once
    /// (even across languages or aliases), and none that the game already has from its store.
    pub fn set_custom_genres(&mut self, game_id: &str, genres: &[String]) -> Result<DetectedGame, String> {
        self.set_custom_genres_opt_lang(game_id, genres, None)
    }

    /// Same as [`Self::set_custom_genres`], normalizing recognized genres into `lang` so typing
    /// a genre in another language never creates duplicates.
    pub fn set_custom_genres_in_lang(
        &mut self,
        game_id: &str,
        genres: &[String],
        lang: Lang,
    ) -> Result<DetectedGame, String> {
        self.set_custom_genres_opt_lang(game_id, genres, Some(lang))
    }

    fn set_custom_genres_opt_lang(
        &mut self,
        game_id: &str,
        genres: &[String],
        lang: Option<Lang>,
    ) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        let mut seen: HashSet<String> = game
            .genres
            .iter()
            .map(|genre| canonical_genre_key(genre))
            .filter(|key| !key.is_empty())
            .collect();
        game.custom_genres = genres
            .iter()
            .filter_map(|genre| {
                let cleaned = clean_genre_label(genre, Some(MAX_GENRE_CHARS));
                if cleaned.is_empty() {
                    return None;
                }
                let normalized = lang
                    .and_then(|l| translate_genre(&cleaned, l))
                    .map(ToString::to_string)
                    .unwrap_or(cleaned);
                let key = canonical_genre_key(&normalized);
                (!key.is_empty() && seen.insert(key)).then_some(normalized)
            })
            .take(MAX_CUSTOM_GENRES)
            .collect();
        Ok(game.clone())
    }

    /// Records a successful launch for the "recently played" view.
    pub fn record_launch(&mut self, game_id: &str, now_ms: u64) -> Result<DetectedGame, String> {
        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };
        game.last_played_at = Some(now_ms);
        game.play_count = game.play_count.saturating_add(1);
        Ok(game.clone())
    }

    /// Applies manual edits (title, executable path, genres, description, favorite) to a single game.
    pub fn apply_manual_update(&mut self, payload: GameManualUpdate) -> Result<DetectedGame, String> {
        self.apply_manual_update_opt_lang(payload, None)
    }

    /// Same as [`Self::apply_manual_update`], normalizing recognized genres into `lang` so
    /// manual edits never introduce cross-language duplicates.
    pub fn apply_manual_update_in_lang(
        &mut self,
        payload: GameManualUpdate,
        lang: Lang,
    ) -> Result<DetectedGame, String> {
        self.apply_manual_update_opt_lang(payload, Some(lang))
    }

    fn apply_manual_update_opt_lang(
        &mut self,
        payload: GameManualUpdate,
        lang: Option<Lang>,
    ) -> Result<DetectedGame, String> {
        let cleaned_exe = match payload
            .executable_path
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
        {
            Some(path) if !crate::models::is_absolute_local_path(&path) => {
                return Err(format!("{}: {path}", T::ExeNotFound.s()));
            }
            other => other,
        };

        let Some(game) = self.get_game_mut(&payload.id) else {
            return Err(format!("{}: {}", T::GameNotFound.s(), payload.id));
        };

        let trimmed_title = payload.title.trim();
        if !trimmed_title.is_empty() {
            game.title = trimmed_title.to_string();
            game.clean_title = clean_game_title(trimmed_title);
            // The user has seen and confirmed (or rewritten) the title
            game.title_provisional = false;
        }

        if let Some(raw_notes) = payload.notes.as_deref() {
            game.notes = sanitize_game_notes(Some(raw_notes));
        }

        if let Some(raw_args) = payload.launch_args.as_deref() {
            game.launch_args = sanitize_launch_args(Some(raw_args));
        }

        if let Some(raw_profiles) = payload.launch_profiles.as_deref() {
            game.launch_profiles = sanitize_launch_profiles(raw_profiles);
        }

        if let Some(raw_active) = payload.active_launch_profile.as_deref() {
            let trimmed = raw_active.trim();
            game.active_launch_profile = if trimmed.is_empty() {
                None
            } else {
                game.launch_profiles
                    .iter()
                    .find(|p| p.id.eq_ignore_ascii_case(trimmed))
                    .map(|p| p.id.clone())
            };
        } else if let Some(current_id) = game.active_launch_profile.as_deref() {
            if !game
                .launch_profiles
                .iter()
                .any(|p| p.id.eq_ignore_ascii_case(current_id))
            {
                game.active_launch_profile = None;
            }
        }

        let previous_exe = game.executable_path.clone();
        let direct_exe_store = matches!(
            game.platform,
            GamePlatform::Xbox
                | GamePlatform::BattleNet
                | GamePlatform::Amazon
                | GamePlatform::Rockstar
                | GamePlatform::Riot
                | GamePlatform::HoYoPlay
        );
        // Preserve a scanner-detected executable when the user leaves the field empty (e.g.
        // editing title/genres on a store game), while allowing an explicit clear when a custom
        // override (`custom_launch`) was previously set.
        let keep_detected_exe =
            cleaned_exe.is_none() && !game.custom_launch && game.executable_path.is_some();
        if !keep_detected_exe {
            if let Some(ref new_exe) = cleaned_exe {
                if previous_exe.as_ref() != Some(new_exe)
                    || (!direct_exe_store && game.launch_uri.is_some())
                {
                    game.custom_launch = true;
                }
            } else {
                game.custom_launch = false;
            }
            game.executable_path = cleaned_exe;
        }

        game.short_description = payload
            .short_description
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());

        let mut seen: HashSet<String> = HashSet::new();
        game.genres = payload
            .genres
            .into_iter()
            .filter_map(|g| {
                let cleaned = clean_genre_label(&g, None);
                if cleaned.is_empty() {
                    return None;
                }
                let normalized = lang
                    .and_then(|l| translate_genre(&cleaned, l))
                    .map(ToString::to_string)
                    .unwrap_or(cleaned);
                let key = canonical_genre_key(&normalized);
                (!key.is_empty() && seen.insert(key)).then_some(normalized)
            })
            .collect();

        if !game.custom_genres.is_empty() {
            let custom = match lang {
                Some(l) => translate_known_genres(&game.custom_genres, l).0,
                None => game.custom_genres.clone(),
            };
            game.custom_genres = dedup_custom_genres_against(&custom, &game.genres);
        }

        if let Some(fav) = payload.is_favorite {
            game.is_favorite = fav;
        }

        game.custom_override = true;
        game.updated_at = now_timestamp_ms();

        let result = game.clone();
        sort_games_by_title(&mut self.games);
        Ok(result)
    }

    /// Copies a user-selected local image file into `covers/` and assigns it to `game_id`.
    pub fn set_local_cover_file(
        &mut self,
        game_id: &str,
        source_image_path: &Path,
        covers_dir: &Path,
    ) -> Result<DetectedGame, String> {
        if !self.games.iter().any(|g| g.id == game_id) {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        }

        let raw_source = source_image_path.to_string_lossy();
        if is_unc_path(&raw_source) || !source_image_path.is_file() {
            return Err(format!(
                "{}: {}",
                T::ImageFileNotFound.s(),
                source_image_path.display()
            ));
        }

        let meta = fs::metadata(source_image_path).map_err(|e| {
            format!(
                "{}: {} ({e})",
                T::ImageFileNotFound.s(),
                source_image_path.display()
            )
        })?;
        if meta.len() == 0 || meta.len() > MAX_LOCAL_COVER_BYTES {
            return Err(format!(
                "{} ({})",
                T::CoverSaveFailed.s(),
                source_image_path.display()
            ));
        }

        let bytes = fs::read(source_image_path).map_err(|e| {
            format!("{} ({}): {e}", T::CoverSaveFailed.s(), source_image_path.display())
        })?;
        let Some(ext) = sniff_image_extension(&bytes) else {
            return Err(format!(
                "{} ({})",
                T::CoverSaveFailed.s(),
                source_image_path.display()
            ));
        };

        fs::create_dir_all(covers_dir).map_err(|e| {
            format!("{} {}: {e}", T::CannotCreateFolder.s(), covers_dir.display())
        })?;

        let safe_stem = sanitize_filename_id(game_id);
        remove_existing_cover_variants(covers_dir, &safe_stem);
        let dest = covers_dir.join(format!("{safe_stem}.{ext}"));

        fs::write(&dest, &bytes).map_err(|e| {
            format!("{} ({}): {e}", T::CoverSaveFailed.s(), dest.display())
        })?;

        let Some(game) = self.get_game_mut(game_id) else {
            return Err(format!("{}: {game_id}", T::GameNotFound.s()));
        };

        game.cover_path = Some(dest.to_string_lossy().to_string());
        game.custom_override = true;
        game.metadata_synced = true;
        game.updated_at = now_timestamp_ms();

        Ok(game.clone())
    }

    /// Builds a `ScanReport` snapshot from the currently stored games.
    pub fn to_report(&self) -> ScanReport {
        ScanReport {
            games: self.games.clone(),
            warnings: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::GamePlatform;
    use crate::platform::Os;
    use tempfile::tempdir;

    #[test]
    fn a_game_installed_under_another_id_takes_the_place_of_its_not_installed_entry() {
        // Listed by a store account under the store's own id, with what the user set on it
        let mut from_account = DetectedGame::new_detected(
            "ubisoft:f40e304d-8e8a-4a2b-b4a4-000000000001".into(),
            "Assassin's Creed\u{ae} Odyssey".into(),
            "Assassin's Creed Odyssey".into(),
            GamePlatform::Ubisoft,
            None,
            String::new(),
            None,
            None,
        );
        from_account.is_installed = false;
        from_account.is_favorite = true;
        from_account.status = Some(crate::models::GameStatus::Backlog);
        from_account.genres = vec!["GDR".into()];
        from_account.tags = vec!["Mondo aperto".into()];
        from_account.steam_store_appid = Some("812140".into());
        // Same title on another store: another copy, left alone
        let mut on_epic = from_account.clone();
        on_epic.id = "epic:odyssey".into();
        on_epic.platform = GamePlatform::Epic;
        let mut store = LibraryStore { games: vec![from_account, on_epic] };

        // The scanner finds it installed, under the launcher's number
        let scanned = DetectedGame::new_detected(
            "ubisoft:5059".into(),
            "Assassin's Creed Odyssey".into(),
            "Assassin's Creed Odyssey".into(),
            GamePlatform::Ubisoft,
            Some("5059".into()),
            "C:/Games/ACOdyssey".into(),
            None,
            Some("uplay://launch/5059/0".into()),
        );
        let report = store.merge_with_scan(ScanReport { games: vec![scanned], warnings: vec![] });

        let mut ids: Vec<&str> = report.games.iter().map(|game| game.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["epic:odyssey", "ubisoft:5059"], "one entry per copy, not two for Ubisoft's");
        let installed = report.games.iter().find(|game| game.id == "ubisoft:5059").unwrap();
        assert!(installed.is_installed);
        assert!(installed.is_favorite);
        assert_eq!(installed.status, Some(crate::models::GameStatus::Backlog));
        assert_eq!(installed.genres, ["GDR"]);
        assert_eq!(installed.steam_store_appid.as_deref(), Some("812140"));
        assert_eq!(installed.launch_uri.as_deref(), Some("uplay://launch/5059/0"));
        let on_epic = report.games.iter().find(|game| game.id == "epic:odyssey").unwrap();
        assert!(!on_epic.is_installed);
    }

    #[test]
    fn preserves_manual_overrides_across_rescans() {
        let tmp = tempdir().unwrap();
        let cover_file = tmp.path().join("custom_cover.png");
        fs::write(&cover_file, b"pngbytes").unwrap();

        let mut store = LibraryStore::default();
        let mut initial = DetectedGame::new_detected(
            "battlenet:fenris".to_string(),
            "Fenris".to_string(),
            "Fenris".to_string(),
            GamePlatform::BattleNet,
            Some("Fenris".to_string()),
            r"C:\Games\Diablo IV".to_string(),
            Some(r"C:\Games\Diablo IV\Diablo IV Launcher.exe".to_string()),
            None,
        );
        initial.cover_path = Some(cover_file.to_string_lossy().to_string());
        store.upsert_game(initial);

        store
            .apply_manual_update(GameManualUpdate {
                id: "battlenet:fenris".to_string(),
                title: "Diablo IV".to_string(),
                executable_path: Some(r"C:\Games\Diablo IV\Diablo IV.exe".to_string()),
                short_description: Some("Ritorno a Sanctuarium.".to_string()),
                genres: vec!["Azione".to_string(), "GDR".to_string()],
                is_favorite: Some(true),
                notes: Some("Stagione 4 - Negromante".to_string()),
                launch_args: Some("-skipintro".to_string()),
                ..Default::default()
            })
            .unwrap();

        // Simulate subsequent raw scan returning original unedited title/exe
        let raw_rescan = ScanReport {
            games: vec![DetectedGame::new_detected(
                "battlenet:fenris".to_string(),
                "Fenris".to_string(),
                "Fenris".to_string(),
                GamePlatform::BattleNet,
                Some("Fenris".to_string()),
                r"C:\Games\Diablo IV".to_string(),
                Some(r"C:\Games\Diablo IV\Diablo IV Launcher.exe".to_string()),
                None,
            )],
            ..Default::default()
        };

        let merged = store.merge_with_scan(raw_rescan);
        let g = &merged.games[0];
        assert_eq!(g.title, "Diablo IV");
        assert_eq!(
            g.executable_path.as_deref(),
            Some(r"C:\Games\Diablo IV\Diablo IV.exe")
        );
        assert_eq!(g.genres, vec!["Azione", "GDR"]);
        assert!(g.is_favorite);
        assert_eq!(g.notes.as_deref(), Some("Stagione 4 - Negromante"));
        assert_eq!(g.launch_args.as_deref(), Some("-skipintro"));
    }

    fn scanned_steam(appid: &str, title: &str, provisional: bool) -> DetectedGame {
        let mut game = DetectedGame::new_detected(
            format!("steam:{appid}"),
            title.to_string(),
            title.to_string(),
            GamePlatform::Steam,
            Some(appid.to_string()),
            format!(r"C:\Steam\steamapps\common\{title}"),
            None,
            Some(format!("steam://rungameid/{appid}")),
        );
        game.title_provisional = provisional;
        game
    }

    fn rescan(store: &mut LibraryStore, game: DetectedGame) -> DetectedGame {
        let merged = store.merge_with_scan(ScanReport {
            games: vec![game],
            ..Default::default()
        });
        merged.games.into_iter().next().unwrap()
    }

    #[test]
    fn legacy_cached_placeholder_title_is_replaced_and_queued_for_resolution() {
        let tmp = tempdir().unwrap();
        let cover_file = tmp.path().join("steam_1321440.png");
        fs::write(&cover_file, b"pngbytes").unwrap();

        // library.json written before the fix: placeholder title, fully "synced"
        let mut legacy = scanned_steam("1321440", "appid_1321440", false);
        legacy.cover_path = Some(cover_file.to_string_lossy().to_string());
        legacy.genres = vec!["Indie".to_string(), "GDR".to_string()];
        legacy.metadata_synced = true;
        legacy.is_favorite = true;

        for custom_override in [false, true] {
            let mut cached = legacy.clone();
            cached.custom_override = custom_override;
            let mut store = LibraryStore {
                games: vec![cached],
            };

            let merged = rescan(&mut store, scanned_steam("1321440", "Cassette Beasts", true));

            assert_eq!(merged.title, "Cassette Beasts", "override={custom_override}");
            assert_eq!(merged.clean_title, "Cassette Beasts");
            assert!(
                merged.title_provisional,
                "must stay flagged so metadata sync fetches the official name"
            );
            // Everything else in the cache survives
            assert!(merged.cover_path.is_some());
            assert_eq!(merged.genres, vec!["Indie", "GDR"]);
            assert!(merged.is_favorite);
        }
    }

    #[test]
    fn resolved_official_title_survives_rescans_of_a_placeholder_manifest() {
        // Metadata sync already replaced the guess with the official store name
        let mut store = LibraryStore {
            games: vec![scanned_steam("1321440", "Cassette Beasts", false)],
        };

        // The manifest on disk still says `appid_1321440`, so the scanner guesses again
        let merged = rescan(&mut store, scanned_steam("1321440", "CassetteBeasts", true));

        assert_eq!(merged.title, "Cassette Beasts");
        assert!(!merged.title_provisional);

        // A manually edited title is confirmed by the user and never re-resolved
        store
            .apply_manual_update(GameManualUpdate {
                id: "steam:1321440".to_string(),
                title: "Cassette Beasts!".to_string(),
                executable_path: None,
                short_description: None,
                genres: vec![],
                is_favorite: None,
                notes: None,
                launch_args: None,
                ..Default::default()
            })
            .unwrap();
        let merged = rescan(&mut store, scanned_steam("1321440", "CassetteBeasts", true));
        assert_eq!(merged.title, "Cassette Beasts!");
        assert!(!merged.title_provisional);
    }

    #[test]
    fn favorite_toggle_is_not_an_override_and_survives_concurrent_sync_write_back() {
        let mut store = LibraryStore {
            games: vec![scanned_steam("1091500", "Cyberpunk 2077", false)],
        };

        // Metadata sync snapshots the game, then spends a while on HTTP...
        let mut in_flight = store.games[0].clone();

        // ...during which the user stars the game
        let starred = store.set_favorite("steam:1091500", true).unwrap();
        assert!(starred.is_favorite);
        assert!(!starred.custom_override, "a favorite must not freeze automatic sync");

        // The stale snapshot is written back with fresh metadata
        in_flight.genres = vec!["GDR".to_string()];
        in_flight.metadata_synced = true;
        let committed = store.commit_enriched_game(in_flight, false).expect("committed");

        assert!(committed.is_favorite, "the star set mid-sync must be kept");
        assert_eq!(store.games[0].genres, vec!["GDR"]);
        assert!(store.games[0].is_favorite);

        assert!(store.set_favorite("steam:404", true).is_err());
    }

    #[test]
    fn sync_write_back_never_clobbers_a_manual_override_or_resurrects_removed_games() {
        let mut store = LibraryStore {
            games: vec![scanned_steam("1091500", "Cyberpunk 2077", false)],
        };
        let in_flight = store.games[0].clone();

        store
            .apply_manual_update(GameManualUpdate {
                id: "steam:1091500".to_string(),
                title: "CP2077".to_string(),
                executable_path: None,
                short_description: None,
                genres: vec!["Preferiti miei".to_string()],
                is_favorite: None,
                notes: None,
                launch_args: None,
                ..Default::default()
            })
            .unwrap();

        assert!(store.commit_enriched_game(in_flight.clone(), false).is_none());
        assert_eq!(store.games[0].title, "CP2077");

        store.games.clear();
        assert!(store.commit_enriched_game(in_flight, false).is_none());
        assert!(store.games.is_empty());
    }

    #[test]
    fn sync_write_back_never_clobbers_a_later_edit_of_a_game_already_customised() {
        let edit = |description: Option<&str>| GameManualUpdate {
            id: "steam:1091500".to_string(),
            title: "CP2077".to_string(),
            short_description: description.map(str::to_string),
            ..Default::default()
        };
        let mut store = LibraryStore {
            games: vec![scanned_steam("1091500", "Cyberpunk 2077", false)],
        };
        store.apply_manual_update(edit(None)).unwrap();
        store.games[0].updated_at = 1_000;

        // Nothing changed while the sync was at work: what it found is written, as for any game
        let mut in_flight = store.games[0].clone();
        in_flight.tags = vec!["Cyberpunk".to_string()];
        in_flight.tags_lang = Some("it".to_string());
        let committed = store.commit_enriched_game_from(in_flight, 1_000, false).unwrap();
        assert_eq!(committed.tags, vec!["Cyberpunk"]);

        // The user edits the game again while the next sync is in flight: their version stands
        let mut in_flight = store.games[0].clone();
        store.apply_manual_update(edit(Some("Mine."))).unwrap();
        in_flight.short_description = Some("The store's.".to_string());
        assert!(store.commit_enriched_game_from(in_flight, 1_000, false).is_none());
        assert_eq!(store.games[0].short_description.as_deref(), Some("Mine."));

        // A match the user picks by hand is their own choice, written with the latest base
        // there is: it is stored even when the clock went back since the row was last touched
        let mut picked = store.games[0].clone();
        picked.title = "Cyberpunk 2077".to_string();
        picked.updated_at = 1;
        let committed = store.commit_enriched_game_from(picked, u64::MAX, false).unwrap();
        assert_eq!(committed.title, "Cyberpunk 2077");
    }

    #[test]
    fn hidden_and_play_history_survive_rescans_and_sync_write_back() {
        let mut store = LibraryStore {
            games: vec![scanned_steam("1091500", "Cyberpunk 2077", false)],
        };
        let in_flight = store.games[0].clone();

        // While a sync is in flight the user launches the game twice and hides it
        store.record_launch("steam:1091500", 1_000).unwrap();
        let played = store.record_launch("steam:1091500", 2_000).unwrap();
        assert_eq!(played.last_played_at, Some(2_000));
        assert_eq!(played.play_count, 2);
        let hidden = store.set_hidden("steam:1091500", true).unwrap();
        assert!(hidden.is_hidden && !hidden.custom_override);

        let committed = store.commit_enriched_game(in_flight, false).unwrap();
        assert!(committed.is_hidden);
        assert_eq!(committed.play_count, 2);
        assert_eq!(committed.last_played_at, Some(2_000));

        // A rescan finds the same manifest again: nothing the user did is lost
        let merged = rescan(&mut store, scanned_steam("1091500", "Cyberpunk 2077", false));
        assert!(merged.is_hidden);
        assert_eq!(merged.play_count, 2);
        assert_eq!(merged.last_played_at, Some(2_000));

        // Steam's own record of the game arrives with a scan: its playtime is taken, and the
        // later of the two "last played" times wins
        let mut from_steam = scanned_steam("1091500", "Cyberpunk 2077", false);
        from_steam.playtime_minutes = Some(754);
        from_steam.last_played_at = Some(1_500);
        let merged = rescan(&mut store, from_steam);
        assert_eq!(merged.playtime_minutes, Some(754));
        assert_eq!(merged.last_played_at, Some(2_000), "the launch from Kanso is more recent");

        let mut from_steam = scanned_steam("1091500", "Cyberpunk 2077", false);
        from_steam.playtime_minutes = Some(800);
        from_steam.last_played_at = Some(9_000);
        let merged = rescan(&mut store, from_steam);
        assert_eq!(merged.playtime_minutes, Some(800));
        assert_eq!(merged.last_played_at, Some(9_000), "played from Steam since then");

        // Tags found by a sync survive rescans; a scan without Steam's records (the file
        // could not be read this time) does not forget the playtime
        let mut synced = store.games[0].clone();
        synced.tags = vec!["Mondo aperto".to_string(), "Cyberpunk".to_string()];
        synced.tags_lang = Some("it".to_string());
        synced.playtime_minutes = None;
        let committed = store.commit_enriched_game(synced, false).unwrap();
        assert_eq!(committed.playtime_minutes, Some(800), "playtime belongs to the scan");
        let merged = rescan(&mut store, scanned_steam("1091500", "Cyberpunk 2077", false));
        assert_eq!(merged.tags, vec!["Mondo aperto", "Cyberpunk"]);
        assert_eq!(merged.tags_lang.as_deref(), Some("it"));
        assert_eq!(merged.playtime_minutes, Some(800));
        assert_eq!(merged.last_played_at, Some(9_000));

        // The status is the user's: scans and syncs carry it along. Achievement counts come
        // with a scan and are kept when a later scan cannot read them.
        store.set_status("steam:1091500", Some(GameStatus::Playing)).unwrap();
        let mut with_achievements = scanned_steam("1091500", "Cyberpunk 2077", false);
        with_achievements.achievements_unlocked = Some(12);
        with_achievements.achievements_total = Some(57);
        let merged = rescan(&mut store, with_achievements);
        assert_eq!(merged.status, Some(GameStatus::Playing));
        assert_eq!((merged.achievements_unlocked, merged.achievements_total), (Some(12), Some(57)));
        let mut stale_sync = store.games[0].clone();
        stale_sync.status = None;
        stale_sync.achievements_total = None;
        stale_sync.steam_store_appid = Some("1091500".to_string());
        let committed = store.commit_enriched_game(stale_sync, false).unwrap();
        assert_eq!(committed.status, Some(GameStatus::Playing));
        assert_eq!(committed.achievements_total, Some(57));
        let merged = rescan(&mut store, scanned_steam("1091500", "Cyberpunk 2077", false));
        assert_eq!((merged.achievements_unlocked, merged.achievements_total), (Some(12), Some(57)));
        assert_eq!(merged.steam_store_appid.as_deref(), Some("1091500"), "what a sync found is kept");
        assert_eq!(store.set_status("steam:1091500", None).unwrap().status, None);
        assert!(store.set_status("missing", None).is_err());

        // The user shows it again while another sync is in flight: stays visible...
        let in_flight = store.games[0].clone();
        store.set_hidden("steam:1091500", false).unwrap();
        assert!(!store.commit_enriched_game(in_flight.clone(), false).unwrap().is_hidden);
        // ...unless that very lookup just classified it as a non-game
        assert!(store.commit_enriched_game(in_flight, true).unwrap().is_hidden);
    }

    #[test]
    fn store_round_trips_through_the_database() {
        let mut db = LibraryDb::open_in_memory().unwrap();
        let mut store = LibraryStore {
            games: vec![
                scanned_steam("2", "Beta", false),
                scanned_steam("1", "alpha", true),
            ],
        };
        store.set_favorite("steam:2", true).unwrap();
        store.save_all(&mut db).unwrap();

        let reloaded = LibraryStore::load(&db).unwrap();
        let titles: Vec<&str> = reloaded.games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["alpha", "Beta"]);
        assert!(reloaded.games[0].title_provisional);
        assert!(reloaded.games[1].is_favorite);

        // A store game a rescan no longer finds stays, marked as not installed
        let mut store = reloaded;
        let report = store.merge_with_scan(ScanReport {
            games: vec![scanned_steam("2", "Beta", false)],
            ..Default::default()
        });
        assert_eq!(report.games.len(), 2, "the interface is told about both");
        store.save_all(&mut db).unwrap();
        assert_eq!(db.game_count().unwrap(), 2);
        assert!(db.get_game("steam:2").unwrap().unwrap().is_favorite);
        assert!(db.get_game("steam:2").unwrap().unwrap().is_installed);
        assert!(!db.get_game("steam:1").unwrap().unwrap().is_installed);
    }

    #[test]
    fn the_user_s_own_genres_are_kept_apart_from_the_store_s() {
        let mut hades = scanned_steam("1145360", "Hades", false);
        hades.genres = vec!["Azione".to_string(), "GDR".to_string()];
        let mut store = LibraryStore { games: vec![hades] };

        let typed = ["  Da   rigiocare ", "azione", "DA RIGIOCARE", "", "Roguelike\u{7}", &"x".repeat(60)].map(str::to_string);
        let saved = store.set_custom_genres("steam:1145360", &typed).unwrap();
        assert_eq!(
            saved.custom_genres,
            ["Da rigiocare".to_string(), "Roguelike".to_string(), "x".repeat(40)],
            "tidied, each once whatever the capitals, none the store already gives"
        );
        assert_eq!(saved.genres, ["Azione", "GDR"], "the store's own are not touched");
        assert!(store.set_custom_genres("steam:missing", &[]).is_err());

        // A rescan, and a sync that fetched the store's genres again, leave them alone
        let rescanned = store.merge_with_scan(ScanReport { games: vec![scanned_steam("1145360", "Hades", false)], ..Default::default() });
        assert_eq!(rescanned.games[0].custom_genres.len(), 3);
        let mut synced = rescanned.games[0].clone();
        synced.genres = vec!["Action".to_string()];
        synced.custom_genres = Vec::new();
        synced.version = Some("stale".to_string());
        let committed = store.commit_enriched_game(synced, false).unwrap();
        assert_eq!((committed.genres.as_slice(), committed.custom_genres.len()), (&["Action".to_string()][..], 3));
        assert_eq!(committed.version, None, "the version is what the scan read, not what a sync carries");

        // They are the user's: a game with only that to its name is not forgotten when it goes
        let gone = store.merge_with_scan(ScanReport::default());
        assert_eq!(gone.games.len(), 1);
        // Clearing them is setting none
        assert!(store.set_custom_genres("steam:1145360", &[]).unwrap().custom_genres.is_empty());
    }

    #[test]
    fn an_emulated_game_the_scan_renames_gets_its_cover_looked_up_again() {
        let emulated = |title: &str| {
            DetectedGame::new_detected(
                "emu:custom-ps4:00000000000000aa".to_string(),
                title.to_string(),
                title.to_string(),
                GamePlatform::Emulator,
                Some("custom-ps4".to_string()),
                "/games/CUSA00900".to_string(),
                Some("/games/CUSA00900/eboot.bin".to_string()),
                None,
            )
        };
        let cover = std::env::temp_dir().join(format!("kanso-renamed-cover-{}.png", std::process::id()));
        fs::write(&cover, b"png").unwrap();
        // What a scan that only knew the file's name left behind: someone else's cover
        let mut wrong = emulated("eboot");
        wrong.cover_path = Some(cover.to_string_lossy().into_owned());
        wrong.steamgriddb_id = Some(42);
        wrong.short_description = Some("A football game.".to_string());
        wrong.genres = vec!["Sports".to_string()];
        wrong.tags = vec!["Football".to_string()];
        wrong.tags_lang = Some("en".to_string());
        wrong.metadata_synced = true;
        wrong.metadata_attempted_at = 1_700_000_000_000;
        wrong.is_favorite = true;
        wrong.playtime_minutes = Some(90);
        let mut store = LibraryStore { games: vec![wrong.clone()] };

        // The same name again: everything stays
        let same = store.merge_with_scan(ScanReport { games: vec![emulated("eboot")], ..Default::default() });
        assert_eq!(same.games[0].cover_path, wrong.cover_path);
        assert_eq!((&same.games[0].tags, &same.games[0].tags_lang), (&wrong.tags, &wrong.tags_lang));
        assert!(same.games[0].metadata_synced);

        // The scan now reads the game's own title: cover and description go, the rest stays
        let renamed = store.merge_with_scan(ScanReport { games: vec![emulated("Bloodborne")], ..Default::default() });
        let game = &renamed.games[0];
        assert_eq!(game.title, "Bloodborne");
        assert_eq!((game.cover_path.as_deref(), game.steamgriddb_id, game.short_description.as_deref()), (None, None, None));
        assert!(game.genres.is_empty() && !game.metadata_synced && game.metadata_attempted_at == 0);
        assert!(game.tags.is_empty() && game.tags_lang.is_none(), "the tags are asked for again too");
        assert!(game.is_favorite, "what the user did with the game is still theirs");
        assert_eq!(game.playtime_minutes, Some(90));

        // A game the user renamed and gave a cover to is left as they made it
        let mut edited = wrong.clone();
        edited.title = "My Bloodborne".to_string();
        edited.custom_override = true;
        let mut store = LibraryStore { games: vec![edited] };
        let kept = store.merge_with_scan(ScanReport { games: vec![emulated("Bloodborne")], ..Default::default() });
        assert_eq!(kept.games[0].title, "My Bloodborne");
        assert_eq!(kept.games[0].cover_path, wrong.cover_path);
        assert_eq!((&kept.games[0].tags, &kept.games[0].tags_lang), (&wrong.tags, &wrong.tags_lang));
        let _ = fs::remove_file(&cover);
    }

    #[test]
    fn uninstalled_games_keep_their_place_and_come_back_when_installed_again() {
        let standalone = |id: &str, title: &str| {
            DetectedGame::new_detected(
                id.to_string(),
                title.to_string(),
                title.to_string(),
                GamePlatform::Standalone,
                None,
                format!("/games/{title}"),
                Some(format!("/games/{title}/game.exe")),
                None,
            )
        };
        let mut finished = scanned_steam("620", "Portal 2", false);
        finished.status = Some(GameStatus::Finished);
        finished.playtime_minutes = Some(540);
        finished.cover_path = Some("/covers/steam_620.png".to_string());
        let mut loved = standalone("standalone:loved", "Loved Indie");
        loved.is_favorite = true;
        let mut store = LibraryStore {
            games: vec![finished, loved, standalone("standalone:loose", "Loose Exe")],
        };

        // Everything is uninstalled (or its folder is no longer scanned)
        let report = store.merge_with_scan(ScanReport::default());
        let ids: Vec<&str> = report.games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(
            ids,
            ["standalone:loved", "steam:620"],
            "a loose executable with nothing attached to it is simply gone"
        );
        assert!(report.games.iter().all(|g| !g.is_installed));
        let portal = &store.games[1];
        assert_eq!(portal.status, Some(GameStatus::Finished));
        assert_eq!(portal.playtime_minutes, Some(540));
        assert_eq!(portal.install_uri().as_deref(), Some("steam://install/620"));
        assert_eq!(store.games[0].install_uri(), None, "nothing can install a local game");

        // A later scan that still does not find them changes nothing
        let again = store.merge_with_scan(ScanReport::default());
        assert_eq!(again.games.len(), 2);

        // Installed again: same entry, on disk, with everything it had
        let report = store.merge_with_scan(ScanReport {
            games: vec![scanned_steam("620", "Portal 2", false)],
            ..Default::default()
        });
        let portal = report.games.iter().find(|g| g.id == "steam:620").unwrap();
        assert!(portal.is_installed);
        assert_eq!(portal.status, Some(GameStatus::Finished));
        assert_eq!(portal.playtime_minutes, Some(540));
    }

    #[test]
    fn uninstalling_is_asked_of_the_game_s_client_or_done_there() {
        let game = |platform: GamePlatform, app_id: Option<&str>| {
            DetectedGame::new_detected(
                "x:1".to_string(),
                "X".to_string(),
                "X".to_string(),
                platform,
                app_id.map(str::to_string),
                "/games/x".to_string(),
                Some("/games/x/x.exe".to_string()),
                None,
            )
        };
        let uri = |platform: GamePlatform, app_id: Option<&str>| game(platform, app_id).uninstall_uri_on(Os::Windows);

        // The two clients that take the request
        assert_eq!(uri(GamePlatform::Steam, Some("620")).as_deref(), Some("steam://uninstall/620"));
        assert_eq!(uri(GamePlatform::Ubisoft, Some("635")).as_deref(), Some("uplay://uninstall/635"));
        // The others: the game or the library in the client, or the apps of Windows
        assert_eq!(uri(GamePlatform::Gog, Some("1207664643")).as_deref(), Some("goggalaxy://openGameView/1207664643"));
        assert_eq!(uri(GamePlatform::Epic, Some("Fortnite")).as_deref(), Some("com.epicgames.launcher://store/library"));
        assert_eq!(uri(GamePlatform::Ea, None).as_deref(), Some("origin2://library/open"));
        assert_eq!(uri(GamePlatform::BattleNet, Some("Diablo IV")).as_deref(), Some("battlenet://"));
        assert_eq!(uri(GamePlatform::Xbox, Some("Microsoft.624F8B84B80")).as_deref(), Some("ms-settings:appsfeatures"));
        // Nothing is built from an id that is not what the client knows the game by
        assert_eq!(uri(GamePlatform::Steam, Some("620; rm -rf")), None);
        assert_eq!(uri(GamePlatform::Steam, None), None);
        assert_eq!(uri(GamePlatform::Gog, Some("../x")), None);
        // A loose program or a game file has no client: Kanso deletes nothing itself
        assert_eq!(uri(GamePlatform::Standalone, None), None);
        assert_eq!(uri(GamePlatform::Emulator, Some("dolphin")), None);
        // What is not installed cannot be uninstalled
        let mut absent = game(GamePlatform::Steam, Some("620"));
        absent.is_installed = false;
        assert_eq!(absent.uninstall_uri_on(Os::Windows), None);
        // On a Mac there is no client for two of the stores, and the others answer alike
        let on_a_mac = |platform: GamePlatform, app_id: &str| game(platform, Some(app_id)).uninstall_uri_on(Os::MacOs);
        assert_eq!(on_a_mac(GamePlatform::Xbox, "Microsoft.624F8B84B80"), None);
        assert_eq!(on_a_mac(GamePlatform::Ubisoft, "635"), None);
        assert_eq!(on_a_mac(GamePlatform::Steam, "620").as_deref(), Some("steam://uninstall/620"));
        assert_eq!(on_a_mac(GamePlatform::Gog, "1207664643").as_deref(), Some("goggalaxy://openGameView/1207664643"));
    }

    #[test]
    fn install_addresses_exist_only_for_stores_that_can_be_asked() {
        let game = |platform: GamePlatform, app_id: Option<&str>, launch_uri: Option<&str>| {
            DetectedGame::new_detected(
                "x:1".to_string(),
                "X".to_string(),
                "X".to_string(),
                platform,
                app_id.map(ToString::to_string),
                String::new(),
                None,
                launch_uri.map(ToString::to_string),
            )
            .install_uri_on(Os::Windows)
        };
        assert_eq!(game(GamePlatform::Steam, Some("620"), None).as_deref(), Some("steam://install/620"));
        assert_eq!(game(GamePlatform::Steam, Some("620 & calc"), None), None, "only a plain appid");
        assert_eq!(
            game(
                GamePlatform::Epic,
                Some("Fortnite"),
                Some("com.epicgames.launcher://apps/ns%3Aitem%3AFortnite?action=launch&silent=true")
            )
            .as_deref(),
            Some("com.epicgames.launcher://apps/ns%3Aitem%3AFortnite?action=install")
        );
        assert_eq!(game(GamePlatform::Epic, Some("Fortnite"), Some("https://example.org/x?action=launch")), None);
        assert_eq!(
            game(GamePlatform::Gog, Some("1207658924"), None).as_deref(),
            Some("goggalaxy://openGameView/1207658924")
        );
        assert_eq!(
            game(GamePlatform::Ubisoft, Some("4553"), Some("uplay://launch/4553/0")).as_deref(),
            Some("uplay://launch/4553/0")
        );
        assert_eq!(game(GamePlatform::Xbox, Some("Microsoft.Game"), None), None);
        assert_eq!(game(GamePlatform::Standalone, None, None), None);
    }

    #[test]
    fn user_genres_normalize_into_active_language_and_prevent_cross_language_duplicates() {
        let mut game = scanned_steam("2344520", "Diablo IV", false);
        game.genres = vec!["Massively Multiplayer".into(), "Action".into()];
        let mut store = LibraryStore { games: vec![game] };

        // While UI is in English, typing Italian/Russian equivalents must NOT duplicate store genres,
        // and known sub-genres normalize into English right at input time
        let saved = store
            .set_custom_genres_in_lang(
                "steam:2344520",
                &[
                    "Multigiocatore di massa".into(), // already present as Massively Multiplayer
                    "Экшен".into(),                   // already present as Action
                    "GDR".into(),                     // -> RPG
                    "Giochi di ruolo".into(),         // alias duplicate of RPG -> dropped
                    "Sparatutto".into(),              // -> Shooter
                    "Пиксельная графика".into(),      // -> Pixel Art
                    "Da rigiocare".into(),            // personal label -> preserved
                ],
                Lang::En,
            )
            .unwrap();
        assert_eq!(
            saved.custom_genres,
            ["RPG", "Shooter", "Pixel Art", "Da rigiocare"]
        );

        // Manual edit modal normalizes known genres, deduplicates cross-language input,
        // and strips any custom_genres now covered by game.genres
        let edited = store
            .apply_manual_update_in_lang(
                GameManualUpdate {
                    id: "steam:2344520".into(),
                    title: "Diablo IV".into(),
                    executable_path: None,
                    short_description: None,
                    genres: vec![
                        "Action".into(),
                        "Azione".into(),
                        "Shooter".into(),
                        "Sparatutto".into(),
                        "Preferiti miei".into(),
                    ],
                    is_favorite: None,
                    notes: None,
                    launch_args: None,
                    ..Default::default()
                },
                Lang::It,
            )
            .unwrap();
        assert_eq!(edited.genres, ["Azione", "Sparatutto", "Preferiti miei"]);
        assert_eq!(
            edited.custom_genres,
            ["GDR", "Pixel Art", "Da rigiocare"],
            "Shooter/Sparatutto moved into genres is dropped from custom_genres; remaining custom genres follow Italian"
        );

        // Automatic metadata write-back drops custom_genres that Steam now supplies (even in another language)
        let mut fresh = scanned_steam("620", "Portal 2", false);
        fresh.custom_genres = vec!["Azione".into(), "Rompicapo".into(), "Co-op serale".into()];
        let mut store2 = LibraryStore { games: vec![fresh.clone()] };
        let mut synced = fresh;
        synced.genres = vec!["Action".into(), "Adventure".into()];
        synced.custom_genres = Vec::new();
        let committed = store2.commit_enriched_game(synced, false).unwrap();
        assert_eq!(committed.genres, ["Action", "Adventure"]);
        assert_eq!(committed.custom_genres, ["Rompicapo", "Co-op serale"]);
    }

    #[test]
    fn merge_keeps_distinct_steam_editions_separate_and_preserves_nonzero_playtime() {
        let mut original = scanned_steam("7670", "BioShock", false);
        original.is_installed = false;
        original.is_favorite = true;
        original.playtime_minutes = Some(420);

        let mut remastered = scanned_steam("409710", "BioShock Remastered", false);
        remastered.clean_title = "BioShock".into();
        remastered.playtime_minutes = Some(0);

        // Secondary Steam account reporting 0 minutes for an installed game with 754 minutes stored
        let mut portal_cached = scanned_steam("620", "Portal 2", false);
        portal_cached.playtime_minutes = Some(754);
        let mut portal_scanned = scanned_steam("620", "Portal 2", false);
        portal_scanned.playtime_minutes = Some(0);

        let mut store = LibraryStore {
            games: vec![original, portal_cached],
        };
        let (_, renames) = store.merge_with_scan_tracking_renames(ScanReport {
            games: vec![remastered, portal_scanned],
            warnings: Vec::new(),
        });
        assert!(renames.is_empty(), "distinct Steam AppIDs must never merge by clean_title");
        assert!(store.games.iter().any(|g| g.id == "steam:7670" && g.is_favorite));
        assert!(store.games.iter().any(|g| g.id == "steam:409710"));
        let portal = store.games.iter().find(|g| g.id == "steam:620").unwrap();
        assert_eq!(portal.playtime_minutes, Some(754));
    }

    #[test]
    fn commit_enriched_preserves_install_state_and_local_cover_validates_image_magic() {
        let mut stale_snapshot = scanned_steam("620", "Portal 2", true);
        let mut live_game = stale_snapshot.clone();
        live_game.is_installed = false;
        live_game.executable_path = Some(r"C:\Custom\portal2.exe".into());
        let mut store = LibraryStore {
            games: vec![live_game],
        };

        stale_snapshot.title = "Portal 2".into();
        stale_snapshot.title_provisional = false;
        stale_snapshot.short_description = Some("Test.".into());
        let committed = store.commit_enriched_game(stale_snapshot, false).unwrap();
        assert!(!committed.is_installed, "stale enrichment snapshot must not flip install state");
        assert_eq!(committed.executable_path.as_deref(), Some(r"C:\Custom\portal2.exe"));

        let dir = tempfile::tempdir().unwrap();
        let fake_png = dir.path().join("fake.png");
        fs::write(&fake_png, b"not an image").unwrap();
        assert!(
            store
                .set_local_cover_file("steam:620", &fake_png, dir.path())
                .is_err(),
            "non-image bytes disguised with .png extension must be rejected"
        );

        let valid_png = dir.path().join("valid.png");
        fs::write(&valid_png, b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();
        assert!(store
            .set_local_cover_file("steam:620", &valid_png, dir.path())
            .is_ok());
    }

    #[test]
    fn inline_notes_do_not_freeze_metadata_sync_and_keep_uninstalled_standalone_games() {
        let mut standalone = DetectedGame::new_detected(
            "standalone:elden".into(),
            "Elden Ring".into(),
            "Elden Ring".into(),
            GamePlatform::Standalone,
            None,
            r"D:\Games\Elden Ring".into(),
            Some(r"D:\Games\Elden Ring\eldenring.exe".into()),
            None,
        );
        let mut store = LibraryStore {
            games: vec![standalone.clone()],
        };
        let noted = store
            .set_notes("standalone:elden", Some("  - Malenia battuta al livello 120  "))
            .unwrap();
        assert!(!noted.custom_override);
        assert_eq!(
            noted.notes.as_deref(),
            Some("- Malenia battuta al livello 120")
        );

        // Concurrent metadata write-back preserves the inline note
        standalone.short_description = Some("L'Interregno.".into());
        let committed = store.commit_enriched_game(standalone, false).unwrap();
        assert_eq!(
            committed.notes.as_deref(),
            Some("- Malenia battuta al livello 120")
        );

        // Even if the standalone folder disappears from disk, a game with personal notes is kept
        let merged = store.merge_with_scan(ScanReport::default());
        assert_eq!(merged.games.len(), 1);
        assert!(!merged.games[0].is_installed);
        assert_eq!(
            merged.games[0].notes.as_deref(),
            Some("- Malenia battuta al livello 120")
        );
    }

    #[test]
    fn manual_edit_and_rescan_never_wipe_executable_path_on_xbox_or_launch_args_games() {
        let mut xbox = DetectedGame::new_detected(
            "xbox:Studio.Game".into(),
            "Xbox Game".into(),
            "Xbox Game".into(),
            GamePlatform::Xbox,
            Some("Studio.Game_abc".into()),
            r"C:\XboxGames\Game".into(),
            Some(r"C:\XboxGames\Game\game.exe".into()),
            Some("msxbox://game/?productId=9AAA".into()),
        );
        let epic = DetectedGame::new_detected(
            "epic:App".into(),
            "Epic Game".into(),
            "Epic Game".into(),
            GamePlatform::Epic,
            Some("App".into()),
            r"C:\Epic\Game".into(),
            Some(r"C:\Epic\Game\game.exe".into()),
            Some("com.epicgames.launcher://apps/App?action=launch&silent=true".into()),
        );
        let mut store = LibraryStore {
            games: vec![xbox.clone(), epic.clone()],
        };

        // Saving a manual edit without passing an exe does not drop the detected exe on Xbox or launchArgs games
        let edited_xbox = store
            .apply_manual_update(GameManualUpdate {
                id: "xbox:Studio.Game".into(),
                title: "Xbox Game".into(),
                executable_path: None,
                short_description: None,
                genres: vec![],
                is_favorite: Some(true),
                notes: None,
                launch_args: None,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            edited_xbox.executable_path.as_deref(),
            Some(r"C:\XboxGames\Game\game.exe")
        );

        let edited_epic = store
            .apply_manual_update(GameManualUpdate {
                id: "epic:App".into(),
                title: "Epic Game".into(),
                executable_path: None,
                short_description: None,
                genres: vec![],
                is_favorite: None,
                notes: None,
                launch_args: Some("-dx12".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            edited_epic.executable_path.as_deref(),
            Some(r"C:\Epic\Game\game.exe")
        );

        // Even if an older DB stored executable_path: None with custom_override: true, rescanning heals it
        xbox.custom_override = true;
        xbox.executable_path = None;
        let mut stale_epic = epic.clone();
        stale_epic.custom_override = true;
        stale_epic.executable_path = None;
        stale_epic.launch_args = Some("-dx12".into());
        let mut stale_store = LibraryStore {
            games: vec![xbox, stale_epic],
        };
        let healed = stale_store.merge_with_scan(ScanReport {
            games: vec![
                DetectedGame::new_detected(
                    "xbox:Studio.Game".into(),
                    "Xbox Game".into(),
                    "Xbox Game".into(),
                    GamePlatform::Xbox,
                    Some("Studio.Game_abc".into()),
                    r"C:\XboxGames\Game".into(),
                    Some(r"C:\XboxGames\Game\game.exe".into()),
                    None,
                ),
                epic,
            ],
            warnings: vec![],
        });
        assert_eq!(
            healed.games.iter().find(|g| g.id == "epic:App").unwrap().executable_path.as_deref(),
            Some(r"C:\Epic\Game\game.exe")
        );
        assert_eq!(
            healed.games.iter().find(|g| g.id == "xbox:Studio.Game").unwrap().executable_path.as_deref(),
            Some(r"C:\XboxGames\Game\game.exe")
        );
    }

    #[test]
    fn hidden_standalone_game_leaves_when_removed_from_disk_and_orphan_detector_handles_config_changes() {
        let mut hidden_in_folder = DetectedGame::new_detected(
            "standalone:0001".into(),
            "Utility".into(),
            "Utility".into(),
            GamePlatform::Standalone,
            None,
            r"D:\Games\Indie\Utility".into(),
            Some(r"D:\Games\Indie\Utility\tool.exe".into()),
            None,
        );
        hidden_in_folder.is_hidden = true;

        let mut fav_in_removed_folder = DetectedGame::new_detected(
            "standalone:0002".into(),
            "Hades".into(),
            "Hades".into(),
            GamePlatform::Standalone,
            None,
            r"D:\Games\Indie\Hades".into(),
            Some(r"D:\Games\Indie\Hades\Hades.exe".into()),
            None,
        );
        fav_in_removed_folder.is_favorite = true;

        let covered_by_exe = DetectedGame::new_detected(
            "standalone:0003".into(),
            "Celeste".into(),
            "Celeste".into(),
            GamePlatform::Standalone,
            None,
            String::new(),
            Some(r"D:\Games\Indie\Celeste\Celeste.exe".into()),
            None,
        );

        let store_games = vec![
            hidden_in_folder.clone(),
            fav_in_removed_folder.clone(),
            covered_by_exe.clone(),
        ];
        let orphaned = standalone_ids_orphaned_by_config_change(
            &store_games,
            &[r"D:\Games\Indie".into()],
            &[r"D:\Games\Indie\Celeste\Celeste.exe".into()],
            &[],
            &[r"D:\Games\Indie\Celeste\Celeste.exe".into()],
        );
        assert_eq!(orphaned, vec!["standalone:0001", "standalone:0002"]);

        // The settings may reach a folder through a link; the games are known by where they are
        #[cfg(target_os = "macos")]
        {
            let disk = tempdir().unwrap();
            let real = std::fs::canonicalize(disk.path()).unwrap();
            std::fs::create_dir_all(real.join("Indie/Hades.app")).unwrap();
            std::os::unix::fs::symlink(real.join("Indie"), real.join("Link")).unwrap();
            let mut hades = covered_by_exe.clone();
            hades.executable_path = Some(real.join("Indie/Hades.app").to_string_lossy().into_owned());
            let link = [real.join("Link").to_string_lossy().into_owned()];
            assert_eq!(standalone_ids_orphaned_by_config_change(&[hades], &link, &[], &[], &[]), ["standalone:0003"]);
        }

        // Hidden-only game disappears completely when rescan no longer sees its folder.
        let mut hidden_only_store = LibraryStore {
            games: vec![hidden_in_folder],
        };
        let merged = hidden_only_store.merge_with_scan(ScanReport::default());
        assert!(merged.games.is_empty());
    }

    #[test]
    fn preserves_custom_launch_across_enrichment_twins_and_standalone_manual_updates() {
        let mut steam = DetectedGame::new_detected(
            "steam:10".into(),
            "Game".into(),
            "Game".into(),
            GamePlatform::Steam,
            Some("10".into()),
            r"C:\Steam\Game".into(),
            Some(r"C:\Steam\Game\mod.exe".into()),
            Some("steam://rungameid/10".into()),
        );
        steam.custom_launch = true;
        steam.is_favorite = true;
        steam.updated_at = 2_000;

        let mut store = LibraryStore {
            games: vec![steam.clone()],
        };

        let mut stale_enriched = steam.clone();
        stale_enriched.updated_at = 1_000;
        stale_enriched.short_description = Some("Stale".into());
        assert!(
            store.commit_enriched_game(stale_enriched, false).is_none(),
            "older background enrichment must not overwrite newer updated_at"
        );

        let mut fresh_enriched = steam;
        fresh_enriched.custom_launch = false;
        fresh_enriched.short_description = Some("Fresh".into());
        let committed = store.commit_enriched_game(fresh_enriched, false).unwrap();
        assert!(committed.custom_launch, "commit_enriched_game must keep custom_launch");

        // Twin migration preserves custom_launch and executable_path.
        let mut epic_old = DetectedGame::new_detected(
            "epic:old".into(),
            "Hades".into(),
            "Hades".into(),
            GamePlatform::Epic,
            None,
            r"C:\Epic\Hades".into(),
            Some(r"C:\Epic\Hades\mod.exe".into()),
            Some("com.epicgames.launcher://apps/old".into()),
        );
        epic_old.custom_launch = true;
        epic_old.is_favorite = true;
        let mut twin_store = LibraryStore {
            games: vec![epic_old],
        };
        let scanned_twin = DetectedGame::new_detected(
            "epic:new".into(),
            "Hades".into(),
            "Hades".into(),
            GamePlatform::Epic,
            Some("AppNew".into()),
            r"C:\Epic\Hades".into(),
            Some(r"C:\Epic\Hades\default.exe".into()),
            Some("com.epicgames.launcher://apps/new".into()),
        );
        let (report, renames) = twin_store.merge_with_scan_tracking_renames(ScanReport {
            games: vec![scanned_twin],
            warnings: vec![],
        });
        assert_eq!(renames, vec![("epic:old".into(), "epic:new".into())]);
        assert!(report.games[0].custom_launch);
        assert_eq!(
            report.games[0].executable_path.as_deref(),
            Some(r"C:\Epic\Hades\mod.exe")
        );

        // Standalone game manual edit rejects relative paths and keeps exe when omitted.
        let standalone = DetectedGame::new_detected(
            "standalone:abc".into(),
            "Solo".into(),
            "Solo".into(),
            GamePlatform::Standalone,
            None,
            r"D:\Games\Solo".into(),
            Some(r"D:\Games\Solo\solo.exe".into()),
            None,
        );
        let mut s_store = LibraryStore {
            games: vec![standalone],
        };
        assert!(s_store
            .apply_manual_update(GameManualUpdate {
                id: "standalone:abc".into(),
                title: "Solo".into(),
                executable_path: Some("relative/solo.exe".into()),
                ..Default::default()
            })
            .is_err());
        let kept = s_store
            .apply_manual_update(GameManualUpdate {
                id: "standalone:abc".into(),
                title: "Solo Edited".into(),
                executable_path: None,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            kept.executable_path.as_deref(),
            Some(r"D:\Games\Solo\solo.exe")
        );
    }
}
