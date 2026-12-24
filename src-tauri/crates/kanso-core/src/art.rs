//! The wide pictures and the logos of Big Picture, where one game at a time fills the screen.
//!
//! They come from the services the covers come from: Steam's own artwork, then SteamGridDB when
//! its key is set, then the Steam page that carries exactly the game's title. They are looked
//! for only while Big Picture is used, a few games at a time, and kept in the `art` folder with
//! an `index.json` that says what was found and when it was looked for. None of this is in the
//! library's database: without the folder, everything is looked for again.

use crate::cleaner::clean_game_title;
use crate::metadata::{
    decode_basic_html_entities, remove_existing_cover_variants, sanitize_filename_id, title_key, MetadataClient,
};
use crate::models::{write_bytes_atomic, DetectedGame, GamePlatform};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

const INDEX_FILE: &str = "index.json";
/// The largest picture kept.
const MAX_PICTURE_BYTES: u64 = 20 * 1024 * 1024;
/// When a picture that nobody has is looked for again.
const RETRY_MISSING_MS: u64 = 14 * 24 * 60 * 60 * 1000;
/// When a look that a service did not answer is taken again.
const RETRY_UNANSWERED_MS: u64 = 3 * 60 * 1000;

/// What is known about the pictures of one game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ArtEntry {
    /// The wide picture and the logo, as files of the `art` folder.
    pub hero: Option<String>,
    pub logo: Option<String>,
    /// What they were looked for by: the Steam app, or the title and the match chosen by hand.
    /// Once it is another one, the pictures are another game's.
    about: String,
    looked_at: u64,
    /// SteamGridDB was among those asked: with a key set later, it is worth asking again.
    asked_sgdb: bool,
    /// Some service did not answer.
    unanswered: bool,
    /// The logo was looked at, and there is something drawn in it. The ones saved before this
    /// was asked are looked at once.
    logo_checked: bool,
}

impl ArtEntry {
    fn is_complete(&self) -> bool {
        self.hero.is_some() && self.logo.is_some()
    }
}

/// The pictures found so far, by game id.
#[derive(Debug, Default)]
pub struct ArtIndex {
    dir: PathBuf,
    games: BTreeMap<String, ArtEntry>,
}

impl ArtIndex {
    /// Reads the index of `dir`. One that is missing or cannot be read is an empty one.
    pub fn load(dir: &Path) -> Self {
        let games = fs::read(dir.join(INDEX_FILE))
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or_default();
        Self { dir: dir.to_path_buf(), games }
    }

    /// The pictures of a game that are on disk, as full paths: the wide one and the logo.
    pub fn pictures(&self, game_id: &str) -> (Option<PathBuf>, Option<PathBuf>) {
        let Some(entry) = self.games.get(game_id) else {
            return (None, None);
        };
        let on_disk = |file: &Option<String>| {
            file.as_deref()
                // The index is a file anyone can edit: only a plain name leads into the folder
                .filter(|name| Path::new(name).file_name().is_some_and(|plain| plain == *name))
                .map(|name| self.dir.join(name))
                .filter(|path| is_picture(path))
        };
        (on_disk(&entry.hero), on_disk(&entry.logo))
    }

    /// When the pictures of a game were last looked for: another picture has another stamp.
    pub fn looked_at(&self, game_id: &str) -> u64 {
        self.games.get(game_id).map_or(0, |entry| entry.looked_at)
    }

    /// Whether it is worth looking for the pictures of `game` now.
    pub fn is_due(&self, game: &DetectedGame, has_api_key: bool, now_ms: u64) -> bool {
        let Some(entry) = self.games.get(&game.id) else {
            return true;
        };
        if entry.about != subject(game) {
            return true;
        }
        let (hero, logo) = self.pictures(&game.id);
        if hero.is_none() && entry.hero.is_some() || logo.is_none() && entry.logo.is_some() {
            return true;
        }
        if entry.logo.is_some() && !entry.logo_checked {
            return true;
        }
        if entry.is_complete() {
            return false;
        }
        let waited = now_ms.saturating_sub(entry.looked_at);
        (has_api_key && !entry.asked_sgdb)
            || waited >= if entry.unanswered { RETRY_UNANSWERED_MS } else { RETRY_MISSING_MS }
    }

    /// What is already there for `game`, to start a look from.
    pub fn known(&self, game: &DetectedGame) -> ArtEntry {
        let mut entry = self
            .games
            .get(&game.id)
            .filter(|entry| entry.about == subject(game))
            .cloned()
            .unwrap_or_default();
        let (hero, logo) = self.pictures(&game.id);
        entry.hero = entry.hero.filter(|_| hero.is_some());
        entry.logo = entry.logo.filter(|_| logo.is_some());
        entry
    }

    /// Takes note of a look and writes the index.
    pub fn record(&mut self, game_id: &str, entry: ArtEntry) -> std::io::Result<()> {
        self.games.insert(game_id.to_string(), entry);
        self.save()
    }

    /// Lets go of the games that left the library, with their pictures.
    pub fn forget_all_but(&mut self, library: &HashSet<String>) -> std::io::Result<()> {
        let gone: Vec<String> = self.games.keys().filter(|id| !library.contains(*id)).cloned().collect();
        if gone.is_empty() {
            return Ok(());
        }
        for id in gone {
            let (hero, logo) = self.pictures(&id);
            for path in [hero, logo].into_iter().flatten() {
                let _ = fs::remove_file(path);
            }
            self.games.remove(&id);
        }
        self.save()
    }

    fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        write_bytes_atomic(&self.dir.join(INDEX_FILE), &serde_json::to_vec(&self.games)?)
    }
}

/// What the pictures of a game are looked for by.
fn subject(game: &DetectedGame) -> String {
    if let Some(appid) = game.steam_store_id().filter(|_| game.platform == GamePlatform::Steam) {
        return format!("steam:{appid}");
    }
    let title = title_key(&clean_game_title(&game.clean_title));
    match chosen_match(game) {
        Some(id) => format!("{title}#{id}"),
        None => title,
    }
}

/// The game of SteamGridDB the user picked for a game that is not on Steam: of two games with
/// the same title, it says which one this is.
fn chosen_match(game: &DetectedGame) -> Option<u64> {
    game.steamgriddb_id.filter(|_| game.custom_override && game.platform != GamePlatform::Steam)
}

fn is_called(name: &str, game: &DetectedGame) -> bool {
    let wanted = title_key(&clean_game_title(&game.clean_title));
    !wanted.is_empty() && title_key(&clean_game_title(&decode_basic_html_entities(name))) == wanted
}

/// The kind of picture `bytes` hold, by how they begin; `None` for anything else, such as an
/// error page served as if it were one.
fn picture_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Whether the file at `path` begins as a picture does: one cut short by a power cut is looked
/// for again.
fn is_picture(path: &Path) -> bool {
    let mut start = Vec::new();
    fs::File::open(path).is_ok_and(|file| file.take(16).read_to_end(&mut start).is_ok())
        && picture_extension(&start).is_some()
}

/// The largest logo worth decoding: Steam asks for 1280×720 at most.
const MAX_LOGO_SIDE: u32 = 8192;
const MAX_LOGO_MEMORY: usize = 128 * 1024 * 1024;
/// Under this a pixel is not seen, from the other one up hardly anything is seen through it.
const CLEAR_ALPHA: u8 = 16;
const SOLID_ALPHA: u8 = 200;
/// How much the grey of a plain surface changes from a point to another, by compression alone.
const PLAIN_SPREAD: u8 = 48;

/// Whether a logo has nothing drawn in it: it is all transparent, and the title would not be
/// seen at all, or it is a plain box of one color, as the one Steam serves for Battlefield 6.
/// What cannot be decoded here is left to the interface, which then writes the title.
fn is_blank_logo(bytes: &[u8]) -> bool {
    if picture_extension(bytes) != Some("png") {
        return false;
    }
    blank_png(bytes).unwrap_or(false)
}

fn blank_png(bytes: &[u8]) -> Option<bool> {
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: MAX_LOGO_MEMORY });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.width.max(info.height) > MAX_LOGO_SIDE {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?.min(MAX_LOGO_MEMORY)];
    let frame = reader.next_frame(&mut pixels).ok()?;
    let (colors, has_alpha) = match frame.color_type {
        png::ColorType::Grayscale => (1, false),
        png::ColorType::GrayscaleAlpha => (1, true),
        png::ColorType::Rgb => (3, false),
        png::ColorType::Rgba => (3, true),
        png::ColorType::Indexed => return None,
    };
    let (mut all_clear, mut all_solid) = (true, true);
    let (mut low, mut high) = ([u8::MAX; 3], [u8::MIN; 3]);
    for pixel in pixels[..frame.buffer_size()].chunks_exact(colors + usize::from(has_alpha)) {
        let alpha = if has_alpha { pixel[colors] } else { u8::MAX };
        all_clear &= alpha < CLEAR_ALPHA;
        all_solid &= alpha >= SOLID_ALPHA;
        for (at, value) in pixel[..colors].iter().enumerate() {
            low[at] = low[at].min(*value);
            high[at] = high[at].max(*value);
        }
    }
    let is_plain = (0..colors).all(|at| high[at].saturating_sub(low[at]) <= PLAIN_SPREAD);
    Some(all_clear || all_solid && is_plain)
}

#[derive(Clone, Copy)]
enum Picture {
    Hero,
    Logo,
}

struct Look<'a> {
    client: &'a MetadataClient,
    game: &'a DetectedGame,
    dir: &'a Path,
    /// The screen shows the larger wide picture better than the small one, and it is worth its size.
    large: bool,
    entry: ArtEntry,
}

impl MetadataClient {
    /// Looks for the wide picture and the logo of `game`, starting from what is `known`, and
    /// saves what it finds in `dir`.
    pub fn find_big_picture_art(
        &self,
        game: &DetectedGame,
        mut known: ArtEntry,
        api_key: Option<&str>,
        large: bool,
        dir: &Path,
        now_ms: u64,
    ) -> ArtEntry {
        let api_key = api_key.map(str::trim).filter(|key| !key.is_empty());
        if let Some(file) = known.logo.as_deref().filter(|_| !known.logo_checked) {
            let path = dir.join(file);
            if fs::read(&path).is_ok_and(|bytes| is_blank_logo(&bytes)) {
                let _ = fs::remove_file(path);
                known.logo = None;
            } else if known.is_complete() {
                return ArtEntry { logo_checked: true, ..known };
            }
        }
        let mut look = Look {
            client: self,
            game,
            dir,
            large,
            entry: ArtEntry {
                about: subject(game),
                looked_at: now_ms,
                asked_sgdb: api_key.is_some(),
                unanswered: false,
                logo_checked: true,
                ..known
            },
        };
        if let Some(key) = api_key.filter(|_| chosen_match(game).is_some() && !look.entry.is_complete()) {
            // Steam's page with the same title may be the other game's: only if there is nothing
            look.on_steamgriddb(key);
            if look.entry.hero.is_some() || look.entry.logo.is_some() {
                return look.entry;
            }
        }
        let official = look.on_its_steam_page();
        if let Some(key) = api_key.filter(|_| !look.entry.is_complete()) {
            look.on_steamgriddb(key);
        }
        if !official && look.entry.hero.is_none() {
            look.on_the_steam_page_called_the_same();
        }
        look.entry
    }
}

impl Look<'_> {
    /// Steam's artwork of the game: its own on Steam; for a game of another store, that of the
    /// page matched to it, once its name turns out to be the same. Returns whether there is
    /// such a page.
    fn on_its_steam_page(&mut self) -> bool {
        match self.game.steam_store_id().and_then(|appid| appid.parse().ok()) {
            Some(appid) => self.on_steam_page(appid, self.game.platform != GamePlatform::Steam),
            None => false,
        }
    }

    fn on_the_steam_page_called_the_same(&mut self) {
        if self.game.platform == GamePlatform::Steam {
            return;
        }
        match self.client.find_steam_app_by_title(&self.game.clean_title) {
            Ok(Some(appid)) => {
                if let Ok(appid) = appid.parse() {
                    self.on_steam_page(appid, true);
                }
            }
            Ok(None) => {}
            Err(_) => self.entry.unanswered = true,
        }
    }

    fn on_steam_page(&mut self, appid: u64, check_name: bool) -> bool {
        let Ok(item) = self
            .client
            .fetch_steam_store_item(appid, serde_json::json!({ "include_assets": true }))
        else {
            self.entry.unanswered = true;
            return false;
        };
        let name = item.as_ref().and_then(|item| item.get("name")).and_then(Value::as_str);
        if check_name && !name.is_some_and(|name| is_called(name, self.game)) {
            return false;
        }
        let listed = |key: &str| item.as_ref().and_then(|item| self.client.steam_asset_url(item, key));
        // Where the pictures of the older apps are, also of the ones no longer on the store.
        // The logo is never listed: it answers there or not at all
        let plain = |file: &str| Some(format!("{}/steam/apps/{appid}/{file}", self.client.steam_assets_base_url));
        let heroes = [
            listed("library_hero_2x").filter(|_| self.large),
            listed("library_hero"),
            plain("library_hero.jpg"),
        ];
        let logos = [plain("logo.png")];
        self.take(Picture::Hero, heroes);
        self.take(Picture::Logo, logos);
        true
    }

    fn on_steamgriddb(&mut self, key: &str) {
        let id = match self.game.steamgriddb_id {
            Some(id) => id,
            None => match self.client.resolve_sgdb_match(key, self.game) {
                Ok(Some(found)) if found.exact_steam_match || is_called(&found.game.name, self.game) => found.game.id,
                Ok(_) => return,
                Err(_) => {
                    self.entry.unanswered = true;
                    return;
                }
            },
        };
        // The black logos are left out: they are drawn for light backgrounds, and here there
        // is a picture behind them
        let questions = [
            (Picture::Hero, format!("heroes/game/{id}?dimensions=1920x620,3840x1240")),
            (Picture::Hero, format!("heroes/game/{id}")),
            (Picture::Logo, format!("logos/game/{id}?styles=official,white,custom")),
        ];
        for (picture, question) in questions {
            if self.has(picture) {
                continue;
            }
            let url = format!("{}/{question}", self.client.sgdb_base_url);
            match self.client.fetch_best_image_url(key, &url, false) {
                Ok(found) => self.take(picture, [found]),
                Err(_) => self.entry.unanswered = true,
            }
        }
    }

    fn has(&self, picture: Picture) -> bool {
        match picture {
            Picture::Hero => self.entry.hero.is_some(),
            Picture::Logo => self.entry.logo.is_some(),
        }
    }

    /// Saves the first of `addresses` that gives a picture, unless there is one already.
    fn take(&mut self, picture: Picture, addresses: impl IntoIterator<Item = Option<String>>) {
        if self.has(picture) {
            return;
        }
        let kind = match picture {
            Picture::Hero => "hero",
            Picture::Logo => "logo",
        };
        let stem = format!("{}-{kind}", sanitize_filename_id(&self.game.id));
        for address in addresses.into_iter().flatten() {
            match self.download(picture, &address, &stem) {
                Ok(None) => {}
                Ok(file) => {
                    match picture {
                        Picture::Hero => self.entry.hero = file,
                        Picture::Logo => self.entry.logo = file,
                    }
                    return;
                }
                Err(()) => self.entry.unanswered = true,
            }
        }
    }

    /// Downloads a picture and returns the name of its file. `Ok(None)`: there is no picture
    /// at that address. `Err`: it could not be asked for, or saved.
    fn download(&self, picture: Picture, address: &str, stem: &str) -> Result<Option<String>, ()> {
        let response = match self.client.agent.get(address).call() {
            Ok(response) => response,
            Err(ureq::Error::Status(429, _)) => return Err(()),
            Err(ureq::Error::Status(400..=499, _)) => return Ok(None),
            Err(_) => return Err(()),
        };
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(MAX_PICTURE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| ())?;
        if bytes.len() as u64 > MAX_PICTURE_BYTES {
            return Ok(None);
        }
        let Some(extension) = picture_extension(&bytes) else {
            return Ok(None);
        };
        if matches!(picture, Picture::Logo) && is_blank_logo(&bytes) {
            return Ok(None);
        }
        fs::create_dir_all(self.dir).map_err(|_| ())?;
        remove_existing_cover_variants(self.dir, stem);
        let file = format!("{stem}.{extension}");
        write_bytes_atomic(&self.dir.join(&file), &bytes).map_err(|_| ())?;
        Ok(Some(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http;
    use std::sync::{Arc, Mutex};
    use tempfile::tempdir;

    // As much of a PNG as the check looks at; the test server answers with text only
    const PICTURE: &str = "RIFF____WEBPpicture";
    const NOW: u64 = 1_800_000_000_000;

    fn game(id: &str, platform: GamePlatform, title: &str, appid: Option<&str>) -> DetectedGame {
        DetectedGame::new_detected(
            id.to_string(),
            title.to_string(),
            title.to_string(),
            platform,
            appid.map(str::to_string),
            String::new(),
            None,
            None,
        )
    }

    /// Steam and SteamGridDB in one: `pages` are the store items by appid, `there` the
    /// addresses (after the host) that give a picture.
    fn services(pages: &'static [(u64, &'static str)], there: &'static [&'static str]) -> (MetadataClient, Arc<Mutex<Vec<String>>>) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let base = Arc::new(Mutex::new(String::new()));
        let own = Arc::clone(&base);
        let address = test_http::spawn(move |request| {
            let path = request.path.clone();
            log.lock().unwrap().push(path.clone());
            let base = own.lock().unwrap().clone();
            if path.starts_with("/IStoreBrowseService/") {
                let items: Vec<Value> = pages
                    .iter()
                    .filter(|(appid, _)| path.contains(&format!("%22appid%22%3A{appid}%7D")))
                    .map(|(appid, name)| {
                        serde_json::json!({
                            "appid": appid, "success": 1, "name": name,
                            "assets": {
                                "asset_url_format": format!("steam/apps/{appid}/${{FILENAME}}?t=1"),
                                "library_hero": "hash/library_hero.jpg",
                                "library_hero_2x": "hash/library_hero_2x.jpg",
                            }
                        })
                    })
                    .collect();
                return (200, serde_json::json!({ "response": { "store_items": items } }).to_string());
            }
            if path.starts_with("/actions/SearchApps/") {
                let apps: Vec<Value> = pages
                    .iter()
                    .map(|(appid, name)| serde_json::json!({ "appid": appid.to_string(), "name": name }))
                    .collect();
                return (200, Value::Array(apps).to_string());
            }
            if path.starts_with("/search/autocomplete/") {
                return (200, r#"{"success":true,"data":[{"id":77,"name":"Alan Wake 2","types":[],"verified":true}]}"#.into());
            }
            if path == "/heroes/game/77?dimensions=1920x620,3840x1240" && there.contains(&"/sgdb/hero.webp") {
                return (200, format!(r#"{{"success":true,"data":[{{"url":"{base}/sgdb/hero.webp"}}]}}"#));
            }
            if path.starts_with("/logos/game/77") && there.contains(&"/sgdb/logo.webp") {
                return (200, format!(r#"{{"success":true,"data":[{{"url":"{base}/sgdb/logo.webp"}}]}}"#));
            }
            if path.starts_with("/heroes/") || path.starts_with("/logos/") {
                return (200, r#"{"success":true,"data":[]}"#.into());
            }
            match there.iter().find(|address| path == **address) {
                Some(address) if address.ends_with("page.png") => (200, "<html>not a picture</html>".into()),
                Some(_) => (200, PICTURE.into()),
                None => (404, "{}".into()),
            }
        });
        *base.lock().unwrap() = address.clone();
        let mut client = MetadataClient::with_base_urls(&address, &address, &address);
        client.steam_assets_base_url = address;
        (client, asked)
    }

    #[test]
    fn a_steam_game_gets_steams_own_pictures() {
        const THERE: &[&str] = &[
            "/steam/apps/620/hash/library_hero.jpg?t=1",
            "/steam/apps/620/hash/library_hero_2x.jpg?t=1",
            "/steam/apps/620/logo.png",
        ];
        let (client, asked) = services(&[(620, "Portal 2")], THERE);
        let dir = tempdir().unwrap();
        let portal = game("steam:620", GamePlatform::Steam, "Portal 2", Some("620"));

        let mut index = ArtIndex::load(dir.path());
        assert!(index.is_due(&portal, false, NOW), "never looked for");
        let found = client.find_big_picture_art(&portal, index.known(&portal), Some(" "), false, dir.path(), NOW);
        assert_eq!(found.hero.as_deref(), Some("steam_620-hero.webp"), "named by what it is, not by its address");
        assert_eq!(found.logo.as_deref(), Some("steam_620-logo.webp"));
        assert!(!asked.lock().unwrap().iter().any(|path| path.contains("_2x")), "a small screen does with the small one");
        index.record(&portal.id, found).unwrap();

        let reread = ArtIndex::load(dir.path());
        assert!(!reread.is_due(&portal, true, NOW + RETRY_MISSING_MS), "nothing is missing");
        let (hero, logo) = reread.pictures("steam:620");
        assert_eq!(fs::read_to_string(hero.clone().unwrap()).unwrap(), PICTURE);
        assert!(logo.is_some());

        // A picture deleted by hand comes back
        fs::remove_file(hero.unwrap()).unwrap();
        assert!(reread.is_due(&portal, false, NOW));
        assert_eq!(reread.known(&portal).hero, None);
        let large = client.find_big_picture_art(&portal, reread.known(&portal), None, true, dir.path(), NOW);
        assert!(large.is_complete());
        let asked = asked.lock().unwrap();
        assert_eq!(asked.iter().filter(|path| path.ends_with("/logo.png")).count(), 1, "what is there is kept");
        assert!(asked.iter().any(|path| path.contains("library_hero_2x")));
    }

    #[test]
    fn a_page_is_used_only_when_it_carries_the_same_title() {
        const THERE: &[&str] = &[
            "/steam/apps/10/hash/library_hero.jpg?t=1",
            "/steam/apps/10/logo.png",
            "/steam/apps/20/hash/library_hero.jpg?t=1",
        ];
        let (client, _) = services(&[(10, "Control"), (20, "Control Ultimate Edition")], THERE);
        let dir = tempdir().unwrap();
        let look = |game: &DetectedGame| client.find_big_picture_art(game, ArtEntry::default(), None, false, dir.path(), NOW);

        assert!(look(&game("epic:control", GamePlatform::Epic, "Control", None)).is_complete(), "found by its title");
        let near = look(&game("epic:other", GamePlatform::Epic, "Control Freak", None));
        assert_eq!((near.hero, near.logo, near.unanswered), (None, None, false));

        // The page matched to it for its texts turns out to be another game's
        let mut wrong = game("gog:quake", GamePlatform::Gog, "Quake", None);
        wrong.steam_store_appid = Some("10".into());
        assert_eq!(look(&wrong).hero, None);
        let mut right = game("gog:control", GamePlatform::Gog, "Control", None);
        right.steam_store_appid = Some("10".into());
        assert!(look(&right).is_complete());
    }

    #[test]
    fn steamgriddb_fills_what_steam_lacks() {
        let (client, asked) = services(&[], &["/sgdb/hero.webp", "/sgdb/logo.webp"]);
        let dir = tempdir().unwrap();
        let alan = game("epic:alan", GamePlatform::Epic, "Alan Wake 2", None);
        let mut index = ArtIndex::load(dir.path());

        let without_key = client.find_big_picture_art(&alan, ArtEntry::default(), None, false, dir.path(), NOW);
        assert_eq!(without_key.hero, None);
        index.record(&alan.id, without_key).unwrap();
        assert!(!index.is_due(&alan, false, NOW + 1), "nobody has it: not asked at every step");
        assert!(index.is_due(&alan, false, NOW + RETRY_MISSING_MS));
        assert!(index.is_due(&alan, true, NOW + 1), "the key was set since");

        let with_key = client.find_big_picture_art(&alan, index.known(&alan), Some("key"), false, dir.path(), NOW);
        assert!(with_key.is_complete());

        // A search hit with another name is another game
        let other = game("epic:other", GamePlatform::Epic, "Alan Wake 3", None);
        let looked = client.find_big_picture_art(&other, ArtEntry::default(), Some("key"), false, dir.path(), NOW);
        assert_eq!(looked.hero, None);
        // Unless the match is the one the game's cover came from
        let mut chosen = other.clone();
        chosen.steamgriddb_id = Some(77);
        assert!(client.find_big_picture_art(&chosen, ArtEntry::default(), Some("key"), false, dir.path(), NOW).is_complete());
        assert!(asked.lock().unwrap().iter().any(|path| path.starts_with("/logos/game/77?styles=official,white,custom")));
    }

    #[test]
    fn of_two_games_with_one_title_the_chosen_one_counts() {
        const THERE: &[&str] =
            &["/steam/apps/10/hash/library_hero.jpg?t=1", "/steam/apps/10/logo.png", "/sgdb/hero.webp", "/sgdb/logo.webp"];
        let (client, asked) = services(&[(10, "Prey")], THERE);
        let dir = tempdir().unwrap();
        let mut prey = game("epic:prey", GamePlatform::Epic, "Prey", None);
        prey.steam_store_appid = Some("10".to_string());
        let mut index = ArtIndex::load(dir.path());
        let of_the_page = client.find_big_picture_art(&prey, ArtEntry::default(), Some("key"), false, dir.path(), NOW);
        assert!(of_the_page.is_complete());
        index.record(&prey.id, of_the_page).unwrap();
        assert!(!asked.lock().unwrap().iter().any(|path| path.contains("/game/77")));

        // Found while looking for a cover, the match says nothing new; picked by hand, it does
        prey.steamgriddb_id = Some(77);
        assert!(!index.is_due(&prey, true, NOW + 1));
        prey.custom_override = true;
        assert!(index.is_due(&prey, true, NOW + 1));
        asked.lock().unwrap().clear();
        let chosen = client.find_big_picture_art(&prey, index.known(&prey), Some("key"), false, dir.path(), NOW);
        assert!(chosen.is_complete());
        assert!(!asked.lock().unwrap().iter().any(|path| path.contains("/steam/apps/")));
        // With no key there is only the page
        assert!(client.find_big_picture_art(&prey, ArtEntry::default(), None, false, dir.path(), NOW).is_complete());
    }

    #[test]
    fn a_picture_cut_short_is_looked_for_again() {
        let dir = tempdir().unwrap();
        let portal = game("steam:620", GamePlatform::Steam, "Portal 2", Some("620"));
        for file in ["hero.webp", "logo.webp"] {
            fs::write(dir.path().join(file), PICTURE).unwrap();
        }
        let mut index = ArtIndex::load(dir.path());
        let entry = ArtEntry {
            hero: Some("hero.webp".to_string()),
            logo: Some("logo.webp".to_string()),
            about: subject(&portal),
            looked_at: NOW,
            logo_checked: true,
            ..ArtEntry::default()
        };
        index.record(&portal.id, entry).unwrap();
        assert!(!index.is_due(&portal, false, NOW + 1));
        fs::write(dir.path().join("hero.webp"), [0; 64]).unwrap();
        assert!(index.is_due(&portal, false, NOW + 1));
        let known = index.known(&portal);
        assert!(known.hero.is_none() && known.logo.is_some());
    }

    /// A PNG of 64×32 pixels, each one as `pixel` says by its place: grey and alpha.
    fn drawn(pixel: impl Fn(u32, u32) -> [u8; 2]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 64, 32);
        encoder.set_color(png::ColorType::GrayscaleAlpha);
        encoder.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = (0..32).flat_map(|y| (0..64).map(move |x| (x, y))).flat_map(|(x, y)| pixel(x, y)).collect();
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
        bytes
    }

    /// The plain grey box Steam serves in place of a logo, with the noise of its compression.
    fn grey_box() -> Vec<u8> {
        drawn(|x, y| [72 + ((x + y) % 9) as u8, 245 + ((x * y) % 11) as u8])
    }

    fn white_letters() -> Vec<u8> {
        drawn(|x, _| if x % 8 < 3 { [255, 255] } else { [255, 0] })
    }

    #[test]
    fn a_logo_with_nothing_in_it_is_no_logo() {
        assert!(is_blank_logo(&grey_box()), "a plain box");
        assert!(is_blank_logo(&drawn(|x, _| [x as u8, 3])), "nothing to be seen, whatever color it has");

        assert!(!is_blank_logo(&white_letters()), "one color is enough on a transparent background");
        assert!(!is_blank_logo(&drawn(|x, _| if x % 8 < 3 { [250, 255] } else { [20, 255] })), "a badge with a drawing");
        assert!(!is_blank_logo(&drawn(|x, y| if (x, y) == (9, 9) { [255, 255] } else { [0, 0] })), "small, but there");

        let whole = grey_box();
        for other in [&whole[..whole.len() / 2], b"\x89PNG\r\n\x1a\nnot a png", PICTURE.as_bytes(), b""] {
            assert!(!is_blank_logo(other), "what cannot be read is not judged");
        }
    }

    #[test]
    fn an_empty_logo_saved_before_gives_its_place_to_another() {
        let (client, asked) = services(&[(620, "Portal 2")], &["/sgdb/logo.webp"]);
        let dir = tempdir().unwrap();
        let portal = game("steam:620", GamePlatform::Steam, "Portal 2", Some("620"));
        let mut index = ArtIndex::load(dir.path());
        let save = |index: &mut ArtIndex, logo: Vec<u8>| {
            fs::write(dir.path().join("steam_620-hero.webp"), PICTURE).unwrap();
            fs::write(dir.path().join("steam_620-logo.png"), logo).unwrap();
            // As the first builds of Big Picture wrote it
            let entry = r#"{"steam:620":{"hero":"steam_620-hero.webp","logo":"steam_620-logo.png","about":"steam:620","lookedAt":1799999999999}}"#;
            fs::write(dir.path().join(INDEX_FILE), entry).unwrap();
            *index = ArtIndex::load(dir.path());
        };

        save(&mut index, white_letters());
        assert!(index.is_due(&portal, false, NOW), "not looked at yet");
        let kept = client.find_big_picture_art(&portal, index.known(&portal), Some("key"), false, dir.path(), NOW);
        assert_eq!(kept.logo.as_deref(), Some("steam_620-logo.png"));
        assert!(asked.lock().unwrap().is_empty(), "a good one is not downloaded again");
        index.record(&portal.id, kept).unwrap();
        assert!(!index.is_due(&portal, true, NOW + 1), "looked at once");

        // Without a key nobody has another: the title takes its place
        save(&mut index, grey_box());
        let without = client.find_big_picture_art(&portal, index.known(&portal), None, false, dir.path(), NOW);
        assert_eq!((without.hero.as_deref(), &without.logo), (Some("steam_620-hero.webp"), &None));
        assert!(!dir.path().join("steam_620-logo.png").exists());
        index.record(&portal.id, without).unwrap();
        assert!(!index.is_due(&portal, false, NOW + 1), "not asked at every step");

        save(&mut index, grey_box());
        let mut portal = portal;
        portal.steamgriddb_id = Some(77);
        let with_key = client.find_big_picture_art(&portal, index.known(&portal), Some("key"), false, dir.path(), NOW);
        assert_eq!(with_key.logo.as_deref(), Some("steam_620-logo.webp"));
    }

    #[test]
    fn a_service_that_does_not_answer_is_asked_again_soon() {
        let client = MetadataClient::with_base_urls("http://127.0.0.1:1", "http://127.0.0.1:1", "http://127.0.0.1:1");
        let dir = tempdir().unwrap();
        let portal = game("steam:620", GamePlatform::Steam, "Portal 2", Some("620"));
        let mut index = ArtIndex::load(dir.path());
        let looked = client.find_big_picture_art(&portal, ArtEntry::default(), None, false, dir.path(), NOW);
        assert!(looked.unanswered && looked.hero.is_none());
        index.record(&portal.id, looked).unwrap();
        assert!(!index.is_due(&portal, false, NOW + RETRY_UNANSWERED_MS - 1));
        assert!(index.is_due(&portal, false, NOW + RETRY_UNANSWERED_MS));
    }

    #[test]
    fn a_page_served_as_a_picture_is_not_saved() {
        assert_eq!(picture_extension(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(picture_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(picture_extension(PICTURE.as_bytes()), Some("webp"));
        for other in [&b"<html>"[..], b"", b"RIFF____WAVEdata", b"GIF89a"] {
            assert_eq!(picture_extension(other), None);
        }
    }

    #[test]
    fn the_index_stays_inside_its_folder_and_follows_the_library() {
        let dir = tempdir().unwrap();
        let art = dir.path().join("art");
        fs::create_dir_all(&art).unwrap();
        fs::write(dir.path().join("secret.png"), PICTURE).unwrap();
        for file in ["a-hero.png", "b-hero.png"] {
            fs::write(art.join(file), PICTURE).unwrap();
        }
        fs::write(
            art.join(INDEX_FILE),
            r#"{"a":{"hero":"a-hero.png"},"b":{"hero":"b-hero.png","logo":"../secret.png"}}"#,
        )
        .unwrap();
        let mut index = ArtIndex::load(&art);
        assert_eq!(index.pictures("a"), (Some(art.join("a-hero.png")), None));
        assert_eq!(index.pictures("b").1, None, "a path is not a file of the folder");

        index.forget_all_but(&HashSet::from(["a".to_string()])).unwrap();
        assert!(art.join("a-hero.png").exists() && !art.join("b-hero.png").exists());
        assert!(dir.path().join("secret.png").exists());
        assert_eq!(ArtIndex::load(&art).pictures("b"), (None, None));

        // Renamed by hand, it is another game to look for
        let mut renamed = game("a", GamePlatform::Epic, "Another title", None);
        assert!(index.is_due(&renamed, false, NOW));
        assert_eq!(index.known(&renamed).hero, None);
        renamed.clean_title.clear();
        assert_eq!(index.known(&renamed).hero.as_deref(), Some("a-hero.png"));

        fs::write(art.join(INDEX_FILE), "not json").unwrap();
        assert_eq!(ArtIndex::load(&art).pictures("a"), (None, None));
    }
}
