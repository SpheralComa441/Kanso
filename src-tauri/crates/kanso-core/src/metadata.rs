use crate::cleaner::{clean_game_title, is_placeholder_title};
use crate::i18n::{Lang, T};
use crate::models::{now_timestamp_ms, DetectedGame, GamePlatform, SgdbGameMatch};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const DEFAULT_SGDB_BASE_URL: &str = "https://www.steamgriddb.com/api/v2";
const DEFAULT_STEAM_STORE_BASE_URL: &str = "https://store.steampowered.com";
const DEFAULT_STEAM_COMMUNITY_BASE_URL: &str = "https://steamcommunity.com";
pub(crate) const DEFAULT_STEAM_API_BASE_URL: &str = "https://api.steampowered.com";
pub(crate) const DEFAULT_STEAM_ASSETS_BASE_URL: &str =
    "https://shared.akamai.steamstatic.com/store_item_assets";

/// Metadata extracted from the public Steam Store API (`&l=italian`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamStoreMetadata {
    pub steam_appid: String,
    /// Official store name of the app, used to replace `appid_<id>` placeholder titles.
    pub name: Option<String>,
    /// Store classification, lower-cased: `game`, `dlc`, `music`, `application`, ...
    pub app_type: Option<String>,
    pub short_description: Option<String>,
    pub genres: Vec<String>,
}

/// Answer of the Steam Store API about one app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SteamStoreLookup {
    Found(SteamStoreMetadata),
    /// The store answered and has no page for this app (delisted, tool, no search hit).
    NotListed,
    /// The store could not be reached or sent an unusable answer: worth retrying later.
    Unavailable,
}

/// What an automatic metadata pass did to a game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnrichOutcome {
    /// Something the user can see changed (title, cover, description, genres, visibility).
    pub changed: bool,
    /// This pass learned the app is not a game (soundtrack, DLC, ...) and hid it.
    pub auto_hidden: bool,
    /// Non-fatal SteamGridDB problem (bad API key, network error) worth surfacing.
    pub warning: Option<String>,
}

/// How many of a game's Steam community tags are kept, most relevant first.
pub(crate) const MAX_GAME_TAGS: usize = 15;

/// How long to wait before automatically retrying a game whose metadata is still incomplete.
pub const METADATA_RETRY_INTERVAL_MS: u64 = 24 * 60 * 60 * 1000;

/// Steam store app types that are not something to launch from a game library.
const NON_GAME_APP_TYPES: &[&str] = &[
    "music",
    "dlc",
    "video",
    "episode",
    "series",
    "advertising",
    "hardware",
];

/// `true` while automatic lookup still has something to find for `game`: a cover (Steam games
/// can always get Steam's own artwork, other stores need a SteamGridDB key), description and
/// genres, the official name behind a provisional title, the store type of a Steam app, its
/// community tags, or texts cached in a language other than `lang`. Hidden games are left alone.
pub fn needs_metadata(game: &DetectedGame, has_api_key: bool, lang: Lang) -> bool {
    // A game that is not on disk is completed when its sheet is opened: a library can hold
    // hundreds of them, and looking each one up unasked would be a download nobody wanted
    if game.is_hidden || !game.is_installed {
        return false;
    }
    let missing_cover = cover_is_missing(game) && (has_api_key || steam_appid_of(game).is_some());
    let missing_details = game.short_description.is_none() && game.genres.is_empty();
    let steam_type_unknown = game.app_type.is_none() && steam_appid_of(game).is_some();
    missing_cover
        || missing_details
        || game.title_provisional
        || steam_type_unknown
        || needs_tags(game, lang)
        || needs_store_page(game)
        || needs_translation(game, lang)
}

/// Whether an automatic metadata pass should run for `game` now. Incomplete games are retried
/// at most once per [`METADATA_RETRY_INTERVAL_MS`] unless `retry_now` (the user asked for a
/// scan, changed language, or just configured an API key). Games whose cached texts or tags
/// belong to another language are always due so a transient error or interruption never leaves
/// mixed languages stuck for a day.
pub fn is_metadata_sync_due(
    game: &DetectedGame,
    has_api_key: bool,
    lang: Lang,
    now_ms: u64,
    retry_now: bool,
) -> bool {
    let wrong_language =
        needs_translation(game, lang) || (game.tags_lang.is_some() && needs_tags(game, lang));
    needs_metadata(game, has_api_key, lang)
        && (retry_now
            || wrong_language
            || game.metadata_attempted_at == 0
            || now_ms.saturating_sub(game.metadata_attempted_at) >= METADATA_RETRY_INTERVAL_MS)
}

/// `true` for an installed game whose only pending metadata work is refreshing its language
/// (description, genres, community tags) and whose Steam store page is already known, so it
/// can be refreshed fifty games per request via `IStoreBrowseService` instead of hitting the
/// strictly rate-limited per-app `appdetails` endpoint one game at a time.
pub(crate) fn can_batch_translate_installed(
    game: &DetectedGame,
    has_api_key: bool,
    lang: Lang,
    now_ms: u64,
    retry_now: bool,
) -> bool {
    if !is_metadata_sync_due(game, has_api_key, lang, now_ms, retry_now) {
        return false;
    }
    let missing_cover = cover_is_missing(game) && (has_api_key || steam_appid_of(game).is_some());
    let missing_details = game.short_description.is_none() && game.genres.is_empty();
    let steam_type_unknown = game.app_type.is_none() && steam_appid_of(game).is_some();
    if missing_cover
        || missing_details
        || game.title_provisional
        || steam_type_unknown
        || needs_store_page(game)
        || game.steam_store_id().is_none()
    {
        return false;
    }
    let translate = needs_translation(game, lang);
    if translate && !game.genres.is_empty() && translate_all_steam_genres(&game.genres, lang).is_none()
    {
        // Contains a genre outside the known Steam store table: let `appdetails` translate it
        return false;
    }
    translate || needs_tags(game, lang)
}

/// `true` for a game that is not on disk and came without any cover: its store gave none
/// (Battle.net never does) and nothing has found one since. Such games are few, so a cover
/// is looked for without waiting for their sheet to be opened (see
/// [`MetadataClient::find_missing_cover`]).
pub fn needs_cover_while_absent(game: &DetectedGame) -> bool {
    !game.is_installed && !game.is_hidden && game.cover_path.is_none()
}

/// Whether a cover should be looked for now, for a game [`needs_cover_while_absent`] names:
/// at most once per [`METADATA_RETRY_INTERVAL_MS`] unless `retry_now`.
pub fn is_absent_cover_due(game: &DetectedGame, now_ms: u64, retry_now: bool) -> bool {
    needs_cover_while_absent(game)
        && (retry_now
            || game.metadata_attempted_at == 0
            || now_ms.saturating_sub(game.metadata_attempted_at) >= METADATA_RETRY_INTERVAL_MS)
}

fn cover_is_missing(game: &DetectedGame) -> bool {
    game.cover_path
        .as_deref()
        .is_none_or(|p| !Path::new(p).is_file())
}

/// Automatically fetched description/genres exist but in another language (or still carry a
/// Steam store genre spelled for another language). Texts the user edited by hand are never
/// replaced.
pub(crate) fn needs_translation(game: &DetectedGame, lang: Lang) -> bool {
    !game.custom_override
        && (game.short_description.is_some() || !game.genres.is_empty())
        && (game.metadata_lang.as_deref() != Some(lang.code())
            || has_foreign_steam_genre(&game.genres, lang))
}

/// Tags were never fetched, or are in another language.
pub(crate) fn needs_tags(game: &DetectedGame, lang: Lang) -> bool {
    game.tags_lang.as_deref() != Some(lang.code())
}

/// A game from another store whose Steam store page was never looked up.
fn needs_store_page(game: &DetectedGame) -> bool {
    game.platform != GamePlatform::Steam && game.steam_store_appid.is_none()
}

fn steam_appid_of(game: &DetectedGame) -> Option<&str> {
    if game.platform != GamePlatform::Steam {
        return None;
    }
    game.platform_app_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

/// Apps asked about in one request to the store service.
pub(crate) const STEAM_SUMMARY_BATCH: usize = 50;
/// `type` of a game in the store service's answers (4 is DLC, 11 a soundtrack, ...).
const STEAM_STORE_TYPE_GAME: u64 = 0;

/// What the store says about a Steam app: enough to decide whether to list it, and to show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamAppSummary {
    pub appid: u64,
    /// `None` when the store does not list the app (delisted, a tool, region-locked).
    pub name: Option<String>,
    pub is_game: bool,
    /// Address of the vertical library cover on Steam's CDN (the landscape header when the
    /// game has no vertical art).
    pub cover_url: Option<String>,
}

/// Community tags that are also store genres, with the genre's official name in each interface
/// language (Italian, English, Spanish, Russian), as the store's `appdetails` spells it. The
/// tag itself is named differently in some languages ("Simulación" / "Simuladores"), and a
/// genre must be spelled one way for the games carrying it to be listed together.
/// "Early Access" is left out on purpose: the tag outlives the early access.
///
/// Read off an app's [`MAX_GAME_TAGS`] most relevant tags, these agree with the genres its
/// publisher chose about three times out of four either way (measured on fifty games of a
/// real library; fewer tags miss genres, more tags invent them).
const STEAM_GENRE_TAGS: &[(u64, [&str; 4])] = &[
    (19, ["Azione", "Action", "Acción", "Экшены"]),
    (21, ["Avventura", "Adventure", "Aventura", "Приключенческие игры"]),
    (122, ["GDR", "RPG", "Rol", "Ролевые игры"]),
    (9, ["Strategia", "Strategy", "Estrategia", "Стратегии"]),
    (599, ["Simulazione", "Simulation", "Simuladores", "Симуляторы"]),
    (597, ["Passatempo", "Casual", "Casual", "Казуальные игры"]),
    (492, ["Indie", "Indie", "Indie", "Инди"]),
    (699, ["Corse", "Racing", "Carreras", "Гонки"]),
    (701, ["Sport", "Sports", "Deportes", "Спорт"]),
    (
        128,
        [
            "Multigiocatore di massa",
            "Massively Multiplayer",
            "Multijugador masivo",
            "Многопользовательские игры",
        ],
    ),
];
/// The store's "Free to Play" genre: read from the app's `is_free` flag, not from a tag.
const STEAM_FREE_TO_PLAY_GENRE: [&str; 4] =
    ["Free-to-Play", "Free To Play", "Free to Play", "Бесплатные"];
/// Additional official/historical Steam spellings of "Free to Play" that map to
/// [`STEAM_FREE_TO_PLAY_GENRE`].
const STEAM_FREE_TO_PLAY_ALIASES: &[&str] = &["Бесплатно", "Бесплатные игры"];

/// Additional official Steam store genres returned by `appdetails` beyond [`STEAM_GENRE_TAGS`]
/// and [`STEAM_FREE_TO_PLAY_GENRE`], in `[It, En, Es, Ru]` order.
const STEAM_EXTRA_STORE_GENRES: &[[&str; 4]] = &[
    ["Accesso anticipato", "Early Access", "Acceso anticipado", "Ранний доступ"],
    ["Accessori", "Utilities", "Utilidades", "Утилиты"],
    [
        "Animazione e modellistica",
        "Animation & Modeling",
        "Animación y modelado",
        "Анимация и моделирование",
    ],
    [
        "Design e illustrazione",
        "Design & Illustration",
        "Diseño e ilustración",
        "Дизайн и иллюстрация",
    ],
    ["Produzione di audio", "Audio Production", "Producción de audio", "Работа со звуком"],
    ["Produzione di video", "Video Production", "Producción de vídeo", "Создание видео"],
    ["Fotoritocco", "Photo Editing", "Edición fotográfica", "Обработка фото"],
    ["Sviluppo di videogiochi", "Game Development", "Desarrollo de juegos", "Разработка игр"],
    ["Educativi", "Education", "Educación", "Образование"],
    [
        "Software di formazione",
        "Software Training",
        "Formación en software",
        "Обучение работе с ПО",
    ],
    ["Pubblicazione su web", "Web Publishing", "Publicación web", "Веб-разработка"],
    ["Contabilità", "Accounting", "Contabilidad", "Бухгалтерия"],
    ["Violenti", "Violent", "Violentos", "Насилие"],
    ["Gore", "Gore", "Gore", "Мясо"],
    ["Nudità", "Nudity", "Desnudos", "Нагота"],
    ["Contenuti sessuali", "Sexual Content", "Contenido sexual", "Сексуальный контент"],
];

/// Common user-typed or Steam community tag spellings that map to an official Steam store
/// genre (identified by its English store name). Kept separate from [`translate_steam_genre`]
/// so automatic Steam sync only treats official store strings as Steam genres while user
/// categories and aliases normalize to the exact same store spelling. Some software genres
/// also list the spelling Kanso wrote before it had the store's: libraries still hold it.
const STEAM_GENRE_USER_ALIASES: &[(&str, &[&str])] = &[
    ("Action", &["Accion", "Экшен", "Экшн"]),
    ("Adventure", &["Приключение", "Приключения"]),
    (
        "RPG",
        &[
            "Giochi di ruolo",
            "Gioco di ruolo",
            "Role-Playing",
            "Role Playing",
            "Roleplaying",
            "Juego de rol",
            "Juegos de rol",
            "Ролевая игра",
            "Ролевая",
            "РПГ",
        ],
    ),
    ("Strategy", &["Strategico", "Strategici", "Стратегия"]),
    (
        "Simulation",
        &[
            "Simulatore",
            "Simulador",
            "Simulación",
            "Simulacion",
            "Симулятор",
        ],
    ),
    ("Casual", &["Казуальная игра", "Казуальная"]),
    ("Indie", &["Indipendente", "Independiente"]),
    ("Racing", &["Automobilismo", "Гонка"]),
    (
        "Sports",
        &[
            "Sportivo",
            "Sportivi",
            "Deporte",
            "Спортивная игра",
            "Спортивные игры",
            "Спортивные",
        ],
    ),
    (
        "Massively Multiplayer",
        &["MMO", "Multigiocatore online di massa", "ММО"],
    ),
    ("Free To Play", &["F2P", "Gratuito", "Gratis"]),
    ("Utilities", &["Utilita", "Utilità"]),
    ("Education", &["Educativo", "Educacion", "Educational", "Образовательная", "Istruzione"]),
    ("Animation & Modeling", &["Animacion y modelado", "Animazione e modellazione"]),
    ("Design & Illustration", &["Diseno e ilustracion"]),
    ("Audio Production", &["Produccion de audio", "Produzione audio"]),
    ("Video Production", &["Produccion de video", "Produzione video", "Обработка видео"]),
    ("Photo Editing", &["Edicion fotografica"]),
    ("Game Development", &["Sviluppo di giochi", "Desarrollo de videojuegos"]),
    ("Software Training", &["Formazione software", "Formación con software", "Обучение"]),
    ("Web Publishing", &["Publicacion web", "Pubblicazione web"]),
    ("Nudity", &["Nudita"]),
];

/// Common gaming genres and sub-genres that users add by hand or edit manually, in
/// `[It, En, Es, Ru]` order alongside common alternate spellings/aliases.
const COMMON_USER_GENRES: &[([&str; 4], &[&str])] = &[
    // Shooters & combat
    (
        ["Sparatutto", "Shooter", "Disparos", "Шутер"],
        &["Шутеры", "Juego de disparos", "Juegos de disparos"],
    ),
    (
        [
            "Sparatutto in prima persona",
            "FPS",
            "FPS",
            "Шутер от первого лица",
        ],
        &[
            "First-Person Shooter",
            "First Person Shooter",
            "Disparos en primera persona",
        ],
    ),
    (
        [
            "Sparatutto in terza persona",
            "Third-Person Shooter",
            "Disparos en tercera persona",
            "Шутер от третьего лица",
        ],
        &["TPS", "Third Person Shooter"],
    ),
    (
        [
            "Sparatutto tattico",
            "Tactical Shooter",
            "Disparos táctico",
            "Тактический шутер",
        ],
        &["Disparos tactico"],
    ),
    (
        [
            "Sparatutto arena",
            "Arena Shooter",
            "Disparos en arena",
            "Арена-шутер",
        ],
        &[],
    ),
    (
        [
            "Sparatutto a scorrimento",
            "Shoot 'Em Up",
            "Shoot 'Em Up",
            "Shoot 'em up",
        ],
        &["Shmup", "Shoot em up"],
    ),
    (
        ["Looter Shooter", "Looter Shooter", "Looter Shooter", "Лутер-шутер"],
        &[],
    ),
    (
        [
            "Extraction Shooter",
            "Extraction Shooter",
            "Extraction Shooter",
            "Экстракшн-шутер",
        ],
        &[],
    ),
    (
        ["Boomer Shooter", "Boomer Shooter", "Boomer Shooter", "Бумер-шутер"],
        &[],
    ),
    (
        ["Hero Shooter", "Hero Shooter", "Hero Shooter", "Геройский шутер"],
        &[],
    ),
    (
        ["Bullet Hell", "Bullet Hell", "Bullet Hell", "Пулевой ад"],
        &["Danmaku"],
    ),
    (
        ["Picchiaduro", "Fighting", "Lucha", "Файтинг"],
        &["Picchiaduro a incontri", "Lotta", "Файтинги"],
    ),
    (
        ["Picchiaduro a scorrimento", "Beat 'em up", "Beat 'em up", "Beat 'em up"],
        &["Beat em up", "Brawler"],
    ),
    (
        ["Hack and Slash", "Hack and Slash", "Hack and Slash", "Слэшер"],
        &["Hack & Slash", "Slasher", "Хак-энд-слэш"],
    ),
    (
        ["Battle Royale", "Battle Royale", "Battle Royale", "Королевская битва"],
        &["Батл-рояль"],
    ),
    // Action-adventure, platformers & exploration
    (
        [
            "Azione e avventura",
            "Action-Adventure",
            "Acción y aventura",
            "Приключенческий экшен",
        ],
        &["Action Adventure", "Accion y aventura", "Azione-Avventura"],
    ),
    (
        ["Platform", "Platformer", "Plataformas", "Платформер"],
        &["Piattaforme", "Платформеры"],
    ),
    (
        ["Metroidvania", "Metroidvania", "Metroidvania", "Метроидвания"],
        &[],
    ),
    (
        ["Stealth", "Stealth", "Sigilo", "Стелс"],
        &["Furtivo", "Furtività", "Furtivita", "Infiltrazione"],
    ),
    (
        ["Mondo aperto", "Open World", "Mundo abierto", "Открытый мир"],
        &["Open-World"],
    ),
    (["Sandbox", "Sandbox", "Sandbox", "Песочница"], &[]),
    (
        ["Sopravvivenza", "Survival", "Supervivencia", "Выживание"],
        &[],
    ),
    (
        ["Esplorazione", "Exploration", "Exploración", "Исследование"],
        &["Exploracion"],
    ),
    (["Parkour", "Parkour", "Parkour", "Паркур"], &[]),
    // RPG & roguelikes
    (
        ["GDR d'azione", "Action RPG", "Rol de acción", "Ролевой экшен"],
        &[
            "ARPG",
            "Action-RPG",
            "GDR azione",
            "Gioco di ruolo d'azione",
            "Giochi di ruolo d'azione",
            "Rol de accion",
            "Экшен-RPG",
        ],
    ),
    (
        ["JRPG", "JRPG", "JRPG", "Японская ролевая игра"],
        &["GDR giapponese", "Rol japonés", "Rol japones"],
    ),
    (["MMORPG", "MMORPG", "MMORPG", "ММОРПГ"], &[]),
    (
        [
            "GDR tattico",
            "Tactical RPG",
            "Rol táctico",
            "Тактическая ролевая игра",
        ],
        &["TRPG", "SRPG", "Rol tactico"],
    ),
    (
        [
            "GDR a turni",
            "Turn-Based RPG",
            "Rol por turnos",
            "Пошаговая ролевая игра",
        ],
        &["Turn Based RPG"],
    ),
    (
        ["CRPG", "CRPG", "CRPG", "Классическая ролевая игра"],
        &["GDR classico", "Classic RPG", "Rol clásico", "Rol clasico"],
    ),
    (
        ["Roguelike", "Roguelike", "Roguelike", "Рогалик"],
        &["Rogue-like", "Роуглайк"],
    ),
    (
        ["Roguelite", "Roguelite", "Roguelite", "Упрощённый рогалик"],
        &["Rogue-lite", "Роуглайт", "Упрощенный рогалик"],
    ),
    (
        [
            "Azione roguelike",
            "Action Roguelike",
            "Roguelike de acción",
            "Экшен-рогалик",
        ],
        &["Roguelike d'azione", "Roguelike de accion"],
    ),
    (
        [
            "Souls-like",
            "Souls-like",
            "Tipo Dark Souls",
            "Похожа на Dark Souls",
        ],
        &["Soulslike", "Stile Souls", "Соулслайк"],
    ),
    (
        [
            "Dungeon Crawler",
            "Dungeon Crawler",
            "Exploración de mazmorras",
            "Подземелья",
        ],
        &["Exploracion de mazmorras"],
    ),
    // Strategy, tactics, management & simulation sub-genres
    (
        [
            "Strategia in tempo reale",
            "RTS",
            "Estrategia en tiempo real",
            "Стратегия в реальном времени",
        ],
        &["Real-Time Strategy", "Real Time Strategy", "РТС"],
    ),
    (
        [
            "Strategia a turni",
            "Turn-Based Strategy",
            "Estrategia por turnos",
            "Пошаговая стратегия",
        ],
        &["Turn Based Strategy", "TBS"],
    ),
    (
        ["Tattico", "Tactical", "Táctico", "Тактика"],
        &["Tattica", "Tactico", "Tactics", "Тактическая игра"],
    ),
    (
        ["A turni", "Turn-Based", "Por turnos", "Пошаговая"],
        &["Turn Based"],
    ),
    (
        [
            "Combattimento a turni",
            "Turn-Based Combat",
            "Combate por turnos",
            "Пошаговые сражения",
        ],
        &["Turn Based Combat"],
    ),
    (
        [
            "Tower Defense",
            "Tower Defense",
            "Defensa de torres",
            "Башенная защита",
        ],
        &["Difesa della torre", "Защита башен"],
    ),
    (["MOBA", "MOBA", "MOBA", "МОБА"], &[]),
    (
        ["Auto Battler", "Auto Battler", "Combate automático", "Автобаттлер"],
        &["Combate automatico", "Auto-Battler", "Autobattler"],
    ),
    (
        [
            "Grande strategia",
            "Grand Strategy",
            "Gran estrategia",
            "Глобальная стратегия",
        ],
        &[],
    ),
    (
        ["Gestionale", "Management", "Gestión", "Менеджмент"],
        &["Gestion", "Gestione", "Управление"],
    ),
    (
        [
            "Costruzione di città",
            "City Builder",
            "Construcción de ciudades",
            "Градостроение",
        ],
        &[
            "Costruzione di citta",
            "Construccion de ciudades",
            "City-Builder",
            "Градостроительный симулятор",
        ],
    ),
    (
        ["Costruzione", "Building", "Construcción", "Строительство"],
        &["Construccion"],
    ),
    (
        ["Creazione", "Crafting", "Fabricación", "Крафтинг"],
        &["Fabricacion", "Крафт"],
    ),
    (
        ["Automazione", "Automation", "Automatización", "Автоматизация"],
        &["Automatizacion"],
    ),
    (
        [
            "Simulatore di colonie",
            "Colony Sim",
            "Simulador de colonias",
            "Симулятор колонии",
        ],
        &["Colonia", "Gestione colonie"],
    ),
    (
        [
            "Agricoltura",
            "Farming Sim",
            "Simulador agrícola",
            "Симулятор фермы",
        ],
        &["Simulatore agricolo", "Farming", "Simulador agricola", "Фермерство"],
    ),
    (
        [
            "Simulatore di vita",
            "Life Sim",
            "Simulador de vida",
            "Симулятор жизни",
        ],
        &["Simulazione di vita"],
    ),
    (
        [
            "Simulatore immersivo",
            "Immersive Sim",
            "Simulador inmersivo",
            "Иммерсивный симулятор",
        ],
        &[],
    ),
    (
        ["Volo", "Flight", "Vuelo", "Полёты"],
        &[
            "Simulatore di volo",
            "Flight Sim",
            "Flight Simulator",
            "Полеты",
            "Авиасимулятор",
        ],
    ),
    (
        ["Guida", "Driving", "Conducción", "Вождение"],
        &["Simulatore di guida", "Conduccion"],
    ),
    // Puzzle, cards, board & party
    (
        ["Rompicapo", "Puzzle", "Puzles", "Головоломка"],
        &["Puzzle Game", "Puzle", "Enigmi", "Головоломки"],
    ),
    (
        [
            "Rompicapo platform",
            "Puzzle Platformer",
            "Puzles y plataformas",
            "Головоломка-платформер",
        ],
        &["Puzzle-Platformer"],
    ),
    (
        ["Gioco di carte", "Card Game", "Juego de cartas", "Карточная игра"],
        &["Carte", "Cards", "Cartas", "Карточные игры", "Карты"],
    ),
    (
        [
            "Costruzione di mazzi",
            "Deckbuilding",
            "Construcción de mazos",
            "Построение колоды",
        ],
        &["Deckbuilder", "Deck-building", "Construccion de mazos", "Колодострой"],
    ),
    (
        ["Gioco da tavolo", "Board Game", "Juego de mesa", "Настольная игра"],
        &["Da tavolo", "Tabletop", "Juegos de mesa", "Настольные игры", "Настолка"],
    ),
    (["Scacchi", "Chess", "Ajedrez", "Шахматы"], &[]),
    (
        ["Giochi di società", "Party Game", "Juegos de fiesta", "Для вечеринок"],
        &["Party", "Giochi di societa", "Juego de fiesta"],
    ),
    (
        ["Quiz", "Trivia", "Preguntas y respuestas", "Викторина"],
        &["Trivial", "Викторины"],
    ),
    (
        [
            "Oggetti nascosti",
            "Hidden Object",
            "Objetos ocultos",
            "Поиск предметов",
        ],
        &[],
    ),
    (["Match 3", "Match 3", "Combina 3", "Три в ряд"], &["Match-3"]),
    (
        ["Escape Room", "Escape Room", "Escape Room", "Побег из комнаты"],
        &["Stanza della fuga"],
    ),
    // Horror, narrative, mystery & adventure sub-genres
    (
        ["Horror", "Horror", "Terror", "Хоррор"],
        &["Orrore", "Ужасы"],
    ),
    (
        [
            "Survival Horror",
            "Survival Horror",
            "Terror y supervivencia",
            "Хоррор на выживание",
        ],
        &["Horror di sopravvivenza"],
    ),
    (
        [
            "Horror psicologico",
            "Psychological Horror",
            "Terror psicológico",
            "Психологический хоррор",
        ],
        &["Terror psicologico"],
    ),
    (
        ["Romanzo visivo", "Visual Novel", "Novela visual", "Визуальная новелла"],
        &["Visual-Novel", "Визуальные новеллы"],
    ),
    (
        ["Punta e clicca", "Point & Click", "Apuntar y clicar", "Point & Click"],
        &["Point and Click", "Punta e clic"],
    ),
    (
        [
            "Avventura grafica",
            "Graphic Adventure",
            "Aventura gráfica",
            "Графическое приключение",
        ],
        &["Aventura grafica"],
    ),
    (
        ["Avventura testuale", "Text-Based", "Basado en texto", "Текстовая"],
        &["Text Adventure", "Aventura de texto", "Текстовый квест"],
    ),
    (
        ["Narrativo", "Story Rich", "Buena trama", "Глубокий сюжет"],
        &[
            "Narrativa",
            "Storia profonda",
            "Trama ricca",
            "Narrative",
            "Сюжетный",
            "Сюжетная",
            "Сюжетные",
        ],
    ),
    (
        [
            "Fiction interattiva",
            "Interactive Fiction",
            "Ficción interactiva",
            "Интерактивная литература",
        ],
        &["Ficcion interactiva"],
    ),
    (
        [
            "Simulatore di camminata",
            "Walking Simulator",
            "Simulador de caminatas",
            "Симулятор ходьбы",
        ],
        &[],
    ),
    (
        [
            "Simulatore di appuntamenti",
            "Dating Sim",
            "Simulador de citas",
            "Симулятор свиданий",
        ],
        &[],
    ),
    (["Mistero", "Mystery", "Misterio", "Тайна"], &[]),
    (
        ["Investigativo", "Detective", "Detectives", "Детектив"],
        &["Investigazione", "Giallo"],
    ),
    (["Thriller", "Thriller", "Suspense", "Триллер"], &[]),
    (
        [
            "Scelte importanti",
            "Choices Matter",
            "Las elecciones importan",
            "Выбор имеет значение",
        ],
        &[],
    ),
    (
        [
            "Finali multipli",
            "Multiple Endings",
            "Finales múltiples",
            "Несколько концовок",
        ],
        &["Finales multiples"],
    ),
    // Art styles, perspectives & tech
    (
        ["Pixel Art", "Pixel Art", "Pixel Art", "Пиксельная графика"],
        &[
            "Pixel Graphics",
            "Grafica pixel",
            "Gráficos pixelados",
            "Graficos pixelados",
            "Пиксель-арт",
            "Пиксельная",
        ],
    ),
    (["Retro", "Retro", "Retro", "Ретро"], &["Retrò"]),
    (
        ["Arcade", "Arcade", "Arcade", "Аркада"],
        &["Аркады", "Аркадная"],
    ),
    (["Anime", "Anime", "Anime", "Аниме"], &[]),
    (
        ["Isometrico", "Isometric", "Isométrico", "Изометрия"],
        &["Isometrica", "Изометрическая"],
    ),
    (
        ["Prima persona", "First-Person", "Primera persona", "От первого лица"],
        &["First Person"],
    ),
    (
        ["Terza persona", "Third Person", "Tercera persona", "От третьего лица"],
        &["Third-Person"],
    ),
    (
        ["Visuale dall'alto", "Top-Down", "Vista cenital", "Вид сверху"],
        &["Top Down"],
    ),
    (
        [
            "Scorrimento laterale",
            "Side Scroller",
            "Desplazamiento lateral",
            "Сайд-скроллер",
        ],
        &["Side-Scroller"],
    ),
    (
        ["Realtà virtuale", "VR", "RV", "VR"],
        &[
            "Realta virtuale",
            "Virtual Reality",
            "Realidad virtual",
            "Виртуальная реальность",
        ],
    ),
    (["Fisica", "Physics", "Física", "Физика"], &[]),
    // Themes & settings
    (
        ["Fantascienza", "Sci-Fi", "Ciencia ficción", "Научная фантастика"],
        &[
            "Sci Fi",
            "Science Fiction",
            "Ciencia ficcion",
            "Фантастика",
            "Сай-фай",
        ],
    ),
    (
        ["Fantasy", "Fantasy", "Fantasía", "Фэнтези"],
        &["Fantasia"],
    ),
    (
        ["Dark Fantasy", "Dark Fantasy", "Fantasía oscura", "Тёмное фэнтези"],
        &["Fantasy oscuro", "Fantasia oscura", "Темное фэнтези"],
    ),
    (["Cyberpunk", "Cyberpunk", "Ciberpunk", "Киберпанк"], &[]),
    (["Steampunk", "Steampunk", "Steampunk", "Стимпанк"], &[]),
    (
        [
            "Post-apocalittico",
            "Post-apocalyptic",
            "Posapocalíptico",
            "Постапокалипсис",
        ],
        &[
            "Post apocalittico",
            "Postapocalittico",
            "Post apocalyptic",
            "Posapocaliptico",
            "Postapocalíptico",
            "Postapocaliptico",
        ],
    ),
    (["Zombie", "Zombies", "Zombis", "Зомби"], &["Zombi"]),
    (["Medievale", "Medieval", "Medieval", "Средневековье"], &[]),
    (
        ["Spazio", "Space", "Espacio", "Космос"],
        &["Spaziale", "Espacial", "Космическая"],
    ),
    (["Guerra", "War", "Guerra", "Война"], &[]),
    (
        ["Militare", "Military", "Militar", "Военная"],
        &["Военные действия"],
    ),
    (
        ["Storico", "Historical", "Histórico", "Историческая"],
        &["Storica", "Historico", "Исторический"],
    ),
    (
        ["Western", "Western", "Oeste", "Вестерн"],
        &["Far West", "Дикий Запад"],
    ),
    (["Pirati", "Pirates", "Piratas", "Пираты"], &[]),
    (["Mitologia", "Mythology", "Mitología", "Мифология"], &[]),
    (
        ["Supereroi", "Superhero", "Superhéroes", "Супергерои"],
        &["Superheroes"],
    ),
    (["Mecha", "Mechs", "Mechas", "Мехи"], &["Mech"]),
    (["Dinosauri", "Dinosaurs", "Dinosaurios", "Динозавры"], &[]),
    (["Vampiri", "Vampire", "Vampiros", "Вампиры"], &["Vampires"]),
    (["Ninja", "Ninja", "Ninjas", "Ниндзя"], &[]),
    (
        ["Samurai", "Samurai", "Samuráis", "Самураи"],
        &["Samurais"],
    ),
    (
        ["Gotico", "Gothic", "Gótico", "Готика"],
        &["Gotica"],
    ),
    (["Noir", "Noir", "Noir", "Нуар"], &[]),
    (
        ["Commedia", "Comedy", "Comedia", "Комедия"],
        &["Comico", "Humor", "Юмор"],
    ),
    // Music, lifestyle, sports & casual sub-genres
    (
        ["Musicale", "Music", "Música", "Музыка"],
        &["Musica", "Музыкальная"],
    ),
    (
        ["Ritmo", "Rhythm", "Ritmo", "Ритм-игра"],
        &["Ritmico", "Rhythm Game", "Ритм"],
    ),
    (
        ["Rilassante", "Relaxing", "Relajante", "Расслабляющая"],
        &[],
    ),
    (["Accogliente", "Cozy", "Acogedor", "Уютная"], &[]),
    (
        [
            "Per famiglie",
            "Family Friendly",
            "Para toda la familia",
            "Для всей семьи",
        ],
        &["Famiglia", "Family", "Familia", "Семейная"],
    ),
    (["Clicker", "Clicker", "Clicker", "Кликер"], &[]),
    (
        ["Incrementale", "Incremental", "Incremental", "Инкрементальная"],
        &[],
    ),
    (["Gacha", "Gacha", "Gacha", "Гача"], &[]),
    (["Pesca", "Fishing", "Pesca", "Рыбалка"], &[]),
    (["Caccia", "Hunting", "Caza", "Охота"], &[]),
    (
        ["Cucina", "Cooking", "Cocina", "Кулинария"],
        &["Готовка"],
    ),
    (
        ["Calcio", "Football", "Fútbol", "Футбол"],
        &["Soccer", "Futbol"],
    ),
    (
        ["Basket", "Basketball", "Baloncesto", "Баскетбол"],
        &["Pallacanestro"],
    ),
    (["Tennis", "Tennis", "Tenis", "Теннис"], &[]),
    (["Golf", "Golf", "Golf", "Гольф"], &[]),
    (
        [
            "Collezionismo",
            "Collectathon",
            "Coleccionismo",
            "Коллекционирование",
        ],
        &[],
    ),
    (
        [
            "Cattura mostri",
            "Creature Collector",
            "Coleccionista de criaturas",
            "Коллекционирование существ",
        ],
        &["Monster Taming", "Monster Catching"],
    ),
    (
        ["Classico", "Classic", "Clásico", "Классика"],
        &["Clasico", "Classici", "Классическая"],
    ),
    (
        ["Difficile", "Difficult", "Difícil", "Сложная"],
        &["Dificil"],
    ),
    (["Hardcore", "Hardcore", "Hardcore", "Хардкор"], &[]),
    (
        ["Atmosferico", "Atmospheric", "Atmosférico", "Атмосферная"],
        &["Atmosferica", "Атмосферный"],
    ),
    (
        ["Realistico", "Realistic", "Realista", "Реализм"],
        &["Realistica", "Реалистичная"],
    ),
    (
        ["Minimalista", "Minimalist", "Minimalista", "Минимализм"],
        &[],
    ),
    (["Astratto", "Abstract", "Abstracto", "Абстрактная"], &[]),
    (["Surreale", "Surreal", "Surrealista", "Сюрреализм"], &[]),
    // Player modes & multiplayer
    (
        [
            "Giocatore singolo",
            "Singleplayer",
            "Un jugador",
            "Для одного игрока",
        ],
        &["Single-player", "Single Player", "Одиночная", "Одиночная игра"],
    ),
    (
        [
            "Multigiocatore",
            "Multiplayer",
            "Multijugador",
            "Мультиплеер",
        ],
        &[
            "Multi-player",
            "Multi Player",
            "Для нескольких игроков",
            "Сетевая игра",
        ],
    ),
    (
        ["Cooperativo", "Co-op", "Cooperativo", "Кооператив"],
        &["Coop", "Кооперативная", "Кооперативная игра"],
    ),
    (
        [
            "Cooperativo locale",
            "Local Co-Op",
            "Cooperativo local",
            "Локальный кооператив",
        ],
        &["Local Coop", "Co-op locale", "Coop locale"],
    ),
    (
        [
            "Cooperativo online",
            "Online Co-Op",
            "Cooperativo en línea",
            "Сетевой кооператив",
        ],
        &["Online Coop", "Co-op online", "Coop online", "Cooperativo en linea"],
    ),
    (
        [
            "Schermo condiviso",
            "Split Screen",
            "Pantalla dividida",
            "Разделённый экран",
        ],
        &["Split-Screen", "Разделенный экран"],
    ),
    (
        ["Competitivo", "Competitive", "Competitivo", "Соревновательная"],
        &["Соревновательный"],
    ),
    (["eSports", "eSports", "eSports", "Киберспорт"], &[]),
    (
        ["PvP", "PvP", "JcJ", "Игрок против игрока"],
        &["Player vs Player"],
    ),
    (["PvE", "PvE", "JcE", "Игрок против ИИ"], &[]),
    (
        [
            "Multipiattaforma",
            "Cross-Platform",
            "Multiplataforma",
            "Кроссплатформенная игра",
        ],
        &["Cross Platform", "Crossplay", "Cross-play"],
    ),
];

fn in_language(names: &[&'static str; 4], lang: Lang) -> &'static str {
    match lang {
        Lang::It => names[0],
        Lang::En => names[1],
        Lang::Es => names[2],
        Lang::Ru => names[3],
    }
}

/// The store genre a community tag stands for, named in `lang`.
fn steam_genre_of_tag(tag_id: u64, lang: Lang) -> Option<&'static str> {
    STEAM_GENRE_TAGS
        .iter()
        .find(|(id, _)| *id == tag_id)
        .map(|(_, names)| in_language(names, lang))
}

fn matches_genre_names(lower: &str, names: &[&str; 4]) -> bool {
    names.iter().any(|candidate| candidate.to_lowercase() == lower)
}

/// Maps a known official Steam store genre (from any of Kanso's four languages) to its
/// canonical Steam spelling in `lang`. Returns `None` for unrecognized/custom genres.
pub fn translate_steam_genre(genre: &str, lang: Lang) -> Option<&'static str> {
    let trimmed = genre.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if matches_genre_names(&lower, &STEAM_FREE_TO_PLAY_GENRE)
        || STEAM_FREE_TO_PLAY_ALIASES
            .iter()
            .any(|alias| alias.to_lowercase() == lower)
    {
        return Some(in_language(&STEAM_FREE_TO_PLAY_GENRE, lang));
    }
    for (_, names) in STEAM_GENRE_TAGS {
        if matches_genre_names(&lower, names) {
            return Some(in_language(names, lang));
        }
    }
    for names in STEAM_EXTRA_STORE_GENRES {
        if matches_genre_names(&lower, names) {
            return Some(in_language(names, lang));
        }
    }
    None
}

/// Maps any known genre — official Steam store genres, their common user/tag aliases, or
/// common gaming sub-genres — from any of Kanso's four languages into its canonical spelling
/// in `lang`. Returns `None` for personal custom labels outside the built-in dictionary.
pub fn translate_genre(genre: &str, lang: Lang) -> Option<&'static str> {
    let trimmed = genre.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(steam) = translate_steam_genre(trimmed, lang) {
        return Some(steam);
    }
    let lower = trimmed.to_lowercase();
    for (canonical_en, aliases) in STEAM_GENRE_USER_ALIASES {
        if aliases.iter().any(|alias| alias.to_lowercase() == lower) {
            return translate_steam_genre(canonical_en, lang);
        }
    }
    for (names, aliases) in COMMON_USER_GENRES {
        if matches_genre_names(&lower, names)
            || aliases.iter().any(|alias| alias.to_lowercase() == lower)
        {
            return Some(in_language(names, lang));
        }
    }
    None
}

/// Language-independent identity of a genre label: known genres across any supported language
/// or alias collapse to the same key, while personal custom labels fall back to their trimmed
/// lowercase spelling.
pub fn canonical_genre_key(genre: &str) -> String {
    let trimmed = genre.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    translate_genre(trimmed, Lang::En)
        .map(str::to_lowercase)
        .unwrap_or_else(|| trimmed.to_lowercase())
}

/// Translates `genres` into `lang` only if non-empty and every entry is a known official Steam
/// store genre. Duplicates created by normalization are removed while preserving order.
pub fn translate_all_steam_genres(genres: &[String], lang: Lang) -> Option<Vec<String>> {
    if genres.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(genres.len());
    for raw in genres {
        let translated = translate_steam_genre(raw, lang)?;
        if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(translated)) {
            out.push(translated.to_string());
        }
    }
    Some(out)
}

/// Translates every known genre (official Steam store genres, aliases, and common gaming
/// sub-genres) in `genres` into `lang`, keeping personal custom labels untouched and
/// collapsing cross-language duplicates while preserving order. Returns the updated list and
/// whether anything changed.
pub fn translate_known_genres(genres: &[String], lang: Lang) -> (Vec<String>, bool) {
    let mut out = Vec::with_capacity(genres.len());
    let mut seen = std::collections::HashSet::with_capacity(genres.len());
    for raw in genres {
        let next = translate_genre(raw, lang)
            .map(ToString::to_string)
            .unwrap_or_else(|| raw.clone());
        let key = canonical_genre_key(&next);
        if !key.is_empty() && seen.insert(key) {
            out.push(next);
        }
    }
    let changed = out != genres;
    (out, changed)
}

/// Returns `custom_genres` without any entry that duplicates `store_genres` or an earlier
/// custom entry (even if spelled in a different language or via an alias).
pub fn dedup_custom_genres_against(
    custom_genres: &[String],
    store_genres: &[String],
) -> Vec<String> {
    let mut seen: std::collections::HashSet<String> = store_genres
        .iter()
        .map(|g| canonical_genre_key(g))
        .filter(|k| !k.is_empty())
        .collect();
    custom_genres
        .iter()
        .filter(|g| {
            let key = canonical_genre_key(g);
            !key.is_empty() && seen.insert(key)
        })
        .cloned()
        .collect()
}

/// Translates only the entries of `genres` that are recognized official Steam genres, dropping
/// any unrecognized foreign auto-fetched genres.
pub(crate) fn translate_only_known_steam_genres(genres: &[String], lang: Lang) -> Vec<String> {
    let mut out = Vec::with_capacity(genres.len());
    for raw in genres {
        if let Some(translated) = translate_steam_genre(raw, lang) {
            if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(translated)) {
                out.push(translated.to_string());
            }
        }
    }
    out
}

/// `true` when `genres` contains a known Steam store genre spelled for a language other than
/// `lang` (for example `"Экшены"` while the interface is in Italian). Hyphen/casing variants
/// of `"Free to Play"` across Latin languages are not flagged as foreign to avoid churn.
pub fn has_foreign_steam_genre(genres: &[String], lang: Lang) -> bool {
    genres.iter().any(|raw| {
        let trimmed = raw.trim();
        let Some(expected) = translate_steam_genre(trimmed, lang) else {
            return false;
        };
        let raw_lower = trimmed.to_lowercase();
        let exp_lower = expected.to_lowercase();
        if raw_lower == exp_lower {
            return false;
        }
        // Treat Latin spellings of Free-to-Play ("Free-to-Play", "Free To Play", "Free to Play")
        // as equivalent for mismatch detection, while still catching Cyrillic <-> Latin switches
        let raw_f2p_latin = matches!(raw_lower.as_str(), "free-to-play" | "free to play");
        let exp_f2p_latin = matches!(exp_lower.as_str(), "free-to-play" | "free to play");
        !(raw_f2p_latin && exp_f2p_latin)
    })
}

/// Steam could not be asked, or its answer could not be read: nothing was learned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SteamUnreachable;

/// What the store service says about a Steam app when many are asked about at once: what a
/// game needs to be found by genre and by tag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamAppDetails {
    pub appid: u64,
    /// `false`: the store does not list the app, so nothing else is known.
    pub listed: bool,
    pub short_description: Option<String>,
    /// Store genres read off the app's tags, most relevant first, in the client's language.
    pub genres: Vec<String>,
    /// Community tags, most relevant first, in the client's language.
    pub tags: Vec<String>,
}

/// Outcome of matching a detected game against SteamGridDB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SgdbResolution {
    pub game: SgdbGameMatch,
    /// `true` when the match came from `GET /games/steam/{appid}` (authoritative for that
    /// Steam app), `false` when it is only the first hit of a text search.
    pub exact_steam_match: bool,
}

/// Official artwork of a Steam app, as full URLs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamArtwork {
    /// Vertical 600x900 library capsule: what the Steam client shows in its library grid.
    pub library_capsule_url: Option<String>,
    /// Landscape 460x215 store header, available for practically every app.
    pub header_url: Option<String>,
}

/// HTTP client for SteamGridDB API v2 and the public Steam Store API.
#[derive(Debug, Clone)]
pub struct MetadataClient {
    sgdb_base_url: String,
    steam_store_base_url: String,
    steam_community_base_url: String,
    steam_api_base_url: String,
    steam_assets_base_url: String,
    /// Language descriptions, genres and tags are requested in.
    lang: Lang,
    /// Names of Steam's community tags in `lang`, memoized on first successful fetch.
    tag_names: Arc<OnceLock<HashMap<u64, String>>>,
    agent: ureq::Agent,
}

impl Default for MetadataClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MetadataClient {
    pub fn new() -> Self {
        let mut client = Self::with_base_urls(
            DEFAULT_SGDB_BASE_URL,
            DEFAULT_STEAM_STORE_BASE_URL,
            DEFAULT_STEAM_COMMUNITY_BASE_URL,
        );
        client.steam_api_base_url = DEFAULT_STEAM_API_BASE_URL.to_string();
        client.steam_assets_base_url = DEFAULT_STEAM_ASSETS_BASE_URL.to_string();
        client
    }

    /// Client against custom endpoints (tests, mirrors). Steam's Web API and its artwork CDN
    /// are expected on the store base URL (`/IStoreBrowseService/...`, `/store_item_assets/...`).
    pub fn with_base_urls(
        sgdb_base_url: &str,
        steam_store_base_url: &str,
        steam_community_base_url: &str,
    ) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .user_agent(crate::USER_AGENT)
            .build();

        let steam_store_base_url = steam_store_base_url.trim_end_matches('/').to_string();
        Self {
            sgdb_base_url: sgdb_base_url.trim_end_matches('/').to_string(),
            steam_api_base_url: steam_store_base_url.clone(),
            steam_assets_base_url: format!("{steam_store_base_url}/store_item_assets"),
            steam_store_base_url,
            steam_community_base_url: steam_community_base_url.trim_end_matches('/').to_string(),
            lang: Lang::It,
            tag_names: Arc::default(),
            agent,
        }
    }

    /// Requests descriptions and genres in `lang` from now on.
    pub fn with_language(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self.tag_names = Arc::default();
        self
    }

    /// Points the store service (`IStoreBrowseService`) at another host than the store site.
    pub fn set_steam_api_base_url(&mut self, base_url: &str) {
        self.steam_api_base_url = base_url.trim_end_matches('/').to_string();
    }

    /// Language descriptions, genres and tags are requested in.
    pub fn language(&self) -> Lang {
        self.lang
    }

    /// Queries the dedicated SteamGridDB endpoint for an exact Steam `appid`:
    /// `GET {sgdb_base_url}/games/steam/{appid}`.
    /// Returns `Ok(None)` if SteamGridDB responds with 404 or `success: false` so callers can fall back cleanly.
    pub fn lookup_sgdb_by_steam_appid(
        &self,
        api_key: &str,
        steam_appid: &str,
    ) -> Result<Option<SgdbGameMatch>, String> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(T::SgdbKeyMissing.s().to_string());
        }
        let clean_appid = steam_appid.trim();
        if clean_appid.is_empty() {
            return Ok(None);
        }

        let url = format!(
            "{}/games/steam/{}",
            self.sgdb_base_url,
            percent_encode_path_segment(clean_appid)
        );

        let response = match self
            .agent
            .get(&url)
            .set("Authorization", &format!("Bearer {trimmed_key}"))
            .set("Accept", "application/json")
            .call()
        {
            Ok(resp) => resp,
            Err(ureq::Error::Status(401 | 403, _)) => {
                return Err(T::SgdbKeyInvalid.s().to_string());
            }
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!(
                    "{} {code} (Steam AppID {clean_appid})",
                    T::SgdbHttpError.s()
                ));
            }
            Err(e) => return Err(format!("{}: {e}", T::SgdbNetworkError.s())),
        };

        let json: Value = response
            .into_json()
            .map_err(|e| format!("{}: {e}", T::SgdbBadResponse.s()))?;

        if json.get("success").and_then(Value::as_bool) != Some(true) {
            return Ok(None);
        }

        let Some(data) = json.get("data") else {
            return Ok(None);
        };

        Ok(parse_sgdb_game_object(data))
    }

    /// Searches SteamGridDB by text query:
    /// `GET {sgdb_base_url}/search/autocomplete/{term}`.
    /// Used both for manual search ("Cerca su SteamGridDB") and as automatic lookup
    /// for non-Steam games (Epic, Battle.net, Standalone) or fallback when Steam `appid` isn't matched.
    pub fn search_steamgriddb(
        &self,
        api_key: &str,
        query: &str,
    ) -> Result<Vec<SgdbGameMatch>, String> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(T::SgdbKeyMissing.s().to_string());
        }
        let cleaned_query = query.trim();
        if cleaned_query.is_empty() {
            return Ok(Vec::new());
        }

        let url = format!(
            "{}/search/autocomplete/{}",
            self.sgdb_base_url,
            percent_encode_path_segment(cleaned_query)
        );

        let response = match self
            .agent
            .get(&url)
            .set("Authorization", &format!("Bearer {trimmed_key}"))
            .set("Accept", "application/json")
            .call()
        {
            Ok(resp) => resp,
            Err(ureq::Error::Status(401 | 403, _)) => {
                return Err(T::SgdbKeyInvalid.s().to_string());
            }
            Err(ureq::Error::Status(404, _)) => return Ok(Vec::new()),
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("{} {code}", T::SgdbHttpError.s()));
            }
            Err(e) => return Err(format!("{}: {e}", T::SgdbNetworkError.s())),
        };

        let json: Value = response
            .into_json()
            .map_err(|e| format!("{}: {e}", T::SgdbBadResponse.s()))?;

        if json.get("success").and_then(Value::as_bool) != Some(true) {
            return Ok(Vec::new());
        }

        let Some(items) = json.get("data").and_then(Value::as_array) else {
            return Ok(Vec::new());
        };

        Ok(items.iter().filter_map(parse_sgdb_game_object).collect())
    }

    /// Resolves the best SteamGridDB game match for a detected game:
    /// - **Steam games** with `appid`: queries `GET /games/steam/{appid}` FIRST for a 100% exact match,
    ///   falling back to `/search/autocomplete/{clean_title}` only if `/games/steam/{appid}` yields no match.
    /// - **Non-Steam games** (Epic, Battle.net, Standalone): queries `/search/autocomplete/{clean_title}`.
    pub fn resolve_sgdb_for_game(
        &self,
        api_key: &str,
        game: &DetectedGame,
    ) -> Result<Option<SgdbGameMatch>, String> {
        Ok(self
            .resolve_sgdb_match(api_key, game)?
            .map(|resolution| resolution.game))
    }

    /// Same lookup as [`Self::resolve_sgdb_for_game`], additionally reporting whether the
    /// result is the exact Steam `appid` match or just a text-search guess.
    pub fn resolve_sgdb_match(
        &self,
        api_key: &str,
        game: &DetectedGame,
    ) -> Result<Option<SgdbResolution>, String> {
        if game.platform == GamePlatform::Steam {
            if let Some(appid) = game
                .platform_app_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                match self.lookup_sgdb_by_steam_appid(api_key, appid) {
                    Ok(Some(exact_match)) => {
                        return Ok(Some(SgdbResolution {
                            game: exact_match,
                            exact_steam_match: true,
                        }))
                    }
                    Ok(None) => {
                        // Exact Steam AppID not indexed on SteamGridDB -> fallback to text autocomplete
                    }
                    // A bad key will fail the text search too: report it instead of hiding it
                    Err(err)
                        if err == T::SgdbKeyInvalid.s() || err == T::SgdbKeyMissing.s() =>
                    {
                        return Err(err)
                    }
                    Err(_) => {
                        // Transient error on Steam endpoint -> try text autocomplete fallback
                    }
                }
            }
        }

        let search_term = if !game.clean_title.trim().is_empty() {
            &game.clean_title
        } else {
            &game.title
        };
        let results = self.search_steamgriddb(api_key, search_term)?;
        Ok(results.into_iter().next().map(|first_hit| SgdbResolution {
            game: first_hit,
            exact_steam_match: false,
        }))
    }

    /// Downloads the vertical `600x900` cover grid for `sgdb_game_id` and saves it locally inside `covers_dir`.
    pub fn download_cover_for_sgdb_id(
        &self,
        api_key: &str,
        sgdb_game_id: u64,
        local_game_id: &str,
        covers_dir: &Path,
    ) -> Result<Option<PathBuf>, String> {
        let trimmed_key = api_key.trim();
        if trimmed_key.is_empty() {
            return Err(T::SgdbKeyMissing.s().to_string());
        }

        // 1. Primary request: 600x900 vertical grids
        let url_600x900 = format!(
            "{}/grids/game/{}?dimensions=600x900",
            self.sgdb_base_url, sgdb_game_id
        );
        let mut chosen_image_url = self.fetch_best_grid_url(trimmed_key, &url_600x900, false)?;

        // 2. Fallback: any vertical grid if exact 600x900 is unavailable
        if chosen_image_url.is_none() {
            let url_any = format!("{}/grids/game/{}", self.sgdb_base_url, sgdb_game_id);
            chosen_image_url = self.fetch_best_grid_url(trimmed_key, &url_any, true)?;
        }

        let Some(img_url) = chosen_image_url else {
            return Ok(None);
        };

        self.download_cover_image(&img_url, local_game_id, covers_dir)
    }

    /// Downloads `image_url` and stores it as the cover of `local_game_id` inside `covers_dir`,
    /// replacing any previous cover. `Ok(None)` when the server has no such image.
    pub fn download_cover_image(
        &self,
        image_url: &str,
        local_game_id: &str,
        covers_dir: &Path,
    ) -> Result<Option<PathBuf>, String> {
        let resp = match self.agent.get(image_url).call() {
            Ok(resp) => resp,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", T::CoverDownloadFailed.s())),
        };

        let content_type = resp.content_type().to_string();
        let ext = detect_image_extension(image_url, &content_type);

        let mut bytes = Vec::new();
        resp.into_reader()
            .take(15 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{}: {e}", T::CoverDownloadFailed.s()))?;

        if bytes.is_empty() {
            return Ok(None);
        }

        fs::create_dir_all(covers_dir).map_err(|e| {
            format!("{} {}: {e}", T::CannotCreateFolder.s(), covers_dir.display())
        })?;

        let safe_stem = sanitize_filename_id(local_game_id);
        remove_existing_cover_variants(covers_dir, &safe_stem);

        let dest = covers_dir.join(format!("{safe_stem}.{ext}"));
        fs::write(&dest, &bytes)
            .map_err(|e| format!("{} ({}): {e}", T::CoverSaveFailed.s(), dest.display()))?;

        Ok(Some(dest))
    }

    /// Asks Steam's public store service for an app's official artwork.
    ///
    /// This is the only reliable source for recent apps: their images live under hashed
    /// paths (`steam/apps/<id>/<hash>/library_capsule.jpg`), so the classic
    /// `.../library_600x900.jpg` URL answers 404 for them.
    pub fn fetch_steam_artwork(&self, steam_appid: &str) -> Option<SteamArtwork> {
        let appid: u64 = steam_appid.trim().parse().ok()?;
        let item = self
            .fetch_steam_store_item(appid, serde_json::json!({ "include_assets": true }))
            .ok()??;
        let assets = item.get("assets")?;
        // e.g. "steam/apps/3883570/${FILENAME}?t=1792307731"
        let url_format = assets.get("asset_url_format")?.as_str()?;

        let asset_url = |key: &str| {
            assets
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|file| !file.is_empty())
                .map(|file| {
                    format!(
                        "{}/{}",
                        self.steam_assets_base_url,
                        url_format.replace("${FILENAME}", file)
                    )
                })
        };

        let artwork = SteamArtwork {
            library_capsule_url: asset_url("library_capsule"),
            header_url: asset_url("header"),
        };
        (artwork != SteamArtwork::default()).then_some(artwork)
    }

    /// Address of a question to Steam's public store service about `appids`.
    fn steam_store_items_url(&self, appids: &[u64], data_request: &Value) -> String {
        let input = serde_json::json!({
            "ids": appids.iter().map(|appid| serde_json::json!({ "appid": appid })).collect::<Vec<_>>(),
            "context": { "language": self.lang.steam_language(), "country_code": "US" },
            "data_request": data_request,
        });
        format!(
            "{}/IStoreBrowseService/GetItems/v1/?input_json={}",
            self.steam_api_base_url,
            percent_encode_path_segment(&input.to_string())
        )
    }

    /// One request to Steam's public store service (no key) about up to
    /// [`STEAM_SUMMARY_BATCH`] apps, with the parts `data_request` asks for. `None`: the
    /// service could not be asked.
    fn fetch_steam_store_items(&self, appids: &[u64], data_request: &Value) -> Option<Vec<Value>> {
        let url = self.steam_store_items_url(appids, data_request);
        let root: Value = self.agent.get(&url).call().ok()?.into_json().ok()?;
        root.get("response")
            .and_then(|response| response.get("store_items"))
            .and_then(Value::as_array)
            .cloned()
    }

    /// Name and kind of many Steam apps at once, from the public store service (no key).
    /// Apps the store does not list come back without a name. `None` means Steam could not
    /// be reached: nothing is known, ask again later.
    pub fn fetch_steam_app_summaries(&self, appids: &[u64]) -> Option<Vec<SteamAppSummary>> {
        let data_request = serde_json::json!({ "include_assets": true });
        let mut summaries = Vec::with_capacity(appids.len());
        for batch in appids.chunks(STEAM_SUMMARY_BATCH) {
            let items = self.fetch_steam_store_items(batch, &data_request)?;
            for appid in batch {
                let listed = listed_store_item(&items, *appid);
                summaries.push(SteamAppSummary {
                    appid: *appid,
                    name: listed
                        .and_then(|item| item.get("name"))
                        .and_then(Value::as_str)
                        .map(|name| decode_basic_html_entities(name).trim().to_string())
                        .filter(|name| !name.is_empty()),
                    is_game: listed
                        .and_then(|item| item.get("type"))
                        .and_then(Value::as_u64)
                        == Some(STEAM_STORE_TYPE_GAME),
                    cover_url: listed.and_then(|item| self.steam_cover_url(item)),
                });
            }
        }
        Some(summaries)
    }

    /// Genres, community tags and description of many Steam apps at once (fifty per request),
    /// in the client's language. The store service has no genre field: the genres are read
    /// off the app's most relevant tags, the ones that are also store genres, and named as
    /// the store names them. `None` means Steam could not be asked: try again later.
    pub fn fetch_steam_app_details(&self, appids: &[u64]) -> Option<Vec<SteamAppDetails>> {
        self.fetch_steam_app_details_cancellable(appids, || false)
    }

    /// Same as [`Self::fetch_steam_app_details`], stopping between batches if `is_cancelled`
    /// returns `true` (returning `None` so callers discard obsolete-language data).
    pub fn fetch_steam_app_details_cancellable(
        &self,
        appids: &[u64],
        is_cancelled: impl Fn() -> bool,
    ) -> Option<Vec<SteamAppDetails>> {
        if is_cancelled() {
            return None;
        }
        let names = self.steam_tag_names()?;
        let data_request = serde_json::json!({
            "include_tag_count": MAX_GAME_TAGS,
            "include_basic_info": true,
        });
        let mut details = Vec::with_capacity(appids.len());
        for batch in appids.chunks(STEAM_SUMMARY_BATCH) {
            if is_cancelled() {
                return None;
            }
            let items = self.fetch_steam_store_items(batch, &data_request)?;
            for appid in batch {
                let Some(item) = listed_store_item(&items, *appid) else {
                    details.push(SteamAppDetails { appid: *appid, ..Default::default() });
                    continue;
                };
                let ranked = ranked_tag_ids(item);
                let genres = steam_genres_of_ranked_tags(item, &ranked, self.lang);

                details.push(SteamAppDetails {
                    appid: *appid,
                    listed: true,
                    short_description: item
                        .get("basic_info")
                        .and_then(|info| info.get("short_description"))
                        .and_then(Value::as_str)
                        .map(|text| decode_basic_html_entities(text).replace("\r\n", "\n").trim().to_string())
                        .filter(|text| !text.is_empty()),
                    genres,
                    tags: named_tags(&ranked, names),
                });
            }
        }
        Some(details)
    }

    /// The cover in a store item's `assets`: the vertical capsule, else the header.
    fn steam_cover_url(&self, item: &Value) -> Option<String> {
        let assets = item.get("assets")?;
        let url_format = assets.get("asset_url_format")?.as_str()?;
        ["library_capsule", "header"].into_iter().find_map(|key| {
            let file = assets.get(key)?.as_str()?.trim();
            (!file.is_empty()).then(|| {
                format!(
                    "{}/{}",
                    self.steam_assets_base_url,
                    url_format.replace("${FILENAME}", file)
                )
            })
        })
    }

    /// One app as the store service describes it, with the parts `data_request` asks for.
    /// `Ok(None)`: the service answered and has no such (visible) app. `Err`: it could not
    /// be asked.
    fn fetch_steam_store_item(&self, appid: u64, data_request: Value) -> Result<Option<Value>, ()> {
        let url = self.steam_store_items_url(&[appid], &data_request);
        let root: Value = self
            .agent
            .get(&url)
            .call()
            .map_err(|_| ())?
            .into_json()
            .map_err(|_| ())?;
        let items = root
            .get("response")
            .and_then(|response| response.get("store_items"))
            .and_then(Value::as_array);
        // An app the store does not show comes back as a stub with `appid: 0`
        Ok(items.and_then(|items| {
            items
                .iter()
                .find(|item| item.get("appid").and_then(Value::as_u64) == Some(appid))
                .cloned()
        }))
    }

    /// Names of Steam's community tags in the client's language, by tag id.
    fn steam_tag_names(&self) -> Option<&HashMap<u64, String>> {
        if let Some(cached) = self.tag_names.get() {
            return Some(cached);
        }
        let url = format!(
            "{}/tagdata/populartags/{}",
            self.steam_store_base_url,
            self.lang.steam_language()
        );
        let list: Vec<Value> = self.agent.get(&url).call().ok()?.into_json().ok()?;
        let names: HashMap<u64, String> = list
            .iter()
            .filter_map(|tag| {
                let id = tag.get("tagid")?.as_u64()?;
                let name = tag.get("name")?.as_str()?.trim();
                (!name.is_empty()).then(|| (id, name.to_string()))
            })
            .collect();
        if names.is_empty() {
            return None;
        }
        let _ = self.tag_names.set(names);
        self.tag_names.get()
    }

    /// The community tags Steam users gave an app ("Souls-like", "Party Game", "Co-op", ...),
    /// most relevant first, in the client's language. These are what the store's own genres
    /// lack. An empty list: the app has none; `None`: Steam could not be asked.
    pub fn fetch_steam_tags(&self, steam_appid: &str) -> Option<Vec<String>> {
        let appid: u64 = steam_appid.trim().parse().ok()?;
        let names = self.steam_tag_names()?;
        let Some(item) = self
            .fetch_steam_store_item(
                appid,
                serde_json::json!({ "include_tag_count": MAX_GAME_TAGS }),
            )
            .ok()?
        else {
            return Some(Vec::new());
        };

        Some(named_tags(&ranked_tag_ids(&item), names))
    }

    fn fetch_best_grid_url(
        &self,
        api_key: &str,
        endpoint_url: &str,
        prefer_vertical: bool,
    ) -> Result<Option<String>, String> {
        let resp = match self
            .agent
            .get(endpoint_url)
            .set("Authorization", &format!("Bearer {api_key}"))
            .set("Accept", "application/json")
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(404, _)) => return Ok(None),
            Err(ureq::Error::Status(401 | 403, _)) => {
                return Err(T::SgdbKeyInvalid.s().to_string())
            }
            Err(e) => return Err(format!("{}: {e}", T::SgdbNetworkError.s())),
        };

        let json: Value = resp
            .into_json()
            .map_err(|e| format!("{}: {e}", T::SgdbBadResponse.s()))?;

        let Some(items) = json.get("data").and_then(Value::as_array) else {
            return Ok(None);
        };

        // Filter out NSFW/humor entries first if clean alternatives exist
        let pick_from = |require_vertical: bool, allow_nsfw: bool| -> Option<String> {
            items.iter().find_map(|item| {
                let nsfw = item.get("nsfw").and_then(Value::as_bool).unwrap_or(false);
                if !allow_nsfw && nsfw {
                    return None;
                }
                if require_vertical {
                    let w = item.get("width").and_then(Value::as_u64).unwrap_or(0);
                    let h = item.get("height").and_then(Value::as_u64).unwrap_or(0);
                    if h <= w {
                        return None;
                    }
                }
                item.get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(ToString::to_string)
            })
        };

        if prefer_vertical {
            if let Some(u) = pick_from(true, false).or_else(|| pick_from(true, true)) {
                return Ok(Some(u));
            }
        }

        Ok(pick_from(false, false).or_else(|| pick_from(false, true)))
    }

    /// Queries the public Steam Store API (no API key required) for the app's official `name`,
    /// type, and Italian `short_description` and `genres`. `None` when nothing was found,
    /// whatever the reason; see [`Self::lookup_steam_store`] to tell the reasons apart.
    pub fn fetch_steam_store_metadata(
        &self,
        known_steam_appid: Option<&str>,
        lookup_title: &str,
    ) -> Option<SteamStoreMetadata> {
        match self.lookup_steam_store(known_steam_appid, lookup_title) {
            SteamStoreLookup::Found(meta) => Some(meta),
            SteamStoreLookup::NotListed | SteamStoreLookup::Unavailable => None,
        }
    }

    /// Looks an app up on the Steam Store by its `appid` or, for non-Steam games, by the first
    /// search hit for `lookup_title`.
    pub fn lookup_steam_store(
        &self,
        known_steam_appid: Option<&str>,
        lookup_title: &str,
    ) -> SteamStoreLookup {
        let appid = match known_steam_appid
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => id.to_string(),
            None => match self.search_steam_store_appid(lookup_title) {
                Ok(Some(found)) => found,
                Ok(None) => return SteamStoreLookup::NotListed,
                Err(()) => return SteamStoreLookup::Unavailable,
            },
        };

        let url = format!(
            "{}/api/appdetails?appids={}&l={}",
            self.steam_store_base_url,
            percent_encode_path_segment(&appid),
            self.lang.steam_language()
        );

        let Ok(resp) = self.agent.get(&url).call() else {
            return SteamStoreLookup::Unavailable;
        };
        let Ok(root) = resp.into_json::<Value>() else {
            return SteamStoreLookup::Unavailable;
        };
        let Some(entry) = root.get(&appid) else {
            return SteamStoreLookup::Unavailable;
        };
        if entry.get("success").and_then(Value::as_bool) != Some(true) {
            return SteamStoreLookup::NotListed;
        }
        let Some(data) = entry.get("data") else {
            return SteamStoreLookup::NotListed;
        };

        let text_field = |key: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .map(decode_basic_html_entities)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };

        let genres = data
            .get("genres")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|g| g.get("description").and_then(Value::as_str))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        SteamStoreLookup::Found(SteamStoreMetadata {
            steam_appid: appid,
            name: text_field("name"),
            app_type: text_field("type").map(|t| t.to_ascii_lowercase()),
            short_description: text_field("short_description"),
            genres,
        })
    }

    /// First Steam appid matching `raw_title`; `Ok(None)` when the search has no hit,
    /// `Err` when the search itself failed.
    /// The Steam store appid matching `title`, searched at most once per enrichment: `known`
    /// carries what an earlier step already learned.
    fn store_app_of(
        &self,
        known: &mut Option<Result<Option<String>, ()>>,
        title: &str,
    ) -> Result<Option<String>, ()> {
        known
            .get_or_insert_with(|| self.search_steam_store_appid(title))
            .clone()
    }

    /// The Steam store app called exactly `title`, give or take edition suffixes, trademark
    /// signs, punctuation and case. Stricter than the first search hit that the metadata of
    /// a single game settles for: this is used on whole libraries, where a near miss would
    /// file a game under another game's genres. `Ok(None)`: no app by that name. `Err`: the
    /// search could not be run.
    pub fn find_steam_app_by_title(&self, title: &str) -> Result<Option<String>, SteamUnreachable> {
        let cleaned = clean_game_title(title);
        let wanted = title_key(&cleaned);
        if wanted.is_empty() {
            return Ok(None);
        }
        let url = format!(
            "{}/actions/SearchApps/{}",
            self.steam_community_base_url,
            percent_encode_path_segment(&cleaned)
        );
        let resp = self.agent.get(&url).call().map_err(|_| SteamUnreachable)?;
        let items: Vec<SteamSearchAppItem> = resp.into_json().map_err(|_| SteamUnreachable)?;
        Ok(items
            .iter()
            .find(|item| title_key(&clean_game_title(&decode_basic_html_entities(&item.name))) == wanted)
            .and_then(SteamSearchAppItem::appid_string))
    }

    fn search_steam_store_appid(&self, raw_title: &str) -> Result<Option<String>, ()> {
        let cleaned = clean_game_title(raw_title);
        if cleaned.is_empty() {
            return Ok(None);
        }
        let url = format!(
            "{}/actions/SearchApps/{}",
            self.steam_community_base_url,
            percent_encode_path_segment(&cleaned)
        );
        let resp = self.agent.get(&url).call().map_err(|_| ())?;
        let items: Vec<SteamSearchAppItem> = resp.into_json().map_err(|_| ())?;
        Ok(items.into_iter().next().and_then(|item| item.appid_string()))
    }

    /// The Steam app whose artwork can stand in as the game's cover: the game itself on Steam;
    /// for a game of another store that has no cover at all, the store page that carries
    /// exactly its title (never a near miss: that would be another game's cover).
    fn steam_art_app_of(&self, game: &DetectedGame) -> Option<String> {
        if let Some(appid) = steam_appid_of(game) {
            return Some(appid.to_string());
        }
        if game.platform == GamePlatform::Steam || game.cover_path.is_some() {
            return None;
        }
        self.find_steam_app_by_title(&game.clean_title).ok().flatten()
    }

    /// Downloads Steam's artwork of `appid` as the cover of `local_game_id`: the vertical
    /// library capsule, else the landscape header. A problem worth telling is left in
    /// `warning` (the first one stays).
    fn download_steam_artwork(
        &self,
        appid: &str,
        local_game_id: &str,
        covers_dir: &Path,
        warning: &mut Option<String>,
    ) -> Option<PathBuf> {
        let artwork = self.fetch_steam_artwork(appid)?;
        for url in [artwork.library_capsule_url, artwork.header_url].into_iter().flatten() {
            match self.download_cover_image(&url, local_game_id, covers_dir) {
                Ok(Some(saved_path)) => return Some(saved_path),
                Ok(None) => {}
                Err(e) => {
                    warning.get_or_insert(e);
                }
            }
        }
        None
    }

    /// Looks for a cover for a game that has none, and nothing else: SteamGridDB when
    /// `api_key` is set, then Steam's artwork (the game's own, or that of the store page
    /// carrying exactly its title). Meant for the games that are not on disk and came from a
    /// store that gives no cover; their texts are left to the passes that handle them.
    ///
    /// Always stamps `metadata_attempted_at`, so that a game nobody has art for is asked
    /// about once a day at most. Returns whether a cover was found.
    pub fn find_missing_cover(&self, game: &mut DetectedGame, api_key: Option<&str>, covers_dir: &Path) -> bool {
        let now = now_timestamp_ms();
        game.metadata_attempted_at = now;
        if game.cover_path.is_some() {
            return false;
        }
        if let Some(key) = api_key.map(str::trim).filter(|key| !key.is_empty()) {
            if let Ok(Some(resolution)) = self.resolve_sgdb_match(key, game) {
                game.steamgriddb_id = Some(resolution.game.id);
                if let Ok(Some(saved_path)) =
                    self.download_cover_for_sgdb_id(key, resolution.game.id, &game.id, covers_dir)
                {
                    game.cover_path = Some(saved_path.to_string_lossy().to_string());
                }
            }
        }
        if game.cover_path.is_none() {
            if let Some(appid) = self.steam_art_app_of(game) {
                if let Some(saved_path) = self.download_steam_artwork(&appid, &game.id, covers_dir, &mut None) {
                    game.cover_path = Some(saved_path.to_string_lossy().to_string());
                }
            }
        }
        if game.cover_path.is_some() {
            game.updated_at = now;
        }
        game.cover_path.is_some()
    }

    /// Automatically enriches a game with its official Steam name (when the scanner could only
    /// produce a provisional title), Steam store type, description & genres in the client's
    /// language, and cover art: SteamGridDB when `api_key` is set, then Steam's own artwork.
    ///
    /// Always stamps `metadata_attempted_at`; `updated_at` moves only when something visible
    /// changed, so an unsuccessful retry leaves the game (and its cached cover URL) untouched.
    pub fn enrich_game_automatically(
        &self,
        game: &mut DetectedGame,
        api_key: Option<&str>,
        covers_dir: &Path,
    ) -> EnrichOutcome {
        let before = game.clone();
        let mut outcome = EnrichOutcome::default();
        let api_key = api_key.map(str::trim).filter(|k| !k.is_empty());
        let steam_appid = steam_appid_of(game).map(ToString::to_string);
        let lang_code = self.lang.code();

        // A provisional title can only be resolved reliably through the exact Steam appid
        let mut needs_title = game.title_provisional && steam_appid.is_some();
        let type_unknown = steam_appid.is_some() && game.app_type.is_none();
        let translate = needs_translation(game, self.lang);
        // What step 1 learns about the Steam store page of a non-Steam game: its appid, that
        // there is none (`Ok(None)`), or that the store could not be asked (`Err`). Pre-seed
        // from what an earlier sync already stored so language switches reuse the matched page
        // without repeating title searches.
        let mut store_app: Option<Result<Option<String>, ()>> = if steam_appid.is_some() {
            None
        } else {
            game.steam_store_appid.as_ref().map(|raw| {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    Ok(None)
                } else if trimmed.bytes().all(|b| b.is_ascii_digit()) {
                    Ok(Some(trimmed.to_string()))
                } else {
                    Ok(None)
                }
            })
        };

        // 1. Official name, type, description & genres via the public Steam Store API. Runs
        //    before the cover lookup so a freshly resolved title also drives SteamGridDB's
        //    text search.
        if needs_title
            || type_unknown
            || translate
            || game.short_description.is_none()
            || game.genres.is_empty()
        {
            let lookup = match &steam_appid {
                Some(id) => self.lookup_steam_store(Some(id.as_str()), &game.clean_title),
                None => match &store_app {
                    Some(Ok(Some(cached_id))) => {
                        self.lookup_steam_store(Some(cached_id.as_str()), &game.clean_title)
                    }
                    Some(Ok(None)) => SteamStoreLookup::NotListed,
                    _ => self.lookup_steam_store(None, &game.clean_title),
                },
            };
            match lookup {
                SteamStoreLookup::Found(meta) => {
                    store_app = Some(Ok(Some(meta.steam_appid.clone())));
                    if needs_title
                        && meta.name.as_deref().is_some_and(|n| apply_resolved_title(game, n))
                    {
                        needs_title = false;
                    }
                    if translate {
                        // Replace the texts cached in the previous language
                        if meta.short_description.is_some() {
                            game.short_description = meta.short_description;
                        }
                        if !meta.genres.is_empty() {
                            game.genres = meta.genres;
                        } else if !game.genres.is_empty() {
                            let (translated, _) =
                                translate_known_genres(&game.genres, self.lang);
                            game.genres = translated;
                        }
                    } else {
                        if game.short_description.is_none() {
                            game.short_description = meta.short_description;
                        }
                        if game.genres.is_empty() && !meta.genres.is_empty() {
                            game.genres = meta.genres;
                        }
                    }
                    if !game.custom_override
                        && (game.short_description.is_some() || !game.genres.is_empty())
                    {
                        game.metadata_lang = Some(lang_code.to_string());
                    }
                    if type_unknown {
                        let app_type = meta.app_type.unwrap_or_else(|| "unknown".to_string());
                        // Soundtracks, DLC and the like are hidden once, when first classified;
                        // the user can always bring them back from "Nascosti"
                        if NON_GAME_APP_TYPES.contains(&app_type.as_str()) && !game.is_hidden {
                            game.is_hidden = true;
                            outcome.auto_hidden = true;
                        }
                        game.app_type = Some(app_type);
                    }
                }
                SteamStoreLookup::NotListed => {
                    if store_app.is_none() {
                        store_app = Some(Ok(None));
                    }
                    if type_unknown {
                        game.app_type = Some("unlisted".to_string());
                    }
                    if translate {
                        // Nothing better exists on Steam: translate any known genres so
                        // they never stay in the previous language, then stop asking.
                        let (translated, _) =
                            translate_known_genres(&game.genres, self.lang);
                        game.genres = translated;
                        game.metadata_lang = Some(lang_code.to_string());
                    }
                }
                SteamStoreLookup::Unavailable => {
                    if store_app.is_none() {
                        store_app = Some(Err(()));
                    }
                }
            }
        }

        // 2. Cover art, when missing
        let mut exact_lookup_done = false;
        if !game.is_hidden && cover_is_missing(game) {
            if let Some(key) = api_key {
                exact_lookup_done = steam_appid.is_some();
                match self.resolve_sgdb_match(key, game) {
                    Ok(Some(resolution)) => {
                        let matched = resolution.game;
                        game.steamgriddb_id = Some(matched.id);
                        if needs_title
                            && resolution.exact_steam_match
                            && apply_resolved_title(game, &matched.name)
                        {
                            needs_title = false;
                        }
                        match self.download_cover_for_sgdb_id(
                            key,
                            matched.id,
                            &game.id,
                            covers_dir,
                        ) {
                            Ok(Some(saved_path)) => {
                                game.cover_path = Some(saved_path.to_string_lossy().to_string());
                            }
                            Ok(None) => {}
                            Err(e) => outcome.warning = Some(e),
                        }
                    }
                    Ok(None) => {}
                    Err(e) => outcome.warning = Some(e),
                }
            }

            // Steam's own artwork: the fallback when SteamGridDB has nothing (very recent or
            // niche games) and the only source when no API key is configured. The vertical
            // library capsule is preferred; the landscape header is better than no cover.
            if cover_is_missing(game) {
                let art_appid = steam_appid.clone().or_else(|| {
                    if game.cover_path.is_none() {
                        self.store_app_of(&mut store_app, &game.clean_title)
                            .ok()
                            .flatten()
                    } else {
                        None
                    }
                });
                if let Some(appid) = art_appid.as_deref() {
                    if let Some(saved_path) =
                        self.download_steam_artwork(appid, &game.id, covers_dir, &mut outcome.warning)
                    {
                        game.cover_path = Some(saved_path.to_string_lossy().to_string());
                    }
                }
            }
        }

        // 3. The store had no usable name (delisted / region-locked app) and SteamGridDB's
        //    exact appid endpoint was not asked yet: ask it for the name alone.
        if needs_title && !exact_lookup_done && !game.is_hidden {
            if let (Some(key), Some(appid)) = (api_key, steam_appid.as_deref()) {
                match self.lookup_sgdb_by_steam_appid(key, appid) {
                    Ok(Some(exact)) => {
                        apply_resolved_title(game, &exact.name);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        outcome.warning.get_or_insert(e);
                    }
                }
            }
        }

        // 4. Community tags, never fetched or in another language. A Steam game is asked by its
        //    appid; any other game by the store page that matched its title.
        if !game.is_hidden && needs_tags(game, self.lang) {
            let tag_app = match &steam_appid {
                Some(appid) => Ok(Some(appid.clone())),
                None => self.store_app_of(&mut store_app, &game.clean_title),
            };
            let tags = match tag_app {
                Ok(Some(appid)) => self.fetch_steam_tags(&appid),
                Ok(None) => Some(Vec::new()),
                Err(()) => None,
            };
            // An answer, even an empty one, settles the matter; no answer is retried later
            if let Some(tags) = tags {
                game.tags = tags;
                game.tags_lang = Some(lang_code.to_string());
            }
        }

        // 5. The Steam store page of a game from another store: reviews, news and anything
        //    else keyed by a Steam appid (plugins) can then find it. No answer is retried later.
        if needs_store_page(game) {
            if let Ok(found) = self.store_app_of(&mut store_app, &game.clean_title) {
                game.steam_store_appid = Some(found.unwrap_or_default());
            }
        }

        // Compare ignoring bookkeeping: the fields this function always touches, and the notes
        // that the tags and the store page were looked up
        let mut comparable = game.clone();
        comparable.tags_lang = before.tags_lang.clone();
        comparable.steam_store_appid = before.steam_store_appid.clone();
        outcome.changed = comparable != before;
        let now = now_timestamp_ms();
        game.metadata_synced = true;
        game.metadata_attempted_at = now;
        if outcome.changed {
            game.updated_at = now;
        }
        outcome
    }

    /// Applies a manual user selection from "Cerca su SteamGridDB", immediately replacing
    /// the local cover image and refreshing metadata for the chosen title.
    pub fn apply_manual_sgdb_selection(
        &self,
        game: &mut DetectedGame,
        api_key: &str,
        sgdb_game_id: u64,
        matched_name: &str,
        covers_dir: &Path,
    ) -> Result<(), String> {
        let saved_cover =
            self.download_cover_for_sgdb_id(api_key, sgdb_game_id, &game.id, covers_dir)?;

        if let Some(path) = saved_cover.as_ref() {
            game.cover_path = Some(path.to_string_lossy().to_string());
        }

        let trimmed_name = matched_name.trim();
        if !trimmed_name.is_empty() {
            game.title = trimmed_name.to_string();
            game.clean_title = clean_game_title(trimmed_name);
            game.title_provisional = false;
        }

        // Refresh description & genres to match the chosen game
        let steam_lookup_id = if game.platform == GamePlatform::Steam {
            game.platform_app_id.as_deref()
        } else {
            None
        };
        let store_meta = self
            .fetch_steam_store_metadata(None, &game.clean_title)
            .or_else(|| self.fetch_steam_store_metadata(steam_lookup_id, &game.clean_title));

        if let Some(meta) = store_meta {
            if saved_cover.is_none() {
                if let Some(fallback_cover) =
                    self.download_steam_artwork(&meta.steam_appid, &game.id, covers_dir, &mut None)
                {
                    game.cover_path = Some(fallback_cover.to_string_lossy().to_string());
                }
            }
            if game.platform != GamePlatform::Steam {
                game.steam_store_appid = Some(meta.steam_appid);
            }
            if meta.short_description.is_some() {
                game.short_description = meta.short_description;
            }
            if !meta.genres.is_empty() {
                game.genres = meta.genres;
                if !game.custom_genres.is_empty() {
                    game.custom_genres =
                        dedup_custom_genres_against(&game.custom_genres, &game.genres);
                }
            }
            game.metadata_lang = Some(self.lang.code().to_string());
        }

        game.steamgriddb_id = Some(sgdb_game_id);
        game.custom_override = true;
        game.metadata_synced = true;
        game.updated_at = now_timestamp_ms();

        Ok(())
    }
}

/// What is left of a title when only its letters and digits count: "Assassin's Creed®:
/// Odyssey" and "ASSASSINS CREED ODYSSEY" are the same game.
pub fn title_key(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The answer about `appid` among the items of a store service reply, if the store lists the
/// app: one it does not list is answered with a stub (`success` other than 1, `appid: 0`).
fn listed_store_item(items: &[Value], appid: u64) -> Option<&Value> {
    items.iter().find(|item| {
        item.get("appid").and_then(Value::as_u64) == Some(appid)
            && item.get("success").and_then(Value::as_u64) == Some(1)
    })
}

/// The store genres of an item of the store service, named in `lang`: read off its community
/// tags (asked with `include_tag_count`), plus "Free to Play" when the item says it is free.
pub(crate) fn steam_genres_of_item(item: &Value, lang: Lang) -> Vec<String> {
    steam_genres_of_ranked_tags(item, &ranked_tag_ids(item), lang)
}

fn steam_genres_of_ranked_tags(item: &Value, ranked: &[u64], lang: Lang) -> Vec<String> {
    let mut genres: Vec<String> = Vec::new();
    for genre in ranked.iter().filter_map(|id| steam_genre_of_tag(*id, lang)) {
        if !genres.iter().any(|known| known == genre) {
            genres.push(genre.to_string());
        }
    }
    if item.get("is_free").and_then(Value::as_bool) == Some(true) {
        genres.push(in_language(&STEAM_FREE_TO_PLAY_GENRE, lang).to_string());
    }
    genres
}

/// Ids of a store item's community tags, most relevant (heaviest) first.
fn ranked_tag_ids(item: &Value) -> Vec<u64> {
    let mut weighted: Vec<(u64, u64)> = item
        .get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(|tag| {
                    let id = tag.get("tagid")?.as_u64()?;
                    Some((id, tag.get("weight").and_then(Value::as_u64).unwrap_or(0)))
                })
                .collect()
        })
        .unwrap_or_default();
    weighted.sort_by_key(|&(_, weight)| std::cmp::Reverse(weight));
    weighted.into_iter().map(|(id, _)| id).collect()
}

/// The first [`MAX_GAME_TAGS`] of `ranked` that Steam has a name for, each once.
fn named_tags(ranked: &[u64], names: &HashMap<u64, String>) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for name in ranked.iter().filter_map(|id| names.get(id)) {
        if !tags.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            tags.push(name.clone());
        }
        if tags.len() == MAX_GAME_TAGS {
            break;
        }
    }
    tags
}

/// Replaces a provisional title with an official `name`, clearing `title_provisional`.
/// Returns `false` (leaving the game untouched) when `name` is itself unusable.
fn apply_resolved_title(game: &mut DetectedGame, name: &str) -> bool {
    let trimmed = name.trim();
    if is_placeholder_title(trimmed) {
        return false;
    }
    game.title = trimmed.to_string();
    game.clean_title = clean_game_title(trimmed);
    game.title_provisional = false;
    true
}

#[derive(Debug, Deserialize)]
struct SteamSearchAppItem {
    appid: Value,
    #[serde(default)]
    name: String,
}

impl SteamSearchAppItem {
    fn appid_string(&self) -> Option<String> {
        match &self.appid {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
}

fn parse_sgdb_game_object(val: &Value) -> Option<SgdbGameMatch> {
    let id = val.get("id")?.as_u64()?;
    let name = val.get("name")?.as_str()?.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let release_year = val
        .get("release_date")
        .and_then(Value::as_i64)
        .and_then(unix_seconds_to_year);

    let verified = val
        .get("verified")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let types = val
        .get("types")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    Some(SgdbGameMatch {
        id,
        name,
        release_year,
        verified,
        types,
    })
}

fn unix_seconds_to_year(ts: i64) -> Option<i32> {
    if ts <= 0 {
        return None;
    }
    // Civil year approximation accurate for game release years (1970..2100)
    let days = ts.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let year = y + i64::from(mp >= 10);
    (1970..=2100).contains(&year).then_some(year as i32)
}

pub fn sanitize_filename_id(raw_id: &str) -> String {
    raw_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn remove_existing_cover_variants(covers_dir: &Path, safe_stem: &str) {
    for ext in ["png", "jpg", "jpeg", "webp"] {
        let candidate = covers_dir.join(format!("{safe_stem}.{ext}"));
        if candidate.is_file() {
            let _ = fs::remove_file(candidate);
        }
    }
}

fn detect_image_extension(url: &str, content_type: &str) -> &'static str {
    let ct = content_type.to_ascii_lowercase();
    if ct.contains("webp") {
        return "webp";
    }
    if ct.contains("jpeg") || ct.contains("jpg") {
        return "jpg";
    }
    if ct.contains("png") {
        return "png";
    }

    let clean_url = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if clean_url.ends_with(".webp") {
        "webp"
    } else if clean_url.ends_with(".jpg") || clean_url.ends_with(".jpeg") {
        "jpg"
    } else {
        "png"
    }
}

pub(crate) fn percent_encode_path_segment(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            b => encoded.push_str(&format!("%{b:02X}")),
        }
    }
    encoded
}

pub(crate) fn decode_basic_html_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&#X27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&reg;", "®")
        .replace("&trade;", "™")
        .replace("&copy;", "©")
        .replace("&amp;", "&")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use tempfile::tempdir;

    pub(crate) fn spawn_mock_api_server() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");
        let recorded_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let paths_clone = Arc::clone(&recorded_paths);
        let base_clone = base_url.clone();

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
                    continue;
                }
                // Drain headers
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                        break;
                    }
                }

                let path = request_line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                paths_clone.lock().unwrap().push(path.clone());

                let (status, content_type, body): (&str, &str, Vec<u8>) =
                    if path == "/games/steam/1091500" {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"success":true,"data":{"id":5276290,"name":"Cyberpunk 2077","verified":true,"release_date":1607558400,"types":["steam"]}}"#.to_vec(),
                        )
                    } else if path == "/games/steam/1321440" {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"success":true,"data":{"id":5330001,"name":"Cassette Beasts","verified":true,"release_date":1682467200,"types":["steam"]}}"#.to_vec(),
                        )
                    } else if path == "/games/steam/777777" {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"success":true,"data":{"id":5440002,"name":"Delisted Gem","verified":false,"types":["steam"]}}"#.to_vec(),
                        )
                    } else if path == "/games/steam/999999" {
                        (
                            "404 Not Found",
                            "application/json",
                            br#"{"success":false,"errors":["Game not found"]}"#.to_vec(),
                        )
                    } else if path.starts_with("/search/autocomplete/") {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"success":true,"data":[{"id":777001,"name":"Diablo IV","verified":true,"release_date":1685923200,"types":["bnet"]},{"id":777002,"name":"Diablo II: Resurrected","verified":true,"types":["bnet"]}]}"#.to_vec(),
                        )
                    } else if path.starts_with("/grids/game/") {
                        let body_str = format!(
                            r#"{{"success":true,"data":[{{"id":1,"width":600,"height":900,"nsfw":false,"url":"{base_clone}/mock-cover.png"}}]}}"#
                        );
                        ("200 OK", "application/json", body_str.into_bytes())
                    } else if path == "/mock-cover.png" {
                        ("200 OK", "image/png", b"\x89PNG\r\n\x1a\nmockcover".to_vec())
                    } else if path.to_ascii_lowercase().starts_with("/actions/searchapps/assassin") {
                        // The exact game is not the first hit
                        (
                            "200 OK",
                            "application/json",
                            r#"[{"appid":"2208920","name":"Assassin's Creed Valhalla"},{"appid":"812140","name":"Assassin's Creed\u00ae Odyssey"},{"appid":"311560","name":"Assassin's Creed Rogue"}]"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/actions/SearchApps/Anno") {
                        // Near misses only
                        (
                            "200 OK",
                            "application/json",
                            br#"[{"appid":"916440","name":"Anno 1800 - Season 4 Pass"},{"appid":"1028630","name":"Anno 1404 - History Edition"}]"#.to_vec(),
                        )
                    } else if path.starts_with("/actions/SearchApps/Invokyr") {
                        (
                            "200 OK",
                            "application/json",
                            br#"[{"appid":"3883570","name":"Invokyr"}]"#.to_vec(),
                        )
                    } else if path.starts_with("/actions/SearchApps/Unknown") {
                        ("200 OK", "application/json", b"[]".to_vec())
                    } else if path.starts_with("/actions/SearchApps/") {
                        (
                            "200 OK",
                            "application/json",
                            br#"[{"appid":"2344520","name":"Diablo IV"}]"#.to_vec(),
                        )
                    } else if path.starts_with("/api/appdetails?appids=1091500") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"1091500":{"success":true,"data":{"short_description":"GDR d'azione futuristico.","genres":[{"id":"3","description":"GDR"}]}}}"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/api/appdetails?appids=1321440")
                        && !path.contains("l=english")
                    {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"1321440":{"success":true,"data":{"type":"game","name":"Cassette Beasts","short_description":"Colleziona mostri e trasformati in loro.","genres":[{"id":"23","description":"Indie"},{"id":"3","description":"GDR"}]}}}"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/")
                        && path.contains("include_basic_info")
                    {
                        // Details of several apps at once: tags out of order, a tag that is
                        // also a genre but that the tag list does not name (19), a free game,
                        // an app the store does not list
                        let english = path.contains("english");
                        let body = format!(
                            r#"{{"response":{{"store_items":[
                                {{"id":620,"appid":620,"success":1,"name":"Portal 2","type":0,
                                 "basic_info":{{"short_description":"{portal}"}},
                                 "tags":[{{"tagid":7178,"weight":300}},{{"tagid":19,"weight":900}},{{"tagid":122,"weight":100}},{{"tagid":493,"weight":50}}]}},
                                {{"id":570,"appid":570,"success":1,"name":"Dota 2","type":0,"is_free":true,
                                 "tags":[{{"tagid":9,"weight":10}},{{"tagid":29482,"weight":5}}]}},
                                {{"id":228980,"success":15,"visible":false,"name":"","appid":0}},
                                {{"id":2344520,"appid":2344520,"success":1,"name":"Diablo IV","type":0,
                                 "basic_info":{{"short_description":"{diablo}"}},
                                 "tags":[{{"tagid":122,"weight":300}},{{"tagid":29482,"weight":20}}]}}
                            ]}}}}"#,
                            portal = if english {
                                "Co-op puzzles.\\r\\n\\r\\nWith portals &amp; lasers."
                            } else {
                                "Rompicapo cooperativi.\\r\\n\\r\\nCon portali &amp; laser."
                            },
                            diablo = if english { "Dark action RPG." } else { "GDR d'azione oscuro." },
                        );
                        ("200 OK", "application/json", body.into_bytes())
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/")
                        && path.contains("%7D%2C%7B%22appid%22")
                    {
                        // Several apps at once, as the real service answers: a game, a DLC,
                        // an app it does not list, another game
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[
                                {"item_type":0,"id":620,"success":1,"visible":true,"name":"Portal 2","appid":620,"type":0,
                                 "assets":{"asset_url_format":"steam/apps/620/${FILENAME}?t=1790187113","header":"header.jpg","library_capsule":"library_600x900.jpg"}},
                                {"item_type":0,"id":1880832,"success":1,"visible":true,"name":"Hogwarts Legacy: Dark Arts Pack","appid":1880832,"type":4},
                                {"item_type":0,"id":228980,"success":15,"visible":false,"name":"","appid":0},
                                {"item_type":0,"id":220,"success":1,"visible":true,"name":"Half-Life\u00ae 2","appid":220,"type":0,
                                 "assets":{"asset_url_format":"steam/apps/220/${FILENAME}?t=1","header":"header.jpg"}},
                                {"item_type":0,"id":105600,"success":1,"visible":true,"name":"Terraria","appid":105600,"type":0}
                            ]}}"#.to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") && path.contains("3883570") {
                        // Recent app: artwork under hashed paths, as the real service answers
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[{"appid":3883570,"name":"Invokyr","assets":{"asset_url_format":"steam/apps/3883570/${FILENAME}?t=1792307731","library_capsule":"1723ba58/library_capsule.jpg","header":"a1d37fb2/header.jpg"}}]}}"#.to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") && path.contains("4588930") {
                        // App whose vertical capsule is listed but missing on the CDN
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[{"appid":4588930,"name":"The Old Flesh of Nuraga","assets":{"asset_url_format":"steam/apps/4588930/${FILENAME}?t=1","library_capsule":"gone/library_capsule.jpg","header":"8da013f4/header.jpg"}}]}}"#.to_vec(),
                        )
                    } else if path.starts_with("/store_item_assets/steam/apps/3883570/1723ba58/library_capsule.jpg") {
                        ("200 OK", "image/jpeg", b"\xff\xd8\xffvertical-capsule".to_vec())
                    } else if path.starts_with("/store_item_assets/steam/apps/4588930/8da013f4/header.jpg") {
                        ("200 OK", "image/jpeg", b"\xff\xd8\xfflandscape-header".to_vec())
                    } else if path.starts_with("/api/appdetails?appids=1321440&l=english") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"1321440":{"success":true,"data":{"type":"game","name":"Cassette Beasts","short_description":"Collect monsters and transform into them.","genres":[{"id":"23","description":"Indie"},{"id":"3","description":"RPG"}]}}}"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/api/appdetails?appids=2000001") {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"2000001":{"success":true,"data":{"type":"Music","name":"Hades Original Soundtrack","short_description":"La colonna sonora.","genres":[]}}}"#.to_vec(),
                        )
                    } else if path.starts_with("/api/appdetails?appids=777777") {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"777777":{"success":false}}"#.to_vec(),
                        )
                    } else if path.starts_with("/api/appdetails?appids=2344520") {
                        (
                            "200 OK",
                            "application/json",
                            r#"{"2344520":{"success":true,"data":{"short_description":"Action RPG oscuro a Sanctuarium.","genres":[{"id":"1","description":"Azione"},{"id":"3","description":"GDR"}]}}}"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/tagdata/populartags/english") {
                        (
                            "200 OK",
                            "application/json",
                            br#"[{"tagid":29482,"name":"Souls-like"},{"tagid":4325,"name":"Turn-Based Combat"},{"tagid":122,"name":"RPG"},{"tagid":7178,"name":"Party Game"}]"#.to_vec(),
                        )
                    } else if path.starts_with("/tagdata/populartags/") {
                        (
                            "200 OK",
                            "application/json",
                            r#"[{"tagid":29482,"name":"Stile Souls"},{"tagid":4325,"name":"Combattimento a turni"},{"tagid":122,"name":"GDR"},{"tagid":7178,"name":"Giochi di società"}]"#.as_bytes().to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") && path.contains("1321440") {
                        // Out of order, with a tag Steam has no name for and a repeated one
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[{"appid":1321440,"success":1,"tags":[{"tagid":122,"weight":500},{"tagid":999999,"weight":900},{"tagid":4325,"weight":501},{"tagid":122,"weight":100}]}]}}"#.to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") && path.contains("2344520") {
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[{"appid":2344520,"success":1,"tags":[{"tagid":122,"weight":300},{"tagid":7178,"weight":20}]}]}}"#.to_vec(),
                        )
                    } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") {
                        // An app the store does not show: the real service answers with a stub
                        (
                            "200 OK",
                            "application/json",
                            br#"{"response":{"store_items":[{"item_type":0,"id":1,"success":15,"visible":false,"name":"","appid":0}]}}"#.to_vec(),
                        )
                    } else {
                        ("404 Not Found", "application/json", b"{}".to_vec())
                    };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let mut writer = stream;
                let _ = writer.write_all(header.as_bytes());
                let _ = writer.write_all(&body);
                let _ = writer.flush();
            }
        });

        (base_url, recorded_paths)
    }

    #[test]
    fn steam_game_uses_exact_steam_appid_endpoint_without_text_autocomplete() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        let mut steam_game = DetectedGame::new_detected(
            "steam:1091500".to_string(),
            "Cyberpunk 2077".to_string(),
            "Cyberpunk 2077".to_string(),
            GamePlatform::Steam,
            Some("1091500".to_string()),
            r"C:\Steam\steamapps\common\Cyberpunk 2077".to_string(),
            None,
            Some("steam://rungameid/1091500".to_string()),
        );

        let outcome = client.enrich_game_automatically(&mut steam_game, Some("test_sgdb_key"), covers_dir.path());
        assert_eq!(outcome.warning, None);

        assert_eq!(steam_game.steamgriddb_id, Some(5276290));
        assert!(steam_game.cover_path.is_some());
        assert!(Path::new(steam_game.cover_path.as_deref().unwrap()).is_file());
        assert_eq!(
            steam_game.short_description.as_deref(),
            Some("GDR d'azione futuristico.")
        );
        assert_eq!(steam_game.genres, vec!["GDR"]);

        let paths = recorded.lock().unwrap().clone();
        assert!(
            paths.iter().any(|p| p == "/games/steam/1091500"),
            "Must call dedicated Steam AppID endpoint: {paths:?}"
        );
        assert!(
            !paths.iter().any(|p| p.starts_with("/search/autocomplete/")),
            "Must NOT call text autocomplete when exact Steam AppID matched: {paths:?}"
        );
    }

    #[test]
    fn steam_game_falls_back_to_autocomplete_when_appid_not_found_and_manual_search_works() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // Unknown Steam AppID 999999 -> 404 -> falls back to /search/autocomplete/
        let fallback_steam_game = DetectedGame::new_detected(
            "steam:999999".to_string(),
            "Diablo IV".to_string(),
            "Diablo IV".to_string(),
            GamePlatform::Steam,
            Some("999999".to_string()),
            r"C:\Steam\steamapps\common\Diablo IV".to_string(),
            None,
            Some("steam://rungameid/999999".to_string()),
        );

        let resolved = client
            .resolve_sgdb_for_game("test_sgdb_key", &fallback_steam_game)
            .expect("fallback succeeds")
            .expect("found via autocomplete fallback");
        assert_eq!(resolved.id, 777001);

        let paths = recorded.lock().unwrap().clone();
        assert!(paths.iter().any(|p| p == "/games/steam/999999"));
        assert!(paths
            .iter()
            .any(|p| p == "/search/autocomplete/Diablo%20IV"));

        // Manual search & selection ("Cerca su SteamGridDB") on a Battle.net game
        let mut bnet_game = DetectedGame::new_detected(
            "battlenet:fenris".to_string(),
            "Fenris".to_string(),
            "Fenris".to_string(),
            GamePlatform::BattleNet,
            Some("Fenris".to_string()),
            r"C:\Games\Diablo IV".to_string(),
            Some(r"C:\Games\Diablo IV\Diablo IV Launcher.exe".to_string()),
            None,
        );

        let manual_results = client
            .search_steamgriddb("test_sgdb_key", "Diablo")
            .expect("manual search succeeds");
        assert_eq!(manual_results.len(), 2);
        assert_eq!(manual_results[0].name, "Diablo IV");
        assert_eq!(manual_results[0].release_year, Some(2023));

        client
            .apply_manual_sgdb_selection(
                &mut bnet_game,
                "test_sgdb_key",
                manual_results[0].id,
                &manual_results[0].name,
                covers_dir.path(),
            )
            .expect("manual selection updates cover and metadata");

        assert_eq!(bnet_game.title, "Diablo IV");
        assert_eq!(bnet_game.steamgriddb_id, Some(777001));
        assert!(bnet_game.custom_override);
        assert!(Path::new(bnet_game.cover_path.as_deref().unwrap()).is_file());
        assert_eq!(
            bnet_game.short_description.as_deref(),
            Some("Action RPG oscuro a Sanctuarium.")
        );
        assert_eq!(bnet_game.genres, vec!["Azione", "GDR"]);
    }

    fn provisional_steam_game(appid: &str, guessed_title: &str) -> DetectedGame {
        let mut game = DetectedGame::new_detected(
            format!("steam:{appid}"),
            guessed_title.to_string(),
            guessed_title.to_string(),
            GamePlatform::Steam,
            Some(appid.to_string()),
            format!(r"C:\Steam\steamapps\common\{guessed_title}"),
            None,
            Some(format!("steam://rungameid/{appid}")),
        );
        game.title_provisional = true;
        game
    }

    #[test]
    fn provisional_steam_title_is_replaced_by_official_store_name_without_api_key() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // Manifest said `appid_1321440`; the scanner could only guess from the install folder
        let mut game = provisional_steam_game("1321440", "CassetteBeasts");

        let outcome = client.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert_eq!(outcome.warning, None);

        assert_eq!(game.title, "Cassette Beasts");
        assert_eq!(game.clean_title, "Cassette Beasts");
        assert!(!game.title_provisional);
        assert_eq!(game.genres, vec!["Indie", "GDR"]);

        let paths = recorded.lock().unwrap().clone();
        assert!(
            !paths.iter().any(|p| p.starts_with("/games/steam/")),
            "No SteamGridDB call expected without an API key: {paths:?}"
        );
    }

    #[test]
    fn provisional_title_is_resolved_even_when_cover_and_metadata_are_already_cached() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();
        let cached_cover = covers_dir.path().join("steam_1321440.png");
        fs::write(&cached_cover, b"cached").unwrap();

        // State of a library synced before the fix: cover, description and genres are all
        // present, only the name is wrong
        let mut game = provisional_steam_game("1321440", "Cassette Beasts (folder)");
        game.cover_path = Some(cached_cover.to_string_lossy().to_string());
        game.short_description = Some("Descrizione in cache.".to_string());
        game.genres = vec!["Indie".to_string()];
        game.metadata_lang = Some("it".to_string());
        game.metadata_synced = true;

        let outcome = client.enrich_game_automatically(&mut game, Some("test_sgdb_key"), covers_dir.path());
        assert_eq!(outcome.warning, None);

        assert_eq!(game.title, "Cassette Beasts");
        assert!(!game.title_provisional);
        // Cached data is left alone
        assert_eq!(game.short_description.as_deref(), Some("Descrizione in cache."));
        assert_eq!(game.genres, vec!["Indie"]);
        assert_eq!(fs::read(&cached_cover).unwrap(), b"cached");

        let paths = recorded.lock().unwrap().clone();
        assert!(
            !paths.iter().any(|p| p.starts_with("/grids/")),
            "Cover must not be downloaded again: {paths:?}"
        );
    }

    #[test]
    fn provisional_title_falls_back_to_exact_sgdb_name_when_store_has_no_entry() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // a) Cover missing: the exact appid match gives both the name and the cover
        let mut without_cover = provisional_steam_game("777777", "delisted_gem");
        let outcome = client.enrich_game_automatically(&mut without_cover, Some("test_sgdb_key"), covers_dir.path());
        assert_eq!(outcome.warning, None);
        assert_eq!(without_cover.title, "Delisted Gem");
        assert!(!without_cover.title_provisional);
        assert!(without_cover.cover_path.is_some());
        let exact_calls = recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|p| *p == "/games/steam/777777")
            .count();
        assert_eq!(exact_calls, 1, "exact appid endpoint must be queried only once");

        // b) Cover already cached: the name alone is fetched from the exact appid endpoint
        let mut with_cover = provisional_steam_game("777777", "delisted_gem");
        with_cover.cover_path = without_cover.cover_path.clone();
        let outcome = client.enrich_game_automatically(&mut with_cover, Some("test_sgdb_key"), covers_dir.path());
        assert_eq!(outcome.warning, None);
        assert_eq!(with_cover.title, "Delisted Gem");
        assert!(!with_cover.title_provisional);
    }

    #[test]
    fn provisional_title_is_kept_and_stays_flagged_when_nothing_resolves_it() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();
        let cached_cover = covers_dir.path().join("steam_424242.png");
        fs::write(&cached_cover, b"cached").unwrap();

        // Unknown everywhere (store 404, SteamGridDB 404). A text-search hit must never be
        // used as the name: it would rename the game to an unrelated title.
        let mut game = provisional_steam_game("424242", "Some Folder Name");
        game.cover_path = Some(cached_cover.to_string_lossy().to_string());

        let _ = client.enrich_game_automatically(&mut game, Some("test_sgdb_key"), covers_dir.path());

        assert_eq!(game.title, "Some Folder Name");
        assert!(game.title_provisional, "must be retried on the next sync");

        // Same guarantee when the cover is missing and SteamGridDB only has a text-search hit
        let mut no_cover = provisional_steam_game("424242", "Some Folder Name");
        let _ = client.enrich_game_automatically(&mut no_cover, Some("test_sgdb_key"), covers_dir.path());
        assert_eq!(no_cover.title, "Some Folder Name");
        assert!(no_cover.title_provisional);
    }

    fn synced_steam_game(appid: &str, title: &str) -> DetectedGame {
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
        game.short_description = Some("Descrizione.".to_string());
        game.genres = vec!["Azione".to_string()];
        game.metadata_lang = Some("it".to_string());
        game.tags_lang = Some("it".to_string());
        game
    }

    #[test]
    fn steam_soundtrack_is_classified_and_hidden_once() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        let mut soundtrack = synced_steam_game("2000001", "Hades Original Soundtrack");
        assert!(needs_metadata(&soundtrack, false, Lang::It), "store type is still unknown");

        let outcome = client.enrich_game_automatically(&mut soundtrack, Some("key"), covers_dir.path());
        assert!(outcome.auto_hidden && outcome.changed);
        assert_eq!(soundtrack.app_type.as_deref(), Some("music"));
        assert!(soundtrack.is_hidden);
        assert!(
            !recorded.lock().unwrap().iter().any(|p| p.starts_with("/grids/")),
            "no cover is downloaded for an entry that was just hidden"
        );
        assert!(!needs_metadata(&soundtrack, true, Lang::It), "hidden entries are left alone");

        // The user brings it back: later passes never hide it again
        soundtrack.is_hidden = false;
        soundtrack.cover_path = None;
        let outcome = client.enrich_game_automatically(&mut soundtrack, None, covers_dir.path());
        assert!(!outcome.auto_hidden);
        assert!(!soundtrack.is_hidden);

        // A real game is classified and stays visible
        let mut game = synced_steam_game("1321440", "Cassette Beasts");
        let outcome = client.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert_eq!(game.app_type.as_deref(), Some("game"));
        assert!(!game.is_hidden && !outcome.auto_hidden);
    }

    #[test]
    fn unsuccessful_retry_leaves_the_game_untouched_but_records_the_attempt() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // Unknown to the store: nothing to fill in, no SteamGridDB key
        let mut game = DetectedGame::new_detected(
            "steam:424242".to_string(),
            "Mystery".to_string(),
            "Mystery".to_string(),
            GamePlatform::Steam,
            Some("424242".to_string()),
            r"C:\Steam\steamapps\common\Mystery".to_string(),
            None,
            None,
        );
        game.app_type = Some("unlisted".to_string());
        game.updated_at = 1_000;

        let outcome = client.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert_eq!(outcome, EnrichOutcome::default());
        assert_eq!(game.updated_at, 1_000, "cover cache-busting stamp must not move");
        assert!(game.metadata_attempted_at > 1_000);
        assert!(game.metadata_synced);
    }

    #[test]
    fn store_without_a_page_marks_the_app_unlisted_instead_of_asking_forever() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // Covers are already cached, so only the type lookup is at stake here
        let cover = covers_dir.path().join("cached.png");
        fs::write(&cover, b"cached").unwrap();
        let cover = Some(cover.to_string_lossy().to_string());

        // 777777: the store answers `success: false`
        let mut delisted = synced_steam_game("777777", "Delisted Gem");
        delisted.cover_path = cover.clone();
        client.enrich_game_automatically(&mut delisted, None, covers_dir.path());
        assert_eq!(delisted.app_type.as_deref(), Some("unlisted"));
        assert!(!needs_metadata(&delisted, false, Lang::It));

        // Store unreachable: the type stays unknown and is asked again later
        let offline = MetadataClient::with_base_urls(&base_url, "http://127.0.0.1:9", &base_url);
        let mut pending = synced_steam_game("1321440", "Cassette Beasts");
        pending.cover_path = cover;
        offline.enrich_game_automatically(&mut pending, None, covers_dir.path());
        assert_eq!(pending.app_type, None);
        assert!(needs_metadata(&pending, false, Lang::It));
    }

    #[test]
    fn incomplete_games_are_retried_once_a_day_unless_asked_now() {
        let now = 10 * METADATA_RETRY_INTERVAL_MS;

        // Non-Steam game with nothing found yet
        let mut game = DetectedGame::new_detected(
            "standalone:1".to_string(),
            "Tiny Quest".to_string(),
            "Tiny Quest".to_string(),
            GamePlatform::Standalone,
            None,
            r"E:\Games\Tiny Quest".to_string(),
            Some(r"E:\Games\Tiny Quest\tiny.exe".to_string()),
            None,
        );
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, false), "never attempted");

        game.metadata_attempted_at = now - 60_000;
        assert!(!is_metadata_sync_due(&game, false, Lang::It, now, false), "attempted a minute ago");
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, true), "user asked for a scan");

        game.metadata_attempted_at = now - METADATA_RETRY_INTERVAL_MS;
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, false), "a day has passed");

        // Complete: description, genres and tags present, cover only matters with an API key
        game.short_description = Some("Descrizione.".to_string());
        game.genres = vec!["Indie".to_string()];
        game.metadata_lang = Some("it".to_string());
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, true), "tags never looked up");
        game.tags_lang = Some("it".to_string());
        assert!(
            is_metadata_sync_due(&game, false, Lang::It, now, true),
            "Steam store page never looked up"
        );
        game.steam_store_appid = Some(String::new());
        assert!(!is_metadata_sync_due(&game, false, Lang::It, now, true));
        assert!(is_metadata_sync_due(&game, true, Lang::It, now, true), "cover missing, key present");

        game.is_hidden = true;
        assert!(!is_metadata_sync_due(&game, true, Lang::It, now, true));
    }

    fn bare_steam_game(appid: &str, title: &str) -> DetectedGame {
        let mut game = synced_steam_game(appid, title);
        game.app_type = Some("game".to_string());
        game
    }

    #[test]
    fn steam_artwork_is_the_cover_fallback_and_needs_no_api_key() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // Recent game unknown to SteamGridDB: the official vertical capsule lives under a
        // hashed path that only Steam's store service reveals
        let mut invokyr = bare_steam_game("3883570", "Invokyr");
        assert!(needs_metadata(&invokyr, false, Lang::It), "a Steam game can get a cover without a key");

        let outcome = client.enrich_game_automatically(&mut invokyr, None, covers_dir.path());
        assert!(outcome.changed);
        assert_eq!(outcome.warning, None);
        let cover = invokyr.cover_path.clone().expect("cover downloaded");
        assert!(cover.ends_with("steam_3883570.jpg"), "{cover}");
        assert_eq!(fs::read(&cover).unwrap(), b"\xff\xd8\xffvertical-capsule");
        assert!(!needs_metadata(&invokyr, false, Lang::It));

        let paths = recorded.lock().unwrap().clone();
        assert!(
            !paths.iter().any(|p| p.starts_with("/games/steam/") || p.starts_with("/search/")),
            "SteamGridDB is not contacted without a key: {paths:?}"
        );
        assert!(paths.iter().any(|p| p
            == "/store_item_assets/steam/apps/3883570/1723ba58/library_capsule.jpg?t=1792307731"));
    }

    /// A game of another store that is not on disk and came without a cover.
    fn coverless_absent_game(title: &str) -> DetectedGame {
        let mut game = DetectedGame::new_detected(
            format!("battlenet:{}", title.to_ascii_lowercase().replace(' ', "-")),
            title.to_string(),
            title.to_string(),
            GamePlatform::BattleNet,
            None,
            String::new(),
            None,
            None,
        );
        game.is_installed = false;
        game
    }

    #[test]
    fn a_game_that_is_not_installed_and_has_no_cover_gets_one_without_being_opened() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();
        let now = now_timestamp_ms();

        // Battle.net names its games and gives no art. With a SteamGridDB key, the cover is
        // the one found there by title
        let mut diablo = coverless_absent_game("Diablo IV");
        assert!(needs_cover_while_absent(&diablo) && is_absent_cover_due(&diablo, now, false));
        assert!(!needs_metadata(&diablo, true, Lang::It), "still left out of the game-by-game sync");
        let texts = (diablo.short_description.clone(), diablo.genres.clone(), diablo.tags.clone());
        assert!(client.find_missing_cover(&mut diablo, Some("test_sgdb_key"), covers_dir.path()));
        let cover = diablo.cover_path.clone().expect("cover downloaded");
        assert_eq!(fs::read(&cover).unwrap(), b"\x89PNG\r\n\x1a\nmockcover");
        assert_eq!(diablo.steamgriddb_id, Some(777001));
        assert_eq!((diablo.short_description.clone(), diablo.genres.clone(), diablo.tags.clone()), texts, "a cover and nothing else");
        assert!(!needs_cover_while_absent(&diablo));
        assert!(
            !recorded.lock().unwrap().iter().any(|p| p.starts_with("/actions/SearchApps/")),
            "no need to ask Steam when SteamGridDB delivered"
        );

        // Without a key: the art of the Steam page that carries exactly the game's title
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let mut invokyr = coverless_absent_game("Invokyr");
        assert!(client.find_missing_cover(&mut invokyr, None, covers_dir.path()));
        assert_eq!(fs::read(invokyr.cover_path.as_deref().unwrap()).unwrap(), b"\xff\xd8\xffvertical-capsule");
        assert!(!recorded.lock().unwrap().iter().any(|p| p.starts_with("/search/")), "SteamGridDB is not asked without a key");

        // Near misses only on Steam, and no key: no cover, and no asking again before a day
        let mut anno = coverless_absent_game("Anno 1800");
        assert!(!client.find_missing_cover(&mut anno, None, covers_dir.path()));
        assert_eq!(anno.cover_path, None, "never another game's cover");
        assert!(needs_cover_while_absent(&anno));
        let now = now_timestamp_ms();
        assert!(!is_absent_cover_due(&anno, now, false));
        assert!(is_absent_cover_due(&anno, now, true), "unless the user asks");
        assert!(is_absent_cover_due(&anno, now + METADATA_RETRY_INTERVAL_MS, false));

        // What has a cover, is on disk or is hidden is none of this pass's business
        let mut with_remote_cover = coverless_absent_game("Diablo IV");
        with_remote_cover.cover_path = Some("https://cdn.example/diablo.jpg".into());
        assert!(!needs_cover_while_absent(&with_remote_cover));
        assert!(!client.find_missing_cover(&mut with_remote_cover, Some("test_sgdb_key"), covers_dir.path()));
        assert_eq!(with_remote_cover.cover_path.as_deref(), Some("https://cdn.example/diablo.jpg"));
        let mut installed = coverless_absent_game("Diablo IV");
        installed.is_installed = true;
        assert!(!needs_cover_while_absent(&installed));
        let mut hidden = coverless_absent_game("Diablo IV");
        hidden.is_hidden = true;
        assert!(!needs_cover_while_absent(&hidden));
    }

    #[test]
    fn steam_artwork_fills_in_when_steamgriddb_has_nothing_and_falls_back_to_the_header() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let covers_dir = tempdir().unwrap();

        // 4588930: SteamGridDB has no exact match (404), its text search returns an unrelated
        // game whose grid is downloaded... so make SteamGridDB truly empty for this check by
        // using a key-less pass first: vertical capsule 404 -> landscape header is used
        let mut nuraga = bare_steam_game("4588930", "The Old Flesh of Nuraga");
        client.enrich_game_automatically(&mut nuraga, None, covers_dir.path());
        let cover = nuraga.cover_path.clone().expect("header used as cover");
        assert_eq!(fs::read(&cover).unwrap(), b"\xff\xd8\xfflandscape-header");

        let paths = recorded.lock().unwrap().clone();
        let capsule_at = paths.iter().position(|p| p.contains("gone/library_capsule.jpg"));
        let header_at = paths.iter().position(|p| p.contains("8da013f4/header.jpg"));
        assert!(capsule_at.is_some() && capsule_at < header_at, "capsule is tried first: {paths:?}");

        // With a key, a SteamGridDB cover wins and Steam's artwork is not requested at all
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let mut cyberpunk = bare_steam_game("1091500", "Cyberpunk 2077");
        client.enrich_game_automatically(&mut cyberpunk, Some("test_sgdb_key"), covers_dir.path());
        assert!(cyberpunk.cover_path.is_some());
        assert!(
            !recorded.lock().unwrap().iter().any(|p| p.starts_with("/IStoreBrowseService/")),
            "no need to ask Steam when SteamGridDB delivered"
        );
    }

    #[test]
    fn cached_texts_are_refetched_when_the_language_changes_but_manual_edits_are_kept() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let english = MetadataClient::with_base_urls(&base_url, &base_url, &base_url)
            .with_language(Lang::En);
        let covers_dir = tempdir().unwrap();
        let cover = covers_dir.path().join("steam_1321440.png");
        fs::write(&cover, b"cached").unwrap();

        // Synced in Italian by a previous session
        let mut game = bare_steam_game("1321440", "Cassette Beasts");
        game.cover_path = Some(cover.to_string_lossy().to_string());
        game.short_description = Some("Colleziona mostri e trasformati in loro.".to_string());
        game.genres = vec!["Indie".to_string(), "GDR".to_string()];
        assert!(!needs_metadata(&game, false, Lang::It));
        assert!(needs_metadata(&game, false, Lang::En), "texts are in another language");

        let outcome = english.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert!(outcome.changed);
        assert_eq!(
            game.short_description.as_deref(),
            Some("Collect monsters and transform into them.")
        );
        assert_eq!(game.genres, vec!["Indie", "RPG"]);
        assert_eq!(game.metadata_lang.as_deref(), Some("en"));
        assert!(!needs_metadata(&game, false, Lang::En));

        // Texts the user wrote by hand are never replaced
        let mut edited = bare_steam_game("1321440", "Cassette Beasts");
        edited.cover_path = Some(cover.to_string_lossy().to_string());
        edited.custom_override = true;
        edited.short_description = Some("La mia descrizione.".to_string());
        // Only the tags, which nobody writes by hand, follow the language
        assert!(needs_metadata(&edited, false, Lang::En));
        english.enrich_game_automatically(&mut edited, None, covers_dir.path());
        assert_eq!(edited.short_description.as_deref(), Some("La mia descrizione."));
        assert_eq!(edited.genres, vec!["Azione"]);
        assert_eq!(edited.tags, vec!["Turn-Based Combat", "RPG"]);
        assert!(!needs_metadata(&edited, false, Lang::En));
    }

    #[test]
    fn steam_tags_are_ranked_named_in_the_interface_language_and_follow_it() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let covers_dir = tempdir().unwrap();
        let cover = covers_dir.path().join("steam_1321440.png");
        fs::write(&cover, b"png").unwrap();

        let mut game = bare_steam_game("1321440", "Cassette Beasts");
        game.cover_path = Some(cover.to_string_lossy().to_string());
        game.tags_lang = None;
        assert!(needs_metadata(&game, false, Lang::It), "tags were never fetched");

        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);
        let outcome = client.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert!(outcome.changed);
        // By weight; the tag without a name and the repeated one are dropped
        assert_eq!(game.tags, vec!["Combattimento a turni", "GDR"]);
        assert_eq!(game.tags_lang.as_deref(), Some("it"));
        assert!(!needs_metadata(&game, false, Lang::It));

        // Another interface language: the tags are fetched again in it
        assert!(needs_metadata(&game, false, Lang::En));
        let english = MetadataClient::with_base_urls(&base_url, &base_url, &base_url)
            .with_language(Lang::En);
        english.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert_eq!(game.tags, vec!["Turn-Based Combat", "RPG"]);
        assert_eq!(game.tags_lang.as_deref(), Some("en"));
        assert!(!needs_metadata(&game, false, Lang::En));
    }

    #[test]
    fn details_of_many_steam_apps_come_from_one_request_with_genres_read_off_the_tags() {
        let (base_url, recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);

        let details = client.fetch_steam_app_details(&[620, 570, 228_980]).expect("answered");
        assert_eq!(details.len(), 3, "one answer per app asked about, in the same order");

        let portal = &details[0];
        assert!(portal.listed);
        assert_eq!(
            portal.short_description.as_deref(),
            Some("Rompicapo cooperativi.\n\nCon portali & laser.")
        );
        // By weight; "Accesso anticipato" (493) is never taken for a genre
        assert_eq!(portal.genres, ["Azione", "GDR"]);
        // Only tags Steam names, by weight: 19 is not in the (mock) tag list
        assert_eq!(portal.tags, ["Giochi di società", "GDR"]);

        let dota = &details[1];
        assert_eq!(dota.genres, ["Strategia", "Free-to-Play"], "free games get the store's genre");
        assert_eq!(dota.tags, ["Stile Souls"]);
        assert_eq!(dota.short_description, None);

        assert_eq!(
            details[2],
            SteamAppDetails { appid: 228_980, ..Default::default() },
            "the store does not list it"
        );

        let asked: Vec<String> = recorded
            .lock()
            .unwrap()
            .iter()
            .filter(|path| path.starts_with("/IStoreBrowseService/"))
            .cloned()
            .collect();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(asked[0].contains("include_tag_count") && asked[0].contains("italian"));

        // Another language: genres as the store spells them there, not as the tags are named
        let english = client.clone().with_language(Lang::En);
        let details = english.fetch_steam_app_details(&[620, 570]).unwrap();
        assert_eq!(details[0].genres, ["Action", "RPG"]);
        assert_eq!(details[0].tags, ["Party Game", "RPG"]);
        assert_eq!(details[1].genres, ["Strategy", "Free To Play"]);
        assert_eq!(steam_genre_of_tag(599, Lang::Es), Some("Simuladores"));
        assert_eq!(steam_genre_of_tag(21, Lang::Ru), Some("Приключенческие игры"));
        assert_eq!(steam_genre_of_tag(493, Lang::En), None);

        // Steam unreachable: nothing is known, rather than "these apps have nothing"
        let dead = MetadataClient::with_base_urls("http://127.0.0.1:9", "http://127.0.0.1:9", "http://127.0.0.1:9");
        assert_eq!(dead.fetch_steam_app_details(&[620]), None);
    }

    #[test]
    fn a_steam_page_is_matched_by_exact_title_only() {
        let (base_url, _recorded) = spawn_mock_api_server();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);

        // Not the first hit, written with other signs and capitals
        assert_eq!(
            client.find_steam_app_by_title("ASSASSIN'S CREED: ODYSSEY - Gold Edition™"),
            Ok(None),
            "an edition the cleaner does not know is another title"
        );
        assert_eq!(client.find_steam_app_by_title("Assassin's Creed Odyssey"), Ok(Some("812140".into())));
        assert_eq!(client.find_steam_app_by_title("assassins creed® odyssey"), Ok(Some("812140".into())));
        // Only near misses: better no page than another game's
        assert_eq!(client.find_steam_app_by_title("Anno 1800"), Ok(None));
        assert_eq!(client.find_steam_app_by_title("Unknown Game"), Ok(None));
        assert_eq!(client.find_steam_app_by_title("™"), Ok(None));
        // The single-hit answer of the mock: the title has to be that very one
        assert_eq!(client.find_steam_app_by_title("Diablo IV"), Ok(Some("2344520".into())));
        assert_eq!(client.find_steam_app_by_title("Diablo"), Ok(None));

        let dead = MetadataClient::with_base_urls("http://127.0.0.1:9", "http://127.0.0.1:9", "http://127.0.0.1:9");
        assert_eq!(dead.find_steam_app_by_title("Diablo IV"), Err(SteamUnreachable));

        assert_eq!(title_key("Assassin's Creed®: Odyssey"), "assassinscreedodyssey");
        assert_eq!(title_key("Ведьмак 3: Дикая Охота"), "ведьмак3дикаяохота");
    }

    /// Run by hand against the real search (or a local forwarder to steamcommunity.com), to
    /// see how many typical titles of other stores find their Steam page:
    /// `KANSO_STEAM_COMMUNITY=https://steamcommunity.com cargo test -p kanso-core real_title_matching -- --nocapture`
    #[test]
    fn real_title_matching_when_the_search_is_provided() {
        let Ok(community) = std::env::var("KANSO_STEAM_COMMUNITY") else {
            return;
        };
        let client = MetadataClient::with_base_urls(&community, &community, &community);
        let titles = [
            "The Witcher 3: Wild Hunt - Game of the Year Edition",
            "Cyberpunk 2077",
            "Assassin's Creed® Odyssey",
            "Anno 1800",
            "Tom Clancy's Rainbow Six® Siege",
            "Far Cry® 5",
            "Alan Wake 2",
            "Rocket League®",
            "Control",
            "Hades",
            "DEATH STRANDING",
            "Baldur's Gate 3",
            "Heroes of Might and Magic® 3: Complete",
            "Disco Elysium - The Final Cut",
            "GWENT: The Witcher Card Game",
            "Grand Theft Auto V",
            "Fortnite",
            "Kingdom Come: Deliverance",
            "Prey",
            "DOOM Eternal",
            "Tomb Raider GAME OF THE YEAR EDITION",
            "Sid Meier's Civilization® VI",
            "Immortals Fenyx Rising",
            "STAR WARS™ Battlefront™ II",
            "Shadow of the Tomb Raider: Definitive Edition",
        ];
        let mut found = 0;
        for title in titles {
            let answer = client.find_steam_app_by_title(title);
            if matches!(answer, Ok(Some(_))) {
                found += 1;
            }
            println!("  {title:55} -> {answer:?}");
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        println!("{found} of {} matched", titles.len());
        assert!(found > 0);
    }

    #[test]
    fn games_from_other_stores_get_the_tags_of_their_steam_store_page() {
        let (base_url, recorded) = spawn_mock_api_server();
        let covers_dir = tempdir().unwrap();
        let client = MetadataClient::with_base_urls(&base_url, &base_url, &base_url);

        // Description and genres already cached: only the tags are missing
        let mut diablo = DetectedGame::new_detected(
            "battlenet:diablo4".to_string(),
            "Diablo IV".to_string(),
            "Diablo IV".to_string(),
            GamePlatform::BattleNet,
            Some("Diablo IV".to_string()),
            r"C:\Games\Diablo IV".to_string(),
            None,
            None,
        );
        diablo.short_description = Some("Action RPG.".to_string());
        diablo.genres = vec!["Azione".to_string()];
        diablo.metadata_lang = Some("it".to_string());

        client.enrich_game_automatically(&mut diablo, None, covers_dir.path());
        assert_eq!(diablo.tags, vec!["GDR", "Giochi di società"]);
        assert_eq!(diablo.tags_lang.as_deref(), Some("it"));
        let paths = recorded.lock().unwrap().clone();
        assert!(paths.iter().any(|p| p.starts_with("/actions/SearchApps/")), "{paths:?}");
        assert!(
            !paths.iter().any(|p| p.starts_with("/api/appdetails")),
            "the cached texts are not fetched again: {paths:?}"
        );

        // The matched store page is remembered (one search served both steps), so reviews,
        // news and plugins can find the game on Steam
        assert_eq!(diablo.steam_store_id(), Some("2344520"));
        assert_eq!(
            paths.iter().filter(|p| p.starts_with("/actions/SearchApps/")).count(),
            1,
            "{paths:?}"
        );
        assert!(!needs_metadata(&diablo, false, Lang::It));

        // A game Steam does not sell: the empty answer is remembered too
        let mut unlisted = diablo.clone();
        unlisted.id = "standalone:x".to_string();
        unlisted.clean_title = "Unknown Homebrew Thing".to_string();
        unlisted.tags_lang = None;
        unlisted.steam_store_appid = None;
        client.enrich_game_automatically(&mut unlisted, None, covers_dir.path());
        assert_eq!(unlisted.steam_store_appid.as_deref(), Some(""));
        assert_eq!(unlisted.steam_store_id(), None);
        assert!(!needs_metadata(&unlisted, false, Lang::It));
    }

    #[test]
    fn tags_stay_pending_while_steam_cannot_be_reached() {
        let covers_dir = tempdir().unwrap();
        let cover = covers_dir.path().join("steam_1.png");
        fs::write(&cover, b"png").unwrap();
        let mut game = bare_steam_game("1", "Offline");
        game.cover_path = Some(cover.to_string_lossy().to_string());
        game.tags_lang = None;

        // Nothing listens here
        let offline = "http://127.0.0.1:9";
        let client = MetadataClient::with_base_urls(offline, offline, offline);
        let outcome = client.enrich_game_automatically(&mut game, None, covers_dir.path());
        assert!(!outcome.changed);
        assert!(game.tags.is_empty());
        assert_eq!(game.tags_lang, None, "asked again at the next retry");
        assert!(needs_metadata(&game, false, Lang::It));
    }

    #[test]
    fn steam_genres_round_trip_cleanly_across_all_four_languages() {
        let sample = vec![
            "Azione".to_string(),
            "Avventura".to_string(),
            "GDR".to_string(),
            "Strategia".to_string(),
            "Simulazione".to_string(),
            "Passatempo".to_string(),
            "Indie".to_string(),
            "Corse".to_string(),
            "Sport".to_string(),
            "Multigiocatore di massa".to_string(),
            "Free-to-Play".to_string(),
            "Accesso anticipato".to_string(),
        ];

        // Full cycle across every supported language and back to Italian
        let ru = translate_all_steam_genres(&sample, Lang::Ru).expect("all known in ru");
        assert_eq!(
            ru,
            vec![
                "Экшены",
                "Приключенческие игры",
                "Ролевые игры",
                "Стратегии",
                "Симуляторы",
                "Казуальные игры",
                "Инди",
                "Гонки",
                "Спорт",
                "Многопользовательские игры",
                "Бесплатные",
                "Ранний доступ",
            ]
        );
        let en = translate_all_steam_genres(&ru, Lang::En).expect("all known in en");
        assert_eq!(
            en,
            vec![
                "Action",
                "Adventure",
                "RPG",
                "Strategy",
                "Simulation",
                "Casual",
                "Indie",
                "Racing",
                "Sports",
                "Massively Multiplayer",
                "Free To Play",
                "Early Access",
            ]
        );
        let es = translate_all_steam_genres(&en, Lang::Es).expect("all known in es");
        assert_eq!(
            es,
            vec![
                "Acción",
                "Aventura",
                "Rol",
                "Estrategia",
                "Simuladores",
                "Casual",
                "Indie",
                "Carreras",
                "Deportes",
                "Multijugador masivo",
                "Free to Play",
                "Acceso anticipado",
            ]
        );
        let back_to_it = translate_all_steam_genres(&es, Lang::It).expect("all known in it");
        assert_eq!(back_to_it, sample);

        // Pairwise check: every table entry translates cleanly between every pair of languages
        for &from in &Lang::ALL {
            for (_, names) in STEAM_GENRE_TAGS {
                let raw = in_language(names, from);
                for &to in &Lang::ALL {
                    assert_eq!(translate_steam_genre(raw, to), Some(in_language(names, to)));
                }
            }
            for names in STEAM_EXTRA_STORE_GENRES {
                let raw = in_language(names, from);
                for &to in &Lang::ALL {
                    assert_eq!(translate_steam_genre(raw, to), Some(in_language(names, to)));
                }
            }
        }
        assert_eq!(translate_steam_genre("Бесплатно", Lang::It), Some("Free-to-Play"));
        assert_eq!(translate_steam_genre("Custom Genre", Lang::It), None);
    }

    #[test]
    fn software_genres_are_spelled_as_the_store_spells_them() {
        // (English store name, language, the store's spelling, the spelling Kanso once wrote)
        let spellings: &[(&str, Lang, &str, &str)] = &[
            ("Utilities", Lang::It, "Accessori", "Utilità"),
            ("Animation & Modeling", Lang::It, "Animazione e modellistica", "Animazione e modellazione"),
            ("Audio Production", Lang::It, "Produzione di audio", "Produzione audio"),
            ("Video Production", Lang::It, "Produzione di video", "Produzione video"),
            ("Video Production", Lang::Ru, "Создание видео", "Обработка видео"),
            ("Game Development", Lang::It, "Sviluppo di videogiochi", "Sviluppo di giochi"),
            ("Game Development", Lang::Es, "Desarrollo de juegos", "Desarrollo de videojuegos"),
            ("Education", Lang::It, "Educativi", "Istruzione"),
            ("Software Training", Lang::It, "Software di formazione", "Formazione software"),
            ("Software Training", Lang::Es, "Formación en software", "Formación con software"),
            ("Software Training", Lang::Ru, "Обучение работе с ПО", "Обучение"),
            ("Web Publishing", Lang::It, "Pubblicazione su web", "Pubblicazione web"),
        ];
        for &(english, lang, store, earlier) in spellings {
            assert_eq!(translate_steam_genre(english, lang), Some(store), "{english:?} in {lang:?}");
            assert_eq!(translate_steam_genre(store, Lang::En), Some(english), "{store:?}");
            // A row stored with the earlier spelling is read as the same genre and rewritten
            assert_eq!(translate_genre(earlier, lang), Some(store), "{earlier:?} in {lang:?}");
            assert_eq!(canonical_genre_key(earlier), canonical_genre_key(store), "{earlier:?}");
        }
        // What a tool synced in Italian carries is known, so a language switch needs no `appdetails`
        let synced = vec!["Accessori".to_string(), "Produzione di audio".to_string()];
        assert_eq!(
            translate_all_steam_genres(&synced, Lang::En),
            Some(vec!["Utilities".to_string(), "Audio Production".to_string()])
        );
    }

    #[test]
    fn wrong_language_games_are_due_immediately_and_foreign_genres_are_detected() {
        let now = 10 * METADATA_RETRY_INTERVAL_MS;
        let covers_dir = tempdir().unwrap();
        let cover = covers_dir.path().join("steam_1321440.png");
        fs::write(&cover, b"png").unwrap();

        let mut game = bare_steam_game("1321440", "Cassette Beasts");
        game.cover_path = Some(cover.to_string_lossy().to_string());
        game.short_description = Some("Russian description.".to_string());
        game.genres = vec!["Экшены".to_string(), "Инди".to_string()];
        game.metadata_lang = Some("ru".to_string());
        game.tags_lang = Some("ru".to_string());
        game.metadata_attempted_at = now - 5_000;

        // Even with a recent attempt and retry_now=false, wrong-language games are due right away
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, false));
        assert!(is_metadata_sync_due(&game, false, Lang::En, now, false));
        assert!(is_metadata_sync_due(&game, false, Lang::Es, now, false));
        assert!(!is_metadata_sync_due(&game, false, Lang::Ru, now, false));

        // Poisoned row: metadata_lang says "it" while genres are still Russian
        game.metadata_lang = Some("it".to_string());
        game.tags_lang = Some("it".to_string());
        assert!(has_foreign_steam_genre(&game.genres, Lang::It));
        assert!(needs_translation(&game, Lang::It));
        assert!(is_metadata_sync_due(&game, false, Lang::It, now, false));

        // Shared Latin spellings do not trigger false foreign-genre detection
        assert!(!has_foreign_steam_genre(&["Indie".into(), "Casual".into()], Lang::En));
        assert!(!has_foreign_steam_genre(&["Indie".into(), "Casual".into()], Lang::Es));
        assert!(!has_foreign_steam_genre(&["Free to Play".into()], Lang::En));
        assert!(!has_foreign_steam_genre(&["Free To Play".into()], Lang::It));
        assert!(has_foreign_steam_genre(&["Бесплатные".into()], Lang::It));
        assert!(has_foreign_steam_genre(&["Indie".into()], Lang::Ru));
    }

    #[test]
    fn non_steam_games_reuse_cached_steam_store_appid_and_delisted_games_translate_known_genres() {
        let (base_url, recorded) = spawn_mock_api_server();
        let covers_dir = tempdir().unwrap();
        let cover = covers_dir.path().join("steam_777777.png");
        fs::write(&cover, b"png").unwrap();

        // Non-Steam game already matched to 2344520: language switch must NOT re-call SearchApps
        let mut diablo = DetectedGame::new_detected(
            "battlenet:diablo4".to_string(),
            "Diablo IV".to_string(),
            "Diablo IV".to_string(),
            GamePlatform::BattleNet,
            Some("Diablo IV".to_string()),
            r"C:\Games\Diablo IV".to_string(),
            None,
            None,
        );
        diablo.cover_path = Some(cover.to_string_lossy().to_string());
        diablo.steam_store_appid = Some("2344520".to_string());
        diablo.short_description = Some("Russian desc.".to_string());
        diablo.genres = vec!["Экшены".to_string(), "Ролевые игры".to_string()];
        diablo.metadata_lang = Some("ru".to_string());
        diablo.tags_lang = Some("ru".to_string());

        let italian = MetadataClient::with_base_urls(&base_url, &base_url, &base_url)
            .with_language(Lang::It);
        italian.enrich_game_automatically(&mut diablo, None, covers_dir.path());
        assert_eq!(diablo.genres, vec!["Azione", "GDR"]);
        assert_eq!(diablo.metadata_lang.as_deref(), Some("it"));
        assert_eq!(diablo.tags_lang.as_deref(), Some("it"));
        let paths = recorded.lock().unwrap().clone();
        assert!(
            !paths.iter().any(|p| p.starts_with("/actions/SearchApps/")),
            "must reuse cached steam_store_appid without repeating SearchApps: {paths:?}"
        );

        // Delisted Steam game (777777 -> success:false) with cached Russian genres:
        // translating to Italian normalizes its genres instead of leaving Russian behind
        let mut delisted = bare_steam_game("777777", "Delisted Gem");
        delisted.cover_path = Some(cover.to_string_lossy().to_string());
        delisted.genres = vec!["Экшены".to_string(), "Приключенческие игры".to_string()];
        delisted.metadata_lang = Some("ru".to_string());
        delisted.tags_lang = Some("it".to_string());
        italian.enrich_game_automatically(&mut delisted, None, covers_dir.path());
        assert_eq!(delisted.genres, vec!["Azione", "Avventura"]);
        assert_eq!(delisted.metadata_lang.as_deref(), Some("it"));
    }

    #[test]
    fn genre_dictionary_has_no_collisions_and_round_trips_every_entry() {
        // Track every lowercased entry across all tables to guarantee zero collisions across rows
        let mut owner: HashMap<String, String> = HashMap::new();
        let mut claim = |term: &str, canonical_en: &str| {
            let key = term.trim().to_lowercase();
            assert!(!key.is_empty(), "empty term under {canonical_en}");
            if let Some(existing) = owner.get(&key) {
                assert_eq!(
                    existing, canonical_en,
                    "collision on {term:?}: claimed by both {existing:?} and {canonical_en:?}"
                );
            } else {
                owner.insert(key, canonical_en.to_string());
            }
        };

        // 1. Official Steam genres
        for &raw in &STEAM_FREE_TO_PLAY_GENRE {
            claim(raw, STEAM_FREE_TO_PLAY_GENRE[1]);
        }
        for &alias in STEAM_FREE_TO_PLAY_ALIASES {
            claim(alias, STEAM_FREE_TO_PLAY_GENRE[1]);
        }
        for (_, names) in STEAM_GENRE_TAGS {
            for &raw in names {
                claim(raw, names[1]);
            }
        }
        for names in STEAM_EXTRA_STORE_GENRES {
            for &raw in names {
                claim(raw, names[1]);
            }
        }
        // 2. Steam genre user aliases
        for &(canonical_en, aliases) in STEAM_GENRE_USER_ALIASES {
            assert!(
                translate_steam_genre(canonical_en, Lang::En) == Some(canonical_en),
                "STEAM_GENRE_USER_ALIASES target {canonical_en:?} must be an official Steam English genre"
            );
            for &alias in aliases {
                claim(alias, canonical_en);
                for &to in &Lang::ALL {
                    assert_eq!(
                        translate_genre(alias, to),
                        translate_steam_genre(canonical_en, to),
                        "alias {alias:?} -> {to:?}"
                    );
                }
                assert_eq!(
                    canonical_genre_key(alias),
                    canonical_en.to_lowercase(),
                    "canonical key for alias {alias:?}"
                );
            }
        }
        // 3. Common user genres + aliases
        let mut seen_common_en: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (names, aliases) in COMMON_USER_GENRES {
            assert!(
                seen_common_en.insert(names[1].to_lowercase()),
                "duplicate English entry in COMMON_USER_GENRES: {:?}",
                names[1]
            );
            for &from in &Lang::ALL {
                let raw = in_language(names, from);
                claim(raw, names[1]);
                for &to in &Lang::ALL {
                    assert_eq!(
                        translate_genre(raw, to),
                        Some(in_language(names, to)),
                        "{raw:?} ({from:?}) -> {to:?}"
                    );
                }
                assert_eq!(canonical_genre_key(raw), names[1].to_lowercase());
            }
            for &alias in *aliases {
                claim(alias, names[1]);
                for &to in &Lang::ALL {
                    assert_eq!(
                        translate_genre(alias, to),
                        Some(in_language(names, to)),
                        "alias {alias:?} -> {to:?}"
                    );
                }
                assert_eq!(canonical_genre_key(alias), names[1].to_lowercase());
            }
        }
    }

    #[test]
    fn translate_known_genres_and_dedup_collapse_cross_language_duplicates() {
        let mixed: Vec<String> = [
            "Azione",
            "Action",
            "Экшен",
            "Multigiocatore di massa",
            "Massively Multiplayer",
            "Sparatutto",
            "Pixel Art",
            "Da rigiocare",
            "da rigiocare",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();

        let (en, changed) = translate_known_genres(&mixed, Lang::En);
        assert!(changed);
        assert_eq!(
            en,
            ["Action", "Massively Multiplayer", "Shooter", "Pixel Art", "Da rigiocare"]
        );

        let (ru, _) = translate_known_genres(&en, Lang::Ru);
        assert_eq!(
            ru,
            [
                "Экшены",
                "Многопользовательские игры",
                "Шутер",
                "Пиксельная графика",
                "Da rigiocare",
            ]
        );

        let (es, _) = translate_known_genres(&ru, Lang::Es);
        assert_eq!(
            es,
            ["Acción", "Multijugador masivo", "Disparos", "Pixel Art", "Da rigiocare"]
        );

        let (it, _) = translate_known_genres(&es, Lang::It);
        assert_eq!(
            it,
            ["Azione", "Multigiocatore di massa", "Sparatutto", "Pixel Art", "Da rigiocare"]
        );

        let store = vec!["Massively Multiplayer".to_string(), "Action".to_string()];
        let custom = vec![
            "Multigiocatore di massa".to_string(),
            "Экшены".to_string(),
            "Sparatutto".to_string(),
            "Shooter".to_string(),
            "Preferiti miei".to_string(),
        ];
        assert_eq!(
            dedup_custom_genres_against(&custom, &store),
            ["Sparatutto", "Preferiti miei"]
        );
    }
}
