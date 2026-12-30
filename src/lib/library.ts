import type { MessageKey } from "../i18n";
import type {
  CustomCollection,
  DetectedGame,
  GameSource,
  GameStatus,
  LibrarySort,
} from "../types/game";
import { PLATFORM_ORDER, sourceOf } from "./platforms.ts";

/**
 * Which slice of the library is shown. Hidden games appear in `hidden` only; every other
 * collection, count and filter ignores them. Games that are not on disk are part of the
 * library like the others, unless the user asked to see installed games only; `notInstalled`
 * lists them either way.
 */
export type LibraryCollection = "all" | "favorites" | "recent" | "notInstalled" | "hidden";

/**
 * The games lists and counts are drawn from, hidden ones always left out: everything, what
 * is on disk ("installed only" is switched on), or what is not (the `notInstalled` collection).
 */
export type LibraryScope = "all" | "installed" | "absent";

export function libraryScope(
  collection: LibraryCollection,
  installedOnly: boolean
): LibraryScope {
  if (collection === "notInstalled") return "absent";
  return installedOnly ? "installed" : "all";
}

export function isInScope(game: DetectedGame, scope: LibraryScope): boolean {
  if (game.isHidden) return false;
  return scope === "all" || (scope === "installed") === game.isInstalled;
}

/** Quick filters combined with AND; `"all"` / `null` means "no constraint". */
export interface LibraryFilters {
  collection: LibraryCollection;
  platform: GameSource | null;
  /** Normalized genre key, see {@link genreKey}. */
  genre: string | null;
  /** Normalized key of a Steam community tag. */
  tag: string | null;
  status: GameStatus | null;
}

export const EMPTY_FILTERS: LibraryFilters = {
  collection: "all",
  platform: null,
  genre: null,
  tag: null,
  status: null,
};

/** The statuses in the order they are listed everywhere. */
export const GAME_STATUSES: readonly GameStatus[] = [
  "backlog",
  "playing",
  "finished",
  "abandoned",
];

/** "Recently played" means within this many days. */
const RECENT_WINDOW_MS = 30 * 24 * 60 * 60 * 1000;

/**
 * Played in the last 30 days. Steam's own records count, so games played years ago must not
 * crowd the list the way "ever launched" would.
 */
export function isRecentlyPlayed(game: DetectedGame, now = Date.now()): boolean {
  return game.lastPlayedAt !== null && now - game.lastPlayedAt <= RECENT_WINDOW_MS;
}

export interface GenreSummary {
  key: string;
  label: string;
  count: number;
}

export interface LibraryCounts {
  /** Games shown in the library: not hidden and, with "installed only", on disk. */
  visible: number;
  favorites: number;
  recent: number;
  /** In the library but not on disk (hidden ones excluded), whatever "installed only" says. */
  notInstalled: number;
  hidden: number;
  /** Platforms and statuses of the games in the scope being browsed. */
  /** By store, and by plugin library (`plugin:<id>`) for the plugins that have games. */
  byPlatform: Record<string, number>;
  byStatus: Record<GameStatus, number>;
}

export function hasActiveFilters(filters: LibraryFilters): boolean {
  return (
    filters.collection !== "all" ||
    filters.platform !== null ||
    filters.genre !== null ||
    filters.tag !== null ||
    filters.status !== null
  );
}

export function activeFilterCount(filters: LibraryFilters): number {
  return (
    Number(filters.collection !== "all") +
    Number(filters.platform !== null) +
    Number(filters.genre !== null) +
    Number(filters.tag !== null) +
    Number(filters.status !== null)
  );
}

/** Case- and whitespace-insensitive identity of a genre tag ("GDR" === " gdr "). */
export function genreKey(genre: string): string {
  return genre.trim().toLocaleLowerCase("it");
}

/**
 * Whether `game` actually appears among the tiles of `kind`: it has at least one genre, or at
 * least one tag among `listedKeys` (tags that merely repeat a genre are not tiles).
 */
export function hasCategory(
  game: DetectedGame,
  kind: "genres" | "tags",
  listedKeys?: ReadonlySet<string>
): boolean {
  const values = kind === "genres" ? game.genres : game.tags;
  return values.some((raw) => {
    const key = genreKey(raw);
    return key !== "" && (listedKeys === undefined || listedKeys.has(key));
  });
}

/**
 * Genres found in the metadata of the games in `scope`, most common first. A genre typed
 * with different casing on different games is counted once, under its first spelling (or the
 * spelling `knownLabels` already gave it in the library).
 */
export function summarizeGenres(
  games: DetectedGame[],
  scope: LibraryScope,
  knownLabels?: ReadonlyMap<string, string>,
  locale = "it"
): GenreSummary[] {
  const byKey = new Map<string, GenreSummary>();
  for (const game of games) {
    if (!isInScope(game, scope)) continue;
    const seenInGame = new Set<string>();
    for (const raw of game.genres) {
      const key = genreKey(raw);
      if (!key || seenInGame.has(key)) continue;
      seenInGame.add(key);
      const entry = byKey.get(key);
      if (entry) {
        entry.count += 1;
      } else {
        byKey.set(key, { key, label: knownLabels?.get(key) ?? raw.trim(), count: 1 });
      }
    }
  }
  return [...byKey.values()].sort(
    (a, b) => b.count - a.count || a.label.localeCompare(b.label, locale)
  );
}

/**
 * Steam community tags found on the games in `scope`, most common first. Tags that merely
 * repeat a genre already listed ("GDR", "Indie") are left to the genre list.
 */
export function summarizeTags(
  games: DetectedGame[],
  genres: GenreSummary[],
  scope: LibraryScope,
  locale = "it"
): GenreSummary[] {
  const genreKeys = new Set(genres.map((genre) => genre.key));
  const byKey = new Map<string, GenreSummary>();
  for (const game of games) {
    if (!isInScope(game, scope)) continue;
    const seenInGame = new Set<string>();
    for (const raw of game.tags) {
      const key = genreKey(raw);
      if (!key || genreKeys.has(key) || seenInGame.has(key)) continue;
      seenInGame.add(key);
      const entry = byKey.get(key);
      if (entry) {
        entry.count += 1;
      } else {
        byKey.set(key, { key, label: raw.trim(), count: 1 });
      }
    }
  }
  return [...byKey.values()].sort(
    (a, b) => b.count - a.count || a.label.localeCompare(b.label, locale)
  );
}

/**
 * The genres or tags of `summary` counted again on `games` alone (one platform's, already in
 * the scope being browsed). Keys and labels stay those of the whole list, so that a tile opens
 * the same filter as the side panel and a tag that repeats a genre stays left out; what none
 * of `games` has is dropped. Most common first, as the whole list.
 */
export function recountCategories(
  summary: GenreSummary[],
  games: DetectedGame[],
  kind: "genres" | "tags",
  locale = "it"
): GenreSummary[] {
  const counts = new Map<string, number>();
  for (const game of games) {
    const seenInGame = new Set<string>();
    for (const raw of kind === "genres" ? game.genres : game.tags) {
      const key = genreKey(raw);
      if (!key || seenInGame.has(key)) continue;
      seenInGame.add(key);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  return summary
    .flatMap((category) => {
      const count = counts.get(category.key);
      return count === undefined ? [] : [{ ...category, count }];
    })
    .sort((a, b) => b.count - a.count || a.label.localeCompare(b.label, locale));
}

/**
 * `installedOnly` decides what the collections hold; `scope` what platforms and statuses are
 * counted on (it differs from the former while the `notInstalled` collection is open).
 */
export function countLibrary(
  games: DetectedGame[],
  installedOnly: boolean,
  scope: LibraryScope
): LibraryCounts {
  const byPlatform = Object.fromEntries(
    PLATFORM_ORDER.map((p) => [p, 0])
  ) as Record<string, number>;
  const counts: LibraryCounts = {
    visible: 0,
    favorites: 0,
    recent: 0,
    notInstalled: 0,
    hidden: 0,
    byPlatform,
    byStatus: { backlog: 0, playing: 0, finished: 0, abandoned: 0 },
  };
  for (const game of games) {
    if (game.isHidden) {
      counts.hidden += 1;
      continue;
    }
    if (!game.isInstalled) counts.notInstalled += 1;
    if (isInScope(game, scope)) {
      if (game.status) counts.byStatus[game.status] += 1;
      const source = sourceOf(game);
      byPlatform[source] = (byPlatform[source] ?? 0) + 1;
    }
    if (installedOnly && !game.isInstalled) continue;
    counts.visible += 1;
    if (game.isFavorite) counts.favorites += 1;
    if (isRecentlyPlayed(game)) counts.recent += 1;
  }
  return counts;
}

export const LIBRARY_SORTS: readonly LibrarySort[] = [
  "title",
  "recent",
  "playtime",
  "launches",
  "achievements",
];

/** What each of the library's own collections is called. */
export const COLLECTION_KEYS: Record<LibraryCollection, MessageKey> = {
  all: "collection.all",
  favorites: "collection.favorites",
  recent: "collection.recent",
  notInstalled: "collection.notInstalled",
  hidden: "collection.hidden",
};

/** What each order is called. */
export const SORT_LABEL_KEYS: Record<LibrarySort, MessageKey> = {
  title: "sort.title",
  recent: "sort.recent",
  playtime: "sort.playtime",
  launches: "sort.launches",
  achievements: "sort.achievements",
};

/**
 * Cross-language canonical genre alias groups so saved Smart Collections keep matching games
 * even after switching the launcher's UI language (`it` ↔ `en` ↔ `es` ↔ `ru`).
 */
const GENRE_ALIAS_GROUPS: readonly (readonly string[])[] = [
  // Official Steam store genres & community aliases
  ["azione", "action", "acción", "accion", "экшен", "экшены", "экшн"],
  ["avventura", "adventure", "aventura", "приключения", "приключение", "приключенческие игры"],
  [
    "gdr",
    "rpg",
    "giochi di ruolo",
    "gioco di ruolo",
    "role-playing",
    "role playing",
    "roleplaying",
    "rol",
    "juego de rol",
    "juegos de rol",
    "ролевые игры",
    "ролевая игра",
    "ролевая",
    "рпг",
  ],
  ["strategia", "strategy", "strategico", "strategici", "estrategia", "стратегии", "стратегия"],
  [
    "simulazione",
    "simulation",
    "simulatore",
    "simulador",
    "simulación",
    "simulacion",
    "simuladores",
    "симуляторы",
    "симулятор",
  ],
  ["passatempo", "casual", "казуальные игры", "казуальная игра", "казуальная"],
  ["indie", "indipendente", "independiente", "инди"],
  ["corse", "racing", "automobilismo", "carreras", "гонки", "гонка"],
  [
    "sport",
    "sports",
    "sportivo",
    "sportivi",
    "deporte",
    "deportes",
    "спорт",
    "спортивная игра",
    "спортивные игры",
    "спортивные",
  ],
  [
    "multigiocatore di massa",
    "massively multiplayer",
    "multigiocatore online di massa",
    "mmo",
    "multijugador masivo",
    "многопользовательские игры",
    "ммо",
  ],
  [
    "free-to-play",
    "free to play",
    "f2p",
    "gratuito",
    "gratis",
    "бесплатные",
    "бесплатно",
    "бесплатные игры",
  ],
  ["accesso anticipato", "early access", "acceso anticipado", "ранний доступ"],
  ["utilità", "utilita", "utilities", "utilidades", "утилиты", "accessori"],
  [
    "animazione e modellazione",
    "animation & modeling",
    "animación y modelado",
    "animacion y modelado",
    "анимация и моделирование",
    "animazione e modellistica",
  ],
  [
    "design e illustrazione",
    "design & illustration",
    "diseño e ilustración",
    "diseno e ilustracion",
    "дизайн и иллюстрация",
  ],
  ["produzione audio", "audio production", "producción de audio", "produccion de audio", "работа со звуком", "produzione di audio"],
  ["produzione video", "video production", "producción de vídeo", "produccion de video", "обработка видео", "produzione di video", "создание видео"],
  ["fotoritocco", "photo editing", "edición fotográfica", "edicion fotografica", "обработка фото"],
  ["sviluppo di giochi", "game development", "desarrollo de videojuegos", "разработка игр", "sviluppo di videogiochi", "desarrollo de juegos"],
  [
    "istruzione",
    "education",
    "educativo",
    "educational",
    "educación",
    "educacion",
    "образование",
    "образовательная",
    "educativi",
  ],
  [
    "formazione software",
    "software training",
    "formación con software",
    "обучение",
    "software di formazione",
    "formación en software",
    "обучение работе с по",
  ],
  ["pubblicazione web", "web publishing", "publicación web", "publicacion web", "веб-разработка", "pubblicazione su web"],
  ["contabilità", "accounting", "contabilidad", "бухгалтерия"],
  ["violenti", "violent", "violentos", "насилие"],
  ["gore", "мясо"],
  ["nudità", "nudita", "nudity", "desnudos", "нагота"],
  ["contenuti sessuali", "sexual content", "contenido sexual", "сексуальный контент"],
  // Common sub-genres & tags (kanso-core metadata.rs COMMON_USER_GENRES)
  ["sparatutto", "shooter", "disparos", "juego de disparos", "juegos de disparos", "шутер", "шутеры"],
  [
    "sparatutto in prima persona",
    "fps",
    "first-person shooter",
    "first person shooter",
    "disparos en primera persona",
    "шутер от первого лица",
  ],
  [
    "sparatutto in terza persona",
    "tps",
    "third-person shooter",
    "third person shooter",
    "disparos en tercera persona",
    "шутер от третьего лица",
  ],
  ["sparatutto tattico", "tactical shooter", "disparos táctico", "disparos tactico", "тактический шутер"],
  ["sparatutto arena", "arena shooter", "disparos en arena", "арена-шутер"],
  ["sparatutto a scorrimento", "shoot 'em up", "shoot em up", "shmup"],
  ["looter shooter", "лутер-шутер"],
  ["extraction shooter", "экстракшн-шутер"],
  ["boomer shooter", "бумер-шутер"],
  ["hero shooter", "геройский шутер"],
  ["bullet hell", "danmaku", "пулевой ад"],
  ["picchiaduro", "picchiaduro a incontri", "fighting", "lucha", "lotta", "файтинг", "файтинги"],
  ["picchiaduro a scorrimento", "beat 'em up", "beat em up", "brawler"],
  ["hack and slash", "hack & slash", "slasher", "слэшер", "хак-энд-слэш"],
  ["battle royale", "королевская битва", "батл-рояль"],
  [
    "azione e avventura",
    "azione-avventura",
    "action-adventure",
    "action adventure",
    "acción y aventura",
    "accion y aventura",
    "приключенческий экшен",
  ],
  ["piattaforme", "platform", "platformer", "plataformas", "платформер", "платформеры"],
  ["metroidvania", "метроидвания"],
  ["stealth", "furtivo", "furtività", "furtivita", "infiltrazione", "sigilo", "стелс"],
  ["mondo aperto", "open world", "open-world", "mundo abierto", "открытый мир"],
  ["sandbox", "песочница"],
  ["sopravvivenza", "survival", "supervivencia", "выживание"],
  ["esplorazione", "exploration", "exploración", "exploracion", "исследование"],
  ["parkour", "паркур"],
  [
    "gdr d'azione",
    "arpg",
    "action rpg",
    "action-rpg",
    "gdr azione",
    "gioco di ruolo d'azione",
    "giochi di ruolo d'azione",
    "rol de acción",
    "rol de accion",
    "ролевой экшен",
    "экшен-rpg",
  ],
  ["jrpg", "gdr giapponese", "rol japonés", "rol japones", "японская ролевая игра"],
  ["mmorpg", "мморпг"],
  ["gdr tattico", "tactical rpg", "trpg", "srpg", "rol táctico", "rol tactico", "тактическая ролевая игра"],
  ["gdr a turni", "turn-based rpg", "turn based rpg", "rol por turnos", "пошаговая ролевая игра"],
  ["crpg", "gdr classico", "classic rpg", "rol clásico", "rol clasico", "классическая ролевая игра"],
  ["roguelike", "rogue-like", "рогалик", "роуглайк"],
  ["roguelite", "rogue-lite", "упрощённый рогалик", "упрощенный рогалик", "роуглайт"],
  ["azione roguelike", "action roguelike", "roguelike d'azione", "roguelike de acción", "roguelike de accion", "экшен-рогалик"],
  ["souls-like", "soulslike", "stile souls", "tipo dark souls", "похожа на dark souls", "соулслайк"],
  ["dungeon crawler", "exploración de mazmorras", "exploracion de mazmorras", "подземелья"],
  [
    "strategia in tempo reale",
    "rts",
    "real-time strategy",
    "real time strategy",
    "estrategia en tiempo real",
    "стратегия в реальном времени",
    "ртс",
  ],
  ["strategia a turni", "turn-based strategy", "turn based strategy", "tbs", "estrategia por turnos", "пошаговая стратегия"],
  ["tattico", "tattica", "tactical", "tactics", "táctico", "tactico", "тактика", "тактическая игра"],
  ["a turni", "turn-based", "turn based", "por turnos", "пошаговая"],
  ["combattimento a turni", "turn-based combat", "turn based combat", "combate por turnos", "пошаговые сражения"],
  ["tower defense", "difesa della torre", "defensa de torres", "башенная защита", "защита башен"],
  ["moba", "моба"],
  ["auto battler", "auto-battler", "autobattler", "combate automático", "combate automatico", "автобаттлер"],
  ["grande strategia", "grand strategy", "gran estrategia", "глобальная стратегия"],
  ["gestionale", "gestione", "management", "gestión", "gestion", "менеджмент", "управление"],
  [
    "costruzione di città",
    "costruzione di citta",
    "city builder",
    "city-builder",
    "construcción de ciudades",
    "construccion de ciudades",
    "градостроение",
    "градостроительный симулятор",
  ],
  ["costruzione", "building", "construcción", "construccion", "строительство"],
  ["creazione", "crafting", "fabricación", "fabricacion", "крафтинг", "крафт"],
  ["automazione", "automation", "automatización", "automatizacion", "автоматизация"],
  ["simulatore di colonie", "colony sim", "colonia", "gestione colonie", "simulador de colonias", "симулятор колонии"],
  ["agricoltura", "farming sim", "farming", "simulatore agricolo", "simulador agrícola", "simulador agricola", "симулятор фермы", "фермерство"],
  ["simulatore di vita", "simulazione di vita", "life sim", "simulador de vida", "симулятор жизни"],
  ["simulatore immersivo", "immersive sim", "simulador inmersivo", "иммерсивный симулятор"],
  ["volo", "flight", "simulatore di volo", "flight sim", "flight simulator", "vuelo", "полёты", "полеты", "авиасимулятор"],
  ["guida", "driving", "simulatore di guida", "conducción", "conduccion", "вождение"],
  ["rompicapo", "puzzle", "puzzle game", "puzle", "puzles", "enigmi", "головоломка", "головоломки"],
  ["rompicapo platform", "puzzle platformer", "puzzle-platformer", "puzles y plataformas", "головоломка-платформер"],
  ["gioco di carte", "card game", "carte", "cards", "juego de cartas", "cartas", "карточная игра", "карточные игры", "карты"],
  [
    "costruzione di mazzi",
    "deckbuilding",
    "deckbuilder",
    "deck-building",
    "construcción de mazos",
    "construccion de mazos",
    "построение колоды",
    "колодострой",
  ],
  ["gioco da tavolo", "board game", "da tavolo", "tabletop", "juego de mesa", "juegos de mesa", "настольная игра", "настольные игры", "настолка"],
  ["scacchi", "chess", "ajedrez", "шахматы"],
  ["giochi di società", "giochi di societa", "party game", "party", "juegos de fiesta", "juego de fiesta", "для вечеринок"],
  ["quiz", "trivia", "trivial", "preguntas y respuestas", "викторина", "викторины"],
  ["oggetti nascosti", "hidden object", "objetos ocultos", "поиск предметов"],
  ["match 3", "match-3", "combina 3", "три в ряд"],
  ["escape room", "stanza della fuga", "побег из комнаты"],
  ["horror", "orrore", "terror", "хоррор", "ужасы"],
  ["survival horror", "horror di sopravvivenza", "terror y supervivencia", "хоррор на выживание"],
  ["horror psicologico", "psychological horror", "terror psicológico", "terror psicologico", "психологический хоррор"],
  ["romanzo visivo", "visual novel", "visual-novel", "novela visual", "визуальная новелла", "визуальные новеллы"],
  ["punta e clicca", "point & click", "point and click", "punta e clic", "apuntar y clicar"],
  ["avventura grafica", "graphic adventure", "aventura gráfica", "aventura grafica", "графическое приключение"],
  ["avventura testuale", "text-based", "text adventure", "basado en texto", "aventura de texto", "текстовая", "текстовый квест"],
  [
    "narrativo",
    "story rich",
    "narrativa",
    "storia profonda",
    "trama ricca",
    "narrative",
    "buena trama",
    "глубокий сюжет",
    "сюжетный",
    "сюжетная",
    "сюжетные",
  ],
  ["fiction interattiva", "interactive fiction", "ficción interactiva", "ficcion interactiva", "интерактивная литература"],
  ["simulatore di camminata", "walking simulator", "simulador de caminatas", "симулятор ходьбы"],
  ["simulatore di appuntamenti", "dating sim", "simulador de citas", "симулятор свиданий"],
  ["mistero", "mystery", "misterio", "тайна"],
  ["investigativo", "detective", "detectives", "investigazione", "giallo", "детектив"],
  ["thriller", "suspense", "триллер"],
  ["scelte importanti", "choices matter", "las elecciones importan", "выбор имеет значение"],
  ["finali multipli", "multiple endings", "finales múltiples", "finales multiples", "несколько концовок"],
  [
    "pixel art",
    "pixel graphics",
    "grafica pixel",
    "gráficos pixelados",
    "graficos pixelados",
    "пиксельная графика",
    "пиксель-арт",
    "пиксельная",
  ],
  ["retro", "retrò", "ретро"],
  ["arcade", "аркада", "аркады", "аркадная"],
  ["anime", "аниме"],
  ["isometrico", "isometric", "isométrico", "isometrica", "изометрия", "изометрическая"],
  ["prima persona", "first-person", "first person", "primera persona", "от первого лица"],
  ["terza persona", "third person", "third-person", "tercera persona", "от третьего лица"],
  ["visuale dall'alto", "top-down", "top down", "vista cenital", "вид сверху"],
  ["scorrimento laterale", "side scroller", "side-scroller", "desplazamiento lateral", "сайд-скроллер"],
  ["realtà virtuale", "realta virtuale", "vr", "rv", "virtual reality", "realidad virtual", "виртуальная реальность"],
  ["fisica", "physics", "física", "физика"],
  [
    "fantascienza",
    "sci-fi",
    "sci fi",
    "science fiction",
    "ciencia ficción",
    "ciencia ficcion",
    "научная фантастика",
    "фантастика",
    "сай-фай",
  ],
  ["fantasy", "fantasía", "fantasia", "фэнтези"],
  ["dark fantasy", "fantasía oscura", "fantasy oscuro", "fantasia oscura", "тёмное фэнтези", "темное фэнтези"],
  ["cyberpunk", "ciberpunk", "киберпанк"],
  ["steampunk", "стимпанк"],
  [
    "post-apocalittico",
    "post apocalittico",
    "postapocalittico",
    "post-apocalyptic",
    "post apocalyptic",
    "posapocalíptico",
    "posapocaliptico",
    "postapocalíptico",
    "postapocaliptico",
    "постапокалипсис",
  ],
  ["zombie", "zombies", "zombis", "zombi", "зомби"],
  ["medievale", "medieval", "средневековье"],
  ["spazio", "space", "espacio", "spaziale", "espacial", "космос", "космическая"],
  ["guerra", "war", "война"],
  ["militare", "military", "militar", "военная", "военные действия"],
  ["storico", "historical", "histórico", "storica", "historico", "историческая", "исторический"],
  ["western", "oeste", "far west", "вестерн", "дикий запад"],
  ["pirati", "pirates", "piratas", "пираты"],
  ["mitologia", "mythology", "mitología", "мифология"],
  ["supereroi", "superhero", "superhéroes", "superheroes", "супергерои"],
  ["mecha", "mechs", "mechas", "mech", "мехи"],
  ["dinosauri", "dinosaurs", "dinosaurios", "динозавры"],
  ["vampiri", "vampire", "vampires", "vampiros", "вампиры"],
  ["ninja", "ninjas", "ниндзя"],
  ["samurai", "samuráis", "samurais", "самураи"],
  ["gotico", "gothic", "gótico", "gotica", "готика"],
  ["noir", "нуар"],
  ["commedia", "comedy", "comedia", "comico", "humor", "комедия", "юмор"],
  ["musicale", "music", "música", "musica", "музыка", "музыкальная"],
  ["ritmo", "rhythm", "ritmico", "rhythm game", "ритм-игра", "ритм"],
  ["rilassante", "relaxing", "relajante", "расслабляющая"],
  ["accogliente", "cozy", "acogedor", "уютная"],
  ["per famiglie", "family friendly", "para toda la familia", "famiglia", "family", "familia", "для всей семьи", "семейная"],
  ["clicker", "кликер"],
  ["incrementale", "incremental", "инкрементальная"],
  ["gacha", "гача"],
  ["pesca", "fishing", "рыбалка"],
  ["caccia", "hunting", "caza", "охота"],
  ["cucina", "cooking", "cocina", "кулинария", "готовка"],
  ["calcio", "football", "fútbol", "futbol", "soccer", "футбол"],
  ["basket", "basketball", "baloncesto", "pallacanestro", "баскетбол"],
  ["tennis", "tenis", "теннис"],
  ["golf", "гольф"],
  ["collezionismo", "collectathon", "coleccionismo", "коллекционирование"],
  ["cattura mostri", "creature collector", "coleccionista de criaturas", "monster taming", "monster catching", "коллекционирование существ"],
  ["classico", "classic", "clásico", "clasico", "classici", "классика", "классическая"],
  ["difficile", "difficult", "difícil", "dificil", "сложная"],
  ["hardcore", "хардкор"],
  ["atmosferico", "atmospheric", "atmosférico", "atmosferica", "атмосферная", "атмосферный"],
  ["realistico", "realistic", "realista", "realistica", "реализм", "реалистичная"],
  ["minimalista", "minimalist", "минимализм"],
  ["astratto", "abstract", "abstracto", "абстрактная"],
  ["surreale", "surreal", "surrealista", "сюрреализм"],
  [
    "giocatore singolo",
    "singleplayer",
    "single-player",
    "single player",
    "un jugador",
    "для одного игрока",
    "одиночная",
    "одиночная игра",
  ],
  [
    "multigiocatore",
    "multiplayer",
    "multi-player",
    "multi player",
    "multijugador",
    "мультиплеер",
    "для нескольких игроков",
    "сетевая игра",
  ],
  ["cooperativo", "co-op", "coop", "кооператив", "кооперативная", "кооперативная игра"],
  ["cooperativo locale", "local co-op", "local coop", "co-op locale", "coop locale", "локальный кооператив"],
  [
    "cooperativo online",
    "online co-op",
    "online coop",
    "co-op online",
    "coop online",
    "cooperativo en línea",
    "cooperativo en linea",
    "сетевой кооператив",
  ],
  ["schermo condiviso", "split screen", "split-screen", "pantalla dividida", "разделённый экран", "разделенный экран"],
  ["competitivo", "competitive", "соревновательная", "соревновательный"],
  ["esports", "киберспорт"],
  ["pvp", "jcj", "player vs player", "игрок против игрока"],
  ["pve", "jce", "игрок против ии"],
  ["multipiattaforma", "cross-platform", "cross platform", "crossplay", "cross-play", "multiplataforma", "кроссплатформенная игра"],
];

const GENRE_CANONICAL_MAP: ReadonlyMap<string, string> = (() => {
  const map = new Map<string, string>();
  for (const group of GENRE_ALIAS_GROUPS) {
    const canonical = group[0];
    for (const alias of group) {
      map.set(alias, canonical);
    }
  }
  return map;
})();

export function canonicalGenreKey(raw: string): string {
  const key = genreKey(raw);
  return GENRE_CANONICAL_MAP.get(key) ?? key;
}

/**
 * The games the current view shows. `installedOnly` is the user's global switch: it leaves
 * out what is not on disk everywhere except in the collection made of exactly those games
 * (and among the hidden ones, a pool of its own).
 */
export function applyLibraryFilters(
  games: DetectedGame[],
  filters: LibraryFilters,
  searchQuery: string,
  installedOnly: boolean,
  sort: LibrarySort = "title",
  locale = "it"
): DetectedGame[] {
  const q = searchQuery.trim().toLowerCase();
  const wantHidden = filters.collection === "hidden";
  const scope = libraryScope(filters.collection, installedOnly);
  const wantGenreCanon = filters.genre ? canonicalGenreKey(filters.genre) : null;

  const matching = games.filter((g) => {
    if (g.isHidden !== wantHidden) return false;
    if (!wantHidden && !isInScope(g, scope)) return false;
    if (filters.collection === "favorites" && !g.isFavorite) return false;
    if (filters.collection === "recent" && !isRecentlyPlayed(g)) return false;
    if (filters.platform && sourceOf(g) !== filters.platform) return false;
    if (filters.status && g.status !== filters.status) return false;
    if (
      wantGenreCanon &&
      !g.genres.some(
        (genre) => genreKey(genre) === filters.genre || canonicalGenreKey(genre) === wantGenreCanon
      )
    ) {
      return false;
    }
    if (filters.tag && !g.tags.some((tag) => genreKey(tag) === filters.tag)) {
      return false;
    }
    if (!q) return true;
    return (
      g.title.toLowerCase().includes(q) ||
      g.cleanTitle.toLowerCase().includes(q) ||
      g.genres.some((genre) => genre.toLowerCase().includes(q)) ||
      g.tags.some((tag) => tag.toLowerCase().includes(q)) ||
      (g.notes !== null && g.notes.toLowerCase().includes(q))
    );
  });

  // In the "recent" slice, default to recent order unless the user chose another explicit sort
  const effectiveSort: LibrarySort =
    filters.collection === "recent" && sort === "title" ? "recent" : sort;
  return sortGames(matching, effectiveSort, locale);
}

export function sortGames(
  games: DetectedGame[],
  sort: LibrarySort,
  locale = "it"
): DetectedGame[] {
  const byTitle = (a: DetectedGame, b: DetectedGame) =>
    a.title.toLowerCase().localeCompare(b.title.toLowerCase(), locale) ||
    a.id.localeCompare(b.id);

  const copy = [...games];
  switch (sort) {
    case "recent":
      return copy.sort((a, b) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0) || byTitle(a, b));
    case "playtime":
      return copy.sort(
        (a, b) => (b.playtimeMinutes ?? -1) - (a.playtimeMinutes ?? -1) || byTitle(a, b)
      );
    case "launches":
      return copy.sort(
        (a, b) =>
          b.playCount - a.playCount ||
          (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0) ||
          byTitle(a, b)
      );
    case "achievements":
      return copy.sort((a, b) => {
        const aUnl = a.achievementsUnlocked ?? -1;
        const bUnl = b.achievementsUnlocked ?? -1;
        if (bUnl !== aUnl) return bUnl - aUnl;
        const aRatio = (a.achievementsTotal ?? 0) > 0 ? (a.achievementsUnlocked ?? 0) / a.achievementsTotal! : -1;
        const bRatio = (b.achievementsTotal ?? 0) > 0 ? (b.achievementsUnlocked ?? 0) / b.achievementsTotal! : -1;
        if (bRatio !== aRatio) return bRatio - aRatio;
        return byTitle(a, b);
      });
    case "title":
    default:
      return copy.sort(byTitle);
  }
}

export function sortGamesByTitle(games: DetectedGame[]): DetectedGame[] {
  return sortGames(games, "title");
}

/** Converts simple legacy `CustomCollection` fields into `LibraryFilters` for the filter bar. */
export function filtersFromCollection(col: CustomCollection): LibraryFilters {
  const validStatus = GAME_STATUSES.includes(col.status as GameStatus)
    ? (col.status as GameStatus)
    : null;
  return {
    collection: col.collection,
    platform: (col.platform as GameSource | null) ?? null,
    genre: col.genre ? genreKey(col.genre) : null,
    tag: col.tag ? genreKey(col.tag) : null,
    status: validStatus,
  };
}

/** Returns `true` when the smart collection uses any boolean rule beyond simple single-field presets. */
export function hasAdvancedCollectionRules(col: CustomCollection): boolean {
  return Boolean(
    col.matchMode === "any" ||
      col.status === "none" ||
      (col.platforms && col.platforms.length > 0) ||
      (col.excludePlatforms && col.excludePlatforms.length > 0) ||
      (col.genres && col.genres.length > 0) ||
      (col.tags && col.tags.length > 0) ||
      (col.excludeStatuses && col.excludeStatuses.length > 0) ||
      (col.minPlaytimeMinutes !== undefined && col.minPlaytimeMinutes !== null) ||
      (col.maxPlaytimeMinutes !== undefined && col.maxPlaytimeMinutes !== null) ||
      (col.neverPlayed !== undefined && col.neverPlayed !== null) ||
      (col.installed !== undefined && col.installed !== null)
  );
}

function matchesTextQuery(game: DetectedGame, q: string): boolean {
  if (!q) return true;
  return (
    game.title.toLowerCase().includes(q) ||
    game.cleanTitle.toLowerCase().includes(q) ||
    game.genres.some((genre) => genre.toLowerCase().includes(q)) ||
    game.customGenres.some((genre) => genre.toLowerCase().includes(q)) ||
    game.tags.some((tag) => tag.toLowerCase().includes(q)) ||
    (game.notes !== null && game.notes.toLowerCase().includes(q))
  );
}

function normalizePlatformToken(raw: string): string {
  const trimmed = raw.trim();
  const lower = trimmed.toLowerCase();
  if (lower === "battlenet" || lower === "battle.net") return "battle.net";
  return lower;
}

/** Evaluates whether a single game matches a saved Smart Collection (simple or boolean rules). */
export function matchesSmartCollectionGame(
  game: DetectedGame,
  col: CustomCollection,
  installedOnly: boolean,
  extraSearchQuery = ""
): boolean {
  const wantHidden = col.collection === "hidden";
  if (game.isHidden !== wantHidden) return false;
  if (col.collection === "favorites" && !game.isFavorite) return false;
  if (col.collection === "recent" && !isRecentlyPlayed(game)) return false;

  if (col.collection === "notInstalled") {
    if (game.isInstalled) return false;
  } else if (col.installed === true) {
    if (!game.isInstalled) return false;
  } else if (col.installed === false) {
    if (game.isInstalled) return false;
  } else if (!wantHidden && installedOnly && !game.isInstalled) {
    return false;
  }

  const extraQ = extraSearchQuery.trim().toLowerCase();
  if (extraQ && !matchesTextQuery(game, extraQ)) return false;

  const clauses: boolean[] = [];

  const includePlatforms = (
    col.platforms && col.platforms.length > 0
      ? col.platforms
      : col.platform
        ? [col.platform]
        : []
  ).map(normalizePlatformToken);
  if (includePlatforms.length > 0) {
    const gameSource = sourceOf(game).toLowerCase();
    clauses.push(includePlatforms.includes(gameSource));
  }

  if (col.excludePlatforms && col.excludePlatforms.length > 0) {
    const excluded = col.excludePlatforms.map(normalizePlatformToken);
    clauses.push(!excluded.includes(sourceOf(game).toLowerCase()));
  }

  const includeGenres =
    col.genres && col.genres.length > 0 ? col.genres : col.genre ? [col.genre] : [];
  if (includeGenres.length > 0) {
    const gameGenres = [...game.genres, ...(game.customGenres ?? [])];
    const genreMatches = (raw: string) => {
      const k = genreKey(raw);
      const canon = canonicalGenreKey(raw);
      return gameGenres.some(
        (gg) => genreKey(gg) === k || canonicalGenreKey(gg) === canon
      );
    };
    clauses.push(
      col.genresMode === "all"
        ? includeGenres.every(genreMatches)
        : includeGenres.some(genreMatches)
    );
  }

  const includeTags = col.tags && col.tags.length > 0 ? col.tags : col.tag ? [col.tag] : [];
  if (includeTags.length > 0) {
    const tagMatches = (raw: string) => {
      const k = genreKey(raw);
      return game.tags.some((gt) => genreKey(gt) === k);
    };
    clauses.push(
      col.tagsMode === "all" ? includeTags.every(tagMatches) : includeTags.some(tagMatches)
    );
  }

  if (col.status === "none") {
    clauses.push(game.status === null);
  } else if (col.status) {
    clauses.push(game.status === col.status);
  }

  if (col.excludeStatuses && col.excludeStatuses.length > 0) {
    const isExcluded = col.excludeStatuses.some((st) =>
      st === "none" ? game.status === null : game.status === st
    );
    clauses.push(!isExcluded);
  }

  if (col.minPlaytimeMinutes !== undefined && col.minPlaytimeMinutes !== null) {
    clauses.push((game.playtimeMinutes ?? 0) >= col.minPlaytimeMinutes);
  }

  if (col.maxPlaytimeMinutes !== undefined && col.maxPlaytimeMinutes !== null) {
    clauses.push((game.playtimeMinutes ?? 0) <= col.maxPlaytimeMinutes);
  }

  if (col.neverPlayed === true) {
    clauses.push(
      (game.playtimeMinutes ?? 0) === 0 && game.playCount === 0 && game.lastPlayedAt === null
    );
  } else if (col.neverPlayed === false) {
    clauses.push(
      (game.playtimeMinutes ?? 0) > 0 || game.playCount > 0 || game.lastPlayedAt !== null
    );
  }

  const colQ = col.query.trim().toLowerCase();
  if (colQ) {
    clauses.push(matchesTextQuery(game, colQ));
  }

  if (clauses.length === 0) return true;
  return col.matchMode === "any" ? clauses.some(Boolean) : clauses.every(Boolean);
}

/** Selects the backing candidate list for evaluating a Smart Collection consistently across views/counts. */
export function smartCollectionPool(
  games: DetectedGame[],
  emulatedGames: DetectedGame[],
  allGames: DetectedGame[],
  col: CustomCollection
): DetectedGame[] {
  const targetPlatforms = (
    col.platforms && col.platforms.length > 0
      ? col.platforms
      : col.platform
        ? [col.platform]
        : []
  ).map(normalizePlatformToken);
  if (col.matchMode === "any" && hasAdvancedCollectionRules(col)) {
    return allGames;
  }
  if (targetPlatforms.length === 1 && targetPlatforms[0] === "emulator") {
    return emulatedGames;
  }
  if (
    targetPlatforms.includes("emulator") ||
    col.collection === "favorites" ||
    col.collection === "hidden" ||
    col.status !== null ||
    (targetPlatforms.length === 0 && hasAdvancedCollectionRules(col))
  ) {
    return allGames;
  }
  return games;
}

/** Filters and sorts all games matching a saved Smart Collection. */
export function evaluateSmartCollection(
  games: DetectedGame[],
  emulatedGames: DetectedGame[],
  allGames: DetectedGame[],
  col: CustomCollection,
  installedOnly: boolean,
  sort: LibrarySort = "title",
  searchQuery = "",
  locale = "it"
): DetectedGame[] {
  const pool = smartCollectionPool(games, emulatedGames, allGames, col);
  const matched = pool.filter((g) =>
    matchesSmartCollectionGame(g, col, installedOnly, searchQuery)
  );
  const effectiveSort: LibrarySort =
    col.collection === "recent" && sort === "title" ? "recent" : sort;
  return sortGames(matched, effectiveSort, locale);
}

/** Counts how many games currently match a saved Smart Collection. */
export function countSmartCollection(
  games: DetectedGame[],
  emulatedGames: DetectedGame[],
  allGames: DetectedGame[],
  col: CustomCollection,
  installedOnly: boolean
): number {
  return evaluateSmartCollection(games, emulatedGames, allGames, col, installedOnly).length;
}

/** Generates a clean slug id for a newly created Smart Collection. */
export function slugifyCollectionId(name: string, existingIds: readonly string[]): string {
  // The cut can leave a dash at the end: saving would strip it, and the id would be another one
  const base =
    name
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 44)
      .replace(/-+$/, "") || "collection";
  const safeBase = base === "constructor" ? "collection" : base;
  if (!existingIds.includes(safeBase)) return safeBase;
  let suffix = 2;
  while (existingIds.includes(`${safeBase}-${suffix}`)) {
    suffix += 1;
  }
  return `${safeBase}-${suffix}`;
}

/** Reads a small per-device UI preference; never throws (private mode, blocked storage). */
export function readUiPreference<T extends string>(
  key: string,
  allowed: readonly T[],
  fallback: T
): T {
  try {
    const raw = localStorage.getItem(key);
    return allowed.includes(raw as T) ? (raw as T) : fallback;
  } catch {
    return fallback;
  }
}

export function writeUiPreference(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // The preference simply won't be remembered
  }
}
