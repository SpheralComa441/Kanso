import { Suspense, lazy, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUpDown,
  Bookmark,
  Check,
  CloudDownload,
  Download,
  EyeOff,
  FilePlus2,
  History,
  LayoutGrid,
  Pencil,
  Plus,
  Star,
  X,
} from "lucide-react";
import { ApiKeyBanner } from "./components/ApiKeyBanner";
import type { CategoryKind } from "./components/CategoryGrid";
import { FilterChip } from "./components/FilterChip";
import { ambienceFor, isSouthernTimeZone, type WeatherNow } from "./lib/ambience";
import { likedEndingSoon } from "./lib/deals";
import { useGamepadNavigation } from "./lib/useGamepadNavigation";
import { useHomePlugins } from "./lib/useHomePlugins";
import { GameList } from "./components/GameList";
import { Header, type PluginCommandEntry, type ViewMode } from "./components/Header";
import type { PluginCommandRun } from "./components/PluginCommandDialog";
import type { SettingsSection } from "./components/SettingsModal";
import { Sidebar, type MainView } from "./components/Sidebar";
import { STATUS_LABEL_KEYS, StatusIcon } from "./components/StatusIcon";
import { TopNav } from "./components/TopNav";
import {
  I18nProvider,
  detectLanguage,
  isLanguageCode,
  useI18n,
  type LanguageCode,
} from "./i18n";
import {
  DEFAULT_BIG_PICTURE,
  DEFAULT_EXPORT_COLUMNS,
  checkForUpdate,
  completeGameDetails,
  completeLibraryInBackground,
  getSettings,
  installGame,
  isBigPicture,
  isCustomExecutableGame,
  isRunningInTauri,
  launchEmulator,
  launchGame,
  listEmulators,
  listPlugins,
  listThemes,
  pluginBadges,
  removeCustomExecutable,
  runPluginCommand,
  saveSettings,
  saveTheme,
  scanGames,
  setActiveLaunchProfile,
  setBigPicture,
  setGameFavorite,
  setGameHidden,
  homeWeather,
  openGameFolder,
  openWeatherSource,
  quitApp,
  uninstallGame,
  setGameGenres,
  setGameNotes,
  mergedGenres,
  setGameStatus,
  subscribeToGameBatchUpdates,
  subscribeToGameRemovals,
  subscribeToGameUpdates,
  syncLibraryMetadata,
  watchBigPicture,
  watchMenuBar,
  watchPluginBadges,
  watchRunningGames,
  watchWindowExpanded,
  withExportDefaults,
} from "./lib/backend";
import {
  EMPTY_FILTERS,
  COLLECTION_KEYS,
  LIBRARY_SORTS,
  SORT_LABEL_KEYS,
  activeFilterCount,
  applyLibraryFilters,
  canonicalGenreKey,
  countLibrary,
  countSmartCollection,
  evaluateSmartCollection,
  filtersFromCollection,
  genreKey,
  hasActiveFilters,
  hasAdvancedCollectionRules,
  hasCategory,
  isInScope,
  libraryScope,
  readUiPreference,
  recountCategories,
  slugifyCollectionId,
  smartCollectionPool,
  sortGamesByTitle,
  summarizeGenres,
  summarizeTags,
  writeUiPreference,
  type LibraryCollection,
  type LibraryFilters,
} from "./lib/library";
import {
  isEmulated,
  offeredPlatforms,
  platformLabel,
  sourceGroupLabel,
  uninstallMode,
  sourceOf,
  setPluginLibraryNames,
} from "./lib/platforms";
import { CARD_INFO_DEFAULT } from "./lib/cardInfo";
import { gamesToUpdate, loadDlssStatus, useDlssStatus } from "./lib/dlss";
import { loadFeatures, useFeatures } from "./lib/features";
import { isMac } from "./lib/platform";
import {
  DEFAULT_ACCESSIBILITY,
  applyTheme,
  offeredGroups,
  offeredPages,
  resolveTheme,
} from "./lib/themes";
import type {
  AccessibilityConfig,
  AddCustomExecutableResult,
  AnimationsChoice,
  AppConfig,
  BadgeEntry,
  CustomCollection,
  DetectedGame,
  EmulatorInfo,
  GameSource,
  GameStatus,
  LibrarySort,
  PluginInfo,
  ScanReport,
  Theme,
  UpdateCheckResult,
  HomeConfig,
  StoreConfig,
} from "./types/game";

const BigPicture = lazy(() => import("./components/bigpicture/BigPicture"));
const CategoryGrid = lazy(() =>
  import("./components/CategoryGrid").then((m) => ({ default: m.CategoryGrid }))
);
const HomeView = lazy(() =>
  import("./components/HomeView").then((m) => ({ default: m.HomeView }))
);
const StoreView = lazy(() =>
  import("./components/StoreView").then((m) => ({ default: m.StoreView }))
);
const NewsView = lazy(() =>
  import("./components/NewsView").then((m) => ({ default: m.NewsView }))
);
const StatsView = lazy(() =>
  import("./components/StatsView").then((m) => ({ default: m.StatsView }))
);
const EmulatorsView = lazy(() =>
  import("./components/EmulatorsView").then((m) => ({ default: m.EmulatorsView }))
);
const GameDetail = lazy(() =>
  import("./components/GameDetail").then((m) => ({ default: m.GameDetail }))
);
const PluginCommandDialog = lazy(() =>
  import("./components/PluginCommandDialog").then((m) => ({ default: m.PluginCommandDialog }))
);
const SettingsModal = lazy(() =>
  import("./components/SettingsModal").then((m) => ({ default: m.SettingsModal }))
);
const ThemeEditor = lazy(() =>
  import("./components/ThemeEditor").then((m) => ({ default: m.ThemeEditor }))
);
const EditGameModal = lazy(() =>
  import("./components/EditGameModal").then((m) => ({ default: m.EditGameModal }))
);
const UpdateModal = lazy(() =>
  import("./components/UpdateModal").then((m) => ({ default: m.UpdateModal }))
);
const CommandPalette = lazy(() =>
  import("./components/CommandPalette").then((m) => ({ default: m.CommandPalette }))
);
const SmartCollectionModal = lazy(() =>
  import("./components/SmartCollectionModal").then((m) => ({ default: m.SmartCollectionModal }))
);
const ExportLibraryModal = lazy(() =>
  import("./components/ExportLibraryModal").then((m) => ({ default: m.ExportLibraryModal }))
);
const AddLocalGameModal = lazy(() =>
  import("./components/AddLocalGameModal").then((m) => ({ default: m.AddLocalGameModal }))
);

const INITIAL_CONFIG: AppConfig = {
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

const SIDEBAR_PREF_KEY = "kanso.ui.sidebar";
const VIEW_MODE_PREF_KEY = "kanso.ui.viewMode";
const MAIN_VIEW_PREF_KEY = "kanso.ui.mainView";
const INSTALLED_ONLY_PREF_KEY = "kanso.ui.installedOnly";

/** Loads the settings, decides the interface language and hosts the translated shell. */
export function App() {
  const [config, setConfig] = useState<AppConfig>(INITIAL_CONFIG);
  const [settingsLoaded, setSettingsLoaded] = useState(false);
  // Until the settings arrive (and on first run) follow the OS language
  const [detectedLanguage] = useState<LanguageCode>(detectLanguage);

  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        let [loaded] = await Promise.all([getSettings(), loadFeatures().catch(() => {})]);
        if (!isLanguageCode(loaded.language)) {
          // First run: remember the detected language so the backend (tray menu, error
          // messages, metadata language) uses it too
          loaded = await saveSettings({ ...loaded, language: detectedLanguage });
        }
        if (mounted) setConfig(loaded);
      } catch {
        // Proceed with defaults
      } finally {
        if (mounted) setSettingsLoaded(true);
      }
    })();
    return () => {
      mounted = false;
    };
  }, [detectedLanguage]);

  const lang = isLanguageCode(config.language) ? config.language : detectedLanguage;

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  return (
    <I18nProvider lang={lang}>
      <Shell
        config={config}
        onConfigChange={setConfig}
        settingsLoaded={settingsLoaded}
      />
    </I18nProvider>
  );
}

interface ShellProps {
  config: AppConfig;
  onConfigChange: (config: AppConfig) => void;
  settingsLoaded: boolean;
}

function Shell({ config, onConfigChange, settingsLoaded }: ShellProps) {
  const { t, lang, plural } = useI18n();
  const tRef = useRef(t);
  tRef.current = t;
  const commandSeqRef = useRef(0);
  const [report, setReport] = useState<ScanReport>({ games: [], warnings: [] });
  const [isScanning, setIsScanning] = useState(true);
  const [isSyncingMetadata, setIsSyncingMetadata] = useState(false);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [settingsEverOpened, setSettingsEverOpened] = useState(false);
  // The category Settings opens on when it is opened for something in particular
  const [settingsSection, setSettingsSection] = useState<SettingsSection | null>(null);
  const [isPaletteOpen, setIsPaletteOpen] = useState(false);
  const [collectionModalState, setCollectionModalState] = useState<{
    collection: CustomCollection | null;
  } | null>(null);
  const [isExportModalOpen, setIsExportModalOpen] = useState(false);
  const [isAddExeModalOpen, setIsAddExeModalOpen] = useState(false);
  const openSettings = (section: SettingsSection | null = null) => {
    if (themeEditorBase) return;
    setIsPaletteOpen(false);
    setDetailGameId(null);
    setEditingGameId(null);
    commandSeqRef.current += 1;
    setCommandRun(null);
    setCollectionModalState(null);
    setIsExportModalOpen(false);
    setIsAddExeModalOpen(false);
    setSettingsEverOpened(true);
    setSettingsSection(section);
    setIsSettingsOpen(true);
  };
  const openAddExeModal = () => {
    if (themeEditorBase) return;
    setIsPaletteOpen(false);
    setDetailGameId(null);
    setEditingGameId(null);
    commandSeqRef.current += 1;
    setCommandRun(null);
    setIsSettingsOpen(false);
    setCollectionModalState(null);
    setIsExportModalOpen(false);
    setIsAddExeModalOpen(true);
  };
  const [detailGameId, setDetailGameId] = useState<string | null>(null);
  const [detailEverOpened, setDetailEverOpened] = useState(false);
  useEffect(() => {
    if (detailGameId) setDetailEverOpened(true);
  }, [detailGameId]);
  const [editingGameId, setEditingGameId] = useState<string | null>(null);
  const [bannerDismissed, setBannerDismissed] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  /** The emulators of this PC, as the last scan found them. */
  const [emulators, setEmulators] = useState<EmulatorInfo[]>([]);
  /** They were read once: until then nobody knows whether this PC has any. */
  const [emulatorsRead, setEmulatorsRead] = useState(false);
  /** The emulator whose page is open in the Emulators section. */
  const [openEmulatorId, setOpenEmulatorId] = useState<string | null>(null);
  useEffect(() => {
    if (emulatorsRead && openEmulatorId && !emulators.some((e) => e.id === openEmulatorId)) {
      setOpenEmulatorId(null);
    }
  }, [emulatorsRead, emulators, openEmulatorId]);
  const [filters, setFilters] = useState<LibraryFilters>(EMPTY_FILTERS);
  const [librarySort, setLibrarySort] = useState<LibrarySort>("title");
  const [activeCollectionId, setActiveCollectionId] = useState<string | null>(null);
  const [isSavingCollection, setIsSavingCollection] = useState(false);
  const [newCollectionName, setNewCollectionName] = useState("");
  /** The page the user chose; what is on screen is `mainView`, further down. */
  const [chosenView, setMainView] = useState<MainView>(() =>
    readUiPreference(
      MAIN_VIEW_PREF_KEY,
      ["home", "store", "news", "library", "stats", "emulators", "genres", "tags"],
      "library"
    )
  );
  /** The global switch: games that are not on disk are left out of every list. */
  const [installedOnly, setInstalledOnly] = useState(
    () => readUiPreference(INSTALLED_ONLY_PREF_KEY, ["on", "off"], "off") === "on"
  );
  const [isSidebarOpen, setIsSidebarOpen] = useState(
    () => readUiPreference(SIDEBAR_PREF_KEY, ["open", "closed"], "open") === "open"
  );
  const [viewMode, setViewMode] = useState<ViewMode>(() =>
    readUiPreference(VIEW_MODE_PREF_KEY, ["grid", "list"], "grid")
  );
  const [launchingId, setLaunchingId] = useState<string | null>(null);
  const [statusNotice, setStatusNotice] = useState<{
    text: string;
    tone: "error" | "success" | "info";
  } | null>(null);
  const showStatus = useCallback(
    (text: string, tone: "error" | "success" | "info" = "error") => {
      setStatusNotice({ text, tone });
    },
    []
  );
  const setStatusMessage = useCallback(
    (next: string | null) => {
      setStatusNotice(next ? { text: next, tone: "error" } : null);
    },
    []
  );
  const dismissNotice = useCallback(() => setStatusNotice(null), []);
  useEffect(() => {
    if (!statusNotice || statusNotice.tone === "error") return;
    const timer = window.setTimeout(() => setStatusNotice(null), 4500);
    return () => window.clearTimeout(timer);
  }, [statusNotice]);
  const [userThemes, setUserThemes] = useState<Theme[]>([]);
  const [themeWarnings, setThemeWarnings] = useState<string[]>([]);
  /** The installed themes were read once: until then the saved theme may not be the one on screen. */
  const [themesLoaded, setThemesLoaded] = useState(false);
  /** Theme shown but not saved: a selection in Settings or a draft in the editor. */
  const [previewTheme, setPreviewTheme] = useState<Theme | null>(null);
  const [themeEditorBase, setThemeEditorBase] = useState<Theme | null>(null);
  /** Accessibility choices being tried in Settings, before they are saved. */
  const [previewAccessibility, setPreviewAccessibility] =
    useState<AccessibilityConfig | null>(null);
  /** The level of animations being tried in Settings, before it is saved. */
  const [previewAnimations, setPreviewAnimations] = useState<AnimationsChoice | null>(null);
  // What is being tried belongs to Settings or to the editor and ends with them, also when
  // something else closes them (the palette opens a game or a page over Settings)
  useEffect(() => {
    if (!isSettingsOpen && themeEditorBase === null) {
      setPreviewTheme(null);
      setPreviewAccessibility(null);
      setPreviewAnimations(null);
    }
  }, [isSettingsOpen, themeEditorBase]);
  const [plugins, setPlugins] = useState<PluginInfo[]>([]);
  /** The list of plugins was read once: until then nobody knows which ones there are. */
  const [pluginsListed, setPluginsListed] = useState(false);
  const [pluginWarnings, setPluginWarnings] = useState<string[]>([]);
  /** Short labels plugins have for the game cards, by game id. */
  const [badges, setBadges] = useState<Record<string, BadgeEntry[]>>({});
  const [runningIds, setRunningIds] = useState<ReadonlySet<string>>(new Set());
  const [commandRun, setCommandRun] = useState<PluginCommandRun | null>(null);
  const [updateCheck, setUpdateCheck] = useState<UpdateCheckResult | null>(null);
  const [isCheckingUpdate, setIsCheckingUpdate] = useState(false);
  const [updateCheckError, setUpdateCheckError] = useState<string | null>(null);
  const [isUpdateModalOpen, setIsUpdateModalOpen] = useState(false);
  const startupUpdateChecked = useRef(false);
  /** Big Picture is on; `null` until the window says whether Kanso started in it. */
  const [isBig, setIsBig] = useState<boolean | null>(null);
  /** The game started from Big Picture that is open now. */
  const [playingId, setPlayingId] = useState<string | null>(null);
  const playingRef = useRef(playingId);
  playingRef.current = playingId;
  /** The list of what is running is some seconds behind: a game known to have closed leaves it at once. */
  const onGameClosed = useCallback((gameId: string) => {
    setPlayingId((now) => (now === gameId ? null : now));
    setRunningIds((prev) => (prev.has(gameId) ? new Set([...prev].filter((id) => id !== gameId)) : prev));
  }, []);
  const editingThemeOrSettings = useRef(false);
  editingThemeOrSettings.current =
    isSettingsOpen ||
    themeEditorBase !== null ||
    editingGameId !== null ||
    collectionModalState !== null ||
    isExportModalOpen ||
    isAddExeModalOpen ||
    isPaletteOpen ||
    // There the update waits in the menu: its dialog is not made for a controller
    isBig !== false;
  const mainRef = useRef<HTMLElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);
  const configRef = useRef(config);
  configRef.current = config;
  const configSaveSeq = useRef(0);

  /* ---------------------------------------------------------------- updates */

  const openUpdateDialog = useCallback(() => {
    setIsUpdateModalOpen(true);
  }, []);

  const runUpdateCheck = useCallback(
    async (manual: boolean) => {
      setIsCheckingUpdate(true);
      if (manual) setUpdateCheckError(null);
      try {
        const result = await checkForUpdate(manual);
        setUpdateCheck(result);
        setUpdateCheckError(null);
        if (
          result.update &&
          (manual ||
            (result.update.version !== config.skippedUpdateVersion &&
              !editingThemeOrSettings.current))
        ) {
          setIsUpdateModalOpen(true);
        }
      } catch (err) {
        if (manual) {
          setUpdateCheckError(
            typeof err === "string"
              ? err
              : err instanceof Error
                ? err.message
                : tRef.current("update.failed")
          );
        }
      } finally {
        setIsCheckingUpdate(false);
      }
    },
    [config.skippedUpdateVersion]
  );

  // Automatic check once the saved settings and selected theme are applied on screen
  useEffect(() => {
    if (!settingsLoaded || !themesLoaded || startupUpdateChecked.current) return;
    if (!config.checkForUpdates) {
      startupUpdateChecked.current = true;
      return;
    }
    const timer = window.setTimeout(() => {
      if (startupUpdateChecked.current) return;
      startupUpdateChecked.current = true;
      void runUpdateCheck(false);
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [settingsLoaded, themesLoaded, config.checkForUpdates, runUpdateCheck]);

  const handleSkipUpdateVersion = useCallback(
    async (version: string) => {
      setIsUpdateModalOpen(false);
      try {
        const saved = await saveSettings({
          ...configRef.current,
          language: lang,
          skippedUpdateVersion: version,
        });
        configRef.current = saved;
        onConfigChange(saved);
      } catch {
        // The modal is already dismissed even if saving fails
      }
    },
    [lang, onConfigChange]
  );

  /* ------------------------------------------------------------------ theme */

  const reloadThemes = useCallback(async () => {
    try {
      const { themes, warnings } = await listThemes();
      setUserThemes(themes);
      setThemeWarnings(warnings);
      return themes;
    } catch {
      return [];
    }
  }, []);

  useEffect(() => {
    void reloadThemes().finally(() => setThemesLoaded(true));
  }, [reloadThemes]);

  // A theme file may have been dropped in by hand since startup
  useEffect(() => {
    if (isSettingsOpen) void reloadThemes();
  }, [isSettingsOpen, reloadThemes]);

  const savedTheme = useMemo(
    () => resolveTheme(config.themeId, userThemes),
    [config.themeId, userThemes]
  );
  /** The theme on screen: the saved one, or the one being tried in Settings or the editor. */
  const activeTheme = previewTheme ?? savedTheme;
  // Before the effects of what is drawn below run: the background of Home reads its colors
  // from the page, and must find those of this theme
  useLayoutEffect(() => {
    applyTheme(
      activeTheme,
      previewAccessibility ?? config.accessibility,
      previewAnimations ?? config.animations
    );
  }, [
    activeTheme,
    previewAccessibility,
    config.accessibility,
    previewAnimations,
    config.animations,
  ]);

  /** Whether Kanso currently fills the screen (maximized or fullscreen). */
  const [isWindowExpanded, setIsWindowExpanded] = useState(false);
  useEffect(() => {
    let active = true;
    let stopWatching: (() => void) | null = null;
    void watchWindowExpanded((expanded) => {
      if (active) setIsWindowExpanded(expanded);
    }).then((stop) => {
      if (active) stopWatching = stop;
      else stop();
    });
    return () => {
      active = false;
      stopWatching?.();
    };
  }, []);

  // What the libraries the plugins bring are called: every name of a platform drawn below
  // reads it, so it is set here, while rendering, before anything below draws
  const libraryNames = useMemo(
    () =>
      new Map(
        plugins.flatMap((plugin): [string, string][] =>
          plugin.library ? [[plugin.id, plugin.library.name]] : []
        )
      ),
    [plugins]
  );
  setPluginLibraryNames(libraryNames);

  // What the side panel offers besides the library: the pages and groups the theme lists,
  // less what the user hid in Settings. Entries and links are drawn from this alone
  const hiddenSections = config.hiddenSections;
  // The Emulators page is the only one that lists the games emulators run: while there are
  // emulators, or such games, it stays offered whatever the theme lists. Until the first
  // scan has said, the page is kept for who was left on it, and not shown to anyone else
  const hasEmulation = emulatorsRead
    ? emulators.length > 0 || report.games.some(isEmulated)
    : chosenView === "emulators";
  const navPages = useMemo(
    () => offeredPages(activeTheme.nav, hiddenSections, hasEmulation),
    [activeTheme.nav, hiddenSections, hasEmulation]
  );
  const navGroups = useMemo(
    () => offeredGroups(activeTheme.nav, hiddenSections),
    [activeTheme.nav, hiddenSections]
  );
  // A page the user hid, or one the theme does not list, is not a place to be left on:
  // the library takes over. The same goes for the tiles of genres and tags
  const viewOffered =
    chosenView === "library" ||
    (chosenView === "genres" || chosenView === "tags"
      ? navGroups.includes(chosenView)
      : navPages.includes(chosenView));
  /** The page on screen: the one the user chose, while the panel offers it. */
  const mainView: MainView = viewOffered ? chosenView : "library";
  // The library becomes the place the user is in, and where Kanso opens next time. Not while
  // a theme is only being tried in Settings or in the editor: leaving it brings the page back
  const tryingTheme = previewTheme !== null;
  useEffect(() => {
    if (!viewOffered && !tryingTheme) {
      setMainView("library");
      writeUiPreference(MAIN_VIEW_PREF_KEY, "library");
    }
  }, [viewOffered, tryingTheme]);

  /* ---------------------------------------------------------------- plugins */

  const reloadBadges = useCallback(async () => {
    try {
      setBadges(await pluginBadges());
    } catch {
      // Labels are a nicety: the library works without them
    }
  }, []);

  const reloadPlugins = useCallback(async () => {
    try {
      const listed = await listPlugins();
      setPlugins(listed.plugins);
      setPluginWarnings(listed.warnings);
    } catch {
      setPlugins([]);
    } finally {
      // Before the labels, which take longer: Home waits for this to say it has nothing
      setPluginsListed(true);
    }
    await reloadBadges();
  }, [reloadBadges]);

  // Plugin names are in the interface language: read them again when it changes
  useEffect(() => {
    if (settingsLoaded) void reloadPlugins();
  }, [settingsLoaded, lang, reloadPlugins]);

  // A plugin folder may have been dropped in by hand since the last look
  useEffect(() => {
    if (isSettingsOpen) void reloadPlugins();
  }, [isSettingsOpen, reloadPlugins]);

  // Labels arrive one game at a time while plugins catch up in the background
  const badgeTimer = useRef<number | null>(null);
  useEffect(() => {
    let active = true;
    let stop: (() => void) | null = null;
    void watchPluginBadges(() => {
      if (badgeTimer.current !== null) window.clearTimeout(badgeTimer.current);
      badgeTimer.current = window.setTimeout(() => void reloadBadges(), 400);
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });
    return () => {
      active = false;
      stop?.();
      if (badgeTimer.current !== null) window.clearTimeout(badgeTimer.current);
    };
  }, [reloadBadges]);

  useEffect(() => {
    let active = true;
    let stop: (() => void) | null = null;
    void watchRunningGames((ids) => {
      if (active) setRunningIds(new Set(ids));
    }).then((unlisten) => {
      if (active) stop = unlisten;
      else unlisten();
    });
    return () => {
      active = false;
      stop?.();
    };
  }, []);

  const startCommand = useCallback(
    async (command: Pick<PluginCommandRun, "pluginId" | "commandId" | "title">) => {
      const seq = (commandSeqRef.current += 1);
      setCommandRun((previous) => ({
        ...command,
        // Running the same command again keeps its last answer on screen meanwhile
        view:
          previous?.pluginId === command.pluginId && previous.commandId === command.commandId
            ? previous.view
            : null,
        error: null,
        isRunning: true,
      }));
      try {
        const view = await runPluginCommand(command.pluginId, command.commandId);
        if (seq !== commandSeqRef.current) return;
        setCommandRun((current) =>
          current && current.isRunning ? { ...current, view, isRunning: false } : current
        );
      } catch (err) {
        if (seq !== commandSeqRef.current) return;
        const error = typeof err === "string" ? err : tRef.current("plugins.actionError");
        setCommandRun((current) =>
          current && current.isRunning ? { ...current, error, isRunning: false } : current
        );
      }
    },
    []
  );

  /* ---------------------------------------------------------------- library */

  const upsertSingleGameInState = useCallback((updated: DetectedGame) => {
    setReport((prev) => {
      const exists = prev.games.some((g) => g.id === updated.id);
      const nextGames = exists
        ? prev.games.map((g) => (g.id === updated.id ? updated : g))
        : [...prev.games, updated];
      return { ...prev, games: sortGamesByTitle(nextGames) };
    });
  }, []);

  /** Patches specific fields on an existing raw `report.games` entry without clobbering unmerged genres. */
  const patchSingleGameInState = useCallback(
    (gameId: string, patch: Partial<DetectedGame>) => {
      setReport((prev) => ({
        ...prev,
        games: prev.games.map((g) => (g.id === gameId ? { ...g, ...patch } : g)),
      }));
    },
    []
  );

  /** Games completed in the background, several at a time: one update of the library. */
  const upsertGamesInState = useCallback((updated: DetectedGame[]) => {
    if (updated.length === 0) return;
    setReport((prev) => {
      const byId = new Map(updated.map((game) => [game.id, game]));
      const kept = prev.games.map((game) => {
        const next = byId.get(game.id);
        byId.delete(game.id);
        return next ?? game;
      });
      return { ...prev, games: sortGamesByTitle([...kept, ...byId.values()]) };
    });
  }, []);

  const metadataSyncSeq = useRef(0);
  const runMetadataSync = useCallback(async (retryNow: boolean) => {
    if (!isRunningInTauri()) return;
    const seq = (metadataSyncSeq.current += 1);
    setIsSyncingMetadata(true);
    try {
      const syncedReport = await syncLibraryMetadata(retryNow);
      if (seq !== metadataSyncSeq.current) return;
      // The scan's warnings stay; the sync adds its own (a plugin's library that failed)
      setReport((prev) => ({
        ...syncedReport,
        warnings: [...prev.warnings, ...syncedReport.warnings.filter((line) => !prev.warnings.includes(line))],
      }));
    } catch {
      // Individual errors do not block library browsing
    } finally {
      if (seq === metadataSyncSeq.current) {
        setIsSyncingMetadata(false);
      }
    }
    if (seq !== metadataSyncSeq.current) return;
    // The games of the store accounts, then genres and tags for the games of other stores
    // that are not installed: a slow, quiet pass whose results arrive in batches
    void completeLibraryInBackground().catch(() => {});
  }, []);

  /**
   * `userRequested`: the user asked for this scan, so games whose metadata lookup already
   * failed today are retried too. The automatic scan at startup stays quiet about them.
   */
  const performScan = useCallback(
    async (userRequested: boolean) => {
      setIsScanning(true);
      setStatusMessage(null);
      try {
        // A scan the user asked for also searches the disks for emulators
        const res = await scanGames(userRequested);
        setReport(res);
        const liveIds = new Set(res.games.map((g) => g.id));
        setDetailGameId((prev) => (prev && !liveIds.has(prev) ? null : prev));
        setEditingGameId((prev) => (prev && !liveIds.has(prev) ? null : prev));
        setLaunchingId((prev) => (prev && !liveIds.has(prev) ? null : prev));
        setRunningIds((prev) => {
          let changed = false;
          const next = new Set<string>();
          for (const id of prev) {
            if (liveIds.has(id)) next.add(id);
            else changed = true;
          }
          return changed ? next : prev;
        });
        // The scan is what finds the emulators kept in the user's games folders
        void listEmulators()
          .then(setEmulators)
          .catch(() => {})
          .finally(() => setEmulatorsRead(true));
        void runMetadataSync(userRequested);
      } catch (err) {
        setStatusMessage(typeof err === "string" ? err : tRef.current("app.scanError"));
      } finally {
        setIsScanning(false);
      }
    },
    [runMetadataSync]
  );

  /** Games the backend took out of the library (entries that should never have been there). */
  const removeGamesFromState = useCallback((ids: string[]) => {
    if (ids.length === 0) return;
    const gone = new Set(ids);
    setReport((prev) => ({ ...prev, games: prev.games.filter((game) => !gone.has(game.id)) }));
    setDetailGameId((prev) => (prev && gone.has(prev) ? null : prev));
    setEditingGameId((prev) => (prev && gone.has(prev) ? null : prev));
    setLaunchingId((prev) => (prev && gone.has(prev) ? null : prev));
    setRunningIds((prev) => {
      let changed = false;
      const next = new Set<string>();
      for (const id of prev) {
        if (!gone.has(id)) next.add(id);
        else changed = true;
      }
      return changed ? next : prev;
    });
  }, []);

  // First scan once the settings (and with them the backend language) are in place
  useEffect(() => {
    if (!settingsLoaded) return;
    let mounted = true;
    const unlisteners: (() => void)[] = [];

    (async () => {
      const stopSingle = await subscribeToGameUpdates((updated) => {
        if (mounted) upsertSingleGameInState(updated);
      });
      if (!mounted) {
        stopSingle();
        return;
      }
      unlisteners.push(stopSingle);

      const stopBatch = await subscribeToGameBatchUpdates((updated) => {
        if (mounted) upsertGamesInState(updated);
      });
      if (!mounted) {
        stopBatch();
        return;
      }
      unlisteners.push(stopBatch);

      const stopRemovals = await subscribeToGameRemovals((ids) => {
        if (mounted) removeGamesFromState(ids);
      });
      if (!mounted) {
        stopRemovals();
        return;
      }
      unlisteners.push(stopRemovals);

      if (mounted) await performScan(false);
    })().catch(() => {});

    return () => {
      mounted = false;
      while (unlisteners.length > 0) {
        unlisteners.pop()?.();
      }
    };
  }, [settingsLoaded, performScan, upsertSingleGameInState, upsertGamesInState, removeGamesFromState]);

  const handleSaveSettings = async (updated: AppConfig) => {
    const foldersChanged =
      JSON.stringify(updated.customFolders) !== JSON.stringify(config.customFolders) ||
      JSON.stringify(updated.customExecutables ?? []) !== JSON.stringify(config.customExecutables ?? []) ||
      JSON.stringify(updated.disabledScanners ?? []) !== JSON.stringify(config.disabledScanners ?? []) ||
      // An emulator added, or a folder of games for one: the scan reads them
      JSON.stringify(updated.emulators) !== JSON.stringify(config.emulators);
    const apiKeyChanged =
      Boolean(updated.steamgriddbApiKey.trim()) &&
      updated.steamgriddbApiKey.trim() !== config.steamgriddbApiKey.trim();
    const languageChanged = updated.language !== lang;
    // Games to add: the ones Game Pass gives on Battle.net, or its catalog for PC
    const gamePassAdded =
      (updated.hasGamePass && !config.hasGamePass) ||
      (updated.gamePassCatalog && !config.gamePassCatalog);

    const saved = await saveSettings(updated);
    configRef.current = saved;
    onConfigChange(saved);
    // Plugins may have been switched on or off, or their labels hidden
    void reloadPlugins();
    // The desktop app says by itself which games a plugin's library brought or took away;
    // the browser preview is asked
    if (!isRunningInTauri() && JSON.stringify(saved.plugins) !== JSON.stringify(config.plugins)) {
      void scanGames().then((res) => setReport((prev) => ({ ...prev, games: res.games })));
    }

    if (foldersChanged) {
      await performScan(true);
    } else if (apiKeyChanged || languageChanged) {
      // A new key can find covers earlier attempts could not; a new language means
      // descriptions and genres have to be fetched again
      void runMetadataSync(true);
    }
    // The background pass reads the catalog, and finds the covers the games still lack
    if (gamePassAdded) {
      void completeLibraryInBackground().catch(() => {});
    }
  };

  const handleAddedCustomExecutable = useCallback(
    (result: AddCustomExecutableResult) => {
      configRef.current = result.config;
      onConfigChange(result.config);
      upsertSingleGameInState(result.game);
      setDetailGameId(result.game.id);
      showStatus(
        t(result.alreadyPresent ? "addExe.alreadyPresent" : "addExe.added", {
          title: result.game.title,
        }),
        result.alreadyPresent ? "info" : "success"
      );
      if (!result.alreadyPresent && isRunningInTauri()) {
        void completeGameDetails(result.game)
          .then((enriched) => {
            upsertSingleGameInState(enriched);
          })
          .catch(() => {});
      }
    },
    [onConfigChange, upsertSingleGameInState, showStatus, t]
  );

  const handleRemoveCustomExecutable = useCallback(
    async (game: DetectedGame) => {
      setStatusMessage(null);
      try {
        const savedConfig = await removeCustomExecutable(game.id);
        configRef.current = savedConfig;
        onConfigChange(savedConfig);
        removeGamesFromState([game.id]);
        setDetailGameId((prev) => (prev === game.id ? null : prev));
        showStatus(t("app.removedFromLibrary", { title: game.title }), "success");
      } catch (err) {
        setStatusMessage(
          typeof err === "string"
            ? err
            : err instanceof Error
              ? err.message
              : t("app.removeError")
        );
      }
    },
    [onConfigChange, removeGamesFromState, showStatus, setStatusMessage, t]
  );

  /** Starts a game (optionally using a custom LaunchProfile), or asks its client to install it. */
  const handleLaunchGame = async (game: DetectedGame, profileId?: string | null) => {
    setLaunchingId(game.id);
    setStatusMessage(null);
    try {
      if (!game.isInstalled) {
        if (!isRunningInTauri()) throw t("app.installPreview");
        await installGame(game);
      } else {
        if (!isRunningInTauri()) throw t("app.launchPreview");
        await launchGame(game, profileId);
      }
    } catch (err) {
      setStatusMessage(
        typeof err === "string"
          ? err
          : t(game.isInstalled ? "app.launchError" : "app.installError", { title: game.title })
      );
    } finally {
      setLaunchingId(null);
    }
  };

  const handleSelectLaunchProfile = async (game: DetectedGame, profileId: string | null) => {
    try {
      upsertSingleGameInState(await setActiveLaunchProfile(game.id, profileId));
    } catch (err) {
      setStatusMessage(typeof err === "string" ? err : t("app.statusError"));
    }
  };

  const handleToggleFavorite = async (game: DetectedGame) => {
    const prevValue = game.isFavorite;
    const nextValue = !prevValue;
    // Optimistic: the star reacts instantly, then the backend confirms
    patchSingleGameInState(game.id, { isFavorite: nextValue });
    try {
      upsertSingleGameInState(await setGameFavorite(game.id, nextValue));
    } catch (err) {
      patchSingleGameInState(game.id, { isFavorite: prevValue });
      setStatusMessage(typeof err === "string" ? err : t("app.favError"));
    }
  };

  const handleToggleHidden = async (game: DetectedGame) => {
    const prevValue = game.isHidden;
    const nextValue = !prevValue;
    patchSingleGameInState(game.id, { isHidden: nextValue });
    // The game leaves the view it was opened from
    setDetailGameId(null);
    try {
      upsertSingleGameInState(await setGameHidden(game.id, nextValue));
    } catch (err) {
      patchSingleGameInState(game.id, { isHidden: prevValue });
      setStatusMessage(typeof err === "string" ? err : t("app.hideError"));
    }
  };

  const handleSetStatus = async (game: DetectedGame, status: GameStatus | null) => {
    const prevStatus = game.status;
    patchSingleGameInState(game.id, { status });
    try {
      upsertSingleGameInState(await setGameStatus(game.id, status));
    } catch (err) {
      patchSingleGameInState(game.id, { status: prevStatus });
      setStatusMessage(typeof err === "string" ? err : t("app.statusError"));
    }
  };

  /** The genres the user gives a game, besides its store's own. */
  const handleSetGenres = async (game: DetectedGame, customGenres: string[]) => {
    try {
      upsertSingleGameInState(await setGameGenres(game.id, customGenres));
    } catch (err) {
      setStatusMessage(typeof err === "string" ? err : t("app.statusError"));
    }
  };

  /** Personal notes written on a game's sheet without freezing automatic metadata sync. */
  const handleSetNotes = async (game: DetectedGame, notes: string | null) => {
    const prevNotes = game.notes;
    patchSingleGameInState(game.id, { notes });
    try {
      upsertSingleGameInState(await setGameNotes(game.id, notes));
    } catch (err) {
      patchSingleGameInState(game.id, { notes: prevNotes });
      setStatusMessage(typeof err === "string" ? err : t("app.statusError"));
    }
  };

  /* ------------------------------------------------------------- navigation */

  /**
   * What the content area shows, as far as the side panel decides it: when this changes the
   * content is replaced (and animated in), while typing in the search box only narrows it.
   */
  const onTiles = mainView === "genres" || mainView === "tags";
  const viewKey = [
    mainView,
    activeCollectionId ?? "",
    filters.collection,
    // On the tiles of genres and tags the platform recounts them in place, like a tab: the
    // page (and the row the user just clicked in) is not replaced
    onTiles ? "" : (filters.platform ?? ""),
    filters.genre ?? "",
    filters.tag ?? "",
    filters.status ?? "",
    mainView === "emulators" ? (openEmulatorId ?? "") : "",
  ].join("|");

  const showView = (view: MainView) => {
    setMainView(view);
    writeUiPreference(MAIN_VIEW_PREF_KEY, view);
  };

  const changeFilters = (next: LibraryFilters) => {
    if (
      activeCollection &&
      !hasAdvancedCollectionRules(activeCollection) &&
      activeCollection.query &&
      searchQuery === activeCollection.query
    ) {
      setSearchQuery("");
    }
    setActiveCollectionId(null);
    setIsSavingCollection(false);
    setFilters(next);
    showView("library");
  };

  const changeSearch = (value: string) => {
    setSearchQuery(value);
    if (
      activeCollection &&
      !hasAdvancedCollectionRules(activeCollection) &&
      value !== activeCollection.query
    ) {
      setActiveCollectionId(null);
    }
    // The search box searches the library, wherever it is typed from; on an emulator's
    // page it searches that emulator's games
    const onEmulatorPage = mainView === "emulators" && openEmulatorId !== null;
    // The page the user chose is what counts, not the one on screen: while a theme that
    // does not offer it is being tried, the library is already shown in its place, and a
    // search typed there must leave the user on the library
    if (value.trim() && chosenView !== "library" && !onEmulatorPage) showView("library");
  };

  const toggleSidebar = () => {
    setIsSidebarOpen((open) => {
      writeUiPreference(SIDEBAR_PREF_KEY, open ? "closed" : "open");
      return !open;
    });
  };

  const changeInstalledOnly = (next: boolean) => {
    setInstalledOnly(next);
    writeUiPreference(INSTALLED_ONLY_PREF_KEY, next ? "on" : "off");
  };

  /** A tile of the genres or tags wall: the library on that category alone. */
  const openCategory = (kind: CategoryKind, key: string) => {
    setActiveCollectionId(null);
    setIsSavingCollection(false);
    setFilters((current) => ({
      ...EMPTY_FILTERS,
      // The tiles were counted on the games being browsed, of the platform chosen above them
      // if any: stay among those
      collection: current.collection === "notInstalled" ? "notInstalled" : "all",
      // The tags are never counted on the emulated games (see `tilesPlatform`)
      platform: kind === "tags" && current.platform === "emulator" ? null : current.platform,
      [kind === "genres" ? "genre" : "tag"]: key,
    }));
    setSearchQuery("");
    showView("library");
  };

  /**
   * The platform the tiles of genres and tags are counted on, chosen above them or in the side
   * panel while they are open. It is the library's own platform filter: a tile opens the
   * library on it, and coming back from there finds it still chosen. Like any platform, it
   * leaves the pool of hidden games, which the tiles do not count.
   */
  const changeTilesPlatform = (platform: GameSource | null) => {
    setFilters((current) => ({
      ...current,
      collection: current.collection === "hidden" ? "all" : current.collection,
      platform,
    }));
  };

  const changeViewMode = (mode: ViewMode) => {
    setViewMode(mode);
    writeUiPreference(VIEW_MODE_PREF_KEY, mode);
  };

  const closeDetail = useCallback(() => setDetailGameId(null), []);
  const closeCommand = useCallback(() => {
    commandSeqRef.current += 1;
    setCommandRun(null);
  }, []);
  const closeEdit = useCallback(() => setEditingGameId(null), []);
  const closeThemeEditor = useCallback(() => {
    setThemeEditorBase(null);
    setPreviewTheme(null);
    setPreviewAnimations(null);
  }, []);

  const activeCollection = useMemo(
    () => config.collections.find((col) => col.id === activeCollectionId) ?? null,
    [config.collections, activeCollectionId]
  );

  useEffect(() => {
    if (activeCollectionId && !activeCollection) {
      setActiveCollectionId(null);
    }
  }, [activeCollectionId, activeCollection]);

  useEffect(() => {
    if (!activeCollection?.sort) {
      setLibrarySort(activeTheme.library.defaultSort);
    }
  }, [activeTheme.id, activeTheme.library.defaultSort, activeCollection?.sort]);

  /* --------------------------------------------------------------- derived */

  // Emulated games have their own section: the library, its counts, genres and tags are
  // A game shows its store's genres and the user's as one list
  const allGames = useMemo(
    () =>
      report.games.map((game) =>
        game.customGenres?.length ? { ...game, genres: mergedGenres(game.genres, game.customGenres) } : game
      ),
    [report.games]
  );
  // about everything else. A hidden emulated game is the exception: "Nascosti" is the one
  // place hidden games can be brought back from, whatever they are.
  const games = useMemo(
    () => allGames.filter((game) => !isEmulated(game) || game.isHidden),
    [allGames]
  );
  const emulatedGames = useMemo(() => allGames.filter(isEmulated), [allGames]);
  // Home is about every game the user plays, whatever runs it
  const homeGames = useMemo(() => allGames.filter((game) => !game.isHidden), [allGames]);
  // The background of Home moves only where things are allowed to move at all
  const animationsChoice = previewAnimations ?? config.animations;
  const motionOff =
    animationsChoice === "off" ||
    (animationsChoice === "theme" && activeTheme.motion.level === "none") ||
    (previewAccessibility ?? config.accessibility).reduceMotion ||
    (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches);
  const showsAmbience = config.home.effects && activeTheme.home.effects === "seasonal" && !motionOff;
  // The weather outside, when the user follows it: asked while Home is in view, and again
  // every half hour. Anything that goes wrong leaves the season to show
  const [weather, setWeather] = useState<WeatherNow | null>(null);
  // DLSS: with the setting on, Kanso asks NVIDIA for its newest version and looks through the
  // games' folders once, in the background, to say at the top how many games are behind.
  // With it off nothing of this runs until the user opens a place that shows DLSS.
  const dlss = useDlssStatus();
  const followsDlss = useFeatures().dlss && config.dlssUpdates;
  useEffect(() => {
    if (followsDlss) void loadDlssStatus().catch(() => {});
  }, [followsDlss]);
  const followsWeather = showsAmbience && config.home.weather && config.home.place !== null;
  const weatherPlaceKey = config.home.place ? `${config.home.place.latitude},${config.home.place.longitude}` : "";
  useEffect(() => {
    if (!followsWeather || mainView !== "home") {
      setWeather(null);
      return;
    }
    let current = true;
    const ask = () => {
      homeWeather()
        .then((answer) => current && setWeather(answer))
        .catch(() => current && setWeather(null));
    };
    ask();
    const timer = window.setInterval(ask, 30 * 60 * 1000);
    return () => {
      current = false;
      window.clearInterval(timer);
    };
  }, [followsWeather, weatherPlaceKey, mainView]);
  // The day it is, looked at again as time passes and when the window comes back: Kanso can
  // stay open for days, and the season or the holiday behind Home is today's
  const [today, setToday] = useState(() => new Date().toDateString());
  useEffect(() => {
    const check = () => setToday(new Date().toDateString());
    const timer = window.setInterval(check, 10 * 60 * 1000);
    window.addEventListener("focus", check);
    document.addEventListener("visibilitychange", check);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", check);
      document.removeEventListener("visibilitychange", check);
    };
  }, []);
  const homeAmbience = useMemo(
    () =>
      showsAmbience
        ? ambienceFor(
            new Date(),
            // South of the equator the seasons are the other way round: the place says so,
            // or else the time zone of this PC
            config.home.place && config.home.weather
              ? config.home.place.latitude < 0
              : isSouthernTimeZone(Intl.DateTimeFormat().resolvedOptions().timeZone ?? ""),
            weather
          )
        : null,
    [showsAmbience, weather, config.home.place, config.home.weather, today]
  );
  const commitInlineConfig = (patch: Partial<AppConfig>) => {
    const previous = configRef.current;
    const optimistic = { ...previous, ...patch };
    configRef.current = optimistic;
    onConfigChange(optimistic);
    const seq = (configSaveSeq.current += 1);
    saveSettings({ ...optimistic, language: lang })
      .then((saved) => {
        if (seq === configSaveSeq.current) {
          configRef.current = saved;
          onConfigChange(saved);
        }
      })
      .catch((err) => {
        if (seq === configSaveSeq.current) {
          configRef.current = previous;
          onConfigChange(previous);
        }
        setStatusMessage(typeof err === "string" ? err : t("settings.saveError"));
      });
  };
  /** Saves a change to the Home settings made on the page itself (the queue of next games). */
  const changeHome = (next: HomeConfig) => commitInlineConfig({ home: next });
  /** Saves a change made on the Store page: a deal liked, or hidden. */
  const changeStore = (next: StoreConfig) => commitInlineConfig({ store: next });

  const selectSmartCollection = (col: CustomCollection) => {
    if (mainView === "library" && activeCollectionId === col.id) {
      setActiveCollectionId(null);
      setFilters(EMPTY_FILTERS);
      setSearchQuery("");
      setLibrarySort(activeTheme.library.defaultSort);
      return;
    }
    const advanced = hasAdvancedCollectionRules(col);
    setActiveCollectionId(col.id);
    setIsSavingCollection(false);
    setFilters(
      advanced
        ? { ...EMPTY_FILTERS, collection: col.collection }
        : filtersFromCollection(col)
    );
    setSearchQuery(advanced ? "" : col.query);
    setLibrarySort(col.sort ?? activeTheme.library.defaultSort);
    showView("library");
  };

  const handleSaveSmartCollection = (savedCol: CustomCollection, isEdit: boolean) => {
    const nextCollections = isEdit
      ? config.collections.map((c) => (c.id === savedCol.id ? savedCol : c))
      : [...config.collections, savedCol];
    commitInlineConfig({ collections: nextCollections });
    const advanced = hasAdvancedCollectionRules(savedCol);
    setActiveCollectionId(savedCol.id);
    setIsSavingCollection(false);
    setFilters(
      advanced
        ? { ...EMPTY_FILTERS, collection: savedCol.collection }
        : filtersFromCollection(savedCol)
    );
    setSearchQuery(advanced ? "" : savedCol.query);
    setLibrarySort(savedCol.sort ?? activeTheme.library.defaultSort);
    setCollectionModalState(null);
    showView("library");
  };

  const deleteSmartCollection = (id: string) => {
    if (activeCollectionId === id) {
      setActiveCollectionId(null);
      setFilters(EMPTY_FILTERS);
      setSearchQuery("");
      setLibrarySort(activeTheme.library.defaultSort);
    }
    commitInlineConfig({
      collections: config.collections.filter((col) => col.id !== id),
    });
  };

  // Changes with what the News page reads: the language's own sources, or the ones the user chose
  const newsSourcesKey = `${lang}|${config.newsSources === null ? "default" : config.newsSources.join(",")}|${config.newsFeeds.map((feed) => `${feed.url} ${feed.topic} ${feed.name}`).join(",")}`;

  // The way from Home to the Store is there only while the Store has its page
  const storeOffered = navPages.includes("store");
  /** One Store view or another: the page, or what the Home page shows of it. */
  const storeView = (compact?: "picks" | "top") => (
    <Suspense fallback={null}>
      <StoreView
        games={homeGames}
        ownedSteamAppIds={ownedSteamAppIds}
        store={config.store}
        onChangeStore={changeStore}
        onOpenSettings={() => openSettings("store")}
        onError={setStatusMessage}
        theme={activeTheme.store}
        compact={compact}
        onOpenStore={storeOffered ? () => showView("store") : undefined}
      />
    </Suspense>
  );
  // What genres, tags, platforms and statuses are counted on: everything, what is on disk
  // ("installed only") or, inside the "not installed" collection, what is not
  const scope = libraryScope(filters.collection, installedOnly);
  const genres = useMemo(() => summarizeGenres(games, scope, undefined, lang), [games, scope, lang]);
  const tags = useMemo(() => summarizeTags(games, genres, scope, lang), [games, genres, scope, lang]);
  const allLibraryGenres = useMemo(
    () => summarizeGenres(allGames, "all", undefined, lang),
    [allGames, lang]
  );
  const allLibraryTags = useMemo(
    () => summarizeTags(allGames, allLibraryGenres, "all", lang),
    [allGames, allLibraryGenres, lang]
  );
  // Where the user stands with a game is about the game, whatever runs it: favorites and
  // statuses count the emulated games too, and choosing either lists them with the others
  const counts = useMemo(() => {
    const counted = countLibrary(games, installedOnly, scope);
    for (const game of emulatedGames) {
      if (game.isHidden) continue;
      if (game.status && isInScope(game, scope)) counted.byStatus[game.status] += 1;
      if (game.isFavorite && (!installedOnly || game.isInstalled)) counted.favorites += 1;
    }
    return counted;
  }, [games, emulatedGames, installedOnly, scope]);
  const collectionCounts = useMemo(() => {
    const map: Record<string, number> = {};
    for (const col of config.collections) {
      map[col.id] = countSmartCollection(games, emulatedGames, allGames, col, installedOnly);
    }
    return map;
  }, [config.collections, games, emulatedGames, allGames, installedOnly]);
  const includesEmulated =
    filters.platform === null &&
    (filters.collection === "favorites" || filters.status !== null);
  const libraryPool = useMemo(
    () =>
      filters.platform === "emulator"
        ? emulatedGames
        : includesEmulated
          ? allGames
          : games,
    [filters.platform, includesEmulated, emulatedGames, allGames, games]
  );
  const filteredGames = useMemo(() => {
    if (activeCollection && hasAdvancedCollectionRules(activeCollection)) {
      return evaluateSmartCollection(
        games,
        emulatedGames,
        allGames,
        activeCollection,
        installedOnly,
        librarySort,
        searchQuery,
        lang
      );
    }
    const list = applyLibraryFilters(
      libraryPool,
      filters,
      searchQuery,
      installedOnly,
      librarySort,
      lang
    );
    return activeCollection?.status === "none"
      ? list.filter((game) => game.status === null)
      : list;
  }, [
    activeCollection,
    games,
    emulatedGames,
    allGames,
    libraryPool,
    filters,
    searchQuery,
    installedOnly,
    librarySort,
    lang,
  ]);
  const scopedGames = useMemo(
    () => games.filter((game) => isInScope(game, scope)),
    [games, scope]
  );
  const scopedEmulatedGames = useMemo(
    () => emulatedGames.filter((game) => isInScope(game, scope)),
    [emulatedGames, scope]
  );
  const genreLabels = useMemo(
    () => new Map(genres.map((genre) => [genre.key, genre.label])),
    [genres]
  );
  const emulatedGenres = useMemo(
    () => summarizeGenres(scopedEmulatedGames, scope, genreLabels, lang),
    [scopedEmulatedGames, scope, genreLabels, lang]
  );
  const allKnownGenreLabels = useMemo(() => {
    const seen = new Set(genres.map((genre) => genre.key));
    return [
      ...genres.map((genre) => genre.label),
      ...emulatedGenres.filter((genre) => !seen.has(genre.key)).map((genre) => genre.label),
    ];
  }, [genres, emulatedGenres]);
  // The tiles of genres and tags count the games of the platform chosen above them, under
  // the names the side panel gives them; on the genres screen Emulators sits beside the stores
  const tilesPlatform =
    mainView === "tags" && filters.platform === "emulator" ? null : filters.platform;
  const tilesGames = useMemo(
    () =>
      tilesPlatform === null
        ? scopedGames
        : tilesPlatform === "emulator"
          ? scopedEmulatedGames
          : scopedGames.filter((game) => sourceOf(game) === tilesPlatform),
    [scopedGames, scopedEmulatedGames, tilesPlatform]
  );
  const tilesGenres = useMemo(
    () =>
      tilesPlatform === null
        ? genres
        : tilesPlatform === "emulator"
          ? emulatedGenres
          : recountCategories(genres, tilesGames, "genres", lang),
    [genres, emulatedGenres, tilesGames, tilesPlatform, lang]
  );
  const tilesTags = useMemo(
    () => (tilesPlatform === null ? tags : recountCategories(tags, tilesGames, "tags", lang)),
    [tags, tilesGames, tilesPlatform, lang]
  );
  // Each tab above the tiles counts only the games that actually appear among those tiles
  // (games without a genre — such as uncategorised ROMs or tools — are not in Genres)
  const listedTagKeys = useMemo(() => new Set(tags.map((tag) => tag.key)), [tags]);
  const tileKind: CategoryKind = mainView === "tags" ? "tags" : "genres";
  const categorizedGames = useMemo(
    () =>
      scopedGames.filter((game) =>
        hasCategory(game, tileKind, tileKind === "tags" ? listedTagKeys : undefined)
      ),
    [scopedGames, tileKind, listedTagKeys]
  );
  const categorizedByPlatform = useMemo(() => {
    const byPlatform: Record<string, number> = {};
    for (const game of categorizedGames) {
      const source = sourceOf(game);
      byPlatform[source] = (byPlatform[source] ?? 0) + 1;
    }
    return byPlatform;
  }, [categorizedGames]);
  const categorizedEmulatedCount = useMemo(
    () => scopedEmulatedGames.filter((game) => hasCategory(game, "genres")).length,
    [scopedEmulatedGames]
  );
  const tilesPlatforms = useMemo(() => {
    const offered = offeredPlatforms(
      categorizedByPlatform,
      tilesPlatform === "emulator" ? null : tilesPlatform,
      t
    ).map((source) => ({
      source,
      count: categorizedByPlatform[source] ?? 0,
    }));
    if (
      mainView === "genres" &&
      (categorizedEmulatedCount > 0 || tilesPlatform === "emulator")
    ) {
      offered.push({ source: "emulator", count: categorizedEmulatedCount });
    }
    return offered;
  }, [categorizedByPlatform, tilesPlatform, t, mainView, categorizedEmulatedCount]);
  const ownedSteamAppIds = useMemo(() => {
    const ids = new Set<string>();
    for (const game of games) {
      if (game.platform === "steam" && game.platformAppId) ids.add(game.platformAppId);
      if (game.steamStoreAppid) ids.add(String(game.steamStoreAppid));
    }
    return ids;
  }, [games]);

  const detailPlugins = useMemo(
    () => plugins.filter((plugin) => plugin.enabled && plugin.gameDetails),
    [plugins]
  );
  // What the plugins add to Home: asked only while Home is the page on screen and its theme
  // has a place for them (once the installed themes are read: before that the theme on screen
  // may not be the user's), never at startup on another page
  const homePluginParts = useHomePlugins(
    plugins,
    config.home.hidden,
    settingsLoaded && themesLoaded && mainView === "home" && activeTheme.home.sections.includes("plugins")
  );
  const pluginCommands = useMemo<PluginCommandEntry[]>(
    () =>
      plugins
        .filter((plugin) => plugin.enabled)
        .flatMap((plugin) =>
          plugin.commands.map((command) => ({
            pluginId: plugin.id,
            commandId: command.id,
            title: command.title,
            description: command.description,
          }))
        ),
    [plugins]
  );

  const activeCollectionPool = useMemo(
    () =>
      activeCollection && hasAdvancedCollectionRules(activeCollection)
        ? smartCollectionPool(games, emulatedGames, allGames, activeCollection)
        : null,
    [activeCollection, games, emulatedGames, allGames]
  );
  // A genre filter whose last game was edited or uninstalled would show an empty library
  const activeGenrePool = filters.platform === "emulator" ? emulatedGenres : genres;
  const platformPoolCount = activeCollectionPool ? activeCollectionPool.length : libraryPool.length;
  const targetGenreCanon = filters.genre ? canonicalGenreKey(filters.genre) : null;
  const poolGenreLabel = useMemo(() => {
    if (!filters.genre || !targetGenreCanon) return null;
    const wantHidden = filters.collection === "hidden";
    for (const game of libraryPool) {
      if (game.isHidden !== wantHidden) continue;
      const found = game.genres.find(
        (genre) => genreKey(genre) === filters.genre || canonicalGenreKey(genre) === targetGenreCanon
      );
      if (found) return found;
    }
    return null;
  }, [filters.collection, filters.genre, targetGenreCanon, libraryPool]);
  const activeGenre =
    (filters.genre
      ? activeGenrePool.find(
          (g) => g.key === filters.genre || canonicalGenreKey(g.key) === targetGenreCanon
        )
      : undefined) ??
    (filters.genre && (poolGenreLabel || activeCollectionId !== null)
      ? {
          key: filters.genre,
          label: poolGenreLabel ?? activeCollection?.genre ?? filters.genre,
          count: 0,
        }
      : null);
  useEffect(() => {
    if (filters.genre && !activeGenre && activeCollectionId === null && platformPoolCount > 0) {
      setFilters((f) => ({ ...f, genre: null }));
    }
  }, [filters.genre, activeGenre, activeCollectionId, platformPoolCount]);

  useEffect(() => {
    if (emulatorsRead && filters.platform === "emulator" && emulatedGames.length === 0) {
      setFilters((f) => ({ ...f, platform: null }));
    }
  }, [emulatorsRead, filters.platform, emulatedGames.length]);

  // Same for a tag (tags also change with the interface language)
  const poolTagLabel = useMemo(() => {
    if (!filters.tag) return null;
    const wantHidden = filters.collection === "hidden";
    for (const game of libraryPool) {
      if (game.isHidden !== wantHidden) continue;
      const found = game.tags.find((tag) => genreKey(tag) === filters.tag);
      if (found) return found;
    }
    return null;
  }, [filters.collection, filters.tag, libraryPool]);
  const activeTag =
    tags.find((tag) => tag.key === filters.tag) ??
    (filters.tag && (poolTagLabel || activeCollectionId !== null)
      ? { key: filters.tag, label: poolTagLabel ?? activeCollection?.tag ?? filters.tag, count: 0 }
      : null);
  useEffect(() => {
    if (filters.tag && !activeTag && activeCollectionId === null && games.length > 0) {
      setFilters((f) => ({ ...f, tag: null }));
    }
  }, [filters.tag, activeTag, activeCollectionId, games.length]);

  // Showing the last hidden game again empties that pool: go back to the library. A saved
  // view drawn from these filters stays open, empty, as it does when its genre or tag is
  // gone; one with advanced rules lists its games by itself, and only the filters go back
  const simpleViewOpen = activeCollection !== null && !hasAdvancedCollectionRules(activeCollection);
  useEffect(() => {
    if (filters.collection === "hidden" && counts.hidden === 0 && !simpleViewOpen) {
      setFilters(EMPTY_FILTERS);
    }
  }, [filters.collection, counts.hidden, simpleViewOpen]);

  // Same when the last game that was not on disk gets installed (or hidden)
  useEffect(() => {
    if (
      filters.collection === "notInstalled" &&
      counts.notInstalled === 0 &&
      games.length > 0 &&
      !simpleViewOpen
    ) {
      setFilters(EMPTY_FILTERS);
    }
  }, [filters.collection, counts.notInstalled, games.length, simpleViewOpen]);

  const detailGame = useMemo(
    () => allGames.find((g) => g.id === detailGameId) ?? null,
    [allGames, detailGameId]
  );
  const editingGame = useMemo(
    // The editor works on the store's genres alone: the user's own are kept apart
    () => report.games.find((g) => g.id === editingGameId) ?? null,
    [report.games, editingGameId]
  );

  // Switching pages or filters starts from the top of the scrolling content area
  useEffect(() => {
    if (mainRef.current) mainRef.current.scrollTop = 0;
  }, [viewKey]);

  // Behind a modal dialog, the underlying shell cannot be reached via Tab or screen readers
  const hasBlockingModal = Boolean(
    detailGame ||
      editingGame ||
      isSettingsOpen ||
      commandRun ||
      isUpdateModalOpen ||
      isPaletteOpen ||
      collectionModalState ||
      isExportModalOpen ||
      isAddExeModalOpen
  );
  useEffect(() => {
    if (bodyRef.current) bodyRef.current.inert = hasBlockingModal;
  }, [hasBlockingModal]);

  // Global Ctrl+K / Cmd+K quick command palette shortcut. On a Mac Ctrl+K is left to text
  // fields, where it deletes to the end of the line
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.metaKey || (e.ctrlKey && !isMac)) || e.altKey) return;
      const key = e.key.toLowerCase();
      // A layout without Latin letters (Russian, Greek…) names the key by its own letter:
      // there the K of the keyboard counts. A Latin layout keeps its own K, wherever it is,
      // and a key that only has a name (Process, when an input method took it; Dead) is
      // nobody's K
      if (key !== "k" && (e.code !== "KeyK" || /^[a-z]*$/.test(key))) return;
      // Big Picture has a search of its own on the same keys
      if (isUpdateModalOpen || isBig !== false) return;
      e.preventDefault();
      setIsPaletteOpen((open) => !open);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isUpdateModalOpen, isBig]);

  /* ------------------------------------------------------------ big picture */

  // Not over something being written: leaving the desktop view would throw it away. The sheet
  // of a game goes along, and is open in Big Picture too
  const canOpenBigPicture = !(
    editingGame ||
    isSettingsOpen ||
    commandRun ||
    isUpdateModalOpen ||
    collectionModalState ||
    isExportModalOpen ||
    isAddExeModalOpen ||
    themeEditorBase !== null
  );
  const openBigPicture = async () => {
    if (isBig !== false || !canOpenBigPicture) return;
    setIsPaletteOpen(false);
    setStatusMessage(null);
    try {
      await setBigPicture(true);
      setIsBig(true);
    } catch (err) {
      setStatusMessage(typeof err === "string" ? err : t("big.openError"));
    }
  };
  const closeBigPicture = async () => {
    setDetailGameId(null);
    // The window that cannot leave full screen is still better with the desktop view in it
    await setBigPicture(false).catch(() => {});
    setIsBig(false);
  };
  const openBigPictureRef = useRef(openBigPicture);
  openBigPictureRef.current = openBigPicture;
  // Asked for from outside, the window is in full screen already: where Big Picture cannot
  // open now, it goes back
  const askedForBigPicture = async () => {
    if (isBig === false && !canOpenBigPicture) await setBigPicture(false).catch(() => {});
    else await openBigPicture();
  };
  const askedForBigPictureRef = useRef(askedForBigPicture);
  askedForBigPictureRef.current = askedForBigPicture;
  const closeBigPictureRef = useRef(closeBigPicture);
  closeBigPictureRef.current = closeBigPicture;
  /** When the menu bar last asked for Big Picture: a held shortcut asks again and again. */
  const askedFromMenuAt = useRef(-Infinity);
  /** How many times it asked for updates: each time Settings brings the answer in view. */
  const [updatesAsked, setUpdatesAsked] = useState(0);
  // What the menu bar of a Mac asks for. Settings, too, do not open over something being
  // written, and Big Picture makes room for them
  const showSettingsFromMenu = async (section: SettingsSection | null) => {
    if (!isSettingsOpen && !canOpenBigPicture) return false;
    if (isBig) await closeBigPicture();
    openSettings(section);
    return true;
  };
  const menuBar = {
    onSettings: () => void showSettingsFromMenu(null),
    onCheckUpdates: async () => {
      if (!(await showSettingsFromMenu("general"))) return;
      setUpdatesAsked((times) => times + 1);
      await runUpdateCheck(true);
    },
    onBigPicture: () => {
      // The window takes about a second to go in or out of full screen
      if (isBig === null || performance.now() - askedFromMenuAt.current < 1000) return;
      askedFromMenuAt.current = performance.now();
      void (isBig ? closeBigPicture() : openBigPicture());
    },
  };
  const menuBarRef = useRef(menuBar);
  menuBarRef.current = menuBar;

  useEffect(() => {
    let gone = false;
    let stop: (() => void) | null = null;
    isBigPicture()
      .catch(() => false)
      .then((on) => !gone && setIsBig(on));
    watchBigPicture({
      onOpen: () => void askedForBigPictureRef.current(),
      onLeft: () => {
        setDetailGameId(null);
        setIsBig(false);
      },
      onPlaying: (gameId) => {
        const before = playingRef.current;
        if (gameId === null && before !== null) onGameClosed(before);
        else setPlayingId(gameId);
      },
    })
      .then((stopWatching) => {
        if (gone) stopWatching();
        else stop = stopWatching;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    let gone = false;
    let stop: (() => void) | null = null;
    watchMenuBar({
      onSettings: () => menuBarRef.current.onSettings(),
      onBigPicture: () => menuBarRef.current.onBigPicture(),
      onCheckUpdates: () => void menuBarRef.current.onCheckUpdates(),
    })
      .then((stopWatching) => {
        if (gone) stopWatching();
        else stop = stopWatching;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const isF11 = e.key === "F11" && !(e.ctrlKey || e.altKey || e.metaKey);
      // In the app these keys belong to an item of the menu bar, which the preview has not
      const isMenuShortcut =
        isMac && !isRunningInTauri() && e.code === "KeyF" && e.metaKey && e.shiftKey && !(e.ctrlKey || e.altKey);
      if (!isF11 && !isMenuShortcut) return;
      e.preventDefault();
      if (e.repeat || isBig === null) return;
      if (isBig) void closeBigPictureRef.current();
      else void openBigPictureRef.current();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isBig]);

  const cycleableViews = useMemo<MainView[]>(
    () => ["library", ...navPages],
    [navPages]
  );
  useGamepadNavigation({
    enabled: config.gamepadNavigation && isBig === false,
    onOpenBigPicture: () => void openBigPicture(),
    onTogglePalette: () => {
      if (!isUpdateModalOpen) setIsPaletteOpen((open) => !open);
    },
    onCyclePage: (delta) => {
      if (hasBlockingModal || themeEditorBase !== null || cycleableViews.length <= 1) return;
      const currentIdx = cycleableViews.indexOf(mainView);
      const baseIdx = currentIdx >= 0 ? currentIdx : 0;
      const nextView =
        cycleableViews[(baseIdx + delta + cycleableViews.length) % cycleableViews.length];
      if (nextView === "emulators") {
        setOpenEmulatorId(null);
        setSearchQuery("");
      }
      showView(nextView);
    },
  });

  // A game that is not on disk arrives with name and cover only: the rest is looked up the
  // first time its sheet is opened (once per language per session, whether or not anything is found)
  const completedIds = useRef(new Set<string>());
  const detailGameRef = useRef(detailGame);
  detailGameRef.current = detailGame;
  const detailGameIdForCompletion = detailGame?.id ?? null;
  const detailGameInstalled = detailGame?.isInstalled ?? true;
  useEffect(() => {
    completedIds.current.clear();
  }, [lang]);
  useEffect(() => {
    const game = detailGameRef.current;
    if (!game || !detailGameIdForCompletion || detailGameInstalled || completedIds.current.has(game.id)) {
      return;
    }
    const lacksDetails = !game.shortDescription && game.genres.length === 0;
    const wrongLanguage =
      (!game.customOverride && game.metadataLang !== null && game.metadataLang !== lang) ||
      (game.tagsLang !== null && game.tagsLang !== lang);
    if (!lacksDetails && !wrongLanguage) {
      return;
    }
    let active = true;
    let settled = false;
    const targetId = game.id;
    completedIds.current.add(targetId);
    completeGameDetails(game)
      .then((updated) => {
        settled = true;
        if (active) upsertSingleGameInState(updated);
      })
      .catch(() => {
        settled = true;
        // The sheet simply stays as it is; opening it in a later session tries again
      });
    return () => {
      active = false;
      if (!settled) {
        completedIds.current.delete(targetId);
      }
    };
  }, [detailGameIdForCompletion, detailGameInstalled, lang, upsertSingleGameInState]);

  /**
   * Where a genre or tag picked on `game`'s sheet is listed: with "installed only" on, a game
   * that is not on disk leads to the others like it, or it would not be among the results.
   */
  const collectionOf = (game: DetectedGame | null): LibraryCollection =>
    game?.isHidden
      ? "hidden"
      : game && !game.isInstalled && installedOnly
        ? "notInstalled"
        : "all";

  const hasApiKey = config.steamgriddbApiKey.trim().length > 0;
  const filterCount = activeFilterCount(filters) + (activeCollection ? 1 : 0);
  const isNarrowed =
    hasActiveFilters(filters) || searchQuery.trim().length > 0 || activeCollection !== null;
  // What "N of M" is measured against: the pool the current view draws from
  const poolSize = activeCollectionPool
    ? activeCollectionPool.filter(
        (g) =>
          g.isHidden === (activeCollection?.collection === "hidden") &&
          (activeCollection?.collection === "notInstalled"
            ? !g.isInstalled
            : activeCollection?.installed === true
              ? g.isInstalled
              : activeCollection?.installed === false
                ? !g.isInstalled
                : !installedOnly || g.isInstalled || activeCollection?.collection === "hidden")
      ).length
    : filters.platform === "emulator"
      ? scopedEmulatedGames.length
      : filters.collection === "hidden"
        ? counts.hidden
        : filters.collection === "notInstalled"
          ? counts.notInstalled + (includesEmulated ? scopedEmulatedGames.length : 0)
          : counts.visible + (includesEmulated ? scopedEmulatedGames.length : 0);
  const filteredGameIds = useMemo(
    () => filteredGames.map((g) => g.id),
    [filteredGames]
  );
  const visibleGamesCount = useMemo(
    () => allGames.filter((g) => !g.isHidden).length,
    [allGames]
  );
  const resolvedExportDefaults = useMemo(
    () => withExportDefaults(config.exportDefaults),
    [config.exportDefaults]
  );
  // Games the search or the filters would also find, were "installed only" switched off
  const absentMatches = useMemo(() => {
    if (!installedOnly || !isNarrowed || scope !== "installed") return 0;
    if (activeCollection && hasAdvancedCollectionRules(activeCollection)) {
      const countAll = evaluateSmartCollection(
        games,
        emulatedGames,
        allGames,
        activeCollection,
        false,
        "title",
        searchQuery,
        lang
      ).length;
      return Math.max(0, countAll - filteredGames.length);
    }
    const allMatching = applyLibraryFilters(libraryPool, filters, searchQuery, false, "title", lang);
    const countAll =
      activeCollection?.status === "none"
        ? allMatching.filter((game) => game.status === null).length
        : allMatching.length;
    return Math.max(0, countAll - filteredGames.length);
  }, [
    installedOnly,
    isNarrowed,
    scope,
    activeCollection,
    games,
    emulatedGames,
    allGames,
    libraryPool,
    filters,
    searchQuery,
    lang,
    filteredGames.length,
  ]);

  const saveCurrentAsCollection = () => {
    const trimmed = newCollectionName.trim().slice(0, 60);
    if (!trimmed) return;
    const id = slugifyCollectionId(
      trimmed,
      config.collections.map((col) => col.id)
    );
    const created: CustomCollection = {
      id,
      name: trimmed,
      collection: filters.collection,
      platform: filters.platform,
      genre: activeGenre?.label ?? filters.genre,
      tag: activeTag?.label ?? filters.tag,
      status: activeCollection?.status === "none" && !filters.status ? "none" : filters.status,
      query: searchQuery.trim(),
      sort: librarySort !== activeTheme.library.defaultSort ? librarySort : null,
    };
    commitInlineConfig({ collections: [...config.collections, created] });
    setActiveCollectionId(created.id);
    setIsSavingCollection(false);
    setNewCollectionName("");
  };

  const availableUpdate =
    updateCheck?.update && updateCheck.update.version !== config.skippedUpdateVersion
      ? updateCheck.update
      : null;
  const pagesPosition = activeTheme.nav.pagesPosition;
  const pageTabs =
    navPages.length > 0 ? (
      <TopNav
        view={mainView}
        pages={navPages}
        nav={activeTheme.nav}
        onOpenHome={() => showView("home")}
        onOpenStore={() => showView("store")}
        onOpenNews={() => showView("news")}
        storeAlerts={likedEndingSoon(config.store.liked).length}
        onOpenStats={() => showView("stats")}
        onOpenEmulators={() => {
          // The entry always leads to the wall of emulators, also from an emulator's page
          setOpenEmulatorId(null);
          setSearchQuery("");
          showView("emulators");
        }}
        emulatorCount={emulators.length}
      />
    ) : null;
  const sidebarPagesPosition =
    pagesPosition === "sidebarTop" || pagesPosition === "sidebarBottom"
      ? pagesPosition
      : undefined;

  // Whether Kanso starts in Big Picture is known in an instant: no view flashes by meanwhile
  if (isBig === null) return null;
  if (isBig) {
    return (
      <Suspense fallback={null}>
        <BigPicture
          config={config}
          games={games}
          emulatedGames={emulatedGames}
          allGames={allGames}
          visibleGames={homeGames}
          installedOnly={installedOnly}
          isScanning={isScanning}
          runningIds={runningIds}
          playingId={playingId}
          sheetGame={detailGame}
          onOpenSheet={setDetailGameId}
          update={availableUpdate}
          onOpenUpdate={() => void closeBigPicture().then(openUpdateDialog)}
          notice={statusNotice}
          onDismissNotice={dismissNotice}
          motionOff={motionOff}
          onLaunch={handleLaunchGame}
          onToggleFavorite={(game) => void handleToggleFavorite(game)}
          onSetStatus={(game, status) => void handleSetStatus(game, status)}
          onSelectLaunchProfile={(game, profileId) => void handleSelectLaunchProfile(game, profileId)}
          onScan={() => void performScan(true)}
          detailPlugins={detailPlugins}
          pluginCommands={pluginCommands}
          offeredPages={navPages}
          newsSourcesKey={newsSourcesKey}
          storeTheme={activeTheme.store}
          ownedSteamAppIds={ownedSteamAppIds}
          onChangeStore={changeStore}
          onChangeHome={changeHome}
          onError={setStatusMessage}
          onGameClosed={onGameClosed}
          onChangeSettings={(next) => commitInlineConfig({ bigPicture: next })}
          onExit={() => void closeBigPicture()}
          onQuit={() => void quitApp().catch(() => {})}
        />
      </Suspense>
    );
  }

  return (
    <div className="flex h-full flex-col text-zinc-100">
      <Header
        searchQuery={searchQuery}
        onSearchChange={changeSearch}
        isSidebarOpen={isSidebarOpen}
        onToggleSidebar={toggleSidebar}
        activeFilterCount={mainView === "library" ? filterCount : 0}
        viewMode={viewMode}
        onViewModeChange={changeViewMode}
        showViewMode={mainView === "library" || (mainView === "emulators" && openEmulatorId !== null)}
        isScanning={isScanning}
        isSyncingMetadata={isSyncingMetadata}
        hasApiKey={hasApiKey}
        overlayDepth={
          Number(Boolean(detailGame)) +
          Number(Boolean(editingGame)) +
          Number(isSettingsOpen) +
          Number(Boolean(commandRun)) +
          Number(isUpdateModalOpen) +
          Number(isPaletteOpen) +
          Number(Boolean(collectionModalState)) +
          Number(isExportModalOpen) +
          Number(isAddExeModalOpen)
        }
        sheetOpen={Boolean(detailGame)}
        settingsDisabled={themeEditorBase !== null}
        onScan={() => void performScan(true)}
        onOpenSettings={() => openSettings()}
        dlssUpdates={followsDlss ? gamesToUpdate(dlss) : 0}
        onOpenDlss={() => openSettings("dlss")}
        availableUpdate={availableUpdate}
        onOpenUpdate={openUpdateDialog}
        pluginCommands={pluginCommands}
        onRunPluginCommand={(command) => void startCommand(command)}
        onOpenPalette={() => setIsPaletteOpen(true)}
        onOpenBigPicture={() => void openBigPicture()}
      />

      <div ref={bodyRef} className="flex min-h-0 flex-1 flex-col">
      {pagesPosition === "top" && pageTabs}

      {settingsLoaded && !hasApiKey && !bannerDismissed && (
        <ApiKeyBanner
          onConfigure={() => openSettings("library")}
          onDismiss={() => setBannerDismissed(true)}
        />
      )}

      <div className="app-body flex min-h-0 flex-1">
        <Sidebar
          isOpen={isSidebarOpen}
          view={mainView}
          onOpenOverview={(kind) => {
            if (kind === "tags" && filters.platform === "emulator") {
              setFilters((current) => ({ ...current, platform: null }));
            }
            showView(kind);
          }}
          filters={filters}
          onFiltersChange={changeFilters}
          onTilesPlatformChange={changeTilesPlatform}
          installedOnly={installedOnly}
          onInstalledOnlyChange={changeInstalledOnly}
          counts={counts}
          genres={genres}
          tags={tags}
          nav={activeTheme.nav}
          hidden={config.hiddenSections}
          pagesSlot={sidebarPagesPosition ? pageTabs : undefined}
          pagesPosition={sidebarPagesPosition}
          collections={config.collections}
          collectionCounts={collectionCounts}
          activeCollectionId={activeCollectionId}
          onSelectCollection={selectSmartCollection}
          onEditCollection={(col) => setCollectionModalState({ collection: col })}
          onCreateCollection={() => setCollectionModalState({ collection: null })}
          onDeleteCollection={deleteSmartCollection}
          expandGenresOnClick={config.expandGenresOnClick}
          settingsLoaded={settingsLoaded}
        />

        <main ref={mainRef} className="app-main scroll-area fade-top min-w-0 flex-1 space-y-4 overflow-y-auto">
          {!isRunningInTauri() && (
            <div className="rounded-lg border border-oled-border bg-oled-surface/70 px-4 py-2 text-xs text-zinc-400">
              {t("app.previewNotice")}
            </div>
          )}

          {/* Another entry of the side panel: the content is new, and comes in as such */}
          <div key={viewKey} className="motion-view space-y-4">
          <Suspense fallback={null}>
          {mainView === "home" ? (
            <HomeView
              games={homeGames}
              home={config.home}
              theme={activeTheme.home}
              themeKey={`${activeTheme.id}|${activeTheme.colors.accent}|${activeTheme.colors.accentSecondary}`}
              ambience={homeAmbience}
              weatherPlace={weather && config.home.place ? config.home.place.name : null}
              onOpenWeatherSource={() => {
                openWeatherSource().catch((err) =>
                  setStatusMessage(err instanceof Error ? err.message : typeof err === "string" ? err : t("app.statusError"))
                );
              }}
              onChangeHome={changeHome}
              onOpenGame={(game) => setDetailGameId(game.id)}
              onLaunch={handleLaunchGame}
              launchingId={launchingId}
              onOpenSettings={() => openSettings("home")}
              deals={storeView("top")}
              recommendations={storeView("picks")}
              pluginParts={homePluginParts}
              pluginsListed={pluginsListed}
              badges={badges}
              cardInfo={config.cardInfo}
            />
          ) : mainView === "store" ? (
            storeView()
          ) : mainView === "news" ? (
            // Not before the settings are in: the sources to ask are theirs to say
            settingsLoaded && <NewsView
              theme={activeTheme.news}
              sourcesKey={newsSourcesKey}
              onOpenSettings={() => openSettings("news")}
              onError={setStatusMessage}
            />
          ) : mainView === "stats" ? (
            <StatsView
              games={allGames}
              statsTheme={activeTheme.stats}
              onOpenGame={(game) => setDetailGameId(game.id)}
              onError={setStatusMessage}
            />
          ) : mainView === "emulators" ? (
            <EmulatorsView
              emulators={emulators}
              games={emulatedGames}
              openId={openEmulatorId}
              onOpen={(id) => {
                setSearchQuery("");
                setOpenEmulatorId(id);
              }}
              onLaunchEmulator={(emulator) => {
                setStatusMessage(null);
                launchEmulator(emulator).catch((err) =>
                  setStatusMessage(
                    isRunningInTauri()
                      ? typeof err === "string"
                        ? err
                        : t("emulators.launchError", { name: emulator.name })
                      : t("emulators.launchPreview", { name: emulator.name })
                  )
                );
              }}
              onOpenSettings={() => openSettings("emulators")}
              onSearch={() => void performScan(true)}
              searchQuery={searchQuery}
              viewMode={viewMode}
              isScanning={isScanning}
              launchingId={launchingId}
              onOpenDetail={(game) => setDetailGameId(game.id)}
              onLaunch={handleLaunchGame}
              onToggleFavorite={handleToggleFavorite}
              badges={badges}
              runningIds={runningIds}
              cardInfo={config.cardInfo}
            />
          ) : mainView === "genres" || mainView === "tags" ? (
            <CategoryGrid
              kind={mainView}
              categories={mainView === "genres" ? tilesGenres : tilesTags}
              games={tilesGames}
              onOpen={(key) => openCategory(mainView, key)}
              platforms={tilesPlatforms}
              allCount={categorizedGames.length}
              platform={tilesPlatform}
              onPlatformChange={changeTilesPlatform}
              showPlatforms={activeTheme.categories.platforms}
            />
          ) : (
            <>
              {/* Active filters, Smart Collection saver, and themed sort selector */}
              {platformPoolCount > 0 && (isNarrowed || activeTheme.library.showSort || activeTheme.library.showExport || activeTheme.library.showAddGame) && (
                <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-zinc-500">
                  <div className="flex flex-wrap items-center gap-2">
                    {isNarrowed && (
                      <>
                        {/* The way back to the tiles the genre or tag was picked from */}
                        {(activeGenre ? navGroups.includes("genres") : activeTag !== null && navGroups.includes("tags")) && (
                          <button
                            id="back-to-overview"
                            type="button"
                            onClick={() => showView(activeGenre ? "genres" : "tags")}
                            className="inline-flex items-center gap-1.5 rounded-full py-0.5 pr-1 text-2xs font-medium text-zinc-400 transition-colors hover:text-zinc-100"
                          >
                            <LayoutGrid className="h-3 w-3" />
                            <span>{t(activeGenre ? "overview.allGenres" : "overview.allTags")}</span>
                          </button>
                        )}
                        {activeCollection && (
                          <>
                            <FilterChip
                              label={activeCollection.name}
                              icon={<Bookmark className="h-3 w-3 fill-accent/30 text-accent" />}
                              onRemove={() => {
                                setActiveCollectionId(null);
                                setFilters(EMPTY_FILTERS);
                                setSearchQuery("");
                                setLibrarySort(activeTheme.library.defaultSort);
                              }}
                            />
                            <button
                              id="edit-smart-collection-button"
                              type="button"
                              onClick={() => setCollectionModalState({ collection: activeCollection })}
                              className="inline-flex items-center gap-1 rounded-full border border-oled-border bg-oled-surface px-2 py-0.5 text-2xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100"
                            >
                              <Pencil className="h-3 w-3 text-accent" />
                              <span>{t("collections.editRules")}</span>
                            </button>
                          </>
                        )}
                        {filters.collection !== "all" && (
                          <FilterChip
                            label={t(COLLECTION_KEYS[filters.collection])}
                            icon={
                              filters.collection === "favorites" ? (
                                <Star className="h-3 w-3 fill-accent text-accent" />
                              ) : filters.collection === "recent" ? (
                                <History className="h-3 w-3 text-zinc-400" />
                              ) : filters.collection === "notInstalled" ? (
                                <CloudDownload className="h-3 w-3 text-zinc-400" />
                              ) : (
                                <EyeOff className="h-3 w-3 text-zinc-400" />
                              )
                            }
                            onRemove={() => {
                              setActiveCollectionId(null);
                              setFilters((f) => ({ ...f, collection: "all" }));
                            }}
                          />
                        )}
                        {filters.platform && (
                          <FilterChip
                            label={sourceGroupLabel(filters.platform, t)}
                            onRemove={() => {
                              setActiveCollectionId(null);
                              setFilters((f) => ({ ...f, platform: null }));
                            }}
                          />
                        )}
                        {activeGenre && (
                          <FilterChip
                            label={activeGenre.label}
                            onRemove={() => {
                              setActiveCollectionId(null);
                              setFilters((f) => ({ ...f, genre: null }));
                            }}
                          />
                        )}
                        {activeTag && (
                          <FilterChip
                            label={activeTag.label}
                            onRemove={() => {
                              setActiveCollectionId(null);
                              setFilters((f) => ({ ...f, tag: null }));
                            }}
                          />
                        )}
                        {filters.status && (
                          <FilterChip
                            label={t(STATUS_LABEL_KEYS[filters.status])}
                            icon={<StatusIcon status={filters.status} className="h-3 w-3 text-zinc-400" />}
                            onRemove={() => {
                              setActiveCollectionId(null);
                              setFilters((f) => ({ ...f, status: null }));
                            }}
                          />
                        )}
                        <span className="tabular-nums">
                          {t("filters.count", {
                            shown: filteredGames.length,
                            total: poolSize,
                          })}
                        </span>
                        {absentMatches > 0 && (
                          <button
                            id="show-absent-matches"
                            type="button"
                            onClick={() => changeInstalledOnly(false)}
                            title={t("filters.absentMatchesHint")}
                            className="tabular-nums text-zinc-400 underline-offset-2 hover:text-zinc-200 hover:underline"
                          >
                            {plural("filters.absentMatches", absentMatches)}
                          </button>
                        )}
                        {filterCount > 1 && (
                          <button
                            type="button"
                            onClick={() => {
                              setActiveCollectionId(null);
                              setFilters(EMPTY_FILTERS);
                              setSearchQuery("");
                              setLibrarySort(activeTheme.library.defaultSort);
                            }}
                            className="text-zinc-400 underline-offset-2 hover:text-zinc-200 hover:underline"
                          >
                            {t("filters.reset")}
                          </button>
                        )}
                        {!activeCollection &&
                          (isSavingCollection ? (
                            <form
                              className="inline-flex items-center gap-1"
                              onSubmit={(e) => {
                                e.preventDefault();
                                saveCurrentAsCollection();
                              }}
                            >
                              <input
                                id="new-collection-name-input"
                                type="text"
                                value={newCollectionName}
                                onChange={(e) => setNewCollectionName(e.target.value)}
                                placeholder={t("collections.namePlaceholder")}
                                maxLength={60}
                                autoFocus
                                className="w-40 rounded-md border border-oled-border bg-oled-surface px-2 py-0.5 text-2xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                              />
                              <button
                                type="submit"
                                disabled={!newCollectionName.trim()}
                                title={t("collections.save")}
                                aria-label={t("collections.save")}
                                className="rounded-md bg-accent p-1 text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-50"
                              >
                                <Check className="h-3 w-3" />
                              </button>
                              <button
                                type="button"
                                onClick={() => {
                                  setIsSavingCollection(false);
                                  setNewCollectionName("");
                                }}
                                aria-label={t("common.cancel")}
                                className="rounded-md p-1 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-200"
                              >
                                <X className="h-3 w-3" />
                              </button>
                            </form>
                          ) : (
                            <div className="inline-flex items-center gap-1.5">
                              <button
                                id="save-smart-collection-button"
                                type="button"
                                onClick={() => setIsSavingCollection(true)}
                                className="inline-flex items-center gap-1 rounded-full border border-oled-border bg-oled-surface px-2.5 py-0.5 text-2xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100"
                              >
                                <Bookmark className="h-3 w-3 text-accent" />
                                <span>{t("collections.saveCurrent")}</span>
                              </button>
                              <button
                                id="new-smart-collection-button"
                                type="button"
                                onClick={() => setCollectionModalState({ collection: null })}
                                className="inline-flex items-center gap-1 rounded-full border border-oled-border bg-oled-surface px-2.5 py-0.5 text-2xs font-medium text-zinc-300 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100"
                              >
                                <Plus className="h-3 w-3 text-accent" />
                                <span>{t("collections.newAdvanced")}</span>
                              </button>
                            </div>
                          ))}
                      </>
                    )}
                  </div>

                  {(activeTheme.library.showAddGame || activeTheme.library.showExport || activeTheme.library.showSort) && (
                    <div className="ml-auto flex items-center gap-2">
                      {activeTheme.library.showAddGame && (
                        <button
                          id="library-add-exe-button"
                          type="button"
                          onClick={openAddExeModal}
                          className="inline-flex items-center gap-1.5 rounded-md border border-oled-border bg-oled-surface px-2.5 py-1 text-2xs font-medium text-zinc-200 transition-colors hover:border-zinc-700 hover:bg-oled-elevated"
                        >
                          <FilePlus2 className="h-3 w-3 text-accent" aria-hidden="true" />
                          <span>{t("addExe.button")}</span>
                        </button>
                      )}
                      {activeTheme.library.showExport && (
                        <button
                          id="library-export-button"
                          type="button"
                          onClick={() => setIsExportModalOpen(true)}
                          className="inline-flex items-center gap-1.5 rounded-md border border-oled-border bg-oled-surface px-2.5 py-1 text-2xs font-medium text-zinc-200 transition-colors hover:border-zinc-700 hover:bg-oled-elevated"
                        >
                          <Download className="h-3 w-3 text-zinc-400" aria-hidden="true" />
                          <span>{t("export.button")}</span>
                        </button>
                      )}
                      {activeTheme.library.showSort && (
                        <label className="inline-flex items-center gap-1.5 text-2xs text-zinc-400">
                          <ArrowUpDown className="h-3 w-3 text-zinc-500" aria-hidden="true" />
                          <span className="sr-only">{t("sort.label")}</span>
                          <select
                            id="library-sort-select"
                            aria-label={t("sort.label")}
                            value={librarySort}
                            onChange={(e) => setLibrarySort(e.target.value as LibrarySort)}
                            className="rounded-md border border-oled-border bg-oled-surface px-2 py-1 text-2xs text-zinc-200 transition-colors hover:border-zinc-700 focus:border-accent/60 focus:outline-none"
                          >
                            {LIBRARY_SORTS.map((mode) => (
                              <option key={mode} value={mode}>
                                {t(SORT_LABEL_KEYS[mode])}
                              </option>
                            ))}
                          </select>
                        </label>
                      )}
                    </div>
                  )}
                </div>
              )}

              <GameList
                games={filteredGames}
                totalDetected={platformPoolCount}
                viewMode={viewMode}
                isScanning={isScanning}
                launchingId={launchingId}
                warnings={report.warnings}
                onOpenDetail={(game) => setDetailGameId(game.id)}
                onLaunch={handleLaunchGame}
                onToggleFavorite={handleToggleFavorite}
                onOpenSettings={() => openSettings("library")}
                onAddLocalGame={openAddExeModal}
                badges={badges}
                runningIds={runningIds}
                cardInfo={config.cardInfo}
              />
            </>
          )}
          </Suspense>
          </div>
        </main>
      </div>

      {pagesPosition === "bottom" && pageTabs}
      </div>

      {commandRun && (
        <Suspense fallback={null}>
          <PluginCommandDialog
            run={commandRun}
            games={allGames}
            isTopmost={
              !detailGame &&
              !editingGame &&
              !isSettingsOpen &&
              !themeEditorBase &&
              !collectionModalState &&
              !isExportModalOpen &&
              !isAddExeModalOpen &&
              !isUpdateModalOpen &&
              !isPaletteOpen
            }
            onClose={closeCommand}
            onRunAgain={() => {
              if (commandRun) void startCommand(commandRun);
            }}
            onOpenGame={(game) => {
              closeCommand();
              setDetailGameId(game.id);
            }}
            onLaunch={handleLaunchGame}
          />
        </Suspense>
      )}

      {(detailGame || detailEverOpened) && (
        <Suspense fallback={null}>
          <GameDetail
            game={detailGame}
            layout={activeTheme.detail.layout}
            cards={activeTheme.detail.cards}
            compact={config.compactDetailWindowed !== false && !isWindowExpanded}
            emulatorName={
              detailGame?.platform === "emulator"
                ? (emulators.find((emulator) => emulator.id === detailGame.platformAppId)?.name ?? null)
                : null
            }
            isLaunching={Boolean(detailGame && launchingId !== null && launchingId === detailGameId)}
            isTopmost={
              Boolean(detailGame) &&
              !editingGame &&
              !isSettingsOpen &&
              !themeEditorBase &&
              !collectionModalState &&
              !isExportModalOpen &&
              !isAddExeModalOpen &&
              !isUpdateModalOpen &&
              !isPaletteOpen
            }
            onClose={closeDetail}
            onLaunch={handleLaunchGame}
            onSelectLaunchProfile={handleSelectLaunchProfile}
            onToggleFavorite={handleToggleFavorite}
            onToggleHidden={handleToggleHidden}
            onEdit={(game) => setEditingGameId(game.id)}
            onError={setStatusMessage}
            onSelectGenre={(key) => {
              if (!detailGame) return;
              setActiveCollectionId(null);
              setFilters({
                ...EMPTY_FILTERS,
                collection: collectionOf(detailGame),
                platform: detailGame.platform === "emulator" ? "emulator" : null,
                genre: key,
              });
              setSearchQuery("");
              showView("library");
              closeDetail();
            }}
            onSelectTag={(key) => {
              if (!detailGame) return;
              const isEmulatedDetail = detailGame.platform === "emulator";
              const genrePool = isEmulatedDetail ? emulatedGenres : genres;
              const isGenreInstead =
                (isEmulatedDetail || !tags.some((tag) => tag.key === key)) &&
                genrePool.some((genre) => genre.key === key);
              setActiveCollectionId(null);
              setFilters({
                ...EMPTY_FILTERS,
                collection: collectionOf(detailGame),
                platform: isEmulatedDetail && isGenreInstead ? "emulator" : null,
                ...(isGenreInstead ? { genre: key } : { tag: key }),
              });
              setSearchQuery("");
              showView("library");
              closeDetail();
            }}
            isRunning={detailGame ? runningIds.has(detailGame.id) : false}
            onSetStatus={handleSetStatus}
            onSetGenres={handleSetGenres}
            onSetNotes={handleSetNotes}
            includeNotesInShare={withExportDefaults(config.exportDefaults).includeNotesInShare}
            onUninstall={(game) => {
              uninstallGame(game)
                .then(() =>
                  showStatus(
                    t(
                      uninstallMode(game) === "uninstall"
                        ? "app.uninstallSent"
                        : isMac && game.platform === "gog"
                          ? "app.uninstallGogOnMac"
                          : "app.uninstallOpened",
                      { client: game.platform === "xbox" ? "Windows" : platformLabel(sourceOf(game), t) }
                    ),
                    "info"
                  )
                )
                .catch((err) =>
                  setStatusMessage(typeof err === "string" ? err : err instanceof Error ? err.message : t("app.statusError"))
                );
            }}
            canRemoveFromLibrary={
              detailGame
                ? isCustomExecutableGame(detailGame, config) ||
                  (detailGame.platform === "standalone" && !detailGame.isInstalled)
                : false
            }
            onRemoveFromLibrary={(game) => void handleRemoveCustomExecutable(game)}
            onOpenFolder={(game) => {
              openGameFolder(game).catch((err) =>
                setStatusMessage(typeof err === "string" ? err : err instanceof Error ? err.message : t("app.statusError"))
              );
            }}
            knownGenres={allKnownGenreLabels}
            plugins={detailPlugins}
          />
        </Suspense>
      )}

      {/* Notices float above every dialog: a failed launch or action confirmation stays readable.
          Fixed colors: the toast must stand out on any theme. */}
      {statusNotice && (
        <div
          role={statusNotice.tone === "error" ? "alert" : "status"}
          className={`fixed bottom-5 left-1/2 z-[60] flex w-[min(40rem,calc(100vw-2rem))] -translate-x-1/2 items-start justify-between gap-4 rounded-lg border px-4 py-3 text-xs leading-relaxed shadow-2xl ${
            statusNotice.tone === "success"
              ? "border-emerald-500/40 bg-emerald-950 text-emerald-100"
              : statusNotice.tone === "info"
                ? "border-sky-500/40 bg-sky-950 text-sky-100"
                : "border-red-500/40 bg-red-950 text-red-100"
          }`}
        >
          <span className="min-w-0 select-text break-words">{statusNotice.text}</span>
          <button
            type="button"
            onClick={() => setStatusNotice(null)}
            className="shrink-0 font-medium underline-offset-2 hover:underline"
          >
            {t("common.close")}
          </button>
        </div>
      )}

      {editingGame && (
        <Suspense fallback={null}>
          <EditGameModal
            game={editingGame}
            hasApiKey={hasApiKey}
            isTopmost={
              !isSettingsOpen &&
              !themeEditorBase &&
              !collectionModalState &&
              !isExportModalOpen &&
              !isAddExeModalOpen &&
              !isUpdateModalOpen &&
              !isPaletteOpen
            }
            onClose={closeEdit}
            onGameUpdated={upsertSingleGameInState}
            onOpenSettings={() => openSettings("library")}
          />
        </Suspense>
      )}

      {(isSettingsOpen || settingsEverOpened) && (
        <Suspense fallback={null}>
          <SettingsModal
            isOpen={isSettingsOpen}
            initialSection={settingsSection}
            initialConfig={config}
            currentLanguage={lang}
            userThemes={userThemes}
            themeWarnings={themeWarnings}
            onClose={() => setIsSettingsOpen(false)}
            onSave={handleSaveSettings}
            onThemesChanged={reloadThemes}
            onPreviewTheme={setPreviewTheme}
            onPreviewAccessibility={setPreviewAccessibility}
            onPreviewAnimations={setPreviewAnimations}
            onCustomizeTheme={(theme) => {
              // The editor is a side panel: close the dialog so the app shows the draft live
              setIsSettingsOpen(false);
              setPreviewAccessibility(null);
              setPreviewAnimations(null);
              setPreviewTheme(theme);
              setThemeEditorBase(theme);
            }}
            plugins={plugins}
            pluginWarnings={pluginWarnings}
            onPluginsChanged={async (saved) => {
              configRef.current = saved;
              onConfigChange(saved);
              await reloadPlugins();
            }}
            onBackupImported={async (saved) => {
              configRef.current = saved;
              onConfigChange(saved);
              await reloadThemes();
              await reloadPlugins();
              void performScan(false);
            }}
            onStoreSignedIn={() => void completeLibraryInBackground().catch(() => {})}
            updateCheck={updateCheck}
            isCheckingUpdate={isCheckingUpdate}
            updateCheckError={updateCheckError}
            updatesAsked={updatesAsked}
            onCheckForUpdate={() => void runUpdateCheck(true)}
            onOpenUpdate={openUpdateDialog}
            isTopmost={
              !themeEditorBase &&
              !collectionModalState &&
              !isExportModalOpen &&
              !isAddExeModalOpen &&
              !isUpdateModalOpen &&
              !isPaletteOpen
            }
          />
        </Suspense>
      )}

      {themeEditorBase && (
        <Suspense fallback={null}>
          <ThemeEditor
            baseTheme={themeEditorBase}
            isTopmost={!collectionModalState && !isExportModalOpen && !isAddExeModalOpen && !isUpdateModalOpen && !isPaletteOpen}
            onPreview={setPreviewTheme}
            onClose={closeThemeEditor}
            onSave={async (draft, replaceId) => {
              const saved = await saveTheme(draft, replaceId);
              await reloadThemes();
              // A theme the user just made is the one they want to use
              onConfigChange(
                await saveSettings({ ...configRef.current, language: lang, themeId: saved.id })
              );
              closeThemeEditor();
            }}
          />
        </Suspense>
      )}

      {collectionModalState !== null && (
        <Suspense fallback={null}>
          <SmartCollectionModal
            isOpen={true}
            initialCollection={collectionModalState.collection}
            defaultSort={activeTheme.library.defaultSort}
            games={games}
            emulatedGames={emulatedGames}
            allGames={allGames}
            knownGenres={allLibraryGenres}
            knownTags={allLibraryTags}
            existingIds={config.collections.map((c) => c.id)}
            installedOnly={installedOnly}
            isTopmost={!isExportModalOpen && !isAddExeModalOpen && !isPaletteOpen && !isUpdateModalOpen}
            zIndex={54}
            onClose={() => setCollectionModalState(null)}
            onSave={handleSaveSmartCollection}
          />
        </Suspense>
      )}

      {isExportModalOpen && (
        <Suspense fallback={null}>
          <ExportLibraryModal
            isOpen={isExportModalOpen}
            activeCollectionName={activeCollection?.name ?? null}
            activeCollectionInstalled={activeCollection?.installed ?? null}
            filteredGameIds={filteredGameIds}
            totalGamesCount={visibleGamesCount}
            installedOnly={installedOnly}
            isNarrowed={isNarrowed}
            baseCollection={filters.collection}
            exportDefaults={resolvedExportDefaults}
            isTopmost={!isAddExeModalOpen && !isPaletteOpen && !isUpdateModalOpen}
            zIndex={54}
            onClose={() => setIsExportModalOpen(false)}
            onError={setStatusMessage}
          />
        </Suspense>
      )}

      {isAddExeModalOpen && (
        <Suspense fallback={null}>
          <AddLocalGameModal
            onClose={() => setIsAddExeModalOpen(false)}
            onAdded={handleAddedCustomExecutable}
            isTopmost={!isPaletteOpen && !isSettingsOpen && !isUpdateModalOpen && !collectionModalState && !isExportModalOpen}
          />
        </Suspense>
      )}

      {isPaletteOpen && (
        <Suspense fallback={null}>
          <CommandPalette
            isOpen={isPaletteOpen}
            isTopmost={!isUpdateModalOpen}
            games={allGames}
            collections={config.collections}
            navPages={navPages}
            navGroups={navGroups}
            activeView={mainView}
            activeThemeId={activeTheme.id}
            userThemes={userThemes}
            pluginCommands={pluginCommands}
            installedOnly={installedOnly}
            settingsDisabled={themeEditorBase !== null}
            onClose={() => setIsPaletteOpen(false)}
            onOpenGame={(game) => {
              setIsPaletteOpen(false);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              closeCommand();
              setCollectionModalState(null);
              setIsExportModalOpen(false);
              setIsAddExeModalOpen(false);
              setDetailGameId(game.id);
            }}
            onLaunchGame={(game, profileId) => {
              setIsPaletteOpen(false);
              void handleLaunchGame(game, profileId);
            }}
            onSelectCollection={(col) => {
              setIsPaletteOpen(false);
              setDetailGameId(null);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              closeCommand();
              setCollectionModalState(null);
              setIsExportModalOpen(false);
              setIsAddExeModalOpen(false);
              selectSmartCollection(col);
            }}
            onNavigate={(view) => {
              setIsPaletteOpen(false);
              setDetailGameId(null);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              closeCommand();
              setCollectionModalState(null);
              setIsExportModalOpen(false);
              setIsAddExeModalOpen(false);
              if (view === "emulators") {
                setOpenEmulatorId(null);
                setSearchQuery("");
              }
              showView(view);
            }}
            onSelectTheme={(theme) => {
              setIsPaletteOpen(false);
              closeThemeEditor();
              commitInlineConfig({ themeId: theme.id });
            }}
            onCustomizeTheme={() => {
              setIsPaletteOpen(false);
              setDetailGameId(null);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              closeCommand();
              setCollectionModalState(null);
              setIsExportModalOpen(false);
              setIsAddExeModalOpen(false);
              setPreviewAccessibility(null);
              setPreviewAnimations(null);
              setPreviewTheme(activeTheme);
              setThemeEditorBase(activeTheme);
            }}
            onRunPluginCommand={(command) => {
              setIsPaletteOpen(false);
              setDetailGameId(null);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              setCollectionModalState(null);
              setIsExportModalOpen(false);
              setIsAddExeModalOpen(false);
              void startCommand(command);
            }}
            onScan={() => {
              setIsPaletteOpen(false);
              void performScan(true);
            }}
            onOpenSettings={() => openSettings()}
            onOpenExport={() => {
              setIsPaletteOpen(false);
              setDetailGameId(null);
              setEditingGameId(null);
              setIsSettingsOpen(false);
              closeCommand();
              setCollectionModalState(null);
              setIsAddExeModalOpen(false);
              setIsExportModalOpen(true);
            }}
            onOpenAddExe={openAddExeModal}
            onOpenBigPicture={canOpenBigPicture ? () => void openBigPicture() : undefined}
            onToggleInstalledOnly={() => {
              setIsPaletteOpen(false);
              changeInstalledOnly(!installedOnly);
            }}
          />
        </Suspense>
      )}

      {isUpdateModalOpen && (
        <Suspense fallback={null}>
          <UpdateModal
            update={updateCheck?.update ?? null}
            isOpen={isUpdateModalOpen}
            isTopmost={true}
            onClose={() => setIsUpdateModalOpen(false)}
            onSkipVersion={(version) => void handleSkipUpdateVersion(version)}
          />
        </Suspense>
      )}
    </div>
  );
}

export default App;
