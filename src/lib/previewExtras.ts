import type {
  BigPictureArt,
  DetectedGame,
  GameAchievements,
  GameDataAnswer,
  HomeDataAnswer,
  PlaySession,
  PluginGameData,
  PluginInfo,
  PluginState,
  PluginView,
} from "../types/game";

/**
 * Stand-ins for what only the desktop app can do (plugins, play history, achievements), so
 * the browser preview shows every screen populated. The desktop app never uses this file.
 */

const DAY = 24 * 60 * 60 * 1000;

type PluginSeed = Omit<PluginInfo, "enabled" | "showBadge" | "bundled" | "library"> & {
  enabledByDefault: boolean;
  library?: PluginInfo["library"];
};

const PLUGINS: PluginSeed[] = [
  {
    id: "howlongtobeat",
    name: "HowLongToBeat",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Durata stimata (storia, extra, completista) da howlongtobeat.com.",
    homepage: "https://howlongtobeat.com",
    hosts: ["howlongtobeat.com"],
    gameDetails: true,
    home: false,
    badge: true,
    background: true,
    commands: [],
    settings: [],
    enabledByDefault: false,
  },
  {
    id: "steam-reviews",
    name: "Recensioni",
    version: "1.0.0",
    author: "Kanso",
    description: "Recensioni degli utenti di Steam e voto Metacritic.",
    homepage: "https://store.steampowered.com",
    hosts: ["api.steampowered.com", "store.steampowered.com"],
    gameDetails: true,
    home: false,
    badge: true,
    background: true,
    commands: [],
    settings: [],
    enabledByDefault: true,
  },
  {
    id: "steam-news",
    name: "Novità e note delle patch",
    version: "1.0.0",
    author: "Kanso",
    description: "Gli ultimi annunci pubblicati dagli sviluppatori su Steam.",
    homepage: "https://store.steampowered.com",
    hosts: ["api.steampowered.com"],
    gameDetails: true,
    home: false,
    badge: false,
    background: false,
    commands: [],
    settings: [
      {
        key: "count",
        kind: "select",
        label: "Quante notizie mostrare",
        help: "",
        default: "4",
        options: ["3", "4", "6", "8"].map((value) => ({ value, label: value })),
      },
    ],
    enabledByDefault: true,
  },
  {
    id: "pcgamingwiki",
    name: "PCGamingWiki",
    version: "1.0.0",
    author: "Kanso",
    description: "Dati tecnici da PCGamingWiki e link alla pagina del gioco.",
    homepage: "https://www.pcgamingwiki.com",
    hosts: ["www.pcgamingwiki.com"],
    gameDetails: true,
    home: false,
    badge: false,
    background: false,
    commands: [],
    settings: [],
    enabledByDefault: false,
  },
  {
    id: "price-history",
    name: "Storico dei prezzi",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Miglior prezzo attuale e minimo storico, da IsThereAnyDeal. Richiede la tua chiave API gratuita.",
    homepage: "https://isthereanydeal.com",
    hosts: ["api.isthereanydeal.com"],
    gameDetails: true,
    home: false,
    badge: false,
    background: false,
    commands: [],
    settings: [
      {
        key: "apiKey",
        kind: "secret",
        label: "Chiave API di IsThereAnyDeal",
        help: "Gratuita: accedi a isthereanydeal.com, apri “My apps”, registra un'app e copia la sua chiave API.",
        default: "",
        options: [],
      },
      {
        key: "country",
        kind: "text",
        label: "Paese dei prezzi (due lettere, es. IT, US, ES)",
        help: "",
        default: "IT",
        options: [],
      },
    ],
    enabledByDefault: false,
  },
  {
    id: "gg-deals",
    name: "Prezzi da GG.deals",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Prezzo più basso ora e minimo storico negli store ufficiali (e, se vuoi, nei keyshop), da GG.deals. Solo giochi presenti su Steam. Richiede la tua chiave API gratuita.",
    homepage: "https://gg.deals/api/",
    hosts: ["api.gg.deals"],
    gameDetails: true,
    home: false,
    badge: false,
    background: false,
    commands: [],
    settings: [
      {
        key: "apiKey",
        kind: "secret",
        label: "Chiave API di GG.deals",
        help: "Gratuita per uso personale: accedi a gg.deals, conferma l'indirizzo email, poi genera la chiave nelle impostazioni dell'account.",
        default: "",
        options: [],
      },
      {
        key: "region",
        kind: "text",
        label: "Regione dei prezzi (due lettere, es. it, eu, us)",
        help: "",
        default: "it",
        options: [],
      },
      {
        key: "keyshops",
        kind: "toggle",
        label: "Mostra anche i prezzi dei keyshop (rivenditori di chiavi, non store ufficiali)",
        help: "",
        default: "false",
        options: [],
      },
    ],
    enabledByDefault: false,
  },
  {
    id: "nexus-mods",
    name: "Mod su Nexus Mods",
    version: "1.1.0",
    author: "Kanso",
    description:
      "Numero di mod su Nexus Mods e link diretto alla pagina del gioco. Non serve account.",
    homepage: "https://www.nexusmods.com",
    hosts: ["data.nexusmods.com", "api.nexusmods.com"],
    gameDetails: true,
    home: false,
    badge: false,
    background: false,
    commands: [],
    settings: [],
    enabledByDefault: false,
  },
  {
    id: "play-tonight",
    name: "Cosa gioco stasera?",
    version: "1.0.0",
    author: "Kanso",
    description: "Propone tre giochi dalla tua libreria. Funziona offline.",
    homepage: null,
    hosts: [],
    gameDetails: false,
    home: false,
    badge: false,
    background: false,
    commands: [
      {
        id: "pick",
        title: "Cosa gioco stasera?",
        description: "Tre proposte dalla tua libreria",
      },
    ],
    settings: [
      {
        key: "includeFinished",
        kind: "toggle",
        label: "Proponi anche i giochi segnati come finiti",
        help: "",
        default: "false",
        options: [],
      },
    ],
    enabledByDefault: true,
  },
  {
    id: "daily-pick",
    name: "Il gioco di oggi",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Un gioco al giorno dalla tua libreria, sulla Home: prima quelli del backlog, poi quelli che non apri da tempo. Funziona offline.",
    homepage: null,
    hosts: [],
    gameDetails: false,
    home: true,
    badge: false,
    background: false,
    commands: [],
    settings: [],
    enabledByDefault: false,
  },
  {
    id: "itch-library",
    name: "Libreria di itch.io",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Importa la tua libreria itch.io tramite chiave API e apre i giochi nell'app itch o nel browser.",
    homepage: "https://itch.io",
    hosts: ["api.itch.io", "img.itch.zone"],
    gameDetails: false,
    home: false,
    library: { name: "itch.io", opens: ["itch"] },
    badge: false,
    background: false,
    commands: [],
    settings: [
      {
        key: "apiKey",
        kind: "secret",
        label: "Chiave API di itch.io",
        help: "Creala su itch.io in Settings → API keys (salvata in locale, inviata solo ad api.itch.io).",
        default: "",
        options: [],
      },
      {
        key: "open",
        kind: "select",
        label: "Avvia apre",
        help: "",
        default: "app",
        options: [
          { value: "app", label: "Il gioco nell'app di itch" },
          { value: "web", label: "La pagina del gioco nel browser" },
        ],
      },
    ],
    enabledByDefault: false,
  },
  {
    id: "protondb",
    name: "ProtonDB & Steam Deck",
    version: "1.0.0",
    author: "Kanso",
    description:
      "Livello di compatibilità Linux/Proton da ProtonDB e stato verificato Steam Deck per i giochi Steam.",
    homepage: "https://www.protondb.com",
    hosts: ["www.protondb.com", "store.steampowered.com"],
    gameDetails: true,
    home: false,
    badge: true,
    background: true,
    commands: [],
    settings: [
      {
        key: "badgeMode",
        kind: "select",
        label: "Formato etichetta sulla card",
        help: "Scegli se mostrare il livello ProtonDB, lo stato Steam Deck o entrambi sulle copertine.",
        default: "both",
        options: [
          { value: "both", label: "Livello + Deck" },
          { value: "tier", label: "Solo livello ProtonDB" },
          { value: "deck", label: "Solo stato Steam Deck" },
        ],
      },
      {
        key: "showDeck",
        kind: "toggle",
        label: "Controlla stato Steam Deck",
        help: "Interroga anche la verifica ufficiale Steam Deck di Valve oltre ai report ProtonDB.",
        default: "true",
        options: [],
      },
      {
        key: "minConfidence",
        kind: "select",
        label: "Affidabilità minima ProtonDB",
        help: "Nasconde i livelli ProtonDB con pochi report della community.",
        default: "any",
        options: [
          { value: "any", label: "Qualsiasi" },
          { value: "low", label: "Bassa o superiore" },
          { value: "good", label: "Buona o forte" },
          { value: "strong", label: "Solo forte" },
        ],
      },
    ],
    enabledByDefault: false,
  },
];

export function previewPlugins(states: Record<string, PluginState>): PluginInfo[] {
  return PLUGINS.map(({ enabledByDefault, ...plugin }) => ({
    ...plugin,
    library: plugin.library ?? null,
    bundled: true,
    enabled: states[plugin.id]?.enabled ?? enabledByDefault,
    showBadge: plugin.badge && (states[plugin.id]?.showBadge ?? true),
  }));
}

/** A stable pseudo-random number in [0, 1) from a text, so samples do not change on reload. */
function hash(text: string): number {
  let value = 2166136261;
  for (let i = 0; i < text.length; i += 1) {
    value = Math.imul(value ^ text.charCodeAt(i), 16777619);
  }
  return ((value >>> 0) % 10000) / 10000;
}

function sampleData(pluginId: string, game: DetectedGame): PluginGameData {
  const roll = hash(pluginId + game.id);
  if (pluginId === "howlongtobeat") {
    const main = Math.round(6 + roll * 50);
    return {
      badge: { text: `${main} h`, label: "Per finirlo", tooltip: "HowLongToBeat · Storia principale" },
      sections: [
        {
          title: "HowLongToBeat",
          blocks: [
            {
              type: "stats",
              items: [
                { label: "Storia principale", value: `${main} h` },
                { label: "Storia + extra", value: `${Math.round(main * 1.7)} h` },
                { label: "Completista", value: `${Math.round(main * 2.9)} h` },
              ],
            },
            {
              type: "links",
              items: [{ label: "Apri su HowLongToBeat", url: "https://howlongtobeat.com/game/1" }],
            },
          ],
        },
      ],
    };
  }
  if (pluginId === "steam-reviews") {
    if (game.platform !== "steam" && !game.steamStoreAppid) return { sections: [] };
    const percent = Math.round(72 + roll * 26);
    return {
      badge: { text: `${percent}%`, label: "Gradimento Steam", tooltip: "Recensioni positive su Steam: Molto positive" },
      sections: [
        {
          title: "Recensioni",
          blocks: [
            {
              type: "meter",
              label: "Utenti di Steam · Molto positive",
              value: percent,
              max: 100,
              valueLabel: `${percent}% positive · 41.208 recensioni`,
            },
            { type: "stats", items: [{ label: "Metacritic", value: `${percent - 4} / 100` }] },
            {
              type: "links",
              items: [{ label: "Recensioni su Steam", url: "https://store.steampowered.com/app/1" }],
            },
          ],
        },
      ],
    };
  }
  if (pluginId === "steam-news") {
    if (game.platform !== "steam") return { sections: [] };
    return {
      sections: [
        {
          title: "Novità",
          blocks: [
            {
              type: "list",
              items: [
                {
                  title: `${game.title}: aggiornamento 1.4`,
                  subtitle: "5 nov 2026 · Note della patch — Correzioni di stabilità e nuove opzioni grafiche.",
                  url: "https://store.steampowered.com/news/app/1/view/1",
                },
                {
                  title: "Saldi d'autunno",
                  subtitle: "1 ott 2026 — Sconti su tutto il catalogo dello studio.",
                  url: "https://store.steampowered.com/news/app/1/view/2",
                },
              ],
            },
          ],
        },
      ],
    };
  }
  if (pluginId === "nexus-mods") {
    // Not for game files run by an emulator, and only for games Nexus Mods lists
    if (game.platform === "emulator" || roll < 0.25) return { sections: [] };
    const mods = Math.round(40 + roll * 26000);
    const slug = game.title.toLowerCase().replace(/[^a-z0-9]+/g, "");
    return {
      sections: [
        {
          title: "Nexus Mods",
          blocks: [
            { type: "stats", items: [{ label: "Mod disponibili", value: mods.toLocaleString("it-IT") }] },
            {
              type: "links",
              items: [{ label: "Sfoglia le mod su Nexus Mods", url: `https://www.nexusmods.com/games/${slug}/mods` }],
            },
          ],
        },
      ],
    };
  }
  if (pluginId === "pcgamingwiki") {
    return {
      sections: [
        {
          title: "PCGamingWiki",
          blocks: [
            {
              type: "stats",
              items: [
                { label: "Ultrawide", value: roll > 0.4 ? "Sì" : "Con una modifica" },
                { label: "HDR", value: roll > 0.6 ? "Sì" : "No" },
                { label: "Controller", value: "Sì" },
              ],
            },
            {
              type: "links",
              items: [{ label: "Apri su PCGamingWiki", url: "https://www.pcgamingwiki.com/wiki/Home" }],
            },
          ],
        },
      ],
    };
  }
  if (pluginId === "protondb") {
    const steamAppId =
      game.platform === "steam"
        ? game.platformAppId
        : game.steamStoreAppid?.trim() || null;
    if (!steamAppId || !/^\d+$/.test(steamAppId)) return { sections: [] };
    const tiers = ["Platinum", "Gold", "Silver"] as const;
    const tier = roll > 0.65 ? tiers[0] : roll > 0.35 ? tiers[1] : tiers[2];
    const deck = roll > 0.45 ? "Verified" : "Playable";
    return {
      badge: {
        text: `${tier} · ${deck}`,
        label: "ProtonDB & Steam Deck",
        tooltip: `ProtonDB: ${tier} · Steam Deck: ${deck}`,
      },
      sections: [
        {
          title: "ProtonDB & Steam Deck",
          blocks: [
            {
              type: "stats",
              items: [
                { label: "ProtonDB", value: tier },
                { label: "Affidabilità", value: roll > 0.5 ? "Alta" : "Buona" },
                { label: "Steam Deck", value: deck },
              ],
            },
            {
              type: "links",
              items: [
                { label: "ProtonDB", url: `https://www.protondb.com/app/${steamAppId}` },
                { label: "Steam Deck", url: `https://store.steampowered.com/app/${steamAppId}` },
              ],
            },
          ],
        },
      ],
    };
  }
  return {
    sections: [
      {
        title: "Prezzi",
        blocks: [
          {
            type: "notice",
            tone: "warning",
            text: "Aggiungi la tua chiave API gratuita di IsThereAnyDeal in Impostazioni → Plugin → Storico dei prezzi per vedere i prezzi.",
          },
          {
            type: "links",
            items: [{ label: "Ottieni una chiave API", url: "https://isthereanydeal.com/apps/my/" }],
          },
        ],
      },
    ],
  };
}

export function previewGameData(pluginId: string, game: DetectedGame): GameDataAnswer {
  const plugin = PLUGINS.find((entry) => entry.id === pluginId);
  return {
    pluginId,
    pluginName: plugin?.name ?? pluginId,
    data: sampleData(pluginId, game),
    error: null,
    logs: [],
    fetchedAt: Date.now(),
  };
}

export function previewCommand(games: DetectedGame[]): PluginView {
  const visible = games.filter((game) => !game.isHidden);
  const notes = [
    { hint: "Continua", note: "Continua · 12 h di gioco" },
    { hint: "Dal backlog", note: "Dal backlog · mai giocato" },
    { hint: "Riscopri", note: "Riscopri · non lo apri da 3 mesi" },
  ];
  const start = Math.floor(Math.random() * Math.max(1, visible.length));
  const picks = notes
    .map((entry, index) => ({ game: visible[(start + index * 2) % visible.length], ...entry }))
    .filter((pick, index, all) => pick.game && all.findIndex((p) => p.game === pick.game) === index);
  return {
    title: "Stasera potresti giocare a…",
    sections: [],
    gamesStyle: "mystery",
    games: picks.map((pick) => ({ id: pick.game.id, note: pick.note, hint: pick.hint })),
  };
}

/** What a plugin adds to the Home page: for "Il gioco di oggi", one game of the library a day. */
export function previewHomeData(pluginId: string, games: DetectedGame[]): HomeDataAnswer {
  const plugin = PLUGINS.find((entry) => entry.id === pluginId);
  const answer = (data: PluginView): HomeDataAnswer => ({
    pluginId,
    pluginName: plugin?.name ?? pluginId,
    data,
    error: null,
    logs: [],
    fetchedAt: Date.now(),
  });
  const nothing: PluginView = { title: null, sections: [], games: [], gamesStyle: "list" };
  if (pluginId !== "daily-pick") return answer(nothing);

  const started = (game: DetectedGame) => (game.playtimeMinutes ?? 0) > 0;
  const waiting = (game: DetectedGame) => game.status === "backlog" || !started(game);
  const candidates = games
    .filter((game) => !game.isHidden)
    .filter((game) => game.status !== "finished" && game.status !== "abandoned")
    .sort((a, b) => (a.id < b.id ? -1 : 1));
  // What is on disk and waits first, as the plugin itself does; the date picks among them
  const pools = [
    candidates.filter((game) => game.isInstalled && waiting(game)),
    candidates.filter((game) => game.isInstalled),
    candidates,
  ];
  const pool = pools.find((entries) => entries.length > 0);
  if (!pool) return answer(nothing);
  const game = pool[Math.floor(hash(new Date().toDateString()) * pool.length)];
  const note = waiting(game)
    ? `Dal backlog${started(game) ? "" : " · mai giocato"}`
    : `Dalla tua libreria · ${Math.max(1, Math.round((game.playtimeMinutes ?? 0) / 60))} h di gioco`;
  return answer({
    title: "Il gioco di oggi",
    sections: [],
    games: [{ id: game.id, note, hint: null }],
    gamesStyle: "cards",
  });
}

/** Twelve weeks of sample play history spread over the games that have play time. */
export function previewSessions(games: DetectedGame[]): PlaySession[] {
  // The sample history is spread over the library's games: the emulated ones are left out
  // so that it stays what the interface tests were written against
  const played = games.filter(
    (game) => !game.isHidden && game.platform !== "emulator" && (game.playtimeMinutes ?? 0) > 0
  );
  if (played.length === 0) return [];
  const sessions: PlaySession[] = [];
  const now = Date.now();
  for (let day = 83; day >= 0; day -= 1) {
    const roll = hash(`day-${day}`);
    if (roll < 0.45) continue;
    const game = played[Math.floor(hash(`game-${day}`) * played.length)];
    const minutes = Math.round(25 + hash(`len-${day}`) * 170);
    sessions.push({
      gameId: game.id,
      startedAt: now - day * DAY - Math.round(roll * 6 * 60 * 60 * 1000),
      seconds: minutes * 60,
      source: game.platform === "steam" ? "steam" : "kanso",
    });
  }
  return sessions;
}

export function previewAchievements(game: DetectedGame): GameAchievements | null {
  if (game.platform !== "steam" || !game.achievementsTotal) return null;
  const unlocked = game.achievementsUnlocked ?? 0;
  const names = [
    ["Primi passi", "Completa il prologo"],
    ["Collezionista", "Trova 50 oggetti rari"],
    ["Senza un graffio", "Sconfiggi un boss senza subire danni"],
    ["Esploratore", "Scopri ogni regione della mappa"],
    ["Maestro artigiano", "Crea un oggetto leggendario"],
    ["Fino in fondo", "Completa la storia principale"],
  ];
  return {
    total: game.achievementsTotal,
    unlocked,
    items: names.map(([name, description], index) => {
      const isUnlocked = index < Math.min(unlocked, 3);
      return {
        id: `A${index}`,
        name,
        description,
        iconUrl: null,
        unlocked: isUnlocked,
        unlockedAt: isUnlocked ? Date.now() - (index + 1) * 9 * DAY : null,
        globalPercent: Math.round((80 - index * 13.5) * 10) / 10,
        progress: !isUnlocked && index === 3 ? 0.6 : null,
      };
    }),
  };
}

/**
 * Drawn stand-ins for the wide pictures and the logos of Big Picture. Some games have no
 * logo, and some nothing at all, as in a real library. A page can give its own in
 * `__KANSO_PREVIEW_ART__`, by game id.
 */
export function previewArt(game: DetectedGame): BigPictureArt {
  const supplied = (globalThis as { __KANSO_PREVIEW_ART__?: Record<string, Partial<BigPictureArt>> })
    .__KANSO_PREVIEW_ART__?.[game.id];
  const none = { gameId: game.id, hero: null, logo: null, updatedAt: 1 };
  if (supplied) return { ...none, ...supplied };
  const roll = hash(`art-${game.id}`);
  if (roll < 0.15) return none;
  const hue = Math.round(hash(`hue-${game.id}`) * 360);
  const svg = (width: number, height: number, body: string) =>
    `data:image/svg+xml;charset=utf-8,${encodeURIComponent(
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">${body}</svg>`
    )}`;
  const hills = Array.from({ length: 4 }, (_, layer) => {
    const points = Array.from({ length: 13 }, (_, i) => {
      const y = 260 + layer * 85 - hash(`${game.id}-${layer}-${i}`) * 170;
      return `${i * 160},${Math.round(y)}`;
    });
    return `<polygon points="0,620 ${points.join(" ")} 1920,620" fill="hsl(${hue + layer * 12} 45% ${34 - layer * 8}%)"/>`;
  }).join("");
  const sunX = Math.round(900 + hash(`sun-${game.id}`) * 800);
  const hero = svg(
    1920,
    620,
    `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="hsl(${hue + 30} 60% 30%)"/><stop offset="1" stop-color="hsl(${hue} 75% 68%)"/></linearGradient></defs><rect width="1920" height="620" fill="url(#s)"/><circle cx="${sunX}" cy="190" r="95" fill="#fff" fill-opacity=".75"/>${hills}`
  );
  if (roll < 0.35) return { ...none, hero };
  const title = game.cleanTitle.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  const width = Math.max(320, title.length * 62);
  const logo = svg(
    width,
    150,
    `<text x="50%" y="105" text-anchor="middle" font-family="Georgia, serif" font-size="80" font-weight="700" letter-spacing="2" fill="#fff" stroke="#000" stroke-opacity=".35" stroke-width="2">${title}</text>`
  );
  return { ...none, hero, logo };
}
