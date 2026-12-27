import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import packageJson from "../../package.json";
import type {
  AddCustomExecutableResult,
  AppConfig,
  AppUpdateInfo,
  AutoBackupConfig,
  BigPictureArt,
  BigPictureConfig,
  PcStatus,
  PcVolume,
  PowerAction,
  AutoBackupEntry,
  BackupImportReport,
  BackupSummary,
  BadgeEntry,
  CollectionMatchMode,
  CustomCollection,
  Deal,
  DealQuery,
  DealsPage,
  DetectedGame,
  EmulatorIdentity,
  EmulatorInfo,
  EmulatorSetting,
  ExportDefaultsConfig,
  ExportFormat,
  ExportLibraryOptions,
  GameAchievements,
  GameDataAnswer,
  HomeDataAnswer,
  HomePluginPart,
  GameManualUpdate,
  GamePlatform,
  GameStatus,
  LaunchProfile,
  LibrarySort,
  PlaySession,
  PluginBatchStatus,
  PluginInfo,
  PluginPreview,
  PluginState,
  PluginView,
  ScanReport,
  SgdbGameMatch,
  StoreAccountInfo,
  Theme,
  UpdateCheckResult,
  UpdateProgress,
  WindowSignIn,
  HideableSection,
  HomeConfig,
  HomeSection,
  PlaceMatch,
  DealStore,
  DlssChange,
  DlssLibrary,
  DlssSource,
  CustomFeed,
  DlssStatus,
  NewsReport,
  NewsSourceInfo,
  LikedDeal,
  StoreConfig,
} from "../types/game";
import {
  PREVIEW_DLSS,
  PREVIEW_DLSS_LATEST,
  PREVIEW_NEWS,
  PREVIEW_NEWS_SOURCES,
  PREVIEW_MOCK_DEALS,
  previewDealsPage,
  PREVIEW_MOCK_EMULATED_GAMES,
  PREVIEW_MOCK_EMULATORS,
  PREVIEW_MOCK_GAMES,
  PREVIEW_PLUGIN_LIBRARY_GAMES,
} from "./previewData";
import {
  previewAchievements,
  previewArt,
  previewCommand,
  previewGameData,
  previewHomeData,
  previewPlugins,
  previewSessions,
} from "./previewExtras";
import {
  DEFAULT_ACCESSIBILITY,
  withAccessibilityDefaults,
  withAnimationsChoice,
  THEME_FORMAT_VERSION,
  withThemeDefaults,
  type ThemeInput,
} from "./themes";
import type { WeatherNow } from "./ambience";
import { CARD_INFO_DEFAULT, withCardInfo } from "./cardInfo";

const BROWSER_STORAGE_KEY = "kanso.browser_preview.config";

const PREVIEW_THEMES_KEY = "kanso.browser_preview.themes";
/**
 * Optional answers for the parts plugins add to Home, by plugin id, in place of the preview's
 * samples: lets a check of the interface show a list, covered cards, words, a failure, or
 * (with `delayMs`) a plugin that is slow to answer.
 */
const PREVIEW_HOME_PARTS_KEY = "kanso.browser_preview.home_parts";

/** Version of this build of Kanso (kept in sync with package.json & tauri.conf.json). */
export const APP_VERSION: string = packageJson.version;

export const SCANNABLE_PLATFORMS = [
  "steam",
  "epic",
  "gog",
  "ubisoft",
  "ea",
  "Battle.net",
  "xbox",
  "amazon",
  "rockstar",
  "riot",
  "hoyoplay",
  "emulators",
  "customFolders",
  "customExecutables",
] as const;

export const EXPORT_COLUMNS = [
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
] as const;

export const DEFAULT_EXPORT_COLUMNS = [
  "title",
  "platform",
  "status",
  "playtime",
  "genres",
  "lastPlayed",
] as const;

export function isUncPath(path: string): boolean {
  return /^[\\/]{2}/.test(path.trim());
}

export function isAbsoluteLocalPath(path: string): boolean {
  const t = path.trim();
  if (!t || isUncPath(t) || /[\u0000-\u001F\u007F]/.test(t)) return false;
  if (/^[A-Za-z]:[\\/]/.test(t)) return true;
  return t.startsWith("/");
}

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function normalizeScannerId(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (trimmed.toLowerCase() === "battlenet") return "Battle.net";
  if (trimmed.toLowerCase() === "custom_folders" || trimmed.toLowerCase() === "customfolders") {
    return "customFolders";
  }
  if (
    trimmed.toLowerCase() === "custom_executables" ||
    trimmed.toLowerCase() === "customexecutables"
  ) {
    return "customExecutables";
  }
  return (
    SCANNABLE_PLATFORMS.find((known) => known.toLowerCase() === trimmed.toLowerCase()) ?? null
  );
}

export function normalizePathKey(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export function withCustomFolders(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const trimmed = item.trim();
    if (!trimmed || trimmed.length > 520 || !isAbsoluteLocalPath(trimmed)) {
      continue;
    }
    const key = normalizePathKey(trimmed);
    if (!seen.has(key)) {
      seen.add(key);
      out.push(trimmed);
    }
  }
  return out;
}

export function withCustomExecutables(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const trimmed = item.trim();
    if (!trimmed || trimmed.length > 520 || !isAbsoluteLocalPath(trimmed)) {
      continue;
    }
    const key = normalizePathKey(trimmed);
    if (!seen.has(key)) {
      seen.add(key);
      out.push(trimmed);
      if (out.length >= 500) break;
    }
  }
  return out;
}

export function standaloneGameId(exePath: string): string {
  const bytes = new TextEncoder().encode(normalizePathKey(exePath));
  let hash = 0xcbf29ce484222325n;
  for (const b of bytes) {
    hash ^= BigInt(b);
    hash = (hash * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return `standalone:${hash.toString(16).padStart(16, "0")}`;
}

export function isCustomExecutableGame(game: DetectedGame, config: AppConfig): boolean {
  if (game.platform !== "standalone") return false;
  const exes = config.customExecutables ?? [];
  const gameExeKey = game.executablePath ? normalizePathKey(game.executablePath) : null;
  return exes.some(
    (entry) =>
      standaloneGameId(entry) === game.id ||
      (gameExeKey !== null && normalizePathKey(entry) === gameExeKey)
  );
}

const GENERIC_BIN_DIRS = new Set([
  "bin",
  "binaries",
  "win64",
  "win32",
  "x64",
  "x86",
  "release",
  "game",
  "retail",
]);

const CONTAINER_DIRS = new Set([
  "desktop",
  "downloads",
  "documents",
  "games",
  "giochi",
  "juegos",
  "program files",
  "program files (x86)",
  "programs",
  "apps",
  "software",
  "portable",
  "indie",
  "users",
  "home",
  "public",
  "tmp",
  "temp",
  "roms",
]);

const GENERIC_EXE_STEMS = new Set([
  "game",
  "launcher",
  "play",
  "start",
  "run",
  "main",
  "client",
  "shipping",
  "application",
  "app",
  "bin",
  "win64",
  "win32",
]);

function prettifyName(name: string): string {
  const replaced = !name.includes(" ") && name.includes("_") ? name.replace(/_/g, " ") : name;
  return replaced.trim().split(/\s+/).filter(Boolean).join(" ");
}

function prettifyExeStem(stem: string): string {
  let working = stem;
  for (const suffix of ["-Win64-Shipping", "-Win32-Shipping", "_Win64_Shipping"]) {
    if (
      working.length > suffix.length &&
      working.toLowerCase().endsWith(suffix.toLowerCase())
    ) {
      working = working.slice(0, working.length - suffix.length);
      break;
    }
  }
  return prettifyName(working);
}

export function suggestTitleFromExePath(exePath: string): string {
  const parts = exePath.trim().split(/[\\/]+/).filter(Boolean);
  if (parts.length === 0) return "";
  const file = parts[parts.length - 1];
  const stem = file.toLowerCase().endsWith(".exe") ? file.slice(0, -4) : file;
  const prettyStem = prettifyExeStem(stem);

  let dirIdx = parts.length - 2;
  while (dirIdx >= 0 && GENERIC_BIN_DIRS.has(parts[dirIdx].toLowerCase())) {
    dirIdx -= 1;
  }
  const candidateDir =
    dirIdx >= 0 && !/^[a-zA-Z]:$/.test(parts[dirIdx]) ? parts[dirIdx] : "";
  const safeDirName =
    candidateDir && !CONTAINER_DIRS.has(candidateDir.toLowerCase()) ? candidateDir : "";

  if (!prettyStem || GENERIC_EXE_STEMS.has(prettyStem.toLowerCase())) {
    if (safeDirName) {
      const prettyDir = prettifyName(safeDirName);
      if (prettyDir) return prettyDir;
    }
  }
  return prettyStem || safeDirName;
}

function deriveSafeInstallDirPreview(exePath: string): string {
  const normalized = exePath.trim().replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  let dirIdx = parts.length - 2;
  while (dirIdx >= 0 && GENERIC_BIN_DIRS.has(parts[dirIdx].toLowerCase())) {
    dirIdx -= 1;
  }
  if (dirIdx < 0) return "";
  const folderName = parts[dirIdx];
  if (/^[a-zA-Z]:$/.test(folderName) || CONTAINER_DIRS.has(folderName.toLowerCase())) {
    return "";
  }
  const prefix = normalized.startsWith("/") ? "/" : "";
  return prefix + parts.slice(0, dirIdx + 1).join(exePath.includes("\\") ? "\\" : "/");
}

export function withDisabledScanners(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const norm = normalizeScannerId(item);
    if (norm && !seen.has(norm)) {
      seen.add(norm);
      out.push(norm);
    }
  }
  return out;
}

export function withAutoBackup(raw: unknown): AutoBackupConfig {
  const cfg = (raw && typeof raw === "object" ? raw : {}) as Partial<AutoBackupConfig>;
  const customDir =
    typeof cfg.customDir === "string" && cfg.customDir.trim() && !isUncPath(cfg.customDir)
      ? cfg.customDir.trim().slice(0, 520)
      : null;
  return {
    enabled: cfg.enabled !== false,
    intervalHours: clampInt(cfg.intervalHours, 1, 2160, 168),
    maxSnapshots: clampInt(cfg.maxSnapshots, 2, 30, 5),
    customDir,
  };
}

export function withExportDefaults(raw: unknown): ExportDefaultsConfig {
  const cfg = (raw && typeof raw === "object" ? raw : {}) as Partial<ExportDefaultsConfig>;
  const format: ExportFormat =
    cfg.format === "csv" || cfg.format === "json" ? cfg.format : "markdown";
  const colsInput = Array.isArray(cfg.columns) ? cfg.columns : [];
  const cols: string[] = [];
  for (const c of colsInput) {
    if (typeof c !== "string") continue;
    const match = EXPORT_COLUMNS.find((k) => k.toLowerCase() === c.trim().toLowerCase());
    if (match && !cols.includes(match)) cols.push(match);
  }
  return {
    format,
    columns: cols.length > 0 ? cols : [...DEFAULT_EXPORT_COLUMNS],
    includeNotesInShare: cfg.includeNotesInShare === true,
  };
}

export const DEFAULT_BIG_PICTURE: BigPictureConfig = {
  startIn: false,
  sounds: true,
  screensaverMinutes: 5,
  compactLibrary: false,
  guideButton: false,
};

function withBigPicture(raw: unknown): BigPictureConfig {
  const cfg = (raw && typeof raw === "object" ? raw : {}) as Partial<BigPictureConfig>;
  return {
    startIn: cfg.startIn === true,
    sounds: cfg.sounds !== false,
    screensaverMinutes: clampInt(cfg.screensaverMinutes, 0, 60, DEFAULT_BIG_PICTURE.screensaverMinutes),
    compactLibrary: cfg.compactLibrary === true,
    guideButton: cfg.guideButton === true,
  };
}

const DEFAULT_CONFIG: AppConfig = {
  steamgriddbApiKey: "",
  customFolders: [],
  customExecutables: [],
  minimizeToTrayOnLaunch: false,
  language: null,
  themeId: null,
  accessibility: DEFAULT_ACCESSIBILITY,
  trackPlaytime: true,
  plugins: {},
  animations: "theme",
  cardInfo: [...CARD_INFO_DEFAULT],
  hiddenSections: [],
  home: { hidden: [], effects: true, weather: false, place: null, upNext: [] },
  store: { hiddenStores: [], hiddenDeals: [], liked: [] },
  newsSources: null,
  newsFeeds: [],
  dlssUpdates: false,
  emulators: [],
  hasGamePass: false,
  gamePassCatalog: false,
  checkForUpdates: true,
  skippedUpdateVersion: null,
  collections: [],
  gamepadNavigation: true,
  expandGenresOnClick: true,
  compactDetailWindowed: true,
  bigPicture: DEFAULT_BIG_PICTURE,
  disabledScanners: [],
  autoBackup: {
    enabled: true,
    intervalHours: 168,
    maxSnapshots: 5,
    customDir: null,
  },
  exportDefaults: {
    format: "markdown",
    columns: [...DEFAULT_EXPORT_COLUMNS],
    includeNotesInShare: false,
  },
  pluginBackgroundFill: true,
  pluginBatchPauseMs: 850,
};

const VALID_COLLECTION_SORTS: readonly LibrarySort[] = [
  "title",
  "recent",
  "playtime",
  "launches",
  "achievements",
];
const VALID_COLLECTION_BASES = [
  "all",
  "favorites",
  "recent",
  "notInstalled",
  "hidden",
] as const;

function sanitizeStringArray(raw: unknown, maxLen: number, maxItems: number): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const cleaned = item.trim().slice(0, maxLen);
    if (!cleaned) continue;
    const key = cleaned.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(cleaned);
    }
    if (out.length >= maxItems) break;
  }
  return out;
}

const CANONICAL_PLATFORMS: Record<string, string> = {
  steam: "steam",
  epic: "epic",
  gog: "gog",
  ea: "ea",
  ubisoft: "ubisoft",
  xbox: "xbox",
  battlenet: "Battle.net",
  "battle.net": "Battle.net",
  amazon: "amazon",
  rockstar: "rockstar",
  riot: "riot",
  hoyoplay: "hoyoplay",
  standalone: "standalone",
  emulator: "emulator",
};

function canonicalPlatformId(raw: string): string | null {
  const trimmed = raw.trim();
  const lower = trimmed.toLowerCase();
  if (lower.startsWith("plugin:")) {
    const id = trimmed.slice(7).trim();
    return id ? `plugin:${id}` : null;
  }
  return CANONICAL_PLATFORMS[lower] ?? null;
}

export function withCollections(raw: unknown): CustomCollection[] {
  if (!Array.isArray(raw)) return [];
  const used = new Set<string>();
  const result: CustomCollection[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const entry = item as Partial<CustomCollection>;
    const name = typeof entry.name === "string" ? entry.name.trim().replace(/\s+/g, " ").slice(0, 60) : "";
    if (!name) continue;
    const rawSlug = (typeof entry.id === "string" && entry.id.trim() ? entry.id : name)
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 48);
    let id = !rawSlug || rawSlug === "constructor" ? "collection" : rawSlug;
    if (used.has(id)) {
      if (typeof entry.id === "string" && entry.id.trim()) continue;
      let suffix = 2;
      while (used.has(`${id}-${suffix}`)) suffix += 1;
      id = `${id}-${suffix}`;
    }
    used.add(id);
    const collection = VALID_COLLECTION_BASES.includes(
      entry.collection as (typeof VALID_COLLECTION_BASES)[number]
    )
      ? (entry.collection as CustomCollection["collection"])
      : "all";
    const sort =
      typeof entry.sort === "string" &&
      VALID_COLLECTION_SORTS.includes(entry.sort as LibrarySort)
        ? (entry.sort as LibrarySort)
        : null;
    const matchMode: CollectionMatchMode = entry.matchMode === "any" ? "any" : "all";
    const genresMode: CollectionMatchMode = entry.genresMode === "all" ? "all" : "any";
    const tagsMode: CollectionMatchMode = entry.tagsMode === "all" ? "all" : "any";
    const rawMin =
      typeof entry.minPlaytimeMinutes === "number" && Number.isFinite(entry.minPlaytimeMinutes)
        ? Math.max(0, Math.min(600_000, Math.round(entry.minPlaytimeMinutes)))
        : null;
    const rawMax =
      typeof entry.maxPlaytimeMinutes === "number" && Number.isFinite(entry.maxPlaytimeMinutes)
        ? Math.max(0, Math.min(600_000, Math.round(entry.maxPlaytimeMinutes)))
        : null;
    const [minPlaytimeMinutes, maxPlaytimeMinutes] =
      rawMin !== null && rawMax !== null && rawMin > rawMax
        ? [rawMax, rawMin]
        : [rawMin, rawMax];

    result.push({
      id,
      name,
      collection,
      platform:
        typeof entry.platform === "string" && entry.platform.trim()
          ? canonicalPlatformId(entry.platform)
          : null,
      genre: typeof entry.genre === "string" && entry.genre.trim() ? entry.genre.trim().slice(0, 40) : null,
      tag: typeof entry.tag === "string" && entry.tag.trim() ? entry.tag.trim().slice(0, 60) : null,
      status: typeof entry.status === "string" && entry.status.trim() ? entry.status.trim() : null,
      query: typeof entry.query === "string" ? entry.query.trim().slice(0, 80) : "",
      sort,
      matchMode,
      platforms: sanitizeStringArray(entry.platforms, 64, 24)
        .map(canonicalPlatformId)
        .filter((p): p is string => p !== null),
      excludePlatforms: sanitizeStringArray(entry.excludePlatforms, 64, 24)
        .map(canonicalPlatformId)
        .filter((p): p is string => p !== null),
      genres: sanitizeStringArray(entry.genres, 40, 24),
      genresMode,
      tags: sanitizeStringArray(entry.tags, 60, 24),
      tagsMode,
      excludeStatuses: sanitizeStringArray(entry.excludeStatuses, 20, 8),
      minPlaytimeMinutes,
      maxPlaytimeMinutes,
      neverPlayed: typeof entry.neverPlayed === "boolean" ? entry.neverPlayed : null,
      installed: typeof entry.installed === "boolean" ? entry.installed : null,
    });
    if (result.length >= 32) break;
  }
  return result;
}

/** Keeps only well-formed per-plugin choices (the preview reads them from localStorage). */
function withPluginDefaults(raw: unknown): Record<string, PluginState> {
  if (!raw || typeof raw !== "object") return {};
  const states: Record<string, PluginState> = {};
  for (const [id, value] of Object.entries(raw as Record<string, Partial<PluginState>>)) {
    if (!value || typeof value !== "object") continue;
    states[id] = {
      enabled: Boolean(value.enabled),
      showBadge: value.showBadge !== false,
      settings:
        value.settings && typeof value.settings === "object" ? { ...value.settings } : {},
    };
  }
  return states;
}

/**
 * The browser preview's library: the built-in samples, or the games a page put in
 * `__KANSO_PREVIEW_GAMES__` before the app loaded (screenshots and interface tests against a
 * library of realistic size). The desktop app never reads either.
 */
function previewLibrary(): DetectedGame[] {
  const supplied = (globalThis as { __KANSO_PREVIEW_GAMES__?: unknown }).__KANSO_PREVIEW_GAMES__;
  return Array.isArray(supplied)
    ? (supplied as DetectedGame[])
    : [...PREVIEW_MOCK_GAMES, ...PREVIEW_MOCK_EMULATED_GAMES];
}

// Same ordering the desktop backend applies to a real scan
let previewGamesState: DetectedGame[] = [...previewLibrary()].sort((a, b) =>
  a.title.toLowerCase().localeCompare(b.title.toLowerCase())
);
const BUILTIN_PREVIEW_GAME_IDS = new Set(previewGamesState.map((g) => g.id));

function buildPreviewCustomExeGame(exePath: string, explicitTitle?: string): DetectedGame {
  const trimmed = exePath.trim();
  const derived = suggestTitleFromExePath(trimmed) || "Local game";
  const cleanedExplicit = explicitTitle
    ? explicitTitle
        .replace(/[\u0000-\u001F\u007F]/g, "")
        .trim()
        .split(/\s+/)
        .filter(Boolean)
        .join(" ")
        .slice(0, 160)
    : "";
  const title = cleanedExplicit || derived;
  return {
    id: standaloneGameId(trimmed),
    title,
    cleanTitle: title,
    platform: "standalone",
    platformAppId: null,
    installDir: deriveSafeInstallDirPreview(trimmed),
    executablePath: trimmed,
    launchUri: null,
    steamgriddbId: null,
    coverPath: null,
    shortDescription: null,
    genres: [],
    isFavorite: false,
    metadataSynced: false,
    customOverride: Boolean(cleanedExplicit && cleanedExplicit !== derived),
    titleProvisional: false,
    appType: null,
    isHidden: false,
    metadataAttemptedAt: 0,
    lastPlayedAt: null,
    playCount: 0,
    metadataLang: null,
    tags: [],
    tagsLang: null,
    playtimeMinutes: null,
    status: null,
    achievementsUnlocked: null,
    achievementsTotal: null,
    steamStoreAppid: null,
    isInstalled: true,
    customGenres: [],
    version: null,
    isFamilyShared: false,
    notes: null,
    launchArgs: null,
    launchProfiles: [],
    activeLaunchProfile: null,
    updatedAt: Date.now(),
  };
}

function syncPreviewCustomExecutables(cfg: AppConfig): void {
  const validExes = withCustomExecutables(cfg.customExecutables);
  const exeKeys = new Set(validExes.map((e) => normalizePathKey(e)));
  const exeIds = new Set(validExes.map((e) => standaloneGameId(e)));

  previewGamesState = previewGamesState.filter((g) => {
    if (BUILTIN_PREVIEW_GAME_IDS.has(g.id) || g.platform !== "standalone") return true;
    const key = g.executablePath ? normalizePathKey(g.executablePath) : null;
    return exeIds.has(g.id) || (key !== null && exeKeys.has(key));
  });

  for (const exe of validExes) {
    const id = standaloneGameId(exe);
    const key = normalizePathKey(exe);
    const exists = previewGamesState.some(
      (g) => g.id === id || (g.executablePath !== null && normalizePathKey(g.executablePath) === key)
    );
    if (!exists) {
      previewGamesState.push(buildPreviewCustomExeGame(exe));
    }
  }
  previewGamesState.sort((a, b) => a.title.toLowerCase().localeCompare(b.title.toLowerCase()));
}

export function isRunningInTauri(): boolean {
  return isTauri();
}

/**
 * Converts a local filesystem cover image path in AppData to a WebView-renderable URL,
 * appending `updatedAt` so replaced covers bust browser cache immediately.
 */
export function resolveCoverUrl(
  coverPath: string | null,
  updatedAt: number
): string | null {
  if (!coverPath) return null;
  if (
    coverPath.startsWith("http://") ||
    coverPath.startsWith("https://") ||
    coverPath.startsWith("data:")
  ) {
    return coverPath;
  }
  if (!isTauri()) {
    return null;
  }
  const assetUrl = convertFileSrc(coverPath);
  const sep = assetUrl.includes("?") ? "&" : "?";
  return `${assetUrl}${sep}v=${updatedAt || 1}`;
}

export async function getSettings(): Promise<AppConfig> {
  if (isTauri()) {
    return invoke<AppConfig>("get_settings");
  }

  try {
    const raw = localStorage.getItem(BROWSER_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_CONFIG };
    const parsed = JSON.parse(raw) as Partial<AppConfig>;
    return {
      steamgriddbApiKey: parsed.steamgriddbApiKey?.trim() ?? "",
      customFolders: withCustomFolders(parsed.customFolders),
      customExecutables: withCustomExecutables(parsed.customExecutables),
      minimizeToTrayOnLaunch: Boolean(parsed.minimizeToTrayOnLaunch),
      language: typeof parsed.language === "string" ? parsed.language : null,
      themeId: typeof parsed.themeId === "string" ? parsed.themeId : null,
      accessibility: withAccessibilityDefaults(parsed.accessibility),
      trackPlaytime: parsed.trackPlaytime !== false,
      plugins: withPluginDefaults(parsed.plugins),
      animations: withAnimationsChoice(parsed.animations),
      cardInfo: withCardInfo(parsed.cardInfo),
      hiddenSections: withHiddenSections(parsed.hiddenSections),
      home: withHomeConfig(parsed.home),
      store: withStoreConfig(parsed.store),
      newsSources: withNewsSources(parsed.newsSources),
      newsFeeds: withNewsFeeds(parsed.newsFeeds),
      dlssUpdates: parsed.dlssUpdates === true,
      emulators: withEmulatorSettings(parsed.emulators),
      hasGamePass: parsed.hasGamePass === true,
      gamePassCatalog: parsed.gamePassCatalog === true,
      checkForUpdates: parsed.checkForUpdates !== false,
      skippedUpdateVersion:
        typeof parsed.skippedUpdateVersion === "string" && parsed.skippedUpdateVersion.trim()
          ? parsed.skippedUpdateVersion.trim()
          : null,
      collections: withCollections(parsed.collections),
      gamepadNavigation: parsed.gamepadNavigation !== false,
      expandGenresOnClick: parsed.expandGenresOnClick !== false,
      compactDetailWindowed: parsed.compactDetailWindowed !== false,
      bigPicture: withBigPicture(parsed.bigPicture),
      disabledScanners: withDisabledScanners(parsed.disabledScanners),
      autoBackup: withAutoBackup(parsed.autoBackup),
      exportDefaults: withExportDefaults(parsed.exportDefaults),
      pluginBackgroundFill: parsed.pluginBackgroundFill !== false,
      pluginBatchPauseMs: clampInt(parsed.pluginBatchPauseMs, 150, 10_000, 850),
    };
  } catch {
    return { ...DEFAULT_CONFIG };
  }
}

function previewPathInsideFolder(candidateKey: string, folderKey: string): boolean {
  return (
    Boolean(folderKey) &&
    (candidateKey === folderKey ||
      (candidateKey.startsWith(folderKey) && candidateKey.charAt(folderKey.length) === "/"))
  );
}

function prunePreviewOrphanedStandaloneGames(
  previousFolders: string[],
  previousExecutables: string[],
  nextFolders: string[],
  nextExecutables: string[]
): void {
  const nextFolderKeys = nextFolders.map(normalizePathKey).filter(Boolean);
  const nextExeKeys = new Set(nextExecutables.map(normalizePathKey).filter(Boolean));
  const removedFolderKeys = previousFolders
    .map(normalizePathKey)
    .filter((k) => Boolean(k) && !nextFolderKeys.includes(k));
  const removedExeKeys = new Set(
    previousExecutables.map(normalizePathKey).filter((k) => Boolean(k) && !nextExeKeys.has(k))
  );
  if (removedFolderKeys.length === 0 && removedExeKeys.size === 0) return;

  previewGamesState = previewGamesState.filter((game) => {
    if (game.platform !== "standalone") return true;
    const exeKey = game.executablePath ? normalizePathKey(game.executablePath) : "";
    const dirKey = normalizePathKey(game.installDir);
    const stillCovered =
      (exeKey !== "" &&
        (nextExeKeys.has(exeKey) ||
          nextFolderKeys.some((fk) => previewPathInsideFolder(exeKey, fk)))) ||
      (dirKey !== "" && nextFolderKeys.some((fk) => previewPathInsideFolder(dirKey, fk)));
    if (stillCovered) return true;
    const belongedToRemoved =
      (exeKey !== "" &&
        (removedExeKeys.has(exeKey) ||
          removedFolderKeys.some((fk) => previewPathInsideFolder(exeKey, fk)))) ||
      (dirKey !== "" && removedFolderKeys.some((fk) => previewPathInsideFolder(dirKey, fk)));
    return !belongedToRemoved;
  });
}

export async function saveSettings(config: AppConfig): Promise<AppConfig> {
  const sanitized: AppConfig = {
    steamgriddbApiKey: config.steamgriddbApiKey.trim(),
    customFolders: withCustomFolders(config.customFolders),
    customExecutables: withCustomExecutables(config.customExecutables),
    minimizeToTrayOnLaunch: config.minimizeToTrayOnLaunch,
    language: config.language,
    themeId: config.themeId,
    accessibility: withAccessibilityDefaults(config.accessibility),
    trackPlaytime: config.trackPlaytime,
    plugins: withPluginDefaults(config.plugins),
    animations: withAnimationsChoice(config.animations),
    cardInfo: withCardInfo(config.cardInfo),
    hiddenSections: withHiddenSections(config.hiddenSections),
    home: withHomeConfig(config.home),
    store: withStoreConfig(config.store),
    newsSources: withNewsSources(config.newsSources),
    newsFeeds: withNewsFeeds(config.newsFeeds),
    dlssUpdates: config.dlssUpdates === true,
    emulators: withEmulatorSettings(config.emulators),
    hasGamePass: config.hasGamePass === true,
    gamePassCatalog: config.gamePassCatalog === true,
    checkForUpdates: config.checkForUpdates !== false,
    skippedUpdateVersion:
      typeof config.skippedUpdateVersion === "string" && config.skippedUpdateVersion.trim()
        ? config.skippedUpdateVersion.trim()
        : null,
    collections: withCollections(config.collections),
    gamepadNavigation: config.gamepadNavigation !== false,
    expandGenresOnClick: config.expandGenresOnClick !== false,
    compactDetailWindowed: config.compactDetailWindowed !== false,
    bigPicture: withBigPicture(config.bigPicture),
    disabledScanners: withDisabledScanners(config.disabledScanners),
    autoBackup: withAutoBackup(config.autoBackup),
    exportDefaults: withExportDefaults(config.exportDefaults),
    pluginBackgroundFill: config.pluginBackgroundFill !== false,
    pluginBatchPauseMs: clampInt(config.pluginBatchPauseMs, 150, 10_000, 850),
  };

  if (isTauri()) {
    return invoke<AppConfig>("save_settings", { config: sanitized });
  }

  const previous = await getSettings();
  localStorage.setItem(BROWSER_STORAGE_KEY, JSON.stringify(sanitized));
  prunePreviewOrphanedStandaloneGames(
    previous.customFolders,
    previous.customExecutables,
    sanitized.customFolders,
    sanitized.customExecutables
  );
  return sanitized;
}

export async function scanGames(thorough = false): Promise<ScanReport> {
  if (isTauri()) {
    // `thorough`: the user asked for it, so the disks are searched for emulators as well
    return invoke<ScanReport>("scan_games", { thorough });
  }

  const cfg = await getSettings();
  syncPreviewPluginLibraries(cfg);
  syncPreviewCustomExecutables(cfg);
  const disabled = new Set((cfg.disabledScanners ?? []).map((s) => s.toLowerCase()));
  const filtered = previewGamesState.filter((g) => {
    if (g.platform === "standalone") {
      if (isCustomExecutableGame(g, cfg)) return !disabled.has("customexecutables");
      return !disabled.has("customfolders");
    }
    if (g.platform === "emulator") return !disabled.has("emulators");
    return !disabled.has(g.platform.toLowerCase());
  });
  return { games: filtered, warnings: [] };
}

export async function addCustomExecutable(
  exePath: string,
  title?: string
): Promise<AddCustomExecutableResult> {
  if (isTauri()) {
    return invoke<AddCustomExecutableResult>("add_custom_executable", {
      exePath,
      title: title?.trim() || null,
    });
  }

  const trimmed = exePath.trim();
  const fileName = trimmed.split(/[\\/]/).pop() ?? "";
  if (
    !trimmed ||
    trimmed.length > 520 ||
    !isAbsoluteLocalPath(trimmed) ||
    !/\.exe$/i.test(fileName) ||
    fileName.slice(0, -4).trim().length === 0
  ) {
    throw new Error("Invalid executable path");
  }

  const cfg = await getSettings();
  syncPreviewCustomExecutables(cfg);
  const exeKey = normalizePathKey(trimmed);
  const gameId = standaloneGameId(trimmed);

  const existing = previewGamesState.find(
    (g) => g.id === gameId || (g.executablePath !== null && normalizePathKey(g.executablePath) === exeKey)
  );
  if (existing) {
    if (existing.platform === "standalone") {
      const wasAbsentOrHidden = !existing.isInstalled || existing.isHidden;
      const inConfig = cfg.customExecutables.some((e) => normalizePathKey(e) === exeKey);
      const nextExes = inConfig
        ? cfg.customExecutables
        : withCustomExecutables([...cfg.customExecutables, trimmed]);
      if (!nextExes.some((e) => normalizePathKey(e) === exeKey)) {
        throw new Error("Maximum number of custom executables reached");
      }
      const nextDisabled = (cfg.disabledScanners ?? []).filter(
        (s) => s.toLowerCase() !== "customexecutables"
      );
      let nextCfg = cfg;
      if (
        !inConfig ||
        nextDisabled.length !== (cfg.disabledScanners ?? []).length
      ) {
        nextCfg = await saveSettings({
          ...cfg,
          customExecutables: nextExes,
          disabledScanners: nextDisabled,
        });
      }
      if (wasAbsentOrHidden) {
        existing.isInstalled = true;
        existing.isHidden = false;
        existing.executablePath = trimmed;
        if (title?.trim()) {
          existing.title = title.trim();
          existing.cleanTitle = existing.title;
          existing.customOverride = true;
          existing.titleProvisional = false;
        }
        existing.updatedAt = Date.now();
        return { game: { ...existing }, config: nextCfg, alreadyPresent: false };
      }
      return { game: { ...existing }, config: nextCfg, alreadyPresent: true };
    }
    return { game: { ...existing }, config: cfg, alreadyPresent: true };
  }

  const nextExes = withCustomExecutables([...cfg.customExecutables, trimmed]);
  if (!nextExes.some((e) => normalizePathKey(e) === exeKey)) {
    throw new Error("Maximum number of custom executables reached");
  }
  const nextDisabled = (cfg.disabledScanners ?? []).filter(
    (s) => s.toLowerCase() !== "customexecutables"
  );
  const savedConfig = await saveSettings({
    ...cfg,
    customExecutables: nextExes,
    disabledScanners: nextDisabled,
  });
  const created = buildPreviewCustomExeGame(trimmed, title);
  previewGamesState.push(created);
  previewGamesState.sort((a, b) => a.title.toLowerCase().localeCompare(b.title.toLowerCase()));
  return { game: { ...created }, config: savedConfig, alreadyPresent: false };
}

export async function removeCustomExecutable(gameId: string): Promise<AppConfig> {
  if (isTauri()) {
    return invoke<AppConfig>("remove_custom_executable", { gameId });
  }

  const cfg = await getSettings();
  const target = previewGamesState.find((g) => g.id === gameId);
  if (!target || target.platform !== "standalone") {
    throw new Error("Game not found");
  }
  const targetExeKey = target.executablePath ? normalizePathKey(target.executablePath) : null;
  const nextExes = cfg.customExecutables.filter(
    (entry) =>
      standaloneGameId(entry) !== gameId &&
      (targetExeKey === null || normalizePathKey(entry) !== targetExeKey)
  );
  const savedConfig = await saveSettings({
    ...cfg,
    customExecutables: nextExes,
  });
  previewGamesState = previewGamesState.filter((g) => g.id !== gameId);
  return savedConfig;
}

/**
 * The browser preview's stand-in for what the desktop app does with the libraries of the
 * plugins: the sample games of the one that brings a library are in the sample library
 * while it is switched on, and leave when it is switched off.
 */
function syncPreviewPluginLibraries(config: AppConfig): void {
  const bringing = new Set(
    previewPlugins(config.plugins)
      .filter((plugin) => plugin.enabled && plugin.library)
      .map((plugin) => plugin.id)
  );
  const kept = previewGamesState.filter(
    (game) => game.platform !== "plugin" || bringing.has(game.platformAppId ?? "")
  );
  const missing = PREVIEW_PLUGIN_LIBRARY_GAMES.filter(
    (game) => bringing.has(game.platformAppId ?? "") && !kept.some((known) => known.id === game.id)
  );
  previewGamesState = [...kept, ...missing].sort((a, b) =>
    a.title.toLowerCase().localeCompare(b.title.toLowerCase())
  );
}

/**
 * Fills in missing covers, descriptions and names. Games still incomplete after an attempt are
 * retried once a day at most, unless `retryNow` (the user explicitly asked for a scan, or just
 * configured an API key).
 */
export async function syncLibraryMetadata(
  retryNow = false
): Promise<ScanReport> {
  if (isTauri()) {
    return invoke<ScanReport>("sync_library_metadata", { retryNow });
  }

  return scanGames();
}

export async function subscribeToGameUpdates(
  onUpdate: (game: DetectedGame) => void
): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }
  const unlisten = await listen<DetectedGame>("library:game-updated", (ev) => {
    onUpdate(ev.payload);
  });
  return unlisten;
}

/** Several games changed at once (a pass that completes the library in the background). */
export async function subscribeToGameBatchUpdates(
  onUpdate: (games: DetectedGame[]) => void
): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }
  return listen<DetectedGame[]>("library:games-updated", (ev) => {
    onUpdate(ev.payload);
  });
}

/** Games left the library (entries a store's list had been wrongly read into): their ids. */
export async function subscribeToGameRemovals(
  onRemoved: (ids: string[]) => void
): Promise<() => void> {
  if (!isTauri()) {
    return () => {};
  }
  return listen<string[]>("library:games-removed", (ev) => {
    onRemoved(ev.payload);
  });
}

/**
 * The slow part of completing the library: the games of the store accounts the user signed
 * in to, then the Steam store page of the games of other stores that are not installed (to
 * file them under its genres and tags). It can take minutes on a large library: what it
 * completes arrives through {@link subscribeToGameBatchUpdates}, and the promise settles
 * when it is done or the stores cannot be reached.
 */
export async function completeLibraryInBackground(): Promise<void> {
  if (isTauri()) {
    await invoke("complete_library");
  }
}

/* ----------------------------------------------------------- store accounts */

// Preview only: pretend accounts, so the sign-in panel can be tried in the browser
let previewAccounts: StoreAccountInfo[] = (
  [
    ["epic", "code"],
    ["gog", "code"],
    ["ubisoft", "window"],
    ["ea", "window"],
    ["Battle.net", "window"],
    ["xbox", "browser"],
  ] as const
).map(([platform, method]) => ({
  platform,
  method,
  connected: false,
  displayName: null,
  needsSignIn: false,
  library: null,
}));

function previewAccount(platform: GamePlatform): StoreAccountInfo {
  return (
    previewAccounts.find((account) => account.platform === platform) ?? {
      platform,
      method: "code",
      connected: false,
      displayName: null,
      needsSignIn: false,
      library: null,
    }
  );
}

function setPreviewAccount(info: StoreAccountInfo): StoreAccountInfo {
  previewAccounts = previewAccounts.map((account) =>
    account.platform === info.platform ? info : account
  );
  return info;
}

/** The stores Kanso can sign in to, and who is signed in to each. */
export async function listStoreAccounts(): Promise<StoreAccountInfo[]> {
  if (isTauri()) {
    return invoke<StoreAccountInfo[]>("list_store_accounts");
  }
  return previewAccounts;
}

/** Opens the store's own sign-in page in the browser (the backend builds the address). */
export async function openStoreSignIn(platform: GamePlatform): Promise<void> {
  if (isTauri()) {
    await invoke("open_store_sign_in", { platform });
  }
}

/**
 * Signs in with what the store's page showed at the end: the code alone or the whole text.
 * Rejects with a message for the user when the code is missing, spent or refused.
 */
export async function storeSignIn(
  platform: GamePlatform,
  pasted: string
): Promise<StoreAccountInfo> {
  if (isTauri()) {
    return invoke<StoreAccountInfo>("store_sign_in", { platform, pasted });
  }
  if (pasted.trim().length < 8) {
    throw "Non trovo un codice in quello che hai incollato.";
  }
  return setPreviewAccount({
    ...previewAccount(platform),
    connected: true,
    displayName: "Giocatore di prova",
    needsSignIn: false,
    library: null,
  });
}

/** The user gave up on the sign-in they started in the browser. */
export async function cancelStoreSignInBrowser(): Promise<void> {
  if (isTauri()) {
    await invoke("cancel_store_sign_in_browser");
  }
}

/**
 * Opens the store's own sign-in page in the user's browser and resolves once the store has
 * sent the browser back to Kanso (on this PC), or the user has given up. The password is
 * typed on the store's page, in the browser: Kanso never handles it.
 */
export async function storeSignInBrowser(platform: GamePlatform): Promise<WindowSignIn> {
  if (isTauri()) {
    return invoke<WindowSignIn>("store_sign_in_browser", { platform });
  }
  return storeSignInWindow(platform);
}

/**
 * Shows the store's own sign-in page in a window and resolves once the user has signed in
 * there, or has closed the window. The password is typed on the store's page: neither the
 * interface nor the backend ever handles it. Rejects with a message for the user when the
 * store did not answer as expected.
 */
export async function storeSignInWindow(platform: GamePlatform): Promise<WindowSignIn> {
  if (isTauri()) {
    return invoke<WindowSignIn>("store_sign_in_window", { platform });
  }
  await new Promise((resolve) => setTimeout(resolve, 600));
  const account = setPreviewAccount({
    ...previewAccount(platform),
    connected: true,
    displayName: platform === "Battle.net" ? null : "Giocatore di prova",
    needsSignIn: false,
    library:
      platform === "ubisoft"
        ? "Giochi letti dall'account: 42 · di cui 7 dall'abbonamento (118 nel suo catalogo) · 3 lasciati fuori perché non per PC (PLAYSTATION 2, SWITCH 1)"
        : "Giochi letti dall'account: 5",
  });
  return { signedIn: true, account, note: null };
}

/**
 * Forgets the store's session (and the browser profile of its sign-in window). Games already
 * in the library stay.
 */
export async function storeSignOut(platform: GamePlatform): Promise<void> {
  if (isTauri()) {
    await invoke("store_sign_out", { platform });
    return;
  }
  setPreviewAccount({
    ...previewAccount(platform),
    connected: false,
    displayName: null,
    needsSignIn: false,
    library: null,
  });
}

/** Calls `onChange` whenever any store account changes state or finishes syncing. */
export async function watchStoreAccounts(onChange: () => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  return listen("accounts:changed", () => onChange());
}

export async function searchSteamGridDbGames(
  query: string
): Promise<SgdbGameMatch[]> {
  if (isTauri()) {
    return invoke<SgdbGameMatch[]>("search_steamgriddb_games", { query });
  }

  const q = query.trim().toLowerCase();
  if (!q) return [];
  return [
    {
      id: 5276290,
      name: `${query.trim()}`,
      releaseYear: 2023,
      verified: true,
      types: ["steam"],
    },
    {
      id: 5276291,
      name: `${query.trim()} (Classic Edition)`,
      releaseYear: 2018,
      verified: false,
      types: ["custom"],
    },
  ];
}

export async function applySteamGridDbMatch(
  gameId: string,
  sgdbGameId: number,
  matchedName: string
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("apply_steamgriddb_match", {
      gameId,
      sgdbGameId,
      matchedName,
    });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) {
    throw new Error("Gioco non trovato.");
  }
  const updated: DetectedGame = {
    ...previewGamesState[idx],
    title: matchedName,
    cleanTitle: matchedName,
    steamgriddbId: sgdbGameId,
    customOverride: true,
    titleProvisional: false,
    updatedAt: Date.now(),
  };
  previewGamesState[idx] = updated;
  return updated;
}

const MAX_PREVIEW_ENV_VARS = 24;
const BLOCKED_PREVIEW_ENV_KEYS = new Set([
  "LD_PRELOAD",
  "LD_LIBRARY_PATH",
  "DYLD_INSERT_LIBRARIES",
  "DYLD_LIBRARY_PATH",
  "DYLD_FRAMEWORK_PATH",
  "DYLD_FALLBACK_LIBRARY_PATH",
  "NODE_OPTIONS",
  "PYTHONINSPECT",
  "PYTHONPATH",
  "PYTHONHOME",
  "PERL5OPT",
  "PERL5LIB",
  "RUBYOPT",
  "RUBYLIB",
  "JAVA_TOOL_OPTIONS",
  "_JAVA_OPTIONS",
  "COR_ENABLE_PROFILING",
  "COR_PROFILER",
  "COR_PROFILER_PATH",
  "CORECLR_ENABLE_PROFILING",
  "CORECLR_PROFILER",
  "CORECLR_PROFILER_PATH",
  "DOTNET_STARTUP_HOOKS",
  "ENV",
  "BASH_ENV",
  "ZDOTDIR",
  "IFS",
  "GLIBC_TUNABLES",
  "GCONV_PATH",
  "HOME",
  "HOMEDRIVE",
  "HOMEPATH",
]);

function isAllowedPreviewEnvKey(raw: string): boolean {
  const k = raw.trim();
  if (!k || k.length > 64) return false;
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(k)) return false;
  return !BLOCKED_PREVIEW_ENV_KEYS.has(k.toUpperCase());
}

function sanitizePreviewEnv(raw: Record<string, string> | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  const seen = new Map<string, string>();
  if (!raw || typeof raw !== "object") return out;
  for (const [k, v] of Object.entries(raw)) {
    if (!isAllowedPreviewEnvKey(k) || typeof v !== "string") continue;
    const key = k.trim();
    const upper = key.toUpperCase();
    const existing = seen.get(upper);
    if (existing) {
      delete out[existing];
    } else if (Object.keys(out).length >= MAX_PREVIEW_ENV_VARS) {
      continue;
    }
    seen.set(upper, key);
    out[key] = v.slice(0, 1024);
  }
  return out;
}

export async function updateGameDetails(
  payload: GameManualUpdate
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("update_game_details", {
      payload,
    });
  }

  const idx = previewGamesState.findIndex((g) => g.id === payload.id);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const current = previewGamesState[idx];
  const rawExe = payload.executablePath?.trim() ?? null;
  if (rawExe && isUncPath(rawExe)) {
    throw new Error("Percorso di rete UNC non consentito.");
  }
  const cleanExe = rawExe ? rawExe.slice(0, 520) : null;
  // Like the backend: an untouched field keeps the executable the scan found, unless the user
  // set their own
  const keepDetectedExe =
    cleanExe === null && !current.customLaunch && Boolean(current.executablePath);
  const nextNotes =
    payload.notes === undefined
      ? current.notes
      : payload.notes && payload.notes.trim()
        ? payload.notes.trim().slice(0, 8000)
        : null;
  const nextLaunchArgs =
    payload.launchArgs === undefined
      ? current.launchArgs
      : payload.launchArgs && payload.launchArgs.trim()
        ? payload.launchArgs.trim().slice(0, 400)
        : null;
  const usedProfileIds = new Set<string>();
  const nextProfiles: LaunchProfile[] =
    payload.launchProfiles === undefined
      ? current.launchProfiles ?? []
      : payload.launchProfiles
          .slice(0, 8)
          .filter((p) => p.name.trim().length > 0)
          .map((p, index) => {
            const base =
              p.id
                .trim()
                .toLowerCase()
                .replace(/[^a-z0-9-]+/g, "-")
                .replace(/^-+|-+$/g, "")
                .slice(0, 40) || `profile-${index + 1}`;
            let id = base;
            let suffix = 2;
            while (usedProfileIds.has(id.toLowerCase())) {
              id = `${base}-${suffix}`;
              suffix += 1;
            }
            usedProfileIds.add(id.toLowerCase());
            return {
              id,
              name: p.name.trim().slice(0, 48),
              executablePath:
                p.executablePath && p.executablePath.trim() && !isUncPath(p.executablePath)
                  ? p.executablePath.trim().slice(0, 520)
                  : null,
              args: p.args && p.args.trim() ? p.args.trim().slice(0, 400) : null,
              env: sanitizePreviewEnv(p.env),
              workingDir:
                p.workingDir && p.workingDir.trim() && !isUncPath(p.workingDir)
                  ? p.workingDir.trim().slice(0, 520)
                  : null,
            };
          });
  const currentActive = current.activeLaunchProfile ?? null;
  const requestedActive =
    payload.activeLaunchProfile === undefined
      ? currentActive
      : payload.activeLaunchProfile?.trim() || null;
  const matchedActive = requestedActive
    ? nextProfiles.find((p) => p.id.toLowerCase() === requestedActive.toLowerCase())?.id ?? null
    : null;
  const exeChanged = cleanExe !== current.executablePath;
  const customLaunch = Boolean(current.customLaunch) || (exeChanged && cleanExe !== null);
  const updated: DetectedGame = {
    ...current,
    title: payload.title.trim() || current.title,
    executablePath: keepDetectedExe ? current.executablePath : cleanExe,
    shortDescription: payload.shortDescription,
    genres: payload.genres,
    isFavorite: payload.isFavorite ?? current.isFavorite,
    notes: nextNotes,
    launchArgs: nextLaunchArgs,
    launchProfiles: nextProfiles,
    activeLaunchProfile: matchedActive,
    customOverride: true,
    customLaunch,
    titleProvisional: false,
    updatedAt: Date.now(),
  };
  previewGamesState[idx] = updated;
  return updated;
}

/** Saves or clears personal notes on a game's sheet without freezing automatic sync. */
export async function setGameNotes(
  gameId: string,
  notes: string | null
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_notes", { gameId, notes });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const cleaned = notes && notes.trim() ? notes.trim().slice(0, 8000) : null;
  const updated: DetectedGame = { ...previewGamesState[idx], notes: cleaned };
  previewGamesState[idx] = updated;
  return updated;
}

export async function setGameLocalCover(
  gameId: string,
  imagePath: string
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_local_cover", {
      gameId,
      imagePath,
    });
  }
  throw new Error("Selezione file locale disponibile nell'app Windows.");
}

export async function setGameFavorite(
  gameId: string,
  isFavorite: boolean
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_favorite", {
      gameId,
      isFavorite,
    });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const updated: DetectedGame = { ...previewGamesState[idx], isFavorite };
  previewGamesState[idx] = updated;
  return updated;
}

export async function setGameHidden(
  gameId: string,
  isHidden: boolean
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_hidden", { gameId, isHidden });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const updated: DetectedGame = { ...previewGamesState[idx], isHidden };
  previewGamesState[idx] = updated;
  return updated;
}

/** Sets where the user stands with a game, or clears it with `null`. */
export async function setGameStatus(
  gameId: string,
  status: GameStatus | null
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_status", { gameId, status });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const updated: DetectedGame = { ...previewGamesState[idx], status };
  previewGamesState[idx] = updated;
  return updated;
}

/** The genres a game shows: its store's and the user's, each once whatever the capitals. */
export function mergedGenres(storeGenres: string[], customGenres: string[]): string[] {
  const seen = new Set<string>();
  return [...storeGenres, ...customGenres].filter((genre) => {
    const key = genre.trim().toLowerCase();
    if (!key || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

/** Sets the genres the user gives a game besides the ones its store lists. */
export async function setGameGenres(gameId: string, genres: string[]): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_game_genres", { gameId, genres });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const own = previewGamesState[idx].genres.map((genre) => genre.toLowerCase());
  const customGenres = mergedGenres(
    [],
    genres.map((genre) => genre.trim().replace(/\s+/g, " ").slice(0, 40))
  )
    .filter((genre) => !own.includes(genre.toLowerCase()))
    .slice(0, 24);
  const updated: DetectedGame = { ...previewGamesState[idx], customGenres };
  previewGamesState[idx] = updated;
  return updated;
}

/** Asks the game's own client to uninstall it (or to show it, where that is all it takes). */
export async function uninstallGame(game: DetectedGame): Promise<void> {
  if (isTauri()) {
    await invoke<void>("uninstall_game", { gameId: game.id });
    return;
  }
  throw new Error(`Anteprima: nell'app la richiesta per ${game.title} andrebbe al client dello store.`);
}

/** Opens the folder a game is in, in the file manager. */
export async function openGameFolder(game: DetectedGame): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_game_folder", { gameId: game.id });
    return;
  }
  throw new Error(`Anteprima: nell'app si aprirebbe la cartella di ${game.title}.`);
}

/**
 * The weather at the place chosen in Settings, for the background of Home; `null` when the
 * user does not follow the weather or the service cannot be reached.
 */
export async function homeWeather(): Promise<WeatherNow | null> {
  if (isTauri()) {
    return invoke<WeatherNow | null>("home_weather");
  }
  // The browser preview contacts nothing: a place named "Neve…" or "Pioggia…" shows that
  const config = await getSettings();
  if (!config.home.weather || !config.home.place) return null;
  const name = config.home.place.name.toLowerCase();
  return { code: name.startsWith("neve") ? 73 : name.startsWith("pioggia") ? 63 : 2, isDay: true };
}

/** The places called `query`, for the user to choose the one whose weather to follow. */
export async function searchWeatherPlaces(query: string): Promise<PlaceMatch[]> {
  if (isTauri()) {
    return invoke<PlaceMatch[]>("search_weather_places", { query });
  }
  const name = query.trim();
  if (name.length < 2) return [];
  return [
    { name, region: "Piemonte, Italia", latitude: 45.07, longitude: 7.69 },
    { name, region: "Anteprima, Altrove", latitude: -33.87, longitude: 151.21 },
  ];
}

/** Opens the site the weather comes from, credited next to it. */
export async function openWeatherSource(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_weather_source");
    return;
  }
  throw new Error("Anteprima: nell'app si aprirebbe open-meteo.com nel browser.");
}

/** The stores whose deals the Store page lists. */
export const DEAL_STORES: DealStore[] = ["steam", "epic", "gog", "microsoft", "others"];

/** The Store settings as the backend would keep them. */
export function withStoreConfig(value: unknown): StoreConfig {
  const raw = (value && typeof value === "object" ? value : {}) as Partial<StoreConfig>;
  const isId = (id: unknown): id is string => typeof id === "string" && /^[A-Za-z0-9:._-]{1,120}$/.test(id);
  const hiddenStores = Array.isArray(raw.hiddenStores) ? raw.hiddenStores : [];
  const seen = new Set<string>();
  const liked = (Array.isArray(raw.liked) ? raw.liked : [])
    .filter(
      (deal): deal is LikedDeal =>
        Boolean(deal) &&
        isId(deal.id) &&
        DEAL_STORES.includes(deal.store) &&
        typeof deal.url === "string" &&
        deal.url.startsWith("https://") &&
        !seen.has(deal.id) &&
        Boolean(seen.add(deal.id))
    )
    .slice(0, 60)
    .map((deal) => ({
      id: deal.id,
      store: deal.store,
      title: String(deal.title ?? "").trim().slice(0, 160),
      url: deal.url,
      endsAt: typeof deal.endsAt === "number" ? deal.endsAt : null,
    }));
  return {
    hiddenStores: DEAL_STORES.filter((store) => hiddenStores.includes(store)),
    hiddenDeals: [...new Set((Array.isArray(raw.hiddenDeals) ? raw.hiddenDeals : []).filter(isId))].slice(0, 300),
    liked,
  };
}

/** The parts of the Home page, in Kanso's own order. */
export const HOME_SECTIONS: HomeSection[] = ["resume", "upNext", "mostPlayed", "recommendations", "deals"];
/** Most games lined up to play next. */
export const MAX_UP_NEXT = 5;

/** What the part of Home added by a plugin is called among the parts the user left out. */
export function homePluginPart(pluginId: string): HomePluginPart {
  return `plugin:${pluginId}`;
}

/** `plugin:` followed by a plugin id as the backend accepts them (2–40 of a-z, 0-9, dashes). */
function isHomePluginPart(value: unknown): value is HomePluginPart {
  return typeof value === "string" && /^plugin:[a-z0-9][a-z0-9-]{1,39}$/.test(value);
}

/** The Home settings as the backend would keep them: known names, a coarse place, five ids. */
export function withHomeConfig(value: unknown): HomeConfig {
  const raw = (value && typeof value === "object" ? value : {}) as Partial<HomeConfig>;
  const hidden = Array.isArray(raw.hidden) ? raw.hidden : [];
  const place =
    raw.place &&
    typeof raw.place.name === "string" &&
    raw.place.name.trim() !== "" &&
    Number.isFinite(raw.place.latitude) &&
    Number.isFinite(raw.place.longitude) &&
    Math.abs(raw.place.latitude) <= 90 &&
    Math.abs(raw.place.longitude) <= 180
      ? {
          name: raw.place.name.trim().slice(0, 80),
          latitude: Math.round(raw.place.latitude * 100) / 100,
          longitude: Math.round(raw.place.longitude * 100) / 100,
        }
      : null;
  const upNext = Array.isArray(raw.upNext) ? raw.upNext.filter((id): id is string => typeof id === "string" && id !== "") : [];
  // The parts plugins add: well-formed plugin ids, each once, after Kanso's own parts
  const pluginParts = [...new Set(hidden.filter(isHomePluginPart))].sort();
  return {
    hidden: [...HOME_SECTIONS.filter((section) => hidden.includes(section)), ...pluginParts],
    effects: raw.effects !== false,
    weather: raw.weather === true && place !== null,
    place,
    upNext: [...new Set(upNext)].slice(0, MAX_UP_NEXT),
  };
}

/** The parts of the side panel that can be hidden, in the order Settings lists them. */
export const HIDEABLE_SECTIONS: HideableSection[] = ["home", "store", "news", "tags"];

function withHiddenSections(value: unknown): HideableSection[] {
  const chosen = Array.isArray(value) ? value : [];
  return HIDEABLE_SECTIONS.filter((section) => chosen.includes(section));
}

export async function launchGame(
  game: DetectedGame,
  profileId?: string | null
): Promise<void> {
  if (isTauri()) {
    // The backend launches what is stored for this id, not what the webview sends
    await invoke<void>("launch_game", {
      gameId: game.id,
      profileId: profileId ?? null,
    });
    return;
  }

  throw new Error(
    `Avvio disponibile nell'applicazione desktop Windows (${game.title}).`
  );
}

export async function setActiveLaunchProfile(
  gameId: string,
  profileId: string | null
): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("set_active_launch_profile", {
      gameId,
      profileId,
    });
  }

  const idx = previewGamesState.findIndex((g) => g.id === gameId);
  if (idx === -1) throw new Error("Gioco non trovato.");
  const profiles = previewGamesState[idx].launchProfiles ?? [];
  const nextActive =
    profileId && profileId.trim() && profiles.some((p) => p.id === profileId.trim())
      ? profileId.trim()
      : null;
  const updated: DetectedGame = {
    ...previewGamesState[idx],
    activeLaunchProfile: nextActive,
  };
  previewGamesState[idx] = updated;
  return updated;
}

/**
 * Looks up what a single game still lacks (description, genres, tags, a local cover). Games
 * that are not on disk are left out of the automatic sync and completed through this.
 */
export async function completeGameDetails(game: DetectedGame): Promise<DetectedGame> {
  if (isTauri()) {
    return invoke<DetectedGame>("complete_game_details", { gameId: game.id });
  }
  return game;
}

/** Asks the game's store client to install a game that is not on disk. */
export async function installGame(game: DetectedGame): Promise<void> {
  if (isTauri()) {
    await invoke<void>("install_game", { gameId: game.id });
    return;
  }
  throw new Error(`Installazione disponibile nell'app Windows (${game.title}).`);
}

/** Stored emulator settings read back: well-formed entries only. */
function withEmulatorSettings(raw: unknown): EmulatorSetting[] {
  if (!Array.isArray(raw)) return [];
  const texts = (value: unknown): string[] =>
    Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];
  return raw
    .filter((entry): entry is Record<string, unknown> => typeof entry === "object" && entry !== null)
    .filter((entry) => typeof entry.id === "string" && entry.id.trim() !== "")
    .map((entry) => ({
      id: String(entry.id).trim(),
      name: typeof entry.name === "string" ? entry.name : "",
      exePath: typeof entry.exePath === "string" ? entry.exePath : "",
      folders: texts(entry.folders),
      extensions: texts(entry.extensions),
      args: typeof entry.args === "string" ? entry.args : "",
    }));
}

/**
 * The emulators on this PC: the ones Kanso found and the ones added in Settings, each with
 * the folders its games are read from. Their games come with the library (`platform:
 * "emulator"`, `platformAppId` naming the emulator).
 */
export async function listEmulators(): Promise<EmulatorInfo[]> {
  if (isTauri()) {
    return invoke<EmulatorInfo[]>("list_emulators");
  }
  // The preview's samples, or the emulators a page put in `__KANSO_PREVIEW_EMULATORS__`
  // before the app loaded (an empty list: a PC with none), as for the games
  const supplied = (globalThis as { __KANSO_PREVIEW_EMULATORS__?: unknown })
    .__KANSO_PREVIEW_EMULATORS__;
  const found = Array.isArray(supplied) ? (supplied as EmulatorInfo[]) : PREVIEW_MOCK_EMULATORS;
  const config = await getSettings();
  const added: EmulatorInfo[] = config.emulators
    .filter((setting) => !found.some((known) => known.id === setting.id))
    .map((setting) => ({
      id: setting.id,
      name: setting.name || setting.id,
      systems: "",
      exePath: setting.exePath,
      folders: setting.folders.map((path) => ({ path, fromEmulator: false })),
      addedByUser: true,
      version: null,
    }));
  return [...found, ...added];
}

/** Opens the emulator itself, with no game. */
export async function launchEmulator(emulator: EmulatorInfo): Promise<void> {
  if (isTauri()) {
    await invoke<void>("launch_emulator", { emulatorId: emulator.id });
    return;
  }
  throw new Error(`Avvio disponibile nell'applicazione desktop Windows (${emulator.name}).`);
}

/** What Kanso recognises an executable as; `null` for a program it does not know. */
export async function identifyEmulator(exePath: string): Promise<EmulatorIdentity | null> {
  if (isTauri()) {
    return invoke<EmulatorIdentity | null>("identify_emulator", { exePath });
  }
  const file = exePath.replace(/\\/g, "/").split("/").pop()?.toLowerCase() ?? "";
  if (file.startsWith("dolphin")) {
    return { id: "dolphin", name: "Dolphin", systems: "GameCube · Wii", extensions: ["iso", "rvz", "gcz", "wbfs"], args: '-b -e "{rom}"' };
  }
  return null;
}

export async function pickEmulatorExecutable(): Promise<string | null> {
  if (!isTauri()) return null;
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Windows", extensions: ["exe"] }],
  });
  return typeof selected === "string" && selected.trim().length > 0 ? selected : null;
}

export async function pickCustomFolder(): Promise<string | null> {
  if (!isTauri()) return null;

  const selected = await open({
    directory: true,
    multiple: false,
  });

  return typeof selected === "string" && selected.trim().length > 0
    ? selected
    : null;
}

export async function pickExecutableFile(): Promise<string | null> {
  if (!isTauri()) return null;

  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Windows", extensions: ["exe"] }],
  });

  return typeof selected === "string" && selected.trim().length > 0
    ? selected
    : null;
}

export async function pickCoverImageFile(): Promise<string | null> {
  if (!isTauri()) return null;

  const selected = await open({
    directory: false,
    multiple: false,
    filters: [
      {
        name: "PNG, JPEG, WebP",
        extensions: ["png", "jpg", "jpeg", "webp"],
      },
    ],
  });

  return typeof selected === "string" && selected.trim().length > 0
    ? selected
    : null;
}

/* ------------------------------------------------------------------ deals */

const dealsInFlight = new Map<string, Promise<DealsPage>>();

/**
 * A page of a store's current discounts, from 1: Steam and GOG a page at a time, for `query`;
 * Epic and the other shops whole, as their only page. `country` (ISO code) selects regional
 * prices; the backend reuses a page for half an hour unless `forceRefresh`, which also reads
 * the store's later pages afresh. A request still pending is shared only by callers with the
 * same `scope`: the backend reads the language and the stores left out from the saved
 * settings, so a caller for whom they changed asks again.
 */
export async function fetchDealsPage(
  store: DealStore,
  page: number,
  query: DealQuery,
  country: string,
  forceRefresh = false,
  scope = ""
): Promise<DealsPage> {
  if (!isTauri()) {
    return previewDealsPage(store, page, query);
  }
  const key = JSON.stringify([store, page, query, country.trim().toUpperCase(), scope]);
  if (!forceRefresh) {
    const pending = dealsInFlight.get(key);
    if (pending) return pending;
  }
  const request = invoke<DealsPage>("fetch_deals_page", { store, page, query, country, forceRefresh }).finally(() => {
    if (dealsInFlight.get(key) === request) {
      dealsInFlight.delete(key);
    }
  });
  if (!forceRefresh) {
    dealsInFlight.set(key, request);
  }
  return request;
}

/** What some liked Steam games are on offer at now: the ones no longer discounted are left out. */
export async function fetchSteamDeals(appids: string[], country: string): Promise<Deal[]> {
  if (!isTauri()) {
    return PREVIEW_MOCK_DEALS.filter((deal) => deal.steamAppid !== null && appids.includes(deal.steamAppid));
  }
  return invoke<Deal[]>("fetch_steam_deals", { appids, country });
}

/** Opens a deal's page in the store's own app when it is installed, else in the default browser. */
export async function openStorePage(url: string): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_store_page", { url });
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

/* ----------------------------------------------------------------- themes */

function readPreviewThemes(): Theme[] {
  try {
    const raw = localStorage.getItem(PREVIEW_THEMES_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    // Themes saved by an earlier version lack the newer sections; one saved before the
    // format marker was kept is of format 2 at most
    return Array.isArray(parsed)
      ? (parsed as ThemeInput[]).map((stored) =>
          withThemeDefaults({ ...stored, kansoTheme: stored.kansoTheme ?? 2 })
        )
      : [];
  } catch {
    return [];
  }
}

function writePreviewThemes(themes: Theme[]): void {
  try {
    // With the marker of the format, as the backend writes its files
    localStorage.setItem(
      PREVIEW_THEMES_KEY,
      JSON.stringify(themes.map((theme) => ({ kansoTheme: THEME_FORMAT_VERSION, ...theme })))
    );
  } catch {
    // Preview only: themes simply won't survive a reload
  }
}

/** Themes installed by the user, plus a warning per invalid file in the themes folder. */
export async function listThemes(): Promise<{
  themes: Theme[];
  warnings: string[];
}> {
  if (isTauri()) {
    return invoke<{ themes: Theme[]; warnings: string[] }>("list_themes");
  }
  return { themes: readPreviewThemes(), warnings: [] };
}

/**
 * Stores a theme made in the editor. `replaceId` overwrites that installed theme; without
 * it a new theme is created.
 */
export async function saveTheme(
  theme: Theme,
  replaceId: string | null
): Promise<Theme> {
  if (isTauri()) {
    return invoke<Theme>("save_theme", { theme, replaceId });
  }
  const themes = readPreviewThemes();
  const slug =
    theme.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "theme";
  let id = replaceId ?? slug;
  for (let n = 2; !replaceId && themes.some((t) => t.id === id); n += 1) {
    id = `${slug}-${n}`;
  }
  const saved: Theme = { ...theme, id };
  writePreviewThemes([...themes.filter((t) => t.id !== id), saved]);
  return saved;
}

export async function deleteTheme(id: string): Promise<void> {
  if (isTauri()) {
    await invoke<void>("delete_theme", { id });
    return;
  }
  writePreviewThemes(readPreviewThemes().filter((t) => t.id !== id));
}

/** Lets the user pick a theme file and installs it. `null` if the dialog was cancelled. */
export async function importThemeFromFile(): Promise<Theme | null> {
  if (!isTauri()) return null;
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Kanso theme", extensions: ["json"] }],
  });
  if (typeof selected !== "string" || !selected.trim()) return null;
  return invoke<Theme>("import_theme", { path: selected });
}

function downloadJsonInBrowser(filename: string, data: unknown): void {
  const blob = new Blob([`${JSON.stringify(data, null, 2)}\n`], {
    type: "application/json;charset=utf-8",
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

function pickJsonTextInBrowser(): Promise<string | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".json,application/json";
    input.oncancel = () => resolve(null);
    input.onchange = () => {
      const file = input.files?.[0];
      if (!file) {
        resolve(null);
        return;
      }
      file
        .text()
        .then(resolve)
        .catch(() => resolve(null));
    };
    input.click();
  });
}

/** Lets the user choose where to write `theme`. `false` if the dialog was cancelled. */
export async function exportThemeToFile(theme: Theme): Promise<boolean> {
  const fileName =
    theme.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "theme";
  if (!isTauri()) {
    const { id: _id, ...portable } = theme;
    downloadJsonInBrowser(`${fileName}.kanso-theme.json`, {
      kansoTheme: THEME_FORMAT_VERSION,
      ...portable,
    });
    return true;
  }
  const path = await save({
    defaultPath: `${fileName}.kanso-theme.json`,
    filters: [{ name: "Kanso theme", extensions: ["json"] }],
  });
  if (!path) return false;
  await invoke<void>("export_theme", { theme, path });
  return true;
}

export async function openThemesFolder(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_themes_folder");
  }
}

/* ----------------------------------------------------- backup & collections */

export async function exportBackupToFile(): Promise<BackupSummary | null> {
  const stamp = new Date().toISOString().slice(0, 10);
  const defaultName = `kanso-backup-${stamp}.kanso-backup.json`;
  if (!isTauri()) {
    const cfg = await getSettings();
    const redacted: AppConfig = { ...cfg, steamgriddbApiKey: "" };
    const themes = readPreviewThemes().map(({ id: _id, ...rest }) => ({
      kansoTheme: THEME_FORMAT_VERSION,
      ...rest,
    }));
    const sessions = previewSessions(previewGamesState);
    downloadJsonInBrowser(defaultName, {
      kansoBackup: 1,
      createdAt: Date.now(),
      appVersion: APP_VERSION,
      config: redacted,
      games: previewGamesState,
      playSessions: sessions,
      themes,
    });
    return {
      gamesCount: previewGamesState.length,
      sessionsCount: sessions.length,
      themesCount: themes.length,
      collectionsCount: redacted.collections.length,
    };
  }
  const path = await save({
    defaultPath: defaultName,
    filters: [{ name: "Kanso backup", extensions: ["json"] }],
  });
  if (!path) return null;
  return invoke<BackupSummary>("export_backup", { path });
}

export async function importBackupFromFile(): Promise<BackupImportReport | null> {
  if (!isTauri()) {
    const text = await pickJsonTextInBrowser();
    if (!text) return null;
    const parsed = JSON.parse(text) as {
      kansoBackup?: number;
      config?: Partial<AppConfig>;
      games?: DetectedGame[];
      themes?: ThemeInput[];
    };
    if (!parsed || parsed.kansoBackup !== 1) {
      throw new Error("Invalid backup file");
    }
    const local = await getSettings();
    const existingColIds = new Set(local.collections.map((c) => c.id).filter(Boolean));
    const incomingCols = (parsed.config?.collections ?? []).map((col) => {
      if (col.id && existingColIds.has(col.id)) return { ...col, id: "" };
      if (col.id) existingColIds.add(col.id);
      return col;
    });
    const merged = await saveSettings({
      ...DEFAULT_CONFIG,
      ...parsed.config,
      steamgriddbApiKey: local.steamgriddbApiKey || parsed.config?.steamgriddbApiKey || "",
      collections: withCollections([...local.collections, ...incomingCols]),
    } as AppConfig);
    let gamesImported = 0;
    if (Array.isArray(parsed.games)) {
      const byId = new Map(previewGamesState.map((g, i) => [g.id, i]));
      for (const incoming of parsed.games) {
        if (!incoming || typeof incoming.id !== "string" || typeof incoming.title !== "string") continue;
        const idx = byId.get(incoming.id);
        if (idx !== undefined) {
          gamesImported += 1;
          const cur = previewGamesState[idx];
          previewGamesState[idx] = {
            ...cur,
            isFavorite: cur.isFavorite || Boolean(incoming.isFavorite),
            isHidden: cur.isHidden || Boolean(incoming.isHidden),
            status: cur.status ?? incoming.status ?? null,
            notes: cur.notes ?? incoming.notes ?? null,
            customGenres: [...new Set([...cur.customGenres, ...(incoming.customGenres ?? [])])],
          };
        } else if (incoming.coverPath?.startsWith("https://")) {
          gamesImported += 1;
          byId.set(incoming.id, previewGamesState.length);
          previewGamesState.push({ ...incoming, isInstalled: false, executablePath: null });
        }
      }
    }
    let themesImported = 0;
    if (Array.isArray(parsed.themes)) {
      for (const th of parsed.themes) {
        if (th && typeof th.name === "string" && th.colors) {
          await saveTheme(withThemeDefaults(th), null);
          themesImported += 1;
        }
      }
    }
    return {
      gamesImported,
      sessionsImported: 0,
      themesImported,
      collectionsImported: merged.collections.length,
      config: merged,
    };
  }
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Kanso backup", extensions: ["json"] }],
  });
  if (typeof selected !== "string" || !selected.trim()) return null;
  return invoke<BackupImportReport>("import_backup", { path: selected });
}

export async function exportCollectionsToFile(
  collections: CustomCollection[]
): Promise<boolean> {
  const clean = withCollections(collections);
  if (!isTauri()) {
    downloadJsonInBrowser("collections.kanso-collections.json", {
      kansoCollections: 1,
      collections: clean,
    });
    return true;
  }
  const path = await save({
    defaultPath: "collections.kanso-collections.json",
    filters: [{ name: "Kanso collections", extensions: ["json"] }],
  });
  if (!path) return false;
  await invoke<number>("export_collections", { path, collections: clean });
  return true;
}

export async function importCollectionsFromFile(): Promise<AppConfig | null> {
  if (!isTauri()) {
    const text = await pickJsonTextInBrowser();
    if (!text) return null;
    const raw = JSON.parse(text) as unknown;
    const list = Array.isArray(raw)
      ? raw
      : raw && typeof raw === "object" && Array.isArray((raw as { collections?: unknown }).collections)
        ? (raw as { collections: unknown[] }).collections
        : null;
    if (!list) throw new Error("Invalid collections JSON");
    const cfg = await getSettings();
    const existingIds = new Set(cfg.collections.map((c) => c.id).filter(Boolean));
    const incoming = list.map((item) => {
      if (item && typeof item === "object") {
        const obj = item as Record<string, unknown>;
        if (typeof obj.id === "string" && obj.id && existingIds.has(obj.id)) {
          return { ...obj, id: "" };
        }
        if (typeof obj.id === "string" && obj.id) existingIds.add(obj.id);
      }
      return item;
    });
    return saveSettings({
      ...cfg,
      collections: withCollections([...cfg.collections, ...incoming]),
    });
  }
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Kanso collections", extensions: ["json"] }],
  });
  if (typeof selected !== "string" || !selected.trim()) return null;
  return invoke<AppConfig>("import_collections", { path: selected });
}

/* ----------------------------------------------------------------- window */

export type WindowAction = "minimize" | "toggleMaximize" | "close";

/** The title bar is drawn by Kanso: its buttons drive the native window. */
export async function windowAction(action: WindowAction): Promise<void> {
  if (!isTauri()) return;
  const appWindow = getCurrentWindow();
  if (action === "minimize") await appWindow.minimize();
  else if (action === "toggleMaximize") await appWindow.toggleMaximize();
  else await appWindow.close();
}

/**
 * Reports whether the window is maximized, now and whenever it is resized (snapping and
 * double-clicking the title bar maximize it without going through Kanso's button).
 * Resolves to the function that stops watching.
 */
export async function watchWindowMaximized(
  onChange: (isMaximized: boolean) => void
): Promise<() => void> {
  if (!isTauri()) return () => {};
  const appWindow = getCurrentWindow();
  const sync = () => {
    appWindow
      .isMaximized()
      .then(onChange)
      .catch(() => {});
  };
  sync();
  return appWindow.onResized(sync);
}

/**
 * Reports whether Kanso currently occupies the full screen (either maximized or OS fullscreen).
 * Outside Tauri, mirrors browser fullscreen or a maximized browser viewport.
 */
export async function watchWindowExpanded(
  onChange: (isExpanded: boolean) => void
): Promise<() => void> {
  if (!isTauri()) {
    const syncBrowser = () => {
      const fullscreen = Boolean(document.fullscreenElement);
      const fillsScreen =
        typeof window.screen?.availWidth === "number" &&
        window.screen.availWidth > 0 &&
        window.innerWidth >= window.screen.availWidth - 40 &&
        window.innerHeight >= window.screen.availHeight - 120;
      onChange(fullscreen || fillsScreen);
    };
    syncBrowser();
    window.addEventListener("resize", syncBrowser);
    document.addEventListener("fullscreenchange", syncBrowser);
    return () => {
      window.removeEventListener("resize", syncBrowser);
      document.removeEventListener("fullscreenchange", syncBrowser);
    };
  }
  const appWindow = getCurrentWindow();
  const sync = () => {
    Promise.all([
      appWindow.isMaximized().catch(() => false),
      appWindow.isFullscreen().catch(() => false),
    ])
      .then(([maximized, fullscreen]) => onChange(Boolean(maximized || fullscreen)))
      .catch(() => {});
  };
  sync();
  return appWindow.onResized(sync);
}

/* ------------------------------------------------------------ big picture */

/**
 * Whether Kanso is in Big Picture: it may have started there. The preview starts there with
 * `?big-picture` in its address.
 */
export async function isBigPicture(): Promise<boolean> {
  if (isTauri()) return invoke<boolean>("is_big_picture");
  return new URLSearchParams(window.location.search).has("big-picture");
}

/** Puts the window in full screen for Big Picture, or back as it was. */
export async function setBigPicture(enabled: boolean): Promise<void> {
  if (isTauri()) await invoke("set_big_picture", { enabled });
}

/** What the PC can be asked for from the menu of Big Picture. */
export async function getPowerActions(): Promise<PowerAction[]> {
  if (isTauri()) return invoke<PowerAction[]>("power_actions");
  return ["sleep", "restart", "shutDown"];
}

/** Puts the PC to sleep, restarts it or shuts it down, once the user has said yes. */
export async function runPowerAction(action: PowerAction): Promise<void> {
  if (isTauri()) await invoke("run_power_action", { action });
}

/** The preview has a volume of its own, which nobody hears. */
let previewVolume: PcVolume = { percent: 45, muted: false };

/** How loud the PC is and how it is connected. */
export async function getPcStatus(): Promise<PcStatus> {
  if (isTauri()) return invoke<PcStatus>("pc_status");
  return { volume: previewVolume, network: "wired" };
}

/** Sets the volume of the PC; resolves to what it became. */
export async function setPcVolume({ percent, muted }: PcVolume): Promise<PcVolume> {
  if (isTauri()) return invoke<PcVolume>("set_pc_volume", { percent, muted });
  previewVolume = { percent, muted };
  return previewVolume;
}

/** Whether a game has a window to go back to at this moment: the lists of what is running are behind. */
export async function isGameOpen(gameId: string): Promise<boolean> {
  if (isTauri()) return invoke<boolean>("is_game_open", { gameId });
  return false;
}

/** Puts a game that is open back in front of Kanso. */
export async function returnToGame(gameId: string): Promise<void> {
  if (isTauri()) await invoke("return_to_game", { gameId });
}

/**
 * Asks a game to close and resolves to whether it did: it may have a question of its own, or not
 * listen. `byForce` ends it without asking, and what was not saved is lost.
 */
export async function closeGame(gameId: string, byForce: boolean): Promise<boolean> {
  if (isTauri()) return invoke<boolean>("close_game", { gameId, byForce });
  return true;
}

/**
 * Reports that Big Picture was asked for from outside (a shortcut, another program), and
 * which game started from it is open, `null` once it closes. Resolves to the function that
 * stops watching.
 */
export async function watchBigPicture(handlers: {
  onOpen: () => void;
  onPlaying: (gameId: string | null) => void;
}): Promise<() => void> {
  if (!isTauri()) return () => {};
  const stops = await Promise.all([
    listen("big-picture:open", () => handlers.onOpen()),
    listen<string | null>("big-picture:playing", (ev) => handlers.onPlaying(ev.payload)),
  ]);
  return () => stops.forEach((stop) => stop());
}

/**
 * Reports the presses of the Guide button of the controller while Kanso is in front, when the
 * user wants it heard: with a game in front it is the backend that brings Kanso back. Resolves
 * to the function that stops watching.
 */
export async function watchGuideButton(onPress: () => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  return listen("big-picture:guide", () => onPress());
}

/** The addresses the webview loads the pictures from; the backend gives them as local files. */
function withArtUrls(art: BigPictureArt): BigPictureArt {
  return {
    ...art,
    hero: resolveCoverUrl(art.hero, art.updatedAt),
    logo: resolveCoverUrl(art.logo, art.updatedAt),
  };
}

/**
 * The wide pictures and the logos known of `gameIds`, the most urgent first. The others are
 * looked for in the background, in that order, and arrive through {@link watchBigPictureArt}.
 * `large`: the screen shows the larger pictures better than the small ones.
 */
export async function getBigPictureArt(gameIds: string[], large: boolean): Promise<BigPictureArt[]> {
  if (isTauri()) {
    return (await invoke<BigPictureArt[]>("big_picture_art", { gameIds, large })).map(withArtUrls);
  }
  return previewGamesState.filter((game) => gameIds.includes(game.id)).map(previewArt);
}

/** Reports the pictures of a game as they are found. Resolves to the function that stops watching. */
export async function watchBigPictureArt(onArt: (art: BigPictureArt) => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  return listen<BigPictureArt>("big-picture:art", (ev) => onArt(withArtUrls(ev.payload)));
}

/* ------------------------------------------------- play time & achievements */

/** Play sessions that started at or after `sinceMs`, oldest first. */
export async function getPlaySessions(sinceMs: number): Promise<PlaySession[]> {
  if (isTauri()) {
    return invoke<PlaySession[]>("get_play_sessions", { sinceMs });
  }
  return previewSessions(previewGamesState).filter((s) => s.startedAt >= sinceMs);
}

/** The achievements Steam lists for a game; `null` when there is nothing to show. */
/* ------------------------------------------------------------------- news */

/** The user's choice of news sources as the backend would keep it: plain ids, each once. */
function withNewsSources(value: unknown): string[] | null {
  if (!Array.isArray(value)) return null;
  return [...new Set(value.filter((id): id is string => typeof id === "string" && /^[a-z0-9-]{1,40}$/.test(id)))];
}

/** Most feeds a user can add by hand. */
export const MAX_CUSTOM_FEEDS = 12;

/** The last labels of host names that are not public sites, as the backend lists them. */
const LOCAL_HOST_ENDINGS = ["localhost", "local", "localdomain", "internal", "lan", "home", "corp", "invalid", "test"];

/**
 * Whether `url` can be a feed's address, as the backend judges it: `https://` in lower case,
 * a public host name (letters, digits and dashes, ending in letters: not an address in
 * numbers, not a local name) with neither a user name nor a port, nothing odd after it.
 */
export function isFeedUrl(url: string): boolean {
  if (!/^https:\/\/[^\s/?#@:"<>\\]+\.[^\s/?#@:"<>\\]+([/?#][^\s"<>\\]*)?$/.test(url) || url.length > 300) {
    return false;
  }
  // The host as the backend reads it: only A-Z are lowered, no other letter passes for one
  const host = url.slice(8).split(/[/?#]/)[0].replace(/[A-Z]/g, (letter) => letter.toLowerCase());
  const labels = host.split(".");
  const last = labels[labels.length - 1];
  return (
    host.length <= 253 &&
    labels.every((label) => /^[a-z0-9-]{1,63}$/.test(label) && !label.startsWith("-") && !label.endsWith("-")) &&
    /^[a-z]{2,}$/.test(last) &&
    !LOCAL_HOST_ENDINGS.includes(last) &&
    host !== "home.arpa" &&
    !host.endsWith(".home.arpa")
  );
}

/** The feeds added by hand as the backend would keep them. */
function withNewsFeeds(value: unknown): CustomFeed[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  return value
    .filter((feed): feed is CustomFeed => Boolean(feed) && typeof feed.url === "string")
    .map((feed) => ({
      name: String(feed.name ?? "").trim().slice(0, 40),
      url: feed.url.trim(),
      topic: feed.topic === "hardware" ? ("hardware" as const) : ("gaming" as const),
    }))
    .filter((feed) => isFeedUrl(feed.url) && !seen.has(feed.url) && Boolean(seen.add(feed.url)))
    .map((feed) => ({ ...feed, name: feed.name || feed.url.replace(/^https:\/\/(www\.|feeds?\.|rss\.)?/, "").split("/")[0] }))
    .slice(0, MAX_CUSTOM_FEEDS);
}

/** Every site whose feed Kanso can read. */
export async function newsSources(): Promise<NewsSourceInfo[]> {
  if (isTauri()) {
    return invoke<NewsSourceInfo[]>("news_sources");
  }
  return PREVIEW_NEWS_SOURCES;
}

function previewNewsSourcesInUse(): string[] {
  let chosen: string[] | null = null;
  let language = "it";
  try {
    const saved = JSON.parse(localStorage.getItem(BROWSER_STORAGE_KEY) ?? "{}");
    chosen = withNewsSources(saved.newsSources);
    if (typeof saved.language === "string") language = saved.language;
  } catch {
    // Nothing saved yet: the language's own sources
  }
  if (chosen) return chosen;
  const own = PREVIEW_NEWS_SOURCES.filter((source) => source.lang === language);
  return (own.length > 0 ? own : PREVIEW_NEWS_SOURCES.filter((source) => source.lang === "en")).map((source) => source.id);
}

/**
 * The latest PC gaming and hardware news from the sources the user keeps, newest first. The
 * backend reuses its last answer for twenty minutes unless `forceRefresh`.
 */
export async function fetchNews(forceRefresh = false): Promise<NewsReport> {
  if (isTauri()) {
    return invoke<NewsReport>("fetch_news", { forceRefresh });
  }
  const inUse = previewNewsSourcesInUse();
  return { items: PREVIEW_NEWS.filter((item) => inUse.includes(item.source)), failedSources: [], fetchedAt: Date.now() };
}

/** Opens an article, or a source's site, in the default browser. */
export async function openNewsLink(url: string): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_news_link", { url });
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

/* ------------------------------------------------------------------- DLSS */

/** The browser preview's own games with DLSS: changed by the buttons, forgotten on reload. */
const previewDlss: Record<string, DlssLibrary[]> = JSON.parse(JSON.stringify(PREVIEW_DLSS));

function previewDlssOnline(): boolean {
  try {
    return JSON.parse(localStorage.getItem(BROWSER_STORAGE_KEY) ?? "{}").dlssUpdates === true;
  } catch {
    return false;
  }
}

function previewDlssStatus(): DlssStatus {
  const online = previewDlssOnline();
  return {
    online,
    latest: online ? PREVIEW_DLSS_LATEST : null,
    checkedAt: online ? Date.now() : null,
    downloaded: [],
    games: Object.entries(previewDlss).map(([gameId, libraries]) => ({
      gameId,
      title: PREVIEW_MOCK_GAMES.find((game) => game.id === gameId)?.title ?? gameId,
      libraries,
    })),
    error: null,
  };
}

/**
 * The versions of the DLSS libraries a game carries, read from the files in its folder.
 * Nothing is downloaded or changed. Empty for a game without DLSS or not on disk.
 */
export async function gameDlss(game: DetectedGame): Promise<DlssLibrary[]> {
  if (isTauri()) {
    return invoke<DlssLibrary[]>("game_dlss", { gameId: game.id });
  }
  return previewDlss[game.id] ?? [];
}

/**
 * DLSS across the library: the games that carry it and, when the user turned the setting on,
 * NVIDIA's newest version. With the setting off nobody is contacted.
 */
export async function dlssStatus(refresh = false): Promise<DlssStatus> {
  if (isTauri()) {
    return invoke<DlssStatus>("dlss_status", { refresh });
  }
  return previewDlssStatus();
}

/** Downloads the libraries of NVIDIA's newest version to this PC (only with the setting on). */
export async function dlssDownload(): Promise<DlssStatus> {
  if (isTauri()) {
    return invoke<DlssStatus>("dlss_download");
  }
  return { ...previewDlssStatus(), downloaded: ["superResolution", "frameGeneration", "rayReconstruction"] };
}

/** Brings a game's DLSS libraries up to date from a source, keeping the originals. */
export async function dlssUpdate(game: { id: string }, source: DlssSource): Promise<DlssChange> {
  if (isTauri()) {
    return invoke<DlssChange>("dlss_update", { gameId: game.id, source });
  }
  const own = previewDlss[game.id] ?? [];
  const donor = source.kind === "game" ? (previewDlss[source.gameId] ?? []) : [];
  let changed = 0;
  const libraries = own.map((library) => {
    const offered =
      source.kind === "nvidia"
        ? PREVIEW_DLSS_LATEST
        : source.kind === "game"
          ? donor.filter((entry) => entry.part === library.part).map((entry) => entry.version).sort(compareDotted).pop()
          : PREVIEW_DLSS_LATEST;
    if (!offered || compareDotted(offered, library.version) <= 0) return library;
    changed += library.copies;
    return { ...library, version: offered, replaced: true };
  });
  if (changed === 0) throw "Nessuna libreria da aggiornare: il gioco ha già questa versione o una più recente";
  // Copies that are now at the same version are one line, as the real reader lists them
  const merged: DlssLibrary[] = [];
  for (const library of libraries) {
    const same = merged.find((entry) => entry.part === library.part && entry.version === library.version);
    if (same) {
      same.copies += library.copies;
      same.replaced = same.replaced || library.replaced;
    } else {
      merged.push({ ...library });
    }
  }
  previewDlss[game.id] = merged;
  return { changed, libraries: merged };
}

/** Puts back the libraries a game shipped with. */
export async function dlssRestore(game: { id: string }): Promise<DlssChange> {
  if (isTauri()) {
    return invoke<DlssChange>("dlss_restore", { gameId: game.id });
  }
  const before = previewDlss[game.id] ?? [];
  previewDlss[game.id] = JSON.parse(JSON.stringify(PREVIEW_DLSS[game.id] ?? []));
  return { changed: before.filter((library) => library.replaced).length, libraries: previewDlss[game.id] };
}

/** Lets the user choose a DLSS library they downloaded themselves. */
export async function pickDlssLibrary(): Promise<string | null> {
  if (!isTauri()) return "C:\\Anteprima\\nvngx_dlss.dll";
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "NVIDIA DLSS", extensions: ["dll"] }],
  });
  return typeof selected === "string" && selected.trim().length > 0 ? selected : null;
}

/** Opens NVIDIA's page of the DLSS libraries, credited where they are downloaded from. */
export async function openDlssSource(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_dlss_source");
    return;
  }
  window.open("https://github.com/NVIDIA/DLSS", "_blank", "noopener,noreferrer");
}

/** Compares two versions written as numbers and dots: "3.7.10" comes before "310.2.1". */
export function compareDotted(a: string, b: string): number {
  const left = a.split(".").map(Number);
  const right = b.split(".").map(Number);
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const difference = (left[index] || 0) - (right[index] || 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

export async function getGameAchievements(
  game: DetectedGame
): Promise<GameAchievements | null> {
  if (isTauri()) {
    return invoke<GameAchievements | null>("get_game_achievements", { gameId: game.id });
  }
  return previewAchievements(game);
}

/**
 * Reports the ids of the games Kanso sees running, now and whenever that changes. Resolves
 * to the function that stops watching.
 */
export async function watchRunningGames(
  onChange: (gameIds: string[]) => void
): Promise<() => void> {
  if (!isTauri()) return () => {};
  let eventSeen = false;
  let disposed = false;
  const unlisten = await listen<string[]>("playtime:running", (ev) => {
    eventSeen = true;
    if (!disposed) onChange(ev.payload);
  });
  invoke<string[]>("get_running_games")
    .then((ids) => {
      if (!eventSeen && !disposed) onChange(ids);
    })
    .catch(() => {});
  return () => {
    disposed = true;
    unlisten();
  };
}

/* ---------------------------------------------------------------- plugins */

/** Every available plugin, plus a warning per folder that is not a valid plugin. */
export async function listPlugins(): Promise<{
  plugins: PluginInfo[];
  warnings: string[];
}> {
  if (isTauri()) {
    return invoke<{ plugins: PluginInfo[]; warnings: string[] }>("list_plugins");
  }
  const config = await getSettings();
  return { plugins: previewPlugins(config.plugins), warnings: [] };
}

/**
 * Lets the user pick a plugin's `plugin.json` and reads it without installing, so they can
 * see what it is and which hosts it contacts first. `null` if the dialog was cancelled.
 */
export async function pickPluginToInstall(): Promise<
  { path: string; preview: PluginPreview } | null
> {
  if (!isTauri()) return null;
  const selected = await open({
    directory: false,
    multiple: false,
    filters: [{ name: "Kanso plugin (plugin.json)", extensions: ["json"] }],
  });
  if (typeof selected !== "string" || !selected.trim()) return null;
  const preview = await invoke<PluginPreview>("inspect_plugin", { path: selected });
  return { path: selected, preview };
}

/** Installs the plugin at `path` and switches it on. Resolves to the settings as saved. */
export async function installPlugin(path: string): Promise<AppConfig> {
  if (!isTauri()) return getSettings();
  return invoke<AppConfig>("install_plugin", { path });
}

/** Removes a plugin the user installed. Resolves to the settings as saved. */
export async function removePlugin(id: string): Promise<AppConfig> {
  if (!isTauri()) return getSettings();
  return invoke<AppConfig>("remove_plugin", { id });
}

export async function openPluginsFolder(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_plugins_folder");
  }
}

/** What a plugin shows in a game's sheet; `force` asks again instead of using the cache. */
export async function pluginGameData(
  pluginId: string,
  game: DetectedGame,
  force = false
): Promise<GameDataAnswer> {
  if (isTauri()) {
    return invoke<GameDataAnswer>("plugin_game_data", {
      pluginId,
      gameId: game.id,
      force,
    });
  }
  return previewGameData(pluginId, game);
}

/**
 * What a plugin adds to the Home page; `force` asks again instead of using the cache. The
 * backend refuses a plugin that is off, adds nothing to Home, or whose part the user left out.
 */
export async function pluginHomeData(pluginId: string, force = false): Promise<HomeDataAnswer> {
  if (isTauri()) {
    return invoke<HomeDataAnswer>("plugin_home_data", { pluginId, force });
  }
  const answer = previewHomeData(pluginId, previewGamesState);
  try {
    const staged = JSON.parse(localStorage.getItem(PREVIEW_HOME_PARTS_KEY) ?? "{}")[pluginId];
    if (!staged || typeof staged !== "object") return answer;
    // `delayMs` stages a plugin that takes its time to answer
    const { delayMs, ...over } = staged as Partial<HomeDataAnswer> & { delayMs?: unknown };
    if (typeof delayMs === "number" && delayMs > 0) {
      await new Promise((resolve) => window.setTimeout(resolve, delayMs));
    }
    return { ...answer, ...over };
  } catch {
    return answer;
  }
}

/** The labels plugins have for the game cards, by game id. */
export async function pluginBadges(): Promise<Record<string, BadgeEntry[]>> {
  if (isTauri()) {
    return invoke<Record<string, BadgeEntry[]>>("plugin_badges");
  }
  const config = await getSettings();
  const labelled = previewPlugins(config.plugins).filter((p) => p.enabled && p.showBadge);
  const badges: Record<string, BadgeEntry[]> = {};
  for (const game of previewGamesState) {
    const entries = labelled.flatMap((plugin) => {
      const badge = previewGameData(plugin.id, game).data?.badge;
      return badge
        ? [
            {
              pluginId: plugin.id,
              pluginName: plugin.name,
              text: badge.text,
              label: badge.label ?? null,
              tooltip: badge.tooltip ?? null,
            },
          ]
        : [];
    });
    if (entries.length > 0) badges[game.id] = entries;
  }
  return badges;
}

/** Calls `onChange` whenever a plugin produced a new label. Resolves to the unsubscriber. */
export async function watchPluginBadges(onChange: () => void): Promise<() => void> {
  if (!isTauri()) return () => {};
  return listen("plugins:badges-updated", () => onChange());
}

export async function runPluginCommand(
  pluginId: string,
  commandId: string
): Promise<PluginView> {
  if (isTauri()) {
    return invoke<PluginView>("run_plugin_command", { pluginId, commandId });
  }
  return previewCommand(previewGamesState);
}

/** Opens a link shown by a plugin in the default browser (`https` only). */
export async function openPluginLink(url: string): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_plugin_link", { url });
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}

/* ----------------------------------------------------------- app updates */

const previewProgressListeners = new Set<(progress: UpdateProgress) => void>();
let previewUpdateCancelled = false;

function nextPreviewVersion(current: string): string {
  const [maj = 0, min = 0, pat = 0] = current
    .split(".")
    .map((part) => Number.parseInt(part, 10) || 0);
  return `${maj}.${min}.${pat + 1}`;
}

function previewSampleUpdate(): AppUpdateInfo | null {
  const custom = (globalThis as { __KANSO_PREVIEW_UPDATE__?: AppUpdateInfo | null })
    .__KANSO_PREVIEW_UPDATE__;
  if (custom !== undefined) return custom;
  if (
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).has("previewUpdate")
  ) {
    const next = nextPreviewVersion(APP_VERSION);
    return {
      currentVersion: APP_VERSION,
      version: next,
      name: `Kanso ${next}`,
      notes: [
        "- **Aggiornamenti direttamente in app.** Kanso verifica le nuove versioni su GitHub, verifica l'impronta SHA-256 del file scaricato e avvia l'aggiornamento senza uscire dall'app.",
        "- **Finestra in tema.** La proposta di aggiornamento segue i colori, i caratteri, gli angoli e le animazioni del tema selezionato.",
        "- Miglioramenti minori alla stabilità e tempi di avvio più rapidi.",
      ].join("\n"),
      publishedAt: new Date().toISOString(),
      releaseUrl: "https://github.com/SpheralComa441/Kanso/releases",
      installerKind: "nsis",
      assetName: `Kanso_${next}_x64-setup.exe`,
      assetSize: 7_450_000,
    };
  }
  return null;
}

/** Checks GitHub Releases for a newer stable version of Kanso. */
export async function checkForUpdate(force = false): Promise<UpdateCheckResult> {
  if (isTauri()) {
    return invoke<UpdateCheckResult>("check_for_update", { force });
  }
  return {
    currentVersion: APP_VERSION,
    checkedAt: Date.now(),
    update: previewSampleUpdate(),
  };
}

/**
 * Downloads, verifies (SHA-256), and starts the installer for `version`.
 * On Windows, Kanso exits once the installer launches and reopens on the new version.
 */
export async function installAppUpdate(version: string): Promise<void> {
  if (isTauri()) {
    await invoke<void>("install_app_update", { version });
    return;
  }
  previewUpdateCancelled = false;
  const total = previewSampleUpdate()?.assetSize ?? 7_450_000;
  for (let step = 0; step <= 10; step++) {
    if (previewUpdateCancelled) {
      throw new Error("CANCELLED");
    }
    const downloaded = Math.round((total * step) / 10);
    const phase = step === 10 ? "verifying" : "downloading";
    for (const listener of previewProgressListeners) {
      listener({ phase, downloaded, total });
    }
    await new Promise((resolve) => window.setTimeout(resolve, 120));
  }
  throw new Error("PREVIEW_ONLY");
}

/** Signals an in-progress update download to stop cleanly. */
export async function cancelAppUpdate(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("cancel_app_update");
    return;
  }
  previewUpdateCancelled = true;
}

/** Opens the verified GitHub release page in the user's browser. */
export async function openReleasePage(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_release_page");
    return;
  }
  const url =
    previewSampleUpdate()?.releaseUrl ??
    "https://github.com/SpheralComa441/Kanso/releases";
  window.open(url, "_blank", "noopener,noreferrer");
}

/** Subscribes to live download / verification / install progress events. */
export async function watchUpdateProgress(
  onProgress: (progress: UpdateProgress) => void
): Promise<() => void> {
  if (isTauri()) {
    return listen<UpdateProgress>("updater:progress", (event) => onProgress(event.payload));
  }
  previewProgressListeners.add(onProgress);
  return () => {
    previewProgressListeners.delete(onProgress);
  };
}

/* ----------------------------------------------------- catalog export & cards */

/** Lets the user choose a directory (e.g. working directory or auto-backup location). */
export async function pickDirectoryPath(defaultPath?: string | null): Promise<string | null> {
  if (!isTauri()) return null;
  const selected = await open({
    directory: true,
    multiple: false,
    defaultPath: defaultPath?.trim() || undefined,
  });
  return typeof selected === "string" && selected.trim().length > 0 ? selected : null;
}

function escapeCsvCellPreview(raw: string): string {
  const sanitized = /^[=+\-@\t\r]/.test(raw) ? `'${raw}` : raw;
  return /[",\r\n]/.test(sanitized) ? `"${sanitized.replace(/"/g, '""')}"` : sanitized;
}

function escapeMdCellPreview(raw: string): string {
  return raw.replace(/\\/g, "\\\\").replace(/\|/g, "\\|").replace(/\r?\n/g, " ").trim();
}

function formatPreviewGames(
  options: ExportLibraryOptions,
  gameIds?: string[] | null
): { content: string; count: number } {
  const cols = options.columns.length > 0 ? options.columns : [...DEFAULT_EXPORT_COLUMNS];
  let selected = previewGamesState;
  if (Array.isArray(gameIds)) {
    const byId = new Map(previewGamesState.map((g) => [g.id, g]));
    selected = gameIds
      .map((id) => byId.get(id))
      .filter((g): g is DetectedGame => Boolean(g));
  }
  const filtered = selected.filter(
    (g) => (options.includeHidden || !g.isHidden) && (!options.installedOnly || g.isInstalled)
  );
  const allGenres = (g: DetectedGame) =>
    [...g.genres, ...(g.customGenres ?? [])].filter((s) => s.trim().length > 0);
  const valueOf = (g: DetectedGame, col: string): string => {
    switch (col) {
      case "title":
        return g.title;
      case "platform":
        return g.platform;
      case "status":
        return g.status ?? "—";
      case "playtime": {
        const mins = g.playtimeMinutes ?? 0;
        if (mins === 0) return "0m";
        const h = Math.floor(mins / 60);
        const m = mins % 60;
        return h > 0 && m > 0 ? `${h}h ${m}m` : h > 0 ? `${h}h` : `${m}m`;
      }
      case "genres": {
        const combined = allGenres(g);
        return combined.length > 0 ? combined.join(", ") : "—";
      }
      case "tags":
        return g.tags.length > 0 ? g.tags.join(", ") : "—";
      case "lastPlayed":
        return g.lastPlayedAt ? new Date(g.lastPlayedAt).toISOString().slice(0, 10) : "—";
      case "playCount":
        return String(g.playCount);
      case "installed":
        return g.isInstalled ? "Sì" : "No";
      case "favorite":
        return g.isFavorite ? "Sì" : "No";
      case "version":
        return g.version?.trim() || "—";
      case "notes":
        return (g.notes ?? "").replace(/[\r\n]/g, " ");
      default:
        return "";
    }
  };
  if (options.format === "json") {
    const rows = filtered.map((g) => {
      const obj: Record<string, unknown> = { id: g.id };
      for (const col of cols) {
        switch (col) {
          case "title":
            obj[col] = g.title;
            break;
          case "platform":
            obj[col] = g.platform;
            break;
          case "status":
            obj[col] = g.status ?? null;
            break;
          case "playtime":
            obj[col] = g.playtimeMinutes ?? 0;
            break;
          case "genres":
            obj[col] = allGenres(g);
            break;
          case "tags":
            obj[col] = [...g.tags];
            break;
          case "lastPlayed":
            obj[col] = g.lastPlayedAt ?? null;
            break;
          case "playCount":
            obj[col] = g.playCount;
            break;
          case "installed":
            obj[col] = g.isInstalled;
            break;
          case "favorite":
            obj[col] = g.isFavorite;
            break;
          case "version":
            obj[col] = g.version ?? null;
            break;
          case "notes":
            obj[col] = g.notes ?? null;
            break;
          default:
            obj[col] = null;
            break;
        }
      }
      return obj;
    });
    return { content: JSON.stringify(rows, null, 2) + "\n", count: filtered.length };
  }
  if (options.format === "csv") {
    const header = cols.map(escapeCsvCellPreview).join(",");
    const body = filtered
      .map((g) =>
        cols
          .map((col) =>
            col === "playtime"
              ? String(g.playtimeMinutes ?? 0)
              : escapeCsvCellPreview(valueOf(g, col))
          )
          .join(",")
      )
      .join("\n");
    return { content: `${header}\n${body}\n`, count: filtered.length };
  }
  const title = options.collectionName?.trim()
    ? `# ${options.collectionName.trim()} — Kanso`
    : "# Libreria Kanso";
  const countLine = `Totale giochi: **${filtered.length}**`;
  const header = `| ${cols.map(escapeMdCellPreview).join(" | ")} |`;
  const sep = `| ${cols.map(() => "---").join(" | ")} |`;
  const rows = filtered.map(
    (g) => `| ${cols.map((col) => escapeMdCellPreview(valueOf(g, col))).join(" | ")} |`
  );
  return { content: [title, "", countLine, "", header, sep, ...rows, ""].join("\n"), count: filtered.length };
}

export async function previewLibraryExport(
  options: ExportLibraryOptions,
  gameIds?: string[] | null
): Promise<{ content: string; count: number }> {
  if (isTauri()) {
    return invoke<{ content: string; count: number }>("preview_library_export", {
      options,
      gameIds: gameIds ?? null,
    });
  }
  return formatPreviewGames(options, gameIds);
}

export async function exportLibraryToFile(
  options: ExportLibraryOptions,
  gameIds?: string[] | null
): Promise<number | null> {
  const ext = options.format === "csv" ? "csv" : options.format === "json" ? "json" : "md";
  const slug = (options.collectionName?.trim() || "kanso-library")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "") || "kanso-library";
  const defaultName = `${slug}.${ext}`;

  if (!isTauri()) {
    const { content, count } = formatPreviewGames(options, gameIds);
    const payload = options.format === "csv" ? `\uFEFF${content}` : content;
    const mime =
      options.format === "csv"
        ? "text/csv;charset=utf-8"
        : options.format === "json"
          ? "application/json;charset=utf-8"
          : "text/markdown;charset=utf-8";
    const blob = new Blob([payload], { type: mime });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = defaultName;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    return count;
  }

  const filterName =
    options.format === "csv" ? "CSV" : options.format === "json" ? "JSON" : "Markdown";
  const path = await save({
    defaultPath: defaultName,
    filters: [{ name: filterName, extensions: [ext] }],
  });
  if (!path) return null;
  return invoke<number>("export_library", { path, options, gameIds: gameIds ?? null });
}

export async function formatGameCard(
  gameId: string,
  includeNotes = false
): Promise<string> {
  if (isTauri()) {
    return invoke<string>("format_game_card", { gameId, includeNotes });
  }
  const game = previewGamesState.find((g) => g.id === gameId);
  if (!game) throw new Error("Gioco non trovato.");
  const lines = [`### ${game.title}${game.isFavorite ? " ★" : ""} — ${game.platform}`];
  const meta: string[] = [];
  if (game.status) meta.push(`Status: ${game.status}`);
  if (game.playtimeMinutes) {
    const h = Math.floor(game.playtimeMinutes / 60);
    const m = game.playtimeMinutes % 60;
    meta.push(`Playtime: ${h > 0 && m > 0 ? `${h}h ${m}m` : h > 0 ? `${h}h` : `${m}m`}`);
  }
  if (meta.length > 0) lines.push(meta.join(" · "));
  const combinedGenres = [...game.genres, ...(game.customGenres ?? [])].filter(
    (s) => s.trim().length > 0
  );
  if (combinedGenres.length > 0) lines.push(`Genres: ${combinedGenres.join(", ")}`);
  if (includeNotes && game.notes?.trim()) {
    const quoted = game.notes
      .trim()
      .split(/\r?\n/)
      .map((line) => `> ${line}`)
      .join("\n");
    lines.push("", quoted);
  }
  return lines.join("\n");
}

/* ----------------------------------------------------- automatic snapshots */

const PREVIEW_AUTOBACKUPS_KEY = "kanso.browser_preview.auto_backups";

function readPreviewAutoBackups(): AutoBackupEntry[] {
  try {
    const raw = localStorage.getItem(PREVIEW_AUTOBACKUPS_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(parsed) ? (parsed as AutoBackupEntry[]) : [];
  } catch {
    return [];
  }
}

export async function listAutoBackupSnapshots(): Promise<AutoBackupEntry[]> {
  if (isTauri()) {
    return invoke<AutoBackupEntry[]>("list_auto_backup_snapshots");
  }
  return readPreviewAutoBackups();
}

export async function runAutoBackupNow(): Promise<AutoBackupEntry | null> {
  if (isTauri()) {
    return invoke<AutoBackupEntry | null>("run_auto_backup_now");
  }
  const cfg = await getSettings();
  const maxKeep = Math.min(30, Math.max(2, cfg.autoBackup?.maxSnapshots ?? 5));
  const createdAt = Date.now();
  const fileName = `kanso-auto-${createdAt}.kanso-backup.json`;
  const entry: AutoBackupEntry = {
    fileName,
    path: `backups/${fileName}`,
    createdAt,
    sizeBytes: Math.max(2048, JSON.stringify(previewGamesState).length),
  };
  const next = [entry, ...readPreviewAutoBackups()].slice(0, maxKeep);
  try {
    localStorage.setItem(PREVIEW_AUTOBACKUPS_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota in preview
  }
  return entry;
}

export async function openAutoBackupFolder(): Promise<void> {
  if (isTauri()) {
    await invoke<void>("open_auto_backup_folder");
  }
}

export async function restoreAutoBackupSnapshot(path: string): Promise<BackupImportReport> {
  if (isTauri()) {
    return invoke<BackupImportReport>("import_backup", { path });
  }
  const config = await getSettings();
  return {
    gamesImported: previewGamesState.length,
    sessionsImported: 0,
    themesImported: 0,
    collectionsImported: config.collections.length,
    config,
  };
}

/* ------------------------------------------------------ plugin batch queue */

const previewBatchListeners = new Set<(status: PluginBatchStatus) => void>();
let previewBatchStatus: PluginBatchStatus = {
  running: false,
  done: 0,
  total: 0,
  currentPluginId: null,
  currentGameTitle: null,
};
let previewBatchTimer: number | null = null;

export async function getPluginBatchStatus(): Promise<PluginBatchStatus> {
  if (isTauri()) {
    return invoke<PluginBatchStatus>("get_plugin_batch_status");
  }
  return { ...previewBatchStatus };
}

export async function startPluginBatchFill(): Promise<PluginBatchStatus> {
  if (isTauri()) {
    return invoke<PluginBatchStatus>("start_plugin_batch_fill");
  }
  if (previewBatchTimer !== null) {
    window.clearInterval(previewBatchTimer);
    previewBatchTimer = null;
  }
  const cfg = await getSettings();
  const activePlugin = previewPlugins(cfg.plugins).find(
    (p) => p.enabled && (p.showBadge || p.gameDetails)
  );
  if (!activePlugin) {
    previewBatchStatus = {
      running: false,
      done: 0,
      total: 0,
      currentPluginId: null,
      currentGameTitle: null,
    };
    for (const listener of previewBatchListeners) listener({ ...previewBatchStatus });
    return { ...previewBatchStatus };
  }
  const games = previewGamesState.filter((g) => !g.isHidden && g.isInstalled).slice(0, 6);
  const total = Math.max(1, games.length);
  let step = 0;
  previewBatchStatus = {
    running: true,
    done: 0,
    total,
    currentPluginId: activePlugin.id,
    currentGameTitle: games[0]?.title ?? null,
  };
  for (const listener of previewBatchListeners) listener({ ...previewBatchStatus });
  previewBatchTimer = window.setInterval(() => {
    step += 1;
    if (step >= total) {
      if (previewBatchTimer !== null) {
        window.clearInterval(previewBatchTimer);
        previewBatchTimer = null;
      }
      previewBatchStatus = {
        running: false,
        done: total,
        total,
        currentPluginId: null,
        currentGameTitle: null,
      };
    } else {
      previewBatchStatus = {
        running: true,
        done: step,
        total,
        currentPluginId: activePlugin.id,
        currentGameTitle: games[step]?.title ?? null,
      };
    }
    for (const listener of previewBatchListeners) listener({ ...previewBatchStatus });
  }, 350);
  return { ...previewBatchStatus };
}

export async function watchPluginBatchProgress(
  onProgress: (status: PluginBatchStatus) => void
): Promise<() => void> {
  if (isTauri()) {
    return listen<PluginBatchStatus>("plugins:batch-progress", (ev) => onProgress(ev.payload));
  }
  previewBatchListeners.add(onProgress);
  return () => {
    previewBatchListeners.delete(onProgress);
  };
}


