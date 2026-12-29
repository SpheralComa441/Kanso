import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  ArrowDownToLine,
  LayoutGrid,
  List,
  PanelLeftClose,
  PanelLeftOpen,
  Puzzle,
  RefreshCw,
  Search,
  Settings,
  Tv,
} from "lucide-react";
import { useI18n } from "../i18n";
import { KansoMark } from "./KansoMark";
import {
  isRunningInTauri,
  watchFullScreen,
  watchWindowMaximized,
  windowAction,
  type WindowAction,
} from "../lib/backend";
import { isMac } from "../lib/platform";
import type { AppUpdateInfo } from "../types/game";

export type ViewMode = "grid" | "list";

/** A command an enabled plugin adds to the Plugins menu. */
export interface PluginCommandEntry {
  pluginId: string;
  commandId: string;
  title: string;
  description: string;
}

interface HeaderProps {
  searchQuery: string;
  onSearchChange: (value: string) => void;
  isSidebarOpen: boolean;
  onToggleSidebar: () => void;
  activeFilterCount: number;
  viewMode: ViewMode;
  onViewModeChange: (mode: ViewMode) => void;
  /** The grid/list switch only applies to the library. */
  showViewMode: boolean;
  isScanning: boolean;
  isSyncingMetadata: boolean;
  hasApiKey: boolean;
  /** How many dialogs are open: the bar is dimmed like the app behind them. */
  overlayDepth: number;
  /**
   * The first of them is a game's sheet, whose backdrop fills the window: the bar shows that
   * instead of a veil of its own.
   */
  sheetOpen: boolean;
  /** The theme editor previews its own draft: Settings would fight over it. */
  settingsDisabled: boolean;
  onScan: () => void;
  onOpenSettings: () => void;
  /** How many games carry a DLSS older than NVIDIA's newest; the mark shows only above zero. */
  dlssUpdates: number;
  onOpenDlss: () => void;
  /** Newer Kanso version ready to install; shown as a compact themed button while available. */
  availableUpdate: AppUpdateInfo | null;
  onOpenUpdate: () => void;
  /** Commands of the enabled plugins; the menu is hidden when there are none. */
  pluginCommands: PluginCommandEntry[];
  onRunPluginCommand: (command: PluginCommandEntry) => void;
  /** Opens the quick command palette (Ctrl+K, ⌘K on a Mac). */
  onOpenPalette: () => void;
  /** Switches to the full-screen view for a controller. */
  onOpenBigPicture: () => void;
}

interface PluginMenuProps {
  commands: PluginCommandEntry[];
  onRun: (command: PluginCommandEntry) => void;
  overlayOpen: boolean;
}

/** The Plugins button and the list of commands it opens. */
function PluginMenu({ commands, onRun, overlayOpen }: PluginMenuProps) {
  const { t } = useI18n();
  const [isOpen, setIsOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (overlayOpen && isOpen) setIsOpen(false);
  }, [overlayOpen, isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    const closeOnOutside = (e: PointerEvent) => {
      if (!rootRef.current?.contains(e.target as Node)) setIsOpen(false);
    };
    const closeOnEscape = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setIsOpen(false);
      }
    };
    window.addEventListener("pointerdown", closeOnOutside);
    window.addEventListener("keydown", closeOnEscape, true);
    return () => {
      window.removeEventListener("pointerdown", closeOnOutside);
      window.removeEventListener("keydown", closeOnEscape, true);
    };
  }, [isOpen]);

  return (
    <div ref={rootRef} className="relative">
      <button
        id="open-plugin-menu-button"
        type="button"
        onClick={() => setIsOpen((open) => !open)}
        aria-haspopup="menu"
        aria-expanded={isOpen}
        title={t("plugins.menu")}
        aria-label={t("plugins.menu")}
        className={`rounded-lg border border-oled-border bg-oled-surface p-2 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100 ${
          isOpen ? "text-zinc-100" : "text-zinc-400"
        }`}
      >
        <Puzzle className="h-3.5 w-3.5" />
      </button>

      {isOpen && (
        <div
          id="plugin-menu"
          role="menu"
          aria-label={t("plugins.menu")}
          className="absolute right-0 top-full z-30 mt-2 w-72 rounded-xl border border-oled-border bg-oled-surface p-1.5 shadow-2xl"
        >
          {commands.map((command) => (
            <button
              key={`${command.pluginId}:${command.commandId}`}
              id={`plugin-command-${command.pluginId}-${command.commandId}`}
              type="button"
              role="menuitem"
              onClick={() => {
                setIsOpen(false);
                onRun(command);
              }}
              className="block w-full rounded-lg px-3 py-2 text-left transition-colors hover:bg-oled-elevated"
            >
              <span className="block text-xs font-medium text-zinc-100">{command.title}</span>
              {command.description && (
                <span className="mt-0.5 block text-2xs text-zinc-500">{command.description}</span>
              )}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Window glyphs on a 10-unit grid, drawn with hairlines like the system ones. */
function Glyph({ children }: { children: ReactNode }) {
  return (
    <svg
      viewBox="0 0 10 10"
      fill="none"
      stroke="currentColor"
      strokeWidth="1"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

/**
 * Minimize / maximize / close, on Windows. Kanso draws its own title bar there (the window has no
 * system frame), so these buttons drive the native window. They stay usable while a dialog is open.
 */
function WindowControls() {
  const { t } = useI18n();
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    let active = true;
    let stopWatching: (() => void) | null = null;
    void watchWindowMaximized((value) => {
      if (active) setIsMaximized(value);
    }).then((stop) => {
      if (active) stopWatching = stop;
      else stop();
    });
    return () => {
      active = false;
      stopWatching?.();
    };
  }, []);

  const buttons: [WindowAction, string, string, ReactNode][] = [
    ["minimize", "minimize", t("window.minimize"), <path d="M1 5.5h8" />],
    [
      "toggleMaximize",
      "maximize",
      isMaximized ? t("window.restore") : t("window.maximize"),
      isMaximized ? (
        <path d="M3.5 3.5v-2h5v5h-2M1.5 3.5h5v5h-5z" />
      ) : (
        <path d="M1.5 1.5h7v7h-7z" />
      ),
    ],
    ["close", "close", t("window.close"), <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" />],
  ];

  return (
    <div className="window-controls">
      {buttons.map(([action, name, label, glyph]) => (
        <button
          key={action}
          id={`window-${name}-button`}
          type="button"
          data-action={name}
          title={label}
          aria-label={label}
          // Like system caption buttons, they are not part of the tab order
          tabIndex={-1}
          onClick={() => void windowAction(action).catch(() => {})}
          className="window-control"
        >
          <Glyph>{glyph}</Glyph>
        </button>
      ))}
    </div>
  );
}

/** Whether a Mac shows the window in full screen, where the buttons at the top left are gone. */
function useFullScreen(): boolean {
  const [isFullScreen, setIsFullScreen] = useState(false);
  useEffect(() => {
    if (!isMac) return;
    let active = true;
    let stopWatching: (() => void) | null = null;
    void watchFullScreen((value) => {
      if (active) setIsFullScreen(value);
    }).then((stop) => {
      if (active) stopWatching = stop;
      else stop();
    });
    return () => {
      active = false;
      stopWatching?.();
    };
  }, []);
  return isFullScreen;
}

/**
 * The top bar: it is also the window's title bar, so its empty areas drag the window and a
 * double click maximizes it (`data-tauri-drag-region="deep"`; buttons and fields are
 * excluded automatically). A Mac draws its own three buttons over its left end.
 */
export function Header({
  searchQuery,
  onSearchChange,
  isSidebarOpen,
  onToggleSidebar,
  activeFilterCount,
  viewMode,
  onViewModeChange,
  showViewMode,
  isScanning,
  isSyncingMetadata,
  hasApiKey,
  overlayDepth,
  sheetOpen,
  settingsDisabled,
  onScan,
  onOpenSettings,
  dlssUpdates,
  onOpenDlss,
  availableUpdate,
  onOpenUpdate,
  pluginCommands,
  onRunPluginCommand,
  onOpenPalette,
  onOpenBigPicture,
}: HeaderProps) {
  const { t } = useI18n();
  const contentRef = useRef<HTMLDivElement>(null);
  const hasTrafficLights = !useFullScreen() && isMac;
  const drawsControls = isRunningInTauri() && !isMac;
  const SidebarIcon = isSidebarOpen ? PanelLeftClose : PanelLeftOpen;
  const sidebarLabel = isSidebarOpen
    ? t("header.hideFilters")
    : t("header.showFilters");

  // Behind a dialog the bar's own controls are out of reach for the keyboard too
  useEffect(() => {
    if (contentRef.current) contentRef.current.inert = overlayDepth > 0;
  }, [overlayDepth]);

  return (
    <header
      data-tauri-drag-region="deep"
      data-veiled={overlayDepth > 0 ? (sheetOpen && overlayDepth === 1 ? "sheet" : "") : undefined}
      data-sheet={sheetOpen ? "" : undefined}
      className={`app-header relative flex shrink-0 items-stretch ${
        drawsControls ? "" : "pr-4"
      }`}
    >
      {/* The right padding keeps the last action clear of the window buttons' hover area */}
      <div
        ref={contentRef}
        className={`app-header-content flex min-w-0 flex-1 items-center gap-3 ${
          hasTrafficLights ? "pl-[92px]" : "pl-4"
        } ${drawsControls ? "pr-3" : ""}`}
      >
        {/* Sidebar toggle, brand & count */}
        <div className="flex shrink-0 items-center gap-3">
          <button
            id="toggle-sidebar-button"
            type="button"
            onClick={onToggleSidebar}
            aria-expanded={isSidebarOpen}
            aria-controls="library-sidebar"
            title={sidebarLabel}
            aria-label={sidebarLabel}
            className="relative rounded-lg p-1.5 text-zinc-400 transition-colors hover:bg-oled-elevated hover:text-zinc-100"
          >
            <SidebarIcon className="h-4 w-4" />
            {!isSidebarOpen && activeFilterCount > 0 && (
              <span className="absolute right-0.5 top-0.5 h-1.5 w-1.5 rounded-full bg-accent" />
            )}
          </button>

          <div className="flex items-center gap-2.5">
            <KansoMark className="h-6 w-6 shrink-0 text-zinc-100" />
            <h1 className="wordmark text-base font-semibold tracking-tight text-zinc-100">
              Kanso
            </h1>
          </div>
        </div>

        {/* Instant search */}
        <div className="relative mx-auto w-full min-w-0 max-w-xl flex-1">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500" />
          <input
            id="library-search-input"
            type="search"
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder={t("header.searchPlaceholder")}
            className={`w-full rounded-lg border border-oled-border bg-oled-surface py-1.5 pl-9 ${
              searchQuery ? "pr-3" : "pr-16"
            } text-sm text-zinc-100 placeholder-zinc-500 transition-colors focus:border-accent/60 focus:outline-none`}
          />
          {!searchQuery && (
            <button
              id="open-command-palette-button"
              type="button"
              onClick={onOpenPalette}
              title={t("palette.openHint")}
              aria-label={t("palette.openHint")}
              className="absolute right-2 top-1/2 hidden -translate-y-1/2 items-center gap-1 rounded border border-oled-border bg-oled-elevated/80 px-1.5 py-0.5 font-mono text-2xs text-zinc-400 transition-colors hover:border-zinc-600 hover:text-zinc-100 sm:inline-flex"
            >
              <span>{isMac ? "⌘K" : "Ctrl K"}</span>
            </button>
          )}
        </div>

        {/* Actions */}
        <div className="flex shrink-0 items-center gap-2">
          {isSyncingMetadata && (
            <span
              role="status"
              className="hidden items-center gap-1.5 text-2xs text-zinc-400 lg:inline-flex"
            >
              <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-accent" />
              {t("header.syncing")}
            </span>
          )}

          {showViewMode && (
            <div
              role="group"
              aria-label={t("header.viewMode")}
              className="flex items-center rounded-lg border border-oled-border bg-oled-surface p-0.5"
            >
              {(
                [
                  ["grid", LayoutGrid, t("header.gridView")],
                  ["list", List, t("header.listView")],
                ] as const
              ).map(([mode, Icon, label]) => (
                <button
                  key={mode}
                  id={`view-mode-${mode}`}
                  type="button"
                  onClick={() => onViewModeChange(mode)}
                  title={label}
                  aria-label={label}
                  aria-pressed={viewMode === mode}
                  className={`rounded-md p-1.5 transition-colors ${
                    viewMode === mode
                      ? "bg-oled-elevated text-zinc-100"
                      : "text-zinc-400 hover:text-zinc-200"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                </button>
              ))}
            </div>
          )}

          {pluginCommands.length > 0 && (
            <PluginMenu
              commands={pluginCommands}
              onRun={onRunPluginCommand}
              overlayOpen={overlayDepth > 0}
            />
          )}

          <button
            id="scan-library-button"
            type="button"
            onClick={onScan}
            disabled={isScanning}
            title={t("header.scanTitle")}
            className="inline-flex items-center gap-1.5 rounded-lg border border-oled-border bg-oled-surface px-3 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-zinc-700 hover:bg-oled-elevated disabled:cursor-not-allowed disabled:opacity-60"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${
                isScanning ? "animate-spin text-accent" : "text-zinc-400"
              }`}
            />
            <span>{isScanning ? t("header.scanning") : t("header.scan")}</span>
          </button>

          {dlssUpdates > 0 && (
            <button
              id="dlss-updates-button"
              type="button"
              onClick={onOpenDlss}
              disabled={settingsDisabled}
              title={t("header.dlssUpdates", { count: dlssUpdates })}
              aria-label={t("header.dlssUpdates", { count: dlssUpdates })}
              className="inline-flex items-center gap-1.5 rounded-lg border border-amber-400/40 bg-amber-400/10 px-2.5 py-1.5 text-xs font-medium text-amber-200 transition-colors hover:bg-amber-400/20 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <span>DLSS</span>
              <span className="rounded-full bg-amber-400 px-1.5 text-2xs font-semibold tabular-nums text-zinc-950">{dlssUpdates}</span>
            </button>
          )}

          {availableUpdate && (
            <button
              id="app-update-button"
              type="button"
              onClick={onOpenUpdate}
              disabled={settingsDisabled}
              title={t("header.updateAvailable", { version: availableUpdate.version })}
              aria-label={t("header.updateAvailable", { version: availableUpdate.version })}
              className="inline-flex items-center gap-1.5 rounded-lg border border-accent/45 bg-accent/15 px-2.5 py-1.5 text-xs font-medium text-zinc-100 transition-colors hover:bg-accent/25 disabled:cursor-not-allowed disabled:opacity-50"
            >
              <ArrowDownToLine className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
              <span className="font-mono text-2xs font-semibold tabular-nums">
                v{availableUpdate.version}
              </span>
            </button>
          )}

          <button
            id="open-big-picture-button"
            type="button"
            onClick={onOpenBigPicture}
            disabled={settingsDisabled}
            title={t("header.bigPicture")}
            aria-label={t("header.bigPicture")}
            className="rounded-lg border border-oled-border bg-oled-surface p-2 text-zinc-400 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Tv className="h-3.5 w-3.5" />
          </button>

          <button
            id="open-settings-button"
            type="button"
            onClick={onOpenSettings}
            disabled={settingsDisabled}
            title={t("header.settings")}
            aria-label={t("header.settings")}
            className="relative rounded-lg border border-oled-border bg-oled-surface p-2 text-zinc-400 transition-colors hover:border-zinc-700 hover:bg-oled-elevated hover:text-zinc-100 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Settings className="h-3.5 w-3.5" />
            {!hasApiKey && (
              <span
                title={t("header.apiKeyMissing")}
                className="absolute -right-0.5 -top-0.5 h-2 w-2 rounded-full border-2 border-oled-bg bg-accent"
              />
            )}
          </button>
        </div>
      </div>

      {/* One veil per open dialog, matching their backdrops; it still drags the window */}
      {Array.from({ length: Math.max(0, overlayDepth - Number(sheetOpen)) }, (_, index) => (
        <div
          key={index}
          aria-hidden="true"
          className="absolute inset-0 bg-black/75 backdrop-blur-sm"
        />
      ))}

      {drawsControls && <WindowControls />}
    </header>
  );
}
