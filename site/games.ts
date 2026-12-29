/**
 * The invented library drawn at the top of the site: the same games as in the screenshots of
 * `docs/screenshots/`, and their covers cut out of them (`site/covers/`).
 */
export type SiteGame = { slug: string; title: string; store: string; hours: number };

export const GAMES: SiteGame[] = [
  { slug: "aether-ward", title: "Aether Ward", store: "Steam", hours: 88 },
  { slug: "alloy-horizon", title: "Alloy Horizon", store: "Amazon Games", hours: 0 },
  { slug: "amber-blade", title: "Amber Blade", store: "Ubisoft", hours: 21 },
  { slug: "ashen-vale", title: "Ashen Vale", store: "Battle.net", hours: 36 },
  { slug: "celestial-echo", title: "Celestial Echo", store: "HoYoPlay", hours: 47 },
  { slug: "driftwood", title: "Driftwood", store: "Epic Games", hours: 14 },
  { slug: "starlight-courier", title: "Starlight Courier", store: "Steam", hours: 71 },
  { slug: "cloudline", title: "Cloudline", store: "EA app", hours: 9 },
  { slug: "neon-alley", title: "Neon Alley", store: "Riot Client", hours: 40 },
  { slug: "ember-road", title: "Ember Road", store: "Steam", hours: 142 },
  { slug: "glass-garden", title: "Glass Garden", store: "GOG", hours: 58 },
  { slug: "midnight-freight", title: "Midnight Freight", store: "Xbox", hours: 12 },
  { slug: "iron-tide", title: "Iron Tide", store: "Rockstar", hours: 26 },
  { slug: "kingdom-of-salt", title: "Kingdom of Salt", store: "GOG", hours: 64 },
  { slug: "moss-and-gears", title: "Moss and Gears", store: "Epic Games", hours: 17 },
  { slug: "chrono-bastion", title: "Chrono Bastion", store: "Steam", hours: 31 },
  { slug: "dust-and-rust", title: "Dust & Rust", store: "Steam", hours: 23 },
  { slug: "verdant-pact", title: "Verdant Pact", store: "GOG", hours: 49 },
  { slug: "lanterne", title: "Lanterne", store: "Epic Games", hours: 6 },
  { slug: "tidebound", title: "Tidebound", store: "Steam", hours: 0 },
];

/** The stores, in the order of Kanso's side panel. */
export const STORES = [
  "Steam",
  "Epic Games",
  "GOG",
  "EA app",
  "Ubisoft",
  "Xbox",
  "Battle.net",
  "Amazon Games",
  "Rockstar",
  "Riot Client",
  "HoYoPlay",
];

export const BIG_PICTURE_VIEWS = [
  ["home", "big-picture"],
  ["library", "big-picture-library"],
  ["store", "big-picture-store"],
  ["tonight", "big-picture-tonight"],
  ["now", "big-picture-now"],
  ["stats", "big-picture-stats"],
  ["search", "big-picture-search"],
] as const;

export type BigPictureView = (typeof BIG_PICTURE_VIEWS)[number][0];
