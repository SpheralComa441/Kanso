import { useEffect, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode } from "react";
import {
  Accessibility,
  AlertTriangle,
  Bookmark,
  Check,
  Download,
  Eye,
  EyeOff,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  Home,
  Joystick,
  KeyRound,
  Languages,
  Library,
  Newspaper,
  Palette,
  Plus,
  Puzzle,
  RefreshCw,
  Settings2,
  SlidersHorizontal,
  Gauge,
  Tag,
  Trash2,
  Upload,
  UserRound,
  X,
  Tv,
} from "lucide-react";
import {
  LANGUAGES,
  LANGUAGE_NAMES,
  isLanguageCode,
  useI18n,
  type LanguageCode,
  type MessageKey,
} from "../i18n";
import {
  APP_VERSION,
  DEFAULT_EXPORT_COLUMNS,
  EXPORT_COLUMNS,
  deleteTheme,
  exportBackupToFile,
  exportCollectionsToFile,
  exportThemeToFile,
  importBackupFromFile,
  importCollectionsFromFile,
  importThemeFromFile,
  isRunningInTauri,
  listAutoBackupSnapshots,
  normalizePathKey,
  openAutoBackupFolder,
  openThemesFolder,
  pickCustomFolder,
  pickDirectoryPath,
  pickExecutableFile,
  restoreAutoBackupSnapshot,
  runAutoBackupNow,
  searchWeatherPlaces,
  DEAL_STORES,
  homePluginPart,
  withAutoBackup,
  withCustomExecutables,
  withDisabledScanners,
  withExportDefaults,
} from "../lib/backend";
import {
  BUILTIN_THEMES,
  DEFAULT_THEME,
  READABLE_FONTS,
  TEXT_SCALE_OPTIONS,
  isBuiltinTheme,
  resolveTheme,
  ANIMATION_CHOICES,
} from "../lib/themes";
import type {
  AccessibilityConfig,
  AnimationsChoice,
  AppConfig,
  AutoBackupConfig,
  AutoBackupEntry,
  BackupImportReport,
  CustomCollection,
  ExportDefaultsConfig,
  ExportFormat,
  HomeSection,
  PlaceMatch,
  PluginInfo,
  PluginState,
  Theme,
  UpdateCheckResult,
} from "../types/game";
import { SCREENSAVER_CHOICES } from "../lib/bigPicture";
import { CARD_INFO_CHOICES } from "../lib/cardInfo";
import { useFeatures } from "../lib/features";
import { isMac, SCANNABLE_PLATFORMS } from "../lib/platform";
import { platformLabel } from "../lib/platforms";
import { isLocalPathHere, isProgramPath } from "../lib/programPaths";
import { DlssSettings } from "./DlssSettings";
import { KansoMark } from "./KansoMark";
import { NewsSettings } from "./NewsSettings";
import { EmulatorsSettings } from "./EmulatorsSettings";
import { PluginsSettings } from "./PluginsSettings";
import { StoreAccountsSettings } from "./StoreAccountsSettings";
import { storeLabel } from "../lib/deals";

/** The categories the settings are grouped in, in the order the dialog lists them. */
export type SettingsSection =
  | "general"
  | "appearance"
  | "home"
  | "store"
  | "news"
  | "dlss"
  | "accessibility"
  | "library"
  | "accounts"
  | "emulators"
  | "plugins";

const SECTIONS: { id: SettingsSection; icon: typeof Palette; label: MessageKey }[] = [
  { id: "general", icon: Settings2, label: "settings.cat.general" },
  { id: "appearance", icon: Palette, label: "settings.cat.appearance" },
  { id: "home", icon: Home, label: "sidebar.home" },
  { id: "store", icon: Tag, label: "sidebar.store" },
  { id: "news", icon: Newspaper, label: "sidebar.news" },
  { id: "dlss", icon: Gauge, label: "dlss.title" },
  { id: "accessibility", icon: Accessibility, label: "a11y.section" },
  { id: "library", icon: Library, label: "settings.cat.library" },
  { id: "accounts", icon: UserRound, label: "accounts.title" },
  { id: "emulators", icon: Joystick, label: "settings.emulators" },
  { id: "plugins", icon: Puzzle, label: "settings.plugins" },
];

/** The parts of Home the user can leave out, with what each one is. */
const HOME_SECTION_CHOICES: [HomeSection, MessageKey, MessageKey][] = [
  ["resume", "home.resume", "settings.homeResumeHelp"],
  ["upNext", "home.upNext", "settings.homeUpNextHelp"],
  ["mostPlayed", "home.mostPlayed", "settings.homeMostPlayedHelp"],
  ["recommendations", "store.picks", "settings.homePicksHelp"],
  ["deals", "settings.homeDeals", "settings.homeDealsHelp"],
];

interface PanelProps {
  id: SettingsSection;
  active: boolean;
  title: string;
  description?: string;
  children: ReactNode;
}

/**
 * The settings of one category. Every panel stays in the page while another is shown: what
 * was typed or started in it (a sign-in under way, a field half filled) is not lost by
 * looking at another category, and Save saves them all.
 */
function Panel({ id, active, title, description, children }: PanelProps) {
  return (
    <div
      role="tabpanel"
      id={`settings-panel-${id}`}
      aria-labelledby={`settings-tab-${id}`}
      hidden={!active}
      className="settings-panel space-y-6"
    >
      <header className="space-y-1.5 border-b border-oled-border pb-4">
        <h3 className="text-sm font-semibold text-zinc-50">{title}</h3>
        {description && <p className="max-w-3xl text-2xs leading-relaxed text-zinc-400">{description}</p>}
      </header>
      {children}
    </div>
  );
}

interface SettingsModalProps {
  isOpen: boolean;
  /** The category to show when the dialog opens; without one, the last one looked at. */
  initialSection?: SettingsSection | null;
  initialConfig: AppConfig;
  /** Language currently shown (the saved one, or the one detected on first run). */
  currentLanguage: LanguageCode;
  userThemes: Theme[];
  themeWarnings?: string[];
  onClose: () => void;
  onSave: (updated: AppConfig) => Promise<void>;
  /** Re-reads the installed themes after an import or a delete. */
  onThemesChanged: () => Promise<Theme[]>;
  /** Shows a theme right away without saving it; `null` goes back to the saved one. */
  onPreviewTheme: (theme: Theme | null) => void;
  /** Same for accessibility choices: tried at once, kept only when saved. */
  onPreviewAccessibility: (accessibility: AccessibilityConfig | null) => void;
  /** Shows the app with this choice for the animations while the dialog is open. */
  onPreviewAnimations: (animations: AnimationsChoice | null) => void;
  onCustomizeTheme: (theme: Theme) => void;
  plugins: PluginInfo[];
  pluginWarnings: string[];
  /** A plugin was installed or removed: adopt the settings the backend saved. */
  onPluginsChanged: (saved: AppConfig) => Promise<void>;
  /** Someone signed in to a store: its games can be fetched. */
  onStoreSignedIn: () => void;
  /** Latest in-app update check status and handlers. */
  updateCheck: UpdateCheckResult | null;
  isCheckingUpdate: boolean;
  updateCheckError: string | null;
  /** Grows each time the menu bar of a Mac asks for updates: the answer is brought in view. */
  updatesAsked: number;
  onCheckForUpdate: () => void;
  onOpenUpdate: () => void;
  /** Called after importing a full `.kanso-backup.json` archive so the shell refreshes everything. */
  onBackupImported?: (config: AppConfig) => Promise<void> | void;
  /** `false` while another modal (such as the update dialog) is stacked on top. */
  isTopmost?: boolean;
}

const SKIPPED_EXE_PATTERNS = isMac
  ? "unins, crash, redist, setup, updater, launcher"
  : "unins, crash, redist, dxsetup, vc_redist, launcher";

export function SettingsModal({
  isOpen,
  initialSection,
  initialConfig,
  currentLanguage,
  userThemes,
  themeWarnings = [],
  onClose,
  onSave,
  onThemesChanged,
  onPreviewTheme,
  onPreviewAccessibility,
  onPreviewAnimations,
  onCustomizeTheme,
  plugins,
  pluginWarnings,
  onPluginsChanged,
  onStoreSignedIn,
  updateCheck,
  isCheckingUpdate,
  updateCheckError,
  updatesAsked,
  onCheckForUpdate,
  onOpenUpdate,
  onBackupImported,
  isTopmost = true,
}: SettingsModalProps) {
  const { t, relativePast } = useI18n();
  const features = useFeatures();
  const sections = SECTIONS.filter((entry) => entry.id !== "dlss" || features.dlss);
  const [section, setSection] = useState<SettingsSection>("general");
  const formRef = useRef<HTMLFormElement>(null);
  // Changes each time the dialog opens or closes: a save that ends after that (the scan it
  // waits for can be long) belongs to a dialog that is no longer the one on screen
  const openingRef = useRef(0);
  const [apiKey, setApiKey] = useState(initialConfig.steamgriddbApiKey);
  const [showKey, setShowKey] = useState(false);
  const [folders, setFolders] = useState<string[]>(initialConfig.customFolders);
  const [manualFolderInput, setManualFolderInput] = useState("");
  const [executables, setExecutables] = useState<string[]>(() =>
    withCustomExecutables(initialConfig.customExecutables)
  );
  const [manualExeInput, setManualExeInput] = useState("");
  const [minimizeOnLaunch, setMinimizeOnLaunch] = useState(
    initialConfig.minimizeToTrayOnLaunch
  );
  const [language, setLanguage] = useState<LanguageCode>(currentLanguage);
  const [themeId, setThemeId] = useState<string | null>(initialConfig.themeId);
  const [accessibility, setAccessibility] = useState<AccessibilityConfig>(
    initialConfig.accessibility
  );
  const [trackPlaytime, setTrackPlaytime] = useState(initialConfig.trackPlaytime);
  const [gamepadNavigation, setGamepadNavigation] = useState(initialConfig.gamepadNavigation);
  const [expandGenresOnClick, setExpandGenresOnClick] = useState(initialConfig.expandGenresOnClick);
  const [compactDetailWindowed, setCompactDetailWindowed] = useState(
    initialConfig.compactDetailWindowed !== false
  );
  const [bigPicture, setBigPicture] = useState(initialConfig.bigPicture);
  const [checkForUpdates, setCheckForUpdates] = useState(initialConfig.checkForUpdates);
  const [animations, setAnimations] = useState(initialConfig.animations);
  const [cardInfo, setCardInfo] = useState(initialConfig.cardInfo);
  const [hiddenSections, setHiddenSections] = useState(initialConfig.hiddenSections);
  const [home, setHome] = useState(initialConfig.home);
  const [store, setStore] = useState(initialConfig.store);
  const [dlssUpdates, setDlssUpdates] = useState(initialConfig.dlssUpdates);
  const [newsSourcesChosen, setNewsSourcesChosen] = useState(initialConfig.newsSources);
  const [newsFeeds, setNewsFeeds] = useState(initialConfig.newsFeeds);
  // Looking for the place whose weather to follow: what was typed, and what was found
  const [placeQuery, setPlaceQuery] = useState("");
  const [places, setPlaces] = useState<PlaceMatch[] | "searching" | null>(null);
  const [emulators, setEmulators] = useState(initialConfig.emulators);
  const [hasGamePass, setHasGamePass] = useState(initialConfig.hasGamePass);
  const [gamePassCatalog, setGamePassCatalog] = useState(initialConfig.gamePassCatalog);
  const [collections, setCollections] = useState<CustomCollection[]>(initialConfig.collections);
  const [disabledScanners, setDisabledScanners] = useState<string[]>(() =>
    withDisabledScanners(initialConfig.disabledScanners)
  );
  const [autoBackup, setAutoBackup] = useState<AutoBackupConfig>(() =>
    withAutoBackup(initialConfig.autoBackup)
  );
  const [autoSnapshots, setAutoSnapshots] = useState<AutoBackupEntry[]>([]);
  const [isRunningAutoBackup, setIsRunningAutoBackup] = useState(false);
  const [intervalDraft, setIntervalDraft] = useState<string>(() =>
    String(withAutoBackup(initialConfig.autoBackup).intervalHours)
  );
  const [keepDraft, setKeepDraft] = useState<string>(() =>
    String(withAutoBackup(initialConfig.autoBackup).maxSnapshots)
  );
  const [exportDefaults, setExportDefaults] = useState<ExportDefaultsConfig>(() =>
    withExportDefaults(initialConfig.exportDefaults)
  );
  const [pluginBackgroundFill, setPluginBackgroundFill] = useState<boolean>(
    initialConfig.pluginBackgroundFill !== false
  );
  const [pluginBatchPauseMs, setPluginBatchPauseMs] = useState<number>(
    initialConfig.pluginBatchPauseMs ?? 850
  );
  const [pluginStates, setPluginStates] = useState<Record<string, PluginState>>(
    initialConfig.plugins
  );
  const [themeNotice, setThemeNotice] = useState<{
    type: "success" | "error";
    text: string;
  } | null>(null);
  const [libraryNotice, setLibraryNotice] = useState<{
    type: "success" | "error";
    text: string;
  } | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    openingRef.current += 1;
    if (isOpen) {
      if (initialSection) setSection(initialSection);
      setIsSaving(false);
      setApiKey(initialConfig.steamgriddbApiKey);
      setFolders(initialConfig.customFolders);
      setExecutables(withCustomExecutables(initialConfig.customExecutables));
      setManualExeInput("");
      setMinimizeOnLaunch(initialConfig.minimizeToTrayOnLaunch);
      setLanguage(currentLanguage);
      setThemeId(initialConfig.themeId);
      setAccessibility(initialConfig.accessibility);
      setTrackPlaytime(initialConfig.trackPlaytime);
      setGamepadNavigation(initialConfig.gamepadNavigation);
      setExpandGenresOnClick(initialConfig.expandGenresOnClick);
      setCompactDetailWindowed(initialConfig.compactDetailWindowed !== false);
      setBigPicture(initialConfig.bigPicture);
      setCheckForUpdates(initialConfig.checkForUpdates);
      setAnimations(initialConfig.animations);
      setCardInfo(initialConfig.cardInfo);
      setHiddenSections(initialConfig.hiddenSections);
      setHome(initialConfig.home);
      setStore(initialConfig.store);
      setDlssUpdates(initialConfig.dlssUpdates);
      setNewsSourcesChosen(initialConfig.newsSources);
      setNewsFeeds(initialConfig.newsFeeds);
      setPlaceQuery("");
      setPlaces(null);
      setEmulators(initialConfig.emulators);
      setHasGamePass(initialConfig.hasGamePass);
      setGamePassCatalog(initialConfig.gamePassCatalog);
      setCollections(initialConfig.collections);
      setDisabledScanners(withDisabledScanners(initialConfig.disabledScanners));
      const cleanAutoBackup = withAutoBackup(initialConfig.autoBackup);
      setAutoBackup(cleanAutoBackup);
      setIntervalDraft(String(cleanAutoBackup.intervalHours));
      setKeepDraft(String(cleanAutoBackup.maxSnapshots));
      setExportDefaults(withExportDefaults(initialConfig.exportDefaults));
      setPluginBackgroundFill(initialConfig.pluginBackgroundFill !== false);
      setPluginBatchPauseMs(initialConfig.pluginBatchPauseMs ?? 850);
      setPluginStates(initialConfig.plugins);
      setManualFolderInput("");
      setShowKey(false);
      setErrorMsg(null);
      setThemeNotice(null);
      setLibraryNotice(null);
      void listAutoBackupSnapshots()
        .then(setAutoSnapshots)
        .catch(() => setAutoSnapshots([]));
    }
    // Only when the dialog opens: edits in progress must survive background updates
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen]);

  const findPlaces = async () => {
    if (placeQuery.trim().length < 2) return;
    setPlaces("searching");
    try {
      setPlaces(await searchWeatherPlaces(placeQuery));
    } catch (err) {
      setPlaces(null);
      setErrorMsg(typeof err === "string" ? err : t("settings.homeWeatherError"));
    }
  };

  const closeWithoutSaving = () => {
    onPreviewTheme(null);
    onPreviewAccessibility(null);
    onPreviewAnimations(null);
    onClose();
  };

  const changeAccessibility = (change: Partial<AccessibilityConfig>) => {
    const next = { ...accessibility, ...change };
    setAccessibility(next);
    onPreviewAccessibility(next);
  };

  useEffect(() => {
    if (!isOpen || !isTopmost) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      closeWithoutSaving();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, isTopmost]);

  const updatesShown = useRef(0);
  useEffect(() => {
    if (!isOpen || updatesShown.current === updatesAsked) return;
    if (section !== "general") {
      setSection("general");
      return;
    }
    updatesShown.current = updatesAsked;
    document.getElementById("settings-check-updates-button")?.scrollIntoView({ block: "center" });
  }, [isOpen, section, updatesAsked]);

  if (!isOpen) return null;

  const showSection = (next: SettingsSection) => {
    setSection(next);
    // Each category starts from its top
    if (formRef.current) formRef.current.scrollTop = 0;
  };

  /** Arrow keys walk the categories, as in any list of tabs. */
  const moveAmongSections = (e: ReactKeyboardEvent, from: SettingsSection) => {
    const index = sections.findIndex((entry) => entry.id === from);
    const target =
      e.key === "ArrowDown" || e.key === "ArrowRight"
        ? sections[(index + 1) % sections.length]
        : e.key === "ArrowUp" || e.key === "ArrowLeft"
          ? sections[(index + sections.length - 1) % sections.length]
          : e.key === "Home"
            ? sections[0]
            : e.key === "End"
              ? sections[sections.length - 1]
              : null;
    if (!target) return;
    e.preventDefault();
    showSection(target.id);
    document.getElementById(`settings-tab-${target.id}`)?.focus();
  };

  const allThemes = [...BUILTIN_THEMES, ...userThemes];
  const selectedTheme = resolveTheme(themeId, userThemes);

  const selectTheme = (theme: Theme) => {
    setThemeId(theme.id);
    onPreviewTheme(theme);
  };

  const reportThemeError = (err: unknown) =>
    setThemeNotice({
      type: "error",
      text: typeof err === "string" ? err : t("theme.error"),
    });

  const handleImportTheme = async () => {
    setThemeNotice(null);
    if (!isRunningInTauri()) {
      setThemeNotice({ type: "error", text: t("theme.previewOnly") });
      return;
    }
    try {
      const imported = await importThemeFromFile();
      if (!imported) return;
      await onThemesChanged();
      selectTheme(imported);
      setThemeNotice({
        type: "success",
        text: t("theme.imported", { name: imported.name }),
      });
    } catch (err) {
      reportThemeError(err);
    }
  };

  const handleExportTheme = async () => {
    setThemeNotice(null);
    try {
      if (await exportThemeToFile(selectedTheme)) {
        setThemeNotice({ type: "success", text: t("theme.exported") });
      }
    } catch (err) {
      reportThemeError(err);
    }
  };

  const handleDeleteTheme = async (theme: Theme) => {
    setThemeNotice(null);
    try {
      await deleteTheme(theme.id);
      await onThemesChanged();
      if (themeId === theme.id) selectTheme(DEFAULT_THEME);
      setThemeNotice({
        type: "success",
        text: t("theme.deleted", { name: theme.name }),
      });
    } catch (err) {
      reportThemeError(err);
    }
  };

  const reportLibraryError = (err: unknown) =>
    setLibraryNotice({
      type: "error",
      text:
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : t("settings.saveError"),
    });

  const handleExportBackup = async () => {
    setLibraryNotice(null);
    try {
      const summary = await exportBackupToFile();
      if (!summary) return;
      setLibraryNotice({
        type: "success",
        text: t("settings.backupExported", {
          games: summary.gamesCount,
          sessions: summary.sessionsCount,
          themes: summary.themesCount,
        }),
      });
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const applyRestoredBackupReport = async (report: BackupImportReport) => {
    const saved = report.config;
    setApiKey(saved.steamgriddbApiKey);
    setFolders(saved.customFolders);
    setExecutables(withCustomExecutables(saved.customExecutables));
    setManualExeInput("");
    setMinimizeOnLaunch(saved.minimizeToTrayOnLaunch);
    if (isLanguageCode(saved.language)) setLanguage(saved.language);
    setThemeId(saved.themeId);
    setAccessibility(saved.accessibility);
    setTrackPlaytime(saved.trackPlaytime);
    setGamepadNavigation(saved.gamepadNavigation);
    setExpandGenresOnClick(saved.expandGenresOnClick);
    setCompactDetailWindowed(saved.compactDetailWindowed !== false);
    setBigPicture(saved.bigPicture);
    setCheckForUpdates(saved.checkForUpdates);
    setAnimations(saved.animations);
    setCardInfo(saved.cardInfo);
    setHiddenSections(saved.hiddenSections);
    setHome(saved.home);
    setStore(saved.store);
    setDlssUpdates(saved.dlssUpdates);
    setNewsSourcesChosen(saved.newsSources);
    setNewsFeeds(saved.newsFeeds);
    setEmulators(saved.emulators);
    setHasGamePass(saved.hasGamePass);
    setGamePassCatalog(saved.gamePassCatalog);
    setCollections(saved.collections);
    setDisabledScanners(withDisabledScanners(saved.disabledScanners));
    const restoredAuto = withAutoBackup(saved.autoBackup);
    setAutoBackup(restoredAuto);
    setIntervalDraft(String(restoredAuto.intervalHours));
    setKeepDraft(String(restoredAuto.maxSnapshots));
    setExportDefaults(withExportDefaults(saved.exportDefaults));
    setPluginBackgroundFill(saved.pluginBackgroundFill !== false);
    setPluginBatchPauseMs(saved.pluginBatchPauseMs ?? 850);
    setPluginStates(saved.plugins);
    onPreviewTheme(null);
    onPreviewAccessibility(null);
    onPreviewAnimations(null);
    await onBackupImported?.(saved);
    setLibraryNotice({
      type: "success",
      text: t("settings.backupImported", {
        games: report.gamesImported,
        sessions: report.sessionsImported,
        themes: report.themesImported,
      }),
    });
  };

  const handleImportBackup = async () => {
    setLibraryNotice(null);
    try {
      const report = await importBackupFromFile();
      if (!report) return;
      await applyRestoredBackupReport(report);
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const handleRunAutoBackupNow = async () => {
    setLibraryNotice(null);
    setIsRunningAutoBackup(true);
    try {
      const created = await runAutoBackupNow();
      const updated = await listAutoBackupSnapshots();
      setAutoSnapshots(updated);
      if (created) {
        setLibraryNotice({
          type: "success",
          text: t("settings.autoBackupCreated"),
        });
      }
    } catch (err) {
      reportLibraryError(err);
    } finally {
      setIsRunningAutoBackup(false);
    }
  };

  const handleRestoreSnapshot = async (path: string) => {
    setLibraryNotice(null);
    try {
      const report = await restoreAutoBackupSnapshot(path);
      await applyRestoredBackupReport(report);
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const handlePickAutoBackupDir = async () => {
    try {
      const picked = await pickDirectoryPath(autoBackup.customDir);
      if (picked) {
        setAutoBackup((prev) => ({ ...prev, customDir: picked }));
      }
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const handleOpenAutoBackupDir = async () => {
    setLibraryNotice(null);
    try {
      await openAutoBackupFolder();
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const handleExportCollections = async () => {
    setLibraryNotice(null);
    try {
      if (await exportCollectionsToFile(collections)) {
        setLibraryNotice({ type: "success", text: t("collections.exported") });
      }
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const handleImportCollections = async () => {
    setLibraryNotice(null);
    try {
      const saved = await importCollectionsFromFile();
      if (!saved) return;
      setCollections(saved.collections);
      await onPluginsChanged(saved);
      setLibraryNotice({
        type: "success",
        text: t("collections.imported", { count: saved.collections.length }),
      });
    } catch (err) {
      reportLibraryError(err);
    }
  };

  const addFolderPath = (rawPath: string): boolean => {
    const trimmed = rawPath.trim();
    if (!trimmed) return false;
    if (trimmed.startsWith("\\\\") || trimmed.startsWith("//")) {
      setErrorMsg(t("addExe.uncError"));
      return false;
    }
    if (!isLocalPathHere(trimmed)) {
      setErrorMsg(t("settings.folderInvalidPath"));
      return false;
    }
    setErrorMsg(null);
    const norm = (f: string) =>
      f.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
    if (!folders.some((f) => norm(f) === norm(trimmed))) {
      setFolders((prev) => [...prev, trimmed]);
    }
    return true;
  };

  const handleBrowseFolder = async () => {
    try {
      const picked = await pickCustomFolder();
      if (picked) addFolderPath(picked);
    } catch (err) {
      setErrorMsg(
        typeof err === "string" ? err : t("settings.folderPickerError")
      );
    }
  };

  const handleAddManualFolder = () => {
    if (!manualFolderInput.trim()) return;
    if (addFolderPath(manualFolderInput)) {
      setManualFolderInput("");
    }
  };

  const addExecutablePath = (rawPath: string): boolean => {
    const trimmed = rawPath.trim();
    if (!trimmed) return false;
    if (trimmed.startsWith("\\\\") || trimmed.startsWith("//")) {
      setErrorMsg(t("addExe.uncError"));
      return false;
    }
    if (!isProgramPath(trimmed)) {
      setErrorMsg(t("addExe.invalidPath"));
      return false;
    }
    setErrorMsg(null);
    setExecutables((prev) => {
      if (prev.some((item) => normalizePathKey(item) === normalizePathKey(trimmed))) {
        return prev;
      }
      if (prev.length >= 500) return prev;
      return [...prev, trimmed];
    });
    return true;
  };

  const handleBrowseExecutable = async () => {
    try {
      const picked = await pickExecutableFile();
      if (picked) addExecutablePath(picked);
    } catch (err) {
      setErrorMsg(
        typeof err === "string" ? err : t("settings.exePickerError")
      );
    }
  };

  const handleAddManualExecutable = () => {
    const trimmed = manualExeInput.trim();
    if (!trimmed) return;
    if (addExecutablePath(trimmed)) {
      setManualExeInput("");
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleanAutoDir = autoBackup.customDir?.trim() ?? "";
    if (cleanAutoDir.startsWith("\\\\") || cleanAutoDir.startsWith("//")) {
      setErrorMsg(t("settings.autoBackupUncError"));
      return;
    }
    const opening = openingRef.current;
    setIsSaving(true);
    setErrorMsg(null);
    try {
      await onSave({
        steamgriddbApiKey: apiKey.trim(),
        customFolders: folders,
        customExecutables: withCustomExecutables(executables),
        minimizeToTrayOnLaunch: minimizeOnLaunch,
        language,
        themeId: selectedTheme.id,
        accessibility,
        trackPlaytime,
        plugins: pluginStates,
        animations,
        // Kept in Kanso's order, whatever order they were ticked in
        cardInfo: CARD_INFO_CHOICES.filter((item) => cardInfo.includes(item)),
        hiddenSections,
        home,
        store,
        dlssUpdates,
        newsSources: newsSourcesChosen,
        newsFeeds,
        // An entry that says nothing (no executable, folder or argument) is not kept
        emulators: emulators.filter(
          (emulator) => emulator.exePath.trim() || emulator.folders.length > 0 || emulator.args.trim()
        ),
        hasGamePass,
        gamePassCatalog,
        checkForUpdates,
        skippedUpdateVersion: initialConfig.skippedUpdateVersion,
        collections,
        gamepadNavigation,
        expandGenresOnClick,
        compactDetailWindowed,
        bigPicture,
        disabledScanners,
        autoBackup: withAutoBackup(autoBackup),
        exportDefaults: withExportDefaults(exportDefaults),
        pluginBackgroundFill,
        pluginBatchPauseMs,
      });
      // Closed meanwhile: the dialog on screen now, if any, was opened after this save
      if (openingRef.current !== opening) return;
      onPreviewTheme(null);
      onPreviewAccessibility(null);
      onPreviewAnimations(null);
      onClose();
    } catch (err) {
      setErrorMsg(typeof err === "string" ? err : t("settings.saveError"));
    } finally {
      if (openingRef.current === opening) setIsSaving(false);
    }
  };

  const keyConfigured = apiKey.trim().length > 0;
  const smallButton =
    "inline-flex items-center gap-1.5 rounded-md border border-oled-border bg-oled-elevated px-2.5 py-1 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600";

  return (
    <div
      className="below-header fixed inset-x-0 bottom-0 z-[52] flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm motion-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) closeWithoutSaving();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-modal-title"
        className="settings-sheet motion-sheet flex w-full flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
      >
        {/* Header */}
        <div className="flex shrink-0 items-center justify-between border-b border-oled-border px-6 py-4">
          <div>
            <h2
              id="settings-modal-title"
              className="text-base font-semibold text-zinc-100"
            >
              {t("settings.title")}
            </h2>
            <p className="mt-0.5 text-xs text-zinc-400">{t("settings.subtitle")}</p>
          </div>
          <button
            id="close-settings-button"
            type="button"
            onClick={closeWithoutSaving}
            aria-label={t("settings.close")}
            className="rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-200"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex min-h-0 flex-1">
          {/* The categories: each shows its own settings on the right */}
          <nav
            id="settings-nav"
            role="tablist"
            aria-orientation="vertical"
            aria-label={t("settings.categories")}
            className="settings-nav scroll-area flex shrink-0 flex-col gap-0.5 overflow-y-auto border-r border-oled-border p-3"
          >
            {sections.map(({ id, icon: Icon, label }) => {
              const selected = section === id;
              return (
                <button
                  key={id}
                  id={`settings-tab-${id}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  aria-controls={`settings-panel-${id}`}
                  tabIndex={selected ? 0 : -1}
                  onClick={() => showSection(id)}
                  onKeyDown={(e) => moveAmongSections(e, id)}
                  className={`nav-item flex w-full items-center gap-2.5 rounded-md px-3 py-2 text-left text-xs ${
                    selected
                      ? "bg-oled-elevated font-medium text-zinc-100"
                      : "text-zinc-400 hover:bg-oled-elevated/60 hover:text-zinc-200"
                  }`}
                >
                  <Icon className={`h-4 w-4 shrink-0 ${selected ? "text-accent" : ""}`} />
                  <span className="min-w-0 flex-1 truncate">{t(label)}</span>
                </button>
              );
            })}
          </nav>

          <form
            id="settings-form"
            ref={formRef}
            // Each field keeps its own value in range: the browser's check would refuse the
            // whole Save, without a word, for a field of a panel that is not in view
            noValidate
            onSubmit={handleSubmit}
            className="min-h-0 min-w-0 flex-1 scroll-area overflow-y-auto px-7 py-6"
          >
            {errorMsg && (
              <div className="mb-5 select-text rounded-lg border border-red-500/30 bg-red-500/10 px-3.5 py-2.5 text-xs text-red-200">
                {errorMsg}
              </div>
            )}


            <Panel
              id="general"
              active={section === "general"}
              title={t("settings.cat.general")}
              description={t("settings.cat.generalHelp")}
            >
              {/* Language */}
              <section className="space-y-2">
                <label
                  htmlFor="language-select"
                  className="flex items-center gap-1.5 text-xs font-medium text-zinc-200"
                >
                  <Languages className="h-3.5 w-3.5 text-accent" />
                  <span>{t("settings.language")}</span>
                </label>
                <select
                  id="language-select"
                  value={language}
                  onChange={(e) => {
                    if (isLanguageCode(e.target.value)) setLanguage(e.target.value);
                  }}
                  className="block w-full max-w-sm rounded-lg border border-oled-border bg-oled-bg px-3 py-2 text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
                >
                  {LANGUAGES.map((code) => (
                    <option key={code} value={code}>
                      {LANGUAGE_NAMES[code]}
                    </option>
                  ))}
                </select>
                <p className="text-2xs text-zinc-500">{t("settings.languageHelp")}</p>
              </section>

              {/* What the side panel shows */}
              <section id="settings-sidebar" className="space-y-2">
                <div>
                  <span className="block text-xs font-medium text-zinc-200">{t("settings.sidebar")}</span>
                  <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.sidebarHelp")}</p>
                </div>
                {(
                  [
                    ["home", "settings.showHome", "settings.showHomeHelp"],
                    ["store", "settings.showStore", "settings.showStoreHelp"],
                    ["news", "settings.showNews", "settings.showNewsHelp"],
                    ["tags", "settings.showTags", "settings.showTagsHelp"],
                  ] as const
                ).map(([name, label, help]) => (
                  <div
                    key={name}
                    className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2"
                  >
                    <div>
                      <label htmlFor={`show-section-${name}`} className="block text-xs font-medium text-zinc-200">
                        {t(label)}
                      </label>
                      <p className="text-2xs text-zinc-500">{t(help)}</p>
                    </div>
                    <input
                      id={`show-section-${name}`}
                      type="checkbox"
                      checked={!hiddenSections.includes(name)}
                      onChange={(e) =>
                        setHiddenSections((current) =>
                          e.target.checked ? current.filter((entry) => entry !== name) : [...current, name]
                        )
                      }
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </div>
                ))}
                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2">
                  <div>
                    <label htmlFor="expand-genres-on-click-checkbox" className="block text-xs font-medium text-zinc-200">
                      {t("settings.expandGenresOnClick")}
                    </label>
                    <p className="text-2xs text-zinc-500">{t("settings.expandGenresOnClickHelp")}</p>
                  </div>
                  <input
                    id="expand-genres-on-click-checkbox"
                    type="checkbox"
                    checked={expandGenresOnClick}
                    onChange={(e) => setExpandGenresOnClick(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </div>
              </section>

              {/* How the app behaves around a game */}
              <div className="space-y-2">
                {/* Launch behavior */}
                <section className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label
                      htmlFor="minimize-to-tray-checkbox"
                      className="block text-xs font-medium text-zinc-200"
                    >
                      {t("settings.trayTitle")}
                    </label>
                    <p className="text-2xs text-zinc-500">{t("settings.trayHelp")}</p>
                  </div>
                  <input
                    id="minimize-to-tray-checkbox"
                    type="checkbox"
                    checked={minimizeOnLaunch}
                    onChange={(e) => setMinimizeOnLaunch(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </section>

                {/* Play time */}
                <section className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label
                      htmlFor="track-playtime-checkbox"
                      className="block text-xs font-medium text-zinc-200"
                    >
                      {t("settings.trackTitle")}
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.trackHelp")}</p>
                  </div>
                  <input
                    id="track-playtime-checkbox"
                    type="checkbox"
                    checked={trackPlaytime}
                    onChange={(e) => setTrackPlaytime(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </section>

                {/* Compact detail sheet when windowed */}
                <section className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label
                      htmlFor="compact-detail-windowed-checkbox"
                      className="block text-xs font-medium text-zinc-200"
                    >
                      {t("settings.compactDetailWindowed")}
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">
                      {t("settings.compactDetailWindowedHelp")}
                    </p>
                  </div>
                  <input
                    id="compact-detail-windowed-checkbox"
                    type="checkbox"
                    checked={compactDetailWindowed}
                    onChange={(e) => setCompactDetailWindowed(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </section>

                {/* Gamepad navigation */}
                <section className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label
                      htmlFor="gamepad-navigation-checkbox"
                      className="flex items-center gap-1.5 text-xs font-medium text-zinc-200"
                    >
                      <Joystick className="h-3.5 w-3.5 text-accent" />
                      <span>{t("settings.gamepadTitle")}</span>
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">
                      {t("settings.gamepadHelp")}
                    </p>
                  </div>
                  <input
                    id="gamepad-navigation-checkbox"
                    type="checkbox"
                    checked={gamepadNavigation}
                    onChange={(e) => setGamepadNavigation(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </section>

                {/* Big Picture */}
                <section
                  id="settings-big-picture"
                  className="space-y-2.5 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5"
                >
                  <div>
                    <span className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
                      <Tv className="h-3.5 w-3.5 text-accent" />
                      <span>{t("settings.bigPictureTitle")}</span>
                    </span>
                    <p className="text-2xs leading-relaxed text-zinc-500">
                      {t("settings.bigPictureHelp")}
                    </p>
                  </div>
                  <label className="flex items-center justify-between gap-4 text-xs text-zinc-300">
                    <span>{t("big.startIn")}</span>
                    <input
                      id="big-picture-start-checkbox"
                      type="checkbox"
                      checked={bigPicture.startIn}
                      onChange={(e) => setBigPicture({ ...bigPicture, startIn: e.target.checked })}
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </label>
                  <label className="flex items-center justify-between gap-4 text-xs text-zinc-300">
                    <span>{t("big.sounds")}</span>
                    <input
                      id="big-picture-sounds-checkbox"
                      type="checkbox"
                      checked={bigPicture.sounds}
                      onChange={(e) => setBigPicture({ ...bigPicture, sounds: e.target.checked })}
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </label>
                  <label className="flex items-center justify-between gap-4 text-xs text-zinc-300">
                    <span>{t("big.compactLibrary")}</span>
                    <input
                      id="big-picture-compact-checkbox"
                      type="checkbox"
                      checked={bigPicture.compactLibrary}
                      onChange={(e) => setBigPicture({ ...bigPicture, compactLibrary: e.target.checked })}
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </label>
                  {features.guideButton && (
                    <label className="flex items-center justify-between gap-4 text-xs text-zinc-300">
                      <span>
                        <span className="block">{t("big.guideButton")}</span>
                        <span className="block text-2xs leading-relaxed text-zinc-500">
                          {t("big.guideButtonNote")} {t("settings.guideButtonHelp")}
                        </span>
                      </span>
                      <input
                        id="big-picture-guide-checkbox"
                        type="checkbox"
                        checked={bigPicture.guideButton}
                        onChange={(e) => setBigPicture({ ...bigPicture, guideButton: e.target.checked })}
                        className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                      />
                    </label>
                  )}
                  <label className="flex items-center justify-between gap-4 text-xs text-zinc-300">
                    <span>{t("big.screensaver")}</span>
                    <select
                      id="big-picture-screensaver-select"
                      value={bigPicture.screensaverMinutes}
                      onChange={(e) => setBigPicture({ ...bigPicture, screensaverMinutes: Number(e.target.value) })}
                      className="rounded-lg border border-oled-border bg-oled-surface px-2.5 py-1 text-xs text-zinc-200 focus:border-accent/60 focus:outline-none"
                    >
                      {[...new Set([...SCREENSAVER_CHOICES, bigPicture.screensaverMinutes])].map((minutes) => (
                        <option key={minutes} value={minutes}>
                          {minutes === 0 ? t("big.screensaverNever") : t("big.screensaverAfter", { minutes })}
                        </option>
                      ))}
                    </select>
                  </label>
                </section>
              </div>

              {/* App updates */}
              <section id="settings-updates" className="space-y-2">
                <span className="block text-xs font-medium text-zinc-200">
                  {t("settings.updatesTitle")}
                </span>

                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label
                      htmlFor="check-for-updates-checkbox"
                      className="block text-xs font-medium text-zinc-200"
                    >
                      {t("settings.updatesAuto")}
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">
                      {t("settings.updatesAutoHelp")}
                    </p>
                  </div>
                  <input
                    id="check-for-updates-checkbox"
                    type="checkbox"
                    checked={checkForUpdates}
                    onChange={(e) => setCheckForUpdates(e.target.checked)}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div className="min-w-0">
                    <span className="block font-mono text-xs font-medium tabular-nums text-zinc-200">
                      {t("settings.updatesCurrent", {
                        version: `v${updateCheck?.currentVersion ?? APP_VERSION}`,
                      })}
                    </span>
                    <p
                      className={`text-2xs leading-relaxed ${
                        updateCheckError
                          ? "text-amber-200"
                          : updateCheck?.update
                            ? "font-medium text-accent"
                            : "text-zinc-500"
                      }`}
                    >
                      {isCheckingUpdate
                        ? t("settings.updatesChecking")
                        : updateCheckError
                          ? t("settings.updatesError", { error: updateCheckError })
                          : updateCheck?.update
                            ? `${t("settings.updatesAvailable", {
                                version: `v${updateCheck.update.version}`,
                              })}${
                                initialConfig.skippedUpdateVersion === updateCheck.update.version
                                  ? ` · ${t("settings.updatesSkipped", {
                                      version: `v${updateCheck.update.version}`,
                                    })}`
                                  : ""
                              }`
                            : updateCheck
                              ? `${t("settings.updatesUpToDate")} ${t("settings.updatesChecked", {
                                  time: relativePast(updateCheck.checkedAt),
                                })}`
                              : t("settings.updatesNotChecked")}
                    </p>
                  </div>

                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      id="settings-check-updates-button"
                      type="button"
                      disabled={isCheckingUpdate}
                      onClick={onCheckForUpdate}
                      className={smallButton}
                    >
                      <RefreshCw
                        className={`h-3 w-3 ${
                          isCheckingUpdate ? "animate-spin text-accent" : "text-zinc-400"
                        }`}
                      />
                      <span>{t("settings.updatesCheckNow")}</span>
                    </button>
                    {updateCheck?.update && (
                      <button
                        id="settings-open-update-button"
                        type="button"
                        onClick={onOpenUpdate}
                        className="inline-flex items-center gap-1.5 rounded-md bg-accent px-3 py-1 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover"
                      >
                        <Download className="h-3 w-3" />
                        <span>{t("settings.updatesOpen")}</span>
                      </button>
                    )}
                  </div>
                </div>
              </section>
            </Panel>

            <Panel
              id="appearance"
              active={section === "appearance"}
              title={t("settings.cat.appearance")}
              description={t("settings.cat.appearanceHelp")}
            >
              {/* Theme */}
              <section className="space-y-2.5">
                <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
                  <Palette className="h-3.5 w-3.5 text-accent" />
                  <span>{t("theme.section")}</span>
                </div>

                <ul className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-2">
                  {allThemes.map((theme) => {
                    const selected = theme.id === selectedTheme.id;
                    const builtIn = isBuiltinTheme(theme);
                    return (
                      <li key={theme.id} className="relative">
                        <button
                          id={`theme-option-${theme.id}`}
                          type="button"
                          onClick={() => selectTheme(theme)}
                          aria-pressed={selected}
                          className={`flex w-full items-center gap-2.5 rounded-lg border px-2.5 py-2 text-left transition-colors ${
                            selected
                              ? "border-accent/70 bg-oled-elevated"
                              : "border-oled-border bg-oled-bg hover:border-zinc-600"
                          }`}
                        >
                          {/* The logo in the theme's own colors, whatever theme is active: drawn
                              in the accent on the theme's page, its heart in the second color */}
                          <span
                            aria-hidden="true"
                            data-theme-mark
                            className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg border"
                            style={{
                              background:
                                theme.effects.ambientLight !== "none"
                                  ? `radial-gradient(circle at 25% 18%, color-mix(in srgb, ${theme.colors.accent} 34%, transparent), transparent 62%), radial-gradient(circle at 82% 85%, color-mix(in srgb, ${theme.colors.accentSecondary} 32%, transparent), transparent 60%), ${theme.colors.background}`
                                  : theme.colors.background,
                              borderColor:
                                theme.effects.surfaceGlow > 0
                                  ? `color-mix(in srgb, ${theme.colors.accent} 48%, ${theme.colors.border})`
                                  : theme.colors.border,
                              boxShadow:
                                theme.effects.surfaceGlow > 0
                                  ? `0 0 12px color-mix(in srgb, ${theme.colors.accent} 28%, transparent)`
                                  : undefined,
                              color: theme.colors.accent,
                            }}
                          >
                            <KansoMark decorative accent={theme.colors.accentSecondary} className="h-8 w-8" />
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-xs font-medium text-zinc-100">
                              {theme.name}
                            </span>
                            <span className="block truncate text-3xs text-zinc-500">
                              {builtIn
                                ? t("theme.builtin")
                                : theme.author
                                  ? t("theme.by", { author: theme.author })
                                  : theme.description}
                            </span>
                          </span>
                        </button>
                        {!builtIn && (
                          <button
                            type="button"
                            onClick={() => void handleDeleteTheme(theme)}
                            aria-label={t("theme.deleteNamed", { name: theme.name })}
                            title={t("common.delete")}
                            className="absolute right-1.5 top-1.5 rounded p-1 text-zinc-500 transition-colors hover:bg-red-500/10 hover:text-red-300"
                          >
                            <Trash2 className="h-3 w-3" />
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>

                <div className="flex flex-wrap gap-2">
                  <button
                    id="customize-theme-button"
                    type="button"
                    onClick={() => onCustomizeTheme(selectedTheme)}
                    className={smallButton}
                  >
                    <SlidersHorizontal className="h-3.5 w-3.5 text-accent" />
                    <span>{t("theme.customize")}</span>
                  </button>
                  <button
                    id="import-theme-button"
                    type="button"
                    onClick={() => void handleImportTheme()}
                    className={smallButton}
                  >
                    <Download className="h-3.5 w-3.5 text-accent" />
                    <span>{t("theme.import")}</span>
                  </button>
                  <button
                    id="export-theme-button"
                    type="button"
                    onClick={() => void handleExportTheme()}
                    className={smallButton}
                  >
                    <Upload className="h-3.5 w-3.5 text-accent" />
                    <span>{t("theme.export")}</span>
                  </button>
                  {isRunningInTauri() && (
                    <button
                      id="open-themes-folder-button"
                      type="button"
                      onClick={() => void openThemesFolder().catch(reportThemeError)}
                      className={smallButton}
                    >
                      <FolderOpen className="h-3.5 w-3.5 text-accent" />
                      <span>{t("theme.openFolder")}</span>
                    </button>
                  )}
                </div>

                {themeNotice && (
                  <p
                    role="status"
                    className={`select-text text-2xs ${
                      themeNotice.type === "success"
                        ? "text-emerald-300"
                        : "text-red-300"
                    }`}
                  >
                    {themeNotice.text}
                  </p>
                )}
                {themeWarnings.length > 0 && (
                  <div className="rounded-lg border border-amber-500/25 bg-amber-500/10 px-3.5 py-2.5 text-2xs text-amber-200">
                    <div className="flex items-start gap-2">
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
                      <ul className="min-w-0 select-text space-y-1 break-words">
                        {themeWarnings.map((warning, idx) => (
                          <li key={idx}>{warning}</li>
                        ))}
                      </ul>
                    </div>
                  </div>
                )}
                <p className="text-2xs leading-relaxed text-zinc-500">
                  {t("theme.help")}
                </p>
              </section>

              {/* Animations: the theme says how things move, the user how much */}
              <section id="settings-animations" className="space-y-2">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span id="animations-label" className="text-xs font-medium text-zinc-200">
                    {t("motion.title")}
                  </span>
                  <div
                    role="group"
                    aria-labelledby="animations-label"
                    className="flex items-center gap-0.5 rounded-lg border border-oled-border bg-oled-bg p-0.5"
                  >
                    {ANIMATION_CHOICES.map((choice) => (
                      <button
                        key={choice}
                        id={`animations-${choice}`}
                        type="button"
                        onClick={() => {
                          setAnimations(choice);
                          onPreviewAnimations(choice);
                        }}
                        aria-pressed={animations === choice}
                        className={`rounded-md px-2.5 py-1 text-xs font-medium transition-colors ${
                          animations === choice
                            ? "bg-oled-elevated text-zinc-100"
                            : "text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {t(`motion.${choice}`)}
                      </button>
                    ))}
                  </div>
                </div>
                <p className="text-2xs leading-relaxed text-zinc-500">{t("motion.help")}</p>
              </section>

              {/* What a cover tells under the pointer, besides the title */}
              <section id="settings-card-info" className="space-y-2">
                <span id="card-info-label" className="block text-xs font-medium text-zinc-200">
                  {t("cardInfo.title")}
                </span>
                <div role="group" aria-labelledby="card-info-label" className="flex flex-wrap gap-1.5">
                  {CARD_INFO_CHOICES.map((item) => {
                    const on = cardInfo.includes(item);
                    return (
                      <button
                        key={item}
                        id={`card-info-${item}`}
                        type="button"
                        aria-pressed={on}
                        onClick={() =>
                          setCardInfo((current) =>
                            on ? current.filter((entry) => entry !== item) : [...current, item]
                          )
                        }
                        className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-xs font-medium transition-colors ${
                          on
                            ? "border-accent/60 bg-accent/10 text-zinc-100"
                            : "border-oled-border bg-oled-bg text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        <Check className={`h-3 w-3 ${on ? "text-accent" : "opacity-0"}`} aria-hidden="true" />
                        <span>{t(`cardInfo.${item}`)}</span>
                      </button>
                    );
                  })}
                </div>
                <p className="text-2xs leading-relaxed text-zinc-500">{t("cardInfo.help")}</p>
              </section>
            </Panel>

            <Panel
              id="home"
              active={section === "home"}
              title={t("sidebar.home")}
              description={t("settings.cat.homeHelp")}
            >
              {/* Which parts of Home are shown */}
              <section id="settings-home-sections" className="space-y-2">
                <span className="block text-xs font-medium text-zinc-200">{t("settings.homeSections")}</span>
                {HOME_SECTION_CHOICES.map(([name, label, help]) => (
                  <div
                    key={name}
                    className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2"
                  >
                    <div>
                      <label htmlFor={`home-section-${name}`} className="block text-xs font-medium text-zinc-200">
                        {t(label)}
                      </label>
                      <p className="text-2xs text-zinc-500">{t(help)}</p>
                    </div>
                    <input
                      id={`home-section-${name}`}
                      type="checkbox"
                      checked={!home.hidden.includes(name)}
                      onChange={(e) =>
                        setHome((current) => ({
                          ...current,
                          hidden: e.target.checked
                            ? current.hidden.filter((entry) => entry !== name)
                            : [...current.hidden, name],
                        }))
                      }
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </div>
                ))}
                {/* One more for each plugin switched on (here, saved or not yet) that adds a part */}
                {plugins
                  .filter((plugin) => plugin.home && (pluginStates[plugin.id]?.enabled ?? plugin.enabled))
                  .map((plugin) => {
                    const part = homePluginPart(plugin.id);
                    return (
                      <div
                        key={part}
                        data-home-plugin={plugin.id}
                        className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2"
                      >
                        <div>
                          <label
                            htmlFor={`home-section-plugin-${plugin.id}`}
                            className="block text-xs font-medium text-zinc-200"
                          >
                            {plugin.name}
                          </label>
                          <p className="text-2xs text-zinc-500">{t("settings.homePluginHelp")}</p>
                        </div>
                        <input
                          id={`home-section-plugin-${plugin.id}`}
                          type="checkbox"
                          checked={!home.hidden.includes(part)}
                          onChange={(e) =>
                            setHome((current) => ({
                              ...current,
                              hidden: e.target.checked
                                ? current.hidden.filter((entry) => entry !== part)
                                : [...current.hidden, part],
                            }))
                          }
                          className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                        />
                      </div>
                    );
                  })}
                <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.homeSectionsHelp")}</p>
              </section>

              {/* What moves behind the top of Home */}
              <section id="settings-home-effects" className="space-y-2">
                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label htmlFor="home-effects-checkbox" className="block text-xs font-medium text-zinc-200">
                      {t("settings.homeEffects")}
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.homeEffectsHelp")}</p>
                  </div>
                  <input
                    id="home-effects-checkbox"
                    type="checkbox"
                    checked={home.effects}
                    onChange={(e) => setHome((current) => ({ ...current, effects: e.target.checked }))}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </div>
              </section>

              {/* The weather outside: off until the user turns it on and names a place */}
              <section id="settings-home-weather" className="space-y-2">
                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <label htmlFor="home-weather-checkbox" className="block text-xs font-medium text-zinc-200">
                      {t("settings.homeWeather")}
                    </label>
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.homeWeatherHelp")}</p>
                  </div>
                  <input
                    id="home-weather-checkbox"
                    type="checkbox"
                    checked={home.weather}
                    disabled={!home.effects}
                    onChange={(e) => setHome((current) => ({ ...current, weather: e.target.checked }))}
                    className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </div>
                {home.weather && home.effects && (
                  <div className="space-y-2 rounded-lg border border-oled-border bg-oled-bg/50 p-3">
                    {home.place ? (
                      <p id="home-weather-place" className="flex items-center justify-between gap-3 text-xs text-zinc-200">
                        <span className="min-w-0 truncate">{home.place.name}</span>
                        <button
                          type="button"
                          onClick={() => setHome((current) => ({ ...current, place: null }))}
                          className="shrink-0 text-2xs text-zinc-400 underline-offset-2 hover:text-zinc-100 hover:underline"
                        >
                          {t("settings.homeWeatherChange")}
                        </button>
                      </p>
                    ) : (
                      <>
                        <div className="flex gap-2">
                          <input
                            id="home-weather-search"
                            type="text"
                            value={placeQuery}
                            onChange={(e) => setPlaceQuery(e.target.value)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") {
                                e.preventDefault();
                                void findPlaces();
                              }
                            }}
                            placeholder={t("settings.homeWeatherPlaceholder")}
                            maxLength={60}
                            className="min-w-0 flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                          />
                          <button
                            id="home-weather-search-button"
                            type="button"
                            onClick={() => void findPlaces()}
                            disabled={placeQuery.trim().length < 2 || places === "searching"}
                            className="rounded-lg border border-oled-border bg-oled-elevated px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600 disabled:opacity-50"
                          >
                            {t("common.search")}
                          </button>
                        </div>
                        {places === "searching" && <p className="text-2xs text-zinc-500">{t("settings.homeWeatherSearching")}</p>}
                        {Array.isArray(places) &&
                          (places.length === 0 ? (
                            <p className="text-2xs text-zinc-500">{t("settings.homeWeatherNone")}</p>
                          ) : (
                            <ul id="home-weather-results" className="space-y-1">
                              {places.map((place) => (
                                <li key={`${place.latitude},${place.longitude}`}>
                                  <button
                                    type="button"
                                    onClick={() => {
                                      setHome((current) => ({
                                        ...current,
                                        place: {
                                          name: place.name,
                                          latitude: place.latitude,
                                          longitude: place.longitude,
                                        },
                                      }));
                                      setPlaces(null);
                                      setPlaceQuery("");
                                    }}
                                    className="flex w-full items-baseline gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-zinc-200 transition-colors hover:bg-oled-elevated"
                                  >
                                    <span className="font-medium">{place.name}</span>
                                    <span className="truncate text-2xs text-zinc-500">{place.region}</span>
                                  </button>
                                </li>
                              ))}
                            </ul>
                          ))}
                      </>
                    )}
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.homeWeatherPrivacy")}</p>
                  </div>
                )}
              </section>
            </Panel>

            <Panel id="store" active={section === "store"} title={t("sidebar.store")} description={t("settings.cat.storeHelp")}>
              {/* Which stores are asked for their deals */}
              <section id="settings-store-stores" className="space-y-2">
                <div>
                  <span className="block text-xs font-medium text-zinc-200">{t("settings.storeStores")}</span>
                  <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.storeStoresHelp")}</p>
                </div>
                {DEAL_STORES.map((name) => (
                  <div
                    key={name}
                    className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2"
                  >
                    <div>
                      <label htmlFor={`store-show-${name}`} className="block text-xs font-medium text-zinc-200">
                        {storeLabel(name, t)}
                      </label>
                      <p className="text-2xs text-zinc-500">{t(`settings.storeFrom.${name}`)}</p>
                    </div>
                    <input
                      id={`store-show-${name}`}
                      type="checkbox"
                      checked={!store.hiddenStores.includes(name)}
                      onChange={(e) =>
                        setStore((current) => ({
                          ...current,
                          hiddenStores: e.target.checked
                            ? current.hiddenStores.filter((entry) => entry !== name)
                            : [...current.hiddenStores, name],
                        }))
                      }
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </div>
                ))}
              </section>

              {/* What the user set aside on the page */}
              <section id="settings-store-kept" className="space-y-2">
                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <span className="block text-xs font-medium text-zinc-200">
                      {t("settings.storeHiddenDeals", { count: store.hiddenDeals.length })}
                    </span>
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.storeHiddenDealsHelp")}</p>
                  </div>
                  <button
                    id="store-restore-hidden-button"
                    type="button"
                    disabled={store.hiddenDeals.length === 0}
                    onClick={() => setStore((current) => ({ ...current, hiddenDeals: [] }))}
                    className="shrink-0 rounded-lg border border-oled-border bg-oled-surface px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:bg-oled-elevated disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    {t("settings.storeRestore")}
                  </button>
                </div>
                <div className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5">
                  <div>
                    <span className="block text-xs font-medium text-zinc-200">
                      {t("settings.storeLiked", { count: store.liked.length })}
                    </span>
                    <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.storeLikedHelp")}</p>
                  </div>
                  <button
                    id="store-forget-liked-button"
                    type="button"
                    disabled={store.liked.length === 0}
                    onClick={() => setStore((current) => ({ ...current, liked: [] }))}
                    className="shrink-0 rounded-lg border border-oled-border bg-oled-surface px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:bg-oled-elevated disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    {t("settings.storeForgetLiked")}
                  </button>
                </div>
                <p className="text-2xs leading-relaxed text-zinc-500">{t("settings.storePrivacy")}</p>
              </section>
            </Panel>

            <Panel id="news" active={section === "news"} title={t("sidebar.news")} description={t("settings.cat.newsHelp")}>
              <NewsSettings
                active={isOpen && section === "news"}
                value={newsSourcesChosen}
                onChange={setNewsSourcesChosen}
                language={language}
                feeds={newsFeeds}
                onFeedsChange={setNewsFeeds}
              />
            </Panel>

            {features.dlss && (
              <Panel id="dlss" active={section === "dlss"} title={t("dlss.title")} description={t("settings.cat.dlssHelp")}>
                <DlssSettings
                  active={isOpen && section === "dlss"}
                  enabled={dlssUpdates}
                  onEnabledChange={setDlssUpdates}
                  saved={initialConfig.dlssUpdates}
                />
              </Panel>
            )}

            <Panel
              id="accessibility"
              active={section === "accessibility"}
              title={t("a11y.section")}
              description={t("settings.cat.accessibilityHelp")}
            >
              {/* Accessibility: applies on top of any theme */}
              <section className="space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span id="a11y-text-scale-label" className="text-xs text-zinc-300">
                    {t("a11y.textSize")}
                  </span>
                  <div
                    role="group"
                    aria-labelledby="a11y-text-scale-label"
                    className="flex rounded-lg border border-oled-border bg-oled-bg p-0.5"
                  >
                    {TEXT_SCALE_OPTIONS.map((percent) => (
                      <button
                        key={percent}
                        id={`a11y-text-scale-${percent}`}
                        type="button"
                        onClick={() => changeAccessibility({ textScale: percent })}
                        aria-pressed={accessibility.textScale === percent}
                        className={`rounded-md px-2.5 py-1 text-xs font-medium tabular-nums transition-colors ${
                          accessibility.textScale === percent
                            ? "bg-oled-elevated text-zinc-100"
                            : "text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {percent}%
                      </button>
                    ))}
                  </div>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-2">
                  <label htmlFor="a11y-font-select" className="text-xs text-zinc-300">
                    {t("a11y.readableFont")}
                  </label>
                  <select
                    id="a11y-font-select"
                    value={accessibility.readableFont ?? ""}
                    onChange={(e) =>
                      changeAccessibility({
                        readableFont:
                          e.target.value === "atkinson" || e.target.value === "opendyslexic"
                            ? e.target.value
                            : null,
                      })
                    }
                    className="rounded-lg border border-oled-border bg-oled-bg px-2.5 py-1.5 text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
                  >
                    <option value="">{t("a11y.fontTheme")}</option>
                    <option value="atkinson">
                      {READABLE_FONTS.atkinson} — {t("a11y.fontLowVision")}
                    </option>
                    <option value="opendyslexic">
                      {READABLE_FONTS.opendyslexic} — {t("a11y.fontDyslexia")}
                    </option>
                  </select>
                </div>

                <ul className="space-y-1.5">
                  {(
                    [
                      ["highContrast", "a11y.highContrast", "a11y.highContrastHelp"],
                      ["reduceMotion", "a11y.reduceMotion", "a11y.reduceMotionHelp"],
                      ["alwaysShowScrollbars", "a11y.scrollbars", "a11y.scrollbarsHelp"],
                      ["strongFocus", "a11y.strongFocus", "a11y.strongFocusHelp"],
                    ] as const
                  ).map(([key, label, help]) => (
                    <li
                      key={key}
                      className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2"
                    >
                      <div>
                        <label
                          htmlFor={`a11y-${key}`}
                          className="block text-xs font-medium text-zinc-200"
                        >
                          {t(label)}
                        </label>
                        <p className="text-2xs text-zinc-500">{t(help)}</p>
                      </div>
                      <input
                        id={`a11y-${key}`}
                        type="checkbox"
                        checked={accessibility[key]}
                        onChange={(e) => changeAccessibility({ [key]: e.target.checked })}
                        className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                      />
                    </li>
                  ))}
                </ul>
              </section>
            </Panel>

            <Panel
              id="library"
              active={section === "library"}
              title={t("settings.cat.library")}
              description={t("settings.cat.libraryHelp")}
            >
              {/* Custom / Standalone Folders */}
              <section className="space-y-2.5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-200">
                    {t("settings.folders")}
                  </span>
                  {isRunningInTauri() && (
                    <button
                      id="browse-custom-folder-button"
                      type="button"
                      onClick={() => void handleBrowseFolder()}
                      className={smallButton}
                    >
                      <FolderPlus className="h-3.5 w-3.5 text-accent" />
                      <span>{t("common.browse")}...</span>
                    </button>
                  )}
                </div>

                <div className="flex gap-2">
                  <input
                    id="manual-folder-input"
                    type="text"
                    value={manualFolderInput}
                    onChange={(e) => setManualFolderInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        handleAddManualFolder();
                      }
                    }}
                    placeholder={t("settings.folderPlaceholder")}
                    className="flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                  />
                  <button
                    id="add-manual-folder-button"
                    type="button"
                    onClick={handleAddManualFolder}
                    className="inline-flex items-center gap-1 rounded-lg border border-oled-border bg-oled-elevated px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    <span>{t("common.add")}</span>
                  </button>
                </div>

                {folders.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-oled-border bg-oled-bg/50 px-3 py-3 text-center text-xs text-zinc-500">
                    {t("settings.noFolders")}
                  </div>
                ) : (
                  <ul className="max-h-36 space-y-1.5 scroll-area overflow-y-auto pr-1">
                    {folders.map((folder, index) => (
                      <li
                        key={`${folder}-${index}`}
                        className="flex items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs"
                      >
                        <span className="truncate font-mono text-zinc-300" title={folder}>
                          {folder}
                        </span>
                        <button
                          id={`remove-folder-${index}`}
                          type="button"
                          onClick={() =>
                            setFolders((prev) => prev.filter((_, i) => i !== index))
                          }
                          aria-label={t("settings.removeFolder", { folder })}
                          className="rounded p-1 text-zinc-500 transition-colors hover:bg-red-500/10 hover:text-red-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </li>
                    ))}
                  </ul>
                )}

                <p className="text-2xs text-zinc-500">
                  {t("settings.foldersHelp", { list: SKIPPED_EXE_PATTERNS })}
                </p>
              </section>

              {/* Individual Local Executables */}
              <section id="settings-custom-executables" className="space-y-2.5 border-t border-oled-border/70 pt-5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-200">
                    {t("settings.executables")}
                  </span>
                  {isRunningInTauri() && (
                    <button
                      id="browse-custom-exe-button"
                      type="button"
                      onClick={() => void handleBrowseExecutable()}
                      className={smallButton}
                    >
                      <FilePlus2 className="h-3.5 w-3.5 text-accent" />
                      <span>{t("common.browse")}...</span>
                    </button>
                  )}
                </div>

                <div className="flex gap-2">
                  <input
                    id="manual-exe-input"
                    type="text"
                    value={manualExeInput}
                    onChange={(e) => setManualExeInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        handleAddManualExecutable();
                      }
                    }}
                    placeholder={t("settings.exePlaceholder")}
                    className="flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                  />
                  <button
                    id="add-manual-exe-button"
                    type="button"
                    onClick={handleAddManualExecutable}
                    className="inline-flex items-center gap-1 rounded-lg border border-oled-border bg-oled-elevated px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-600"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    <span>{t("common.add")}</span>
                  </button>
                </div>

                {executables.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-oled-border bg-oled-bg/50 px-3 py-3 text-center text-xs text-zinc-500">
                    {t("settings.noExecutables")}
                  </div>
                ) : (
                  <ul className="max-h-36 space-y-1.5 scroll-area overflow-y-auto pr-1">
                    {executables.map((exe, index) => (
                      <li
                        key={`${exe}-${index}`}
                        className="flex items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs"
                      >
                        <span className="truncate font-mono text-zinc-300" title={exe}>
                          {exe}
                        </span>
                        <button
                          id={`remove-exe-${index}`}
                          type="button"
                          onClick={() =>
                            setExecutables((prev) => prev.filter((_, i) => i !== index))
                          }
                          aria-label={t("settings.removeExecutable", { exe })}
                          className="rounded p-1 text-zinc-500 transition-colors hover:bg-red-500/10 hover:text-red-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </li>
                    ))}
                  </ul>
                )}

                <p className="text-2xs text-zinc-500">
                  {t("settings.executablesHelp")}
                </p>
              </section>

              {/* Active platform / source scanners */}
              <section id="settings-scanners" className="space-y-2.5 border-t border-oled-border/70 pt-5">
                <div>
                  <span className="block text-xs font-medium text-zinc-200">
                    {t("settings.scannersTitle")}
                  </span>
                  <p className="mt-0.5 text-2xs leading-relaxed text-zinc-500">
                    {t("settings.scannersHelp")}
                  </p>
                </div>
                <div className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
                  {SCANNABLE_PLATFORMS.filter((id) => features.scanners.includes(id)).map((scannerId) => {
                    const checked = !disabledScanners.includes(scannerId);
                    const label =
                      scannerId === "emulators"
                        ? t("sidebar.emulators")
                        : scannerId === "customFolders"
                          ? t("settings.folders")
                          : scannerId === "customExecutables"
                            ? t("settings.executables")
                            : platformLabel(scannerId, t);
                    return (
                      <label
                        key={scannerId}
                        htmlFor={`scanner-toggle-${scannerId}`}
                        className="flex cursor-pointer items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-3 py-2 text-xs text-zinc-200 transition-colors hover:border-zinc-700"
                      >
                        <span className="truncate">{label}</span>
                        <input
                          id={`scanner-toggle-${scannerId}`}
                          type="checkbox"
                          checked={checked}
                          onChange={(e) =>
                            setDisabledScanners((prev) =>
                              e.target.checked
                                ? prev.filter((item) => item !== scannerId)
                                : [...prev, scannerId]
                            )
                          }
                          className="h-3.5 w-3.5 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                        />
                      </label>
                    );
                  })}
                </div>
              </section>

              {/* SteamGridDB API Key */}
              <section className="space-y-2">
                <div className="flex items-center justify-between">
                  <label
                    htmlFor="steamgriddb-api-key-input"
                    className="flex items-center gap-1.5 text-xs font-medium text-zinc-200"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-accent" />
                    <span>SteamGridDB API Key</span>
                  </label>
                  <span
                    className={`rounded-full px-2 py-0.5 text-2xs font-medium ${
                      keyConfigured
                        ? "bg-emerald-500/15 text-emerald-300"
                        : "bg-zinc-800 text-zinc-400"
                    }`}
                  >
                    {keyConfigured
                      ? t("settings.keyConfigured")
                      : t("settings.keyMissing")}
                  </span>
                </div>

                <div className="relative">
                  <input
                    id="steamgriddb-api-key-input"
                    type={showKey ? "text" : "password"}
                    value={apiKey}
                    onChange={(e) => setApiKey(e.target.value)}
                    placeholder={t("settings.keyPlaceholder")}
                    autoComplete="off"
                    spellCheck={false}
                    className="w-full rounded-lg border border-oled-border bg-oled-bg py-2 pl-3 pr-10 font-mono text-xs text-zinc-100 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                  />
                  <button
                    id="toggle-apikey-visibility"
                    type="button"
                    onClick={() => setShowKey((v) => !v)}
                    aria-label={showKey ? t("settings.hideKey") : t("settings.showKey")}
                    className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded p-1 text-zinc-400 hover:text-zinc-200"
                  >
                    {showKey ? (
                      <EyeOff className="h-3.5 w-3.5" />
                    ) : (
                      <Eye className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>
                <p className="select-text text-2xs leading-relaxed text-zinc-500">
                  {t("settings.keyHelp", {
                    url: "steamgriddb.com/profile/preferences/api",
                  })}
                </p>
              </section>

              {/* Smart Collections (.kanso-collections.json) */}
              <section className="space-y-2.5 border-t border-oled-border/70 pt-5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
                    <Bookmark className="h-3.5 w-3.5 text-accent" />
                    <span>{t("collections.title")}</span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      id="import-collections-button"
                      type="button"
                      onClick={() => void handleImportCollections()}
                      className={smallButton}
                    >
                      <Download className="h-3.5 w-3.5 text-accent" />
                      <span>{t("collections.import")}</span>
                    </button>
                    <button
                      id="export-collections-button"
                      type="button"
                      disabled={collections.length === 0}
                      onClick={() => void handleExportCollections()}
                      className={`${smallButton} disabled:opacity-50`}
                    >
                      <Upload className="h-3.5 w-3.5 text-accent" />
                      <span>{t("collections.export")}</span>
                    </button>
                  </div>
                </div>

                {collections.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-oled-border bg-oled-bg/50 px-3 py-2.5 text-xs text-zinc-500">
                    {t("collections.empty")}
                  </div>
                ) : (
                  <ul className="max-h-36 space-y-1.5 scroll-area overflow-y-auto pr-1">
                    {collections.map((col) => (
                      <li
                        key={col.id}
                        className="flex items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs"
                      >
                        <div className="min-w-0">
                          <span className="block truncate font-medium text-zinc-200">
                            {col.name}
                          </span>
                          <span className="block truncate font-mono text-3xs text-zinc-500">
                            {[col.collection, col.platform, col.genre, col.tag, col.status, col.sort]
                              .filter(Boolean)
                              .join(" · ")}
                          </span>
                        </div>
                        <button
                          type="button"
                          onClick={() =>
                            setCollections((prev) => prev.filter((item) => item.id !== col.id))
                          }
                          aria-label={t("collections.remove", { name: col.name })}
                          className="rounded p-1 text-zinc-500 transition-colors hover:bg-red-500/10 hover:text-red-300"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
                <p className="text-2xs text-zinc-500">{t("collections.settingsHelp")}</p>
              </section>

              {/* Full Local Backup (.kanso-backup.json) */}
              <section className="space-y-2.5 border-t border-oled-border/70 pt-5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-xs font-medium text-zinc-200">
                    {t("settings.backupTitle")}
                  </span>
                  <div className="flex flex-wrap gap-2">
                    <button
                      id="export-backup-button"
                      type="button"
                      onClick={() => void handleExportBackup()}
                      className={smallButton}
                    >
                      <Upload className="h-3.5 w-3.5 text-accent" />
                      <span>{t("settings.backupExport")}</span>
                    </button>
                    <button
                      id="import-backup-button"
                      type="button"
                      onClick={() => void handleImportBackup()}
                      className={smallButton}
                    >
                      <Download className="h-3.5 w-3.5 text-accent" />
                      <span>{t("settings.backupImport")}</span>
                    </button>
                  </div>
                </div>
                <p className="text-2xs leading-relaxed text-zinc-500">
                  {t("settings.backupHelp")}
                </p>
                {libraryNotice && (
                  <p
                    role="status"
                    className={`select-text text-2xs ${
                      libraryNotice.type === "success" ? "text-emerald-300" : "text-red-300"
                    }`}
                  >
                    {libraryNotice.text}
                  </p>
                )}
              </section>

              {/* Periodic Auto-Backup & Snapshots */}
              <section id="settings-auto-backup" className="space-y-3 border-t border-oled-border/70 pt-5">
                <div className="flex items-start justify-between gap-4">
                  <div>
                    <label htmlFor="auto-backup-enabled-checkbox" className="block text-xs font-medium text-zinc-200">
                      {t("settings.autoBackupTitle")}
                    </label>
                    <p className="mt-0.5 text-2xs leading-relaxed text-zinc-500">
                      {t("settings.autoBackupHelp")}
                    </p>
                  </div>
                  <input
                    id="auto-backup-enabled-checkbox"
                    type="checkbox"
                    checked={autoBackup.enabled}
                    onChange={(e) =>
                      setAutoBackup((prev) => ({ ...prev, enabled: e.target.checked }))
                    }
                    className="mt-0.5 h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                  />
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <label className="space-y-1 text-2xs text-zinc-300">
                    <span>{t("settings.autoBackupInterval")}</span>
                    <div className="flex items-center gap-1.5">
                      <input
                        id="auto-backup-interval-input"
                        type="number"
                        min={1}
                        max={2160}
                        value={intervalDraft}
                        onChange={(e) => {
                          const raw = e.target.value;
                          setIntervalDraft(raw);
                          const n = Number(raw);
                          if (raw.trim() && Number.isFinite(n)) {
                            setAutoBackup((prev) => ({
                              ...prev,
                              intervalHours: Math.min(2160, Math.max(1, Math.round(n))),
                            }));
                          }
                        }}
                        onBlur={() => {
                          const n = Number(intervalDraft);
                          const clamped =
                            intervalDraft.trim() && Number.isFinite(n)
                              ? Math.min(2160, Math.max(1, Math.round(n)))
                              : autoBackup.intervalHours;
                          setAutoBackup((prev) => ({ ...prev, intervalHours: clamped }));
                          setIntervalDraft(String(clamped));
                        }}
                        className="w-24 rounded-md border border-oled-border bg-oled-bg px-2.5 py-1.5 font-mono text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
                      />
                      <span className="text-zinc-500">{t("detail.hoursUnit")}</span>
                    </div>
                  </label>

                  <label className="space-y-1 text-2xs text-zinc-300">
                    <span>{t("settings.autoBackupKeep")}</span>
                    <input
                      id="auto-backup-keep-input"
                      type="number"
                      min={2}
                      max={30}
                      value={keepDraft}
                      onChange={(e) => {
                        const raw = e.target.value;
                        setKeepDraft(raw);
                        const n = Number(raw);
                        if (raw.trim() && Number.isFinite(n)) {
                          setAutoBackup((prev) => ({
                            ...prev,
                            maxSnapshots: Math.min(30, Math.max(2, Math.round(n))),
                          }));
                        }
                      }}
                      onBlur={() => {
                        const n = Number(keepDraft);
                        const clamped =
                          keepDraft.trim() && Number.isFinite(n)
                            ? Math.min(30, Math.max(2, Math.round(n)))
                            : autoBackup.maxSnapshots;
                        setAutoBackup((prev) => ({ ...prev, maxSnapshots: clamped }));
                        setKeepDraft(String(clamped));
                      }}
                      className="block w-24 rounded-md border border-oled-border bg-oled-bg px-2.5 py-1.5 font-mono text-xs text-zinc-100 focus:border-accent/60 focus:outline-none"
                    />
                  </label>
                </div>

                <div className="space-y-1">
                  <span className="block text-2xs text-zinc-300">{t("settings.autoBackupDir")}</span>
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      id="auto-backup-dir-input"
                      type="text"
                      maxLength={520}
                      value={autoBackup.customDir ?? ""}
                      onChange={(e) =>
                        setAutoBackup((prev) => ({
                          ...prev,
                          customDir: e.target.value || null,
                        }))
                      }
                      placeholder={t("settings.autoBackupDefaultDir")}
                      className="min-w-0 flex-1 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 font-mono text-2xs text-zinc-200 placeholder-zinc-500 focus:border-accent/60 focus:outline-none"
                    />
                    {isRunningInTauri() && (
                      <>
                        <button
                          type="button"
                          onClick={() => void handlePickAutoBackupDir()}
                          className={smallButton}
                        >
                          <FolderPlus className="h-3.5 w-3.5 text-accent" />
                          <span>{t("common.browse")}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleOpenAutoBackupDir()}
                          className={smallButton}
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                          <span>{t("settings.autoBackupOpenFolder")}</span>
                        </button>
                      </>
                    )}
                    <button
                      id="run-auto-backup-now-button"
                      type="button"
                      disabled={isRunningAutoBackup}
                      onClick={() => void handleRunAutoBackupNow()}
                      className={smallButton}
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 text-accent ${isRunningAutoBackup ? "animate-spin" : ""}`}
                      />
                      <span>{t("settings.autoBackupRunNow")}</span>
                    </button>
                  </div>
                  {(autoBackup.customDir?.trim().startsWith("\\\\") ||
                    autoBackup.customDir?.trim().startsWith("//")) && (
                    <p role="alert" className="text-2xs text-red-300">
                      {t("settings.autoBackupUncError")}
                    </p>
                  )}
                </div>

                {autoSnapshots.length === 0 ? (
                  <div className="rounded-lg border border-dashed border-oled-border bg-oled-bg/50 px-3 py-2.5 text-xs text-zinc-500">
                    {t("settings.autoBackupEmpty")}
                  </div>
                ) : (
                  <ul className="max-h-40 space-y-1.5 scroll-area overflow-y-auto pr-1">
                    {autoSnapshots.map((snap) => (
                      <li
                        key={snap.path}
                        className="flex items-center justify-between gap-2 rounded-lg border border-oled-border bg-oled-bg px-3 py-1.5 text-xs"
                      >
                        <div className="min-w-0">
                          <span className="block truncate font-mono text-2xs text-zinc-200">
                            {snap.fileName}
                          </span>
                          <span className="text-3xs text-zinc-500">
                            {relativePast(snap.createdAt)} · {Math.max(1, Math.round(snap.sizeBytes / 1024))} KB
                          </span>
                        </div>
                        <button
                          type="button"
                          onClick={() => void handleRestoreSnapshot(snap.path)}
                          className="shrink-0 rounded-md border border-oled-border bg-oled-elevated px-2.5 py-1 text-2xs font-medium text-accent transition-colors hover:border-accent/50"
                        >
                          {t("settings.autoBackupRestore")}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </section>

              {/* Default Export Settings */}
              <section id="settings-export-defaults" className="space-y-3 border-t border-oled-border/70 pt-5">
                <div>
                  <span className="block text-xs font-medium text-zinc-200">
                    {t("settings.exportDefaultsTitle")}
                  </span>
                  <p className="mt-0.5 text-2xs leading-relaxed text-zinc-500">
                    {t("settings.exportDefaultsHelp")}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-3">
                  <label className="flex items-center gap-2 text-2xs text-zinc-300">
                    <span>{t("settings.exportDefaultFormat")}</span>
                    <select
                      id="export-default-format-select"
                      value={exportDefaults.format}
                      onChange={(e) =>
                        setExportDefaults((prev) => ({
                          ...prev,
                          format: e.target.value as ExportFormat,
                        }))
                      }
                      className="rounded-md border border-oled-border bg-oled-bg px-2.5 py-1 text-xs text-zinc-100"
                    >
                      <option value="markdown">{t("export.fmtMarkdown")}</option>
                      <option value="csv">{t("export.fmtCsv")}</option>
                      <option value="json">{t("export.fmtJson")}</option>
                    </select>
                  </label>

                  <label className="flex items-center gap-2 text-2xs text-zinc-300">
                    <input
                      id="export-share-notes-checkbox"
                      type="checkbox"
                      checked={exportDefaults.includeNotesInShare}
                      onChange={(e) =>
                        setExportDefaults((prev) => ({
                          ...prev,
                          includeNotesInShare: e.target.checked,
                        }))
                      }
                      className="h-3.5 w-3.5 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                    <span>{t("settings.exportIncludeNotes")}</span>
                  </label>
                </div>

                <div className="flex flex-wrap gap-1.5">
                  {EXPORT_COLUMNS.map((col) => {
                    const active = exportDefaults.columns.includes(col);
                    return (
                      <button
                        key={col}
                        type="button"
                        onClick={() =>
                          setExportDefaults((prev) => {
                            const nextCols = active
                              ? prev.columns.length > 1
                                ? prev.columns.filter((c) => c !== col)
                                : prev.columns
                              : EXPORT_COLUMNS.filter(
                                  (known) => known === col || prev.columns.includes(known)
                                );
                            return {
                              ...prev,
                              columns:
                                nextCols.length > 0 ? nextCols : [...DEFAULT_EXPORT_COLUMNS],
                            };
                          })
                        }
                        className={`rounded-full border px-2.5 py-1 text-2xs transition-colors ${
                          active
                            ? "border-accent/60 bg-accent/15 font-medium text-accent"
                            : "border-oled-border bg-oled-bg text-zinc-400 hover:border-zinc-600 hover:text-zinc-200"
                        }`}
                      >
                        {t(`export.col.${col}`)}
                      </button>
                    );
                  })}
                </div>
              </section>
            </Panel>

            <Panel
              id="accounts"
              active={section === "accounts"}
              title={t("accounts.title")}
              description={t("accounts.help")}
            >
              {/* Store accounts */}
              <section id="settings-accounts" className="space-y-2.5">
                <StoreAccountsSettings isOpen={isOpen} onSignedIn={onStoreSignedIn} />
                {/* Nothing tells Kanso about a Game Pass subscription: the user does */}
                {(features.gamePass
                  ? ([
                      ["game-pass-catalog-checkbox", "accounts.gamePassCatalog", gamePassCatalog, setGamePassCatalog],
                      ["game-pass-checkbox", "accounts.gamePass", hasGamePass, setHasGamePass],
                    ] as const)
                  : []
                ).map(([id, key, checked, setChecked]) => (
                  <div
                    key={id}
                    className="flex items-center justify-between gap-4 rounded-lg border border-oled-border bg-oled-bg px-3.5 py-2.5"
                  >
                    <div>
                      <label htmlFor={id} className="block text-xs font-medium text-zinc-200">
                        {t(`${key}.title`)}
                      </label>
                      <p className="text-2xs leading-relaxed text-zinc-500">{t(`${key}.help`)}</p>
                    </div>
                    <input
                      id={id}
                      type="checkbox"
                      checked={checked}
                      onChange={(e) => setChecked(e.target.checked)}
                      className="h-4 w-4 shrink-0 rounded border-zinc-600 bg-oled-surface accent-accent"
                    />
                  </div>
                ))}
              </section>
            </Panel>

            <Panel
              id="emulators"
              active={section === "emulators"}
              title={t("settings.emulators")}
              description={t("settings.emulatorsHelp")}
            >
              {/* Emulators and the folders of their games */}
              <EmulatorsSettings settings={emulators} onChange={setEmulators} onError={setErrorMsg} />
            </Panel>

            <Panel
              id="plugins"
              active={section === "plugins"}
              title={t("settings.plugins")}
              description={t("settings.pluginsHelp")}
            >
              {/* Plugins */}
              <section id="settings-plugins" className="space-y-2.5">
                <PluginsSettings
                  plugins={plugins}
                  warnings={pluginWarnings}
                  states={pluginStates}
                  onStatesChange={setPluginStates}
                  onInstalledChanged={onPluginsChanged}
                  // A removed plugin takes its part of Home with it, here as in what is saved:
                  // left in this dialog's copy, Save would write the entry back
                  onRemoved={(id) =>
                    setHome((current) => ({
                      ...current,
                      hidden: current.hidden.filter((entry) => entry !== homePluginPart(id)),
                    }))
                  }
                  backgroundFill={pluginBackgroundFill}
                  batchPauseMs={pluginBatchPauseMs}
                  onBackgroundFillChange={setPluginBackgroundFill}
                  onBatchPauseMsChange={setPluginBatchPauseMs}
                />
              </section>
            </Panel>
          </form>
        </div>

        {/* Footer */}
        <div className="flex shrink-0 items-center justify-end gap-2.5 border-t border-oled-border px-6 py-4">
          <button
            id="cancel-settings-button"
            type="button"
            onClick={closeWithoutSaving}
            className="rounded-lg border border-oled-border bg-oled-bg px-3.5 py-1.5 text-xs font-medium text-zinc-300 transition-colors hover:bg-oled-elevated"
          >
            {t("common.cancel")}
          </button>
          <button
            id="save-settings-button"
            type="submit"
            form="settings-form"
            disabled={isSaving}
            className="inline-flex items-center gap-1.5 rounded-lg bg-accent px-4 py-1.5 text-xs font-semibold text-zinc-950 transition-colors hover:bg-accent-hover disabled:opacity-60"
          >
            <Check className="h-3.5 w-3.5" />
            <span>{isSaving ? t("settings.saving") : t("settings.save")}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
