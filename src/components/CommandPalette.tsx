import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  Bookmark,
  Check,
  Compass,
  Download,
  FilePlus2,
  FolderSync,
  Gamepad2,
  HardDrive,
  Palette,
  Play,
  Puzzle,
  Search,
  Settings,
  SlidersHorizontal,
  Star,
  Tv,
  X,
} from "lucide-react";
import { useI18n } from "../i18n";
import { resolveCoverUrl } from "../lib/backend";
import { isMac } from "../lib/platform";
import { PLATFORM_META, platformLabel, sourceGroupLabel, sourceOf } from "../lib/platforms";
import { BUILTIN_THEMES } from "../lib/themes";
import type {
  CustomCollection,
  DetectedGame,
  GameSource,
  NavGroup,
  NavPage,
  Theme,
} from "../types/game";
import type { PluginCommandEntry } from "./Header";
import type { MainView } from "./Sidebar";

interface PaletteItem {
  id: string;
  group: "games" | "collections" | "pages" | "themes" | "plugins" | "actions";
  title: string;
  subtitle?: string;
  keywords?: string;
  icon: ReactNode;
  coverUrl?: string | null;
  canLaunch?: boolean;
  isCurrent?: boolean;
  onSelect: () => void;
  onLaunch?: () => void;
}

export interface CommandPaletteProps {
  isOpen: boolean;
  isTopmost?: boolean;
  games: DetectedGame[];
  collections: CustomCollection[];
  navPages: NavPage[];
  navGroups?: readonly NavGroup[];
  activeView: MainView;
  activeThemeId: string;
  userThemes: Theme[];
  pluginCommands: PluginCommandEntry[];
  installedOnly: boolean;
  settingsDisabled?: boolean;
  onClose: () => void;
  onOpenGame: (game: DetectedGame) => void;
  onLaunchGame: (game: DetectedGame, profileId?: string | null) => void;
  onSelectCollection: (collection: CustomCollection) => void;
  onNavigate: (view: MainView) => void;
  onSelectTheme: (theme: Theme) => void;
  onCustomizeTheme: () => void;
  onRunPluginCommand: (command: PluginCommandEntry) => void;
  onScan: () => void;
  onOpenSettings: () => void;
  onOpenExport?: () => void;
  onOpenAddExe?: () => void;
  onOpenBigPicture?: () => void;
  onToggleInstalledOnly: () => void;
}

const MAX_GAME_RESULTS = 12;

export function CommandPalette({
  isOpen,
  isTopmost = true,
  games,
  collections,
  navPages,
  navGroups = ["library", "genres", "tags"],
  activeView,
  activeThemeId,
  userThemes,
  pluginCommands,
  installedOnly,
  settingsDisabled = false,
  onClose,
  onOpenGame,
  onLaunchGame,
  onSelectCollection,
  onNavigate,
  onSelectTheme,
  onCustomizeTheme,
  onRunPluginCommand,
  onScan,
  onOpenSettings,
  onOpenExport,
  onOpenAddExe,
  onOpenBigPicture,
  onToggleInstalledOnly,
}: CommandPaletteProps) {
  const { t, duration } = useI18n();
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const [brokenCovers, setBrokenCovers] = useState<ReadonlySet<string>>(() => new Set());
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!isOpen) {
      setBrokenCovers(new Set());
      return;
    }
    setQuery("");
    setActiveIndex(0);
    const frame = window.requestAnimationFrame(() => {
      inputRef.current?.focus();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [isOpen]);

  const items = useMemo<PaletteItem[]>(() => {
    if (!isOpen) return [];
    const q = query.trim().toLowerCase();
    const matches = (text: string) => !q || text.toLowerCase().includes(q);

    const out: PaletteItem[] = [];

    // 1. Games (visible first; when query is empty, show recently played / favorites)
    const visibleGames = games.filter((g) => !g.isHidden);
    const matchedGames = q
      ? visibleGames
          .filter(
            (g) =>
              g.title.toLowerCase().includes(q) ||
              g.cleanTitle.toLowerCase().includes(q) ||
              g.genres.some((genre) => genre.toLowerCase().includes(q)) ||
              g.tags.some((tag) => tag.toLowerCase().includes(q)) ||
              (g.launchProfiles ?? []).some((p) => p.name.toLowerCase().includes(q))
          )
          .sort((a, b) => {
            const aStarts = a.title.toLowerCase().startsWith(q) ? 0 : 1;
            const bStarts = b.title.toLowerCase().startsWith(q) ? 0 : 1;
            if (aStarts !== bStarts) return aStarts - bStarts;
            return (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0) || a.title.localeCompare(b.title);
          })
          .slice(0, MAX_GAME_RESULTS)
      : [...visibleGames]
          .sort(
            (a, b) =>
              Number(b.isFavorite) - Number(a.isFavorite) ||
              (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0) ||
              a.title.localeCompare(b.title)
          )
          .slice(0, 6);

    for (const game of matchedGames) {
      const storeLabel = platformLabel(sourceOf(game), t);
      const timeLabel =
        game.playtimeMinutes && game.playtimeMinutes > 0
          ? ` · ${duration(game.playtimeMinutes)}`
          : "";
      out.push({
        id: `game:${game.id}`,
        group: "games",
        title: game.title,
        subtitle: `${storeLabel}${timeLabel}`,
        coverUrl: resolveCoverUrl(game.coverPath, game.updatedAt),
        icon: game.isFavorite ? (
          <Star className="h-3.5 w-3.5 fill-accent text-accent" />
        ) : (
          <Gamepad2 className="h-3.5 w-3.5 text-zinc-400" />
        ),
        canLaunch: game.isInstalled,
        onSelect: () => {
          onClose();
          onOpenGame(game);
        },
        onLaunch: game.isInstalled
          ? () => {
              onClose();
              onLaunchGame(game);
            }
          : undefined,
      });

      if (game.isInstalled && game.launchProfiles && game.launchProfiles.length > 0) {
        for (const profile of game.launchProfiles) {
          if (
            q &&
            !profile.name.toLowerCase().includes(q) &&
            !game.title.toLowerCase().includes(q) &&
            !game.cleanTitle.toLowerCase().includes(q)
          ) {
            continue;
          }
          out.push({
            id: `game:${game.id}:profile:${profile.id}`,
            group: "games",
            title: `${game.title} — ${profile.name}`,
            subtitle: `${storeLabel} · ${t("edit.launchProfileBadge")}`,
            icon: <Play className="h-3.5 w-3.5 text-accent" />,
            canLaunch: true,
            onSelect: () => {
              onClose();
              onLaunchGame(game, profile.id);
            },
            onLaunch: () => {
              onClose();
              onLaunchGame(game, profile.id);
            },
          });
        }
      }
    }

    // 2. Smart Collections
    for (const col of collections) {
      const targetPlatforms =
        col.platforms && col.platforms.length > 0
          ? col.platforms
          : col.platform
            ? [col.platform]
            : [];
      const targetGenres =
        col.genres && col.genres.length > 0
          ? col.genres
          : col.genre
            ? [col.genre]
            : [];
      const targetTags =
        col.tags && col.tags.length > 0 ? col.tags : col.tag ? [col.tag] : [];
      const searchable = [
        col.name,
        col.query,
        col.status ?? "",
        ...targetPlatforms,
        ...targetGenres,
        ...targetTags,
      ];
      if (!searchable.some((token) => matches(token))) {
        continue;
      }
      const platformLabels = targetPlatforms.map((p) =>
        p === "emulator" ||
        p.startsWith("plugin:") ||
        Object.prototype.hasOwnProperty.call(PLATFORM_META, p)
          ? sourceGroupLabel(p as GameSource, t)
          : p
      );
      out.push({
        id: `collection:${col.id}`,
        group: "collections",
        title: col.name,
        subtitle:
          [
            platformLabels.length > 0 ? platformLabels.join(", ") : null,
            targetGenres.length > 0 ? targetGenres.join(", ") : null,
            targetTags.length > 0 ? targetTags.join(", ") : null,
            col.query || null,
          ]
            .filter(Boolean)
            .join(" · ") || undefined,
        icon: <Bookmark className="h-3.5 w-3.5 text-accent" />,
        onSelect: () => {
          onClose();
          onSelectCollection(col);
        },
      });
    }

    // 3. Pages
    const pageCandidates: { view: MainView; label: string }[] = [
      ...(navPages.includes("home") ? [{ view: "home" as const, label: t("sidebar.home") }] : []),
      { view: "library", label: t("sidebar.library") },
      ...(navPages.includes("store") ? [{ view: "store" as const, label: t("sidebar.store") }] : []),
      ...(navPages.includes("news") ? [{ view: "news" as const, label: t("sidebar.news") }] : []),
      ...(navPages.includes("stats") ? [{ view: "stats" as const, label: t("sidebar.stats") }] : []),
      ...(navPages.includes("emulators")
        ? [{ view: "emulators" as const, label: t("sidebar.emulators") }]
        : []),
      ...(navGroups.includes("genres")
        ? [{ view: "genres" as const, label: t("sidebar.genre") }]
        : []),
      ...(navGroups.includes("tags") ? [{ view: "tags" as const, label: t("sidebar.tags") }] : []),
    ];
    for (const page of pageCandidates) {
      if (!matches(page.label)) continue;
      out.push({
        id: `page:${page.view}`,
        group: "pages",
        title: page.label,
        isCurrent: activeView === page.view,
        icon: <Compass className="h-3.5 w-3.5 text-zinc-400" />,
        onSelect: () => {
          onClose();
          onNavigate(page.view);
        },
      });
    }

    // 4. Quick Actions
    const actions: (Omit<PaletteItem, "group"> & { keywords?: string })[] = [
      {
        id: "action:scan",
        title: t("palette.actionScan"),
        icon: <FolderSync className="h-3.5 w-3.5 text-accent" />,
        onSelect: () => {
          onClose();
          onScan();
        },
      },
      ...(onOpenBigPicture
        ? [
            {
              id: "action:big-picture",
              title: t("header.bigPicture"),
              keywords: "big picture tv controller gamepad schermo intero full screen pantalla completa экран f11",
              icon: <Tv className="h-3.5 w-3.5 text-accent" />,
              onSelect: () => {
                onClose();
                onOpenBigPicture();
              },
            },
          ]
        : []),
      ...(onOpenAddExe && !settingsDisabled
        ? [
            {
              id: "action:add-exe",
              title: t("palette.actionAddExe"),
              keywords: `${isMac ? "app" : "exe"} local file add standalone gioco locale aggiungi`,
              icon: <FilePlus2 className="h-3.5 w-3.5 text-accent" />,
              onSelect: () => {
                onClose();
                onOpenAddExe();
              },
            },
          ]
        : []),
      ...(onOpenExport
        ? [
            {
              id: "action:export",
              title: t("palette.actionExport"),
              icon: <Download className="h-3.5 w-3.5 text-accent" />,
              onSelect: () => {
                onClose();
                onOpenExport();
              },
            },
          ]
        : []),
      ...(settingsDisabled
        ? []
        : [
            {
              id: "action:customize-theme",
              title: t("palette.actionCustomizeTheme"),
              icon: <SlidersHorizontal className="h-3.5 w-3.5 text-accent" />,
              onSelect: () => {
                onClose();
                onCustomizeTheme();
              },
            },
          ]),
      {
        id: "action:installed-only",
        title: t("palette.actionToggleInstalled"),
        subtitle: installedOnly ? "ON" : "OFF",
        icon: <HardDrive className="h-3.5 w-3.5 text-zinc-400" />,
        onSelect: () => {
          onClose();
          onToggleInstalledOnly();
        },
      },
      ...(settingsDisabled
        ? []
        : [
            {
              id: "action:settings",
              title: t("palette.actionSettings"),
              icon: <Settings className="h-3.5 w-3.5 text-zinc-400" />,
              onSelect: () => {
                onClose();
                onOpenSettings();
              },
            },
          ]),
    ];
    for (const action of actions) {
      if (matches(action.title) || (action.keywords && matches(action.keywords))) {
        const { keywords: _kw, ...rest } = action;
        out.push({ ...rest, group: "actions" });
      }
    }

    // 5. Plugin commands
    for (const cmd of pluginCommands) {
      if (!matches(cmd.title) && !matches(cmd.description)) continue;
      out.push({
        id: `plugin:${cmd.pluginId}:${cmd.commandId}`,
        group: "plugins",
        title: cmd.title,
        subtitle: cmd.description || undefined,
        icon: <Puzzle className="h-3.5 w-3.5 text-accent" />,
        onSelect: () => {
          onClose();
          onRunPluginCommand(cmd);
        },
      });
    }

    // 6. Themes (always searchable when not editing a theme)
    const allThemes = settingsDisabled ? [] : [...BUILTIN_THEMES, ...userThemes];
    for (const theme of allThemes) {
      if (!q && theme.id !== activeThemeId) continue;
      if (q && !matches(theme.name) && !matches(t("palette.themes"))) continue;
      out.push({
        id: `theme:${theme.id}`,
        group: "themes",
        title: theme.name,
        subtitle: theme.description || undefined,
        isCurrent: theme.id === activeThemeId,
        icon: (
          <span
            aria-hidden="true"
            className="inline-block h-3.5 w-3.5 rounded-full border border-white/20"
            style={{ background: theme.colors.accent }}
          />
        ),
        onSelect: () => {
          onClose();
          onSelectTheme(theme);
        },
      });
    }

    return out;
  }, [
    isOpen,
    query,
    games,
    collections,
    navPages,
    navGroups,
    activeView,
    activeThemeId,
    userThemes,
    pluginCommands,
    installedOnly,
    settingsDisabled,
    t,
    duration,
    onClose,
    onOpenGame,
    onLaunchGame,
    onSelectCollection,
    onNavigate,
    onSelectTheme,
    onCustomizeTheme,
    onRunPluginCommand,
    onScan,
    onOpenSettings,
    onOpenExport,
    onOpenAddExe,
    onOpenBigPicture,
    onToggleInstalledOnly,
  ]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  useEffect(() => {
    const activeEl = listRef.current?.querySelector<HTMLElement>(
      `[data-palette-index="${activeIndex}"]`
    );
    activeEl?.scrollIntoView({ block: "nearest" });
  }, [activeIndex]);

  useEffect(() => {
    if (!isOpen || !isTopmost) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [isOpen, isTopmost, onClose]);

  if (!isOpen) return null;

  const safeIndex = items.length > 0 ? Math.min(activeIndex, items.length - 1) : -1;

  const groupLabels: Record<PaletteItem["group"], string> = {
    games: t("palette.games"),
    collections: t("palette.collections"),
    pages: t("palette.pages"),
    actions: t("palette.actions"),
    plugins: t("palette.plugins"),
    themes: t("palette.themes"),
  };

  return (
    <div
      className="below-header fixed inset-x-0 bottom-0 z-[55] flex items-start justify-center bg-black/70 px-4 pt-10 backdrop-blur-sm motion-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("palette.openHint")}
        className="motion-sheet flex max-h-[min(34rem,calc(100vh-7rem))] w-full max-w-xl flex-col overflow-hidden rounded-xl border border-oled-border bg-oled-surface shadow-2xl"
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            if (items.length > 0) setActiveIndex((i) => (i + 1) % items.length);
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            if (items.length > 0) setActiveIndex((i) => (i - 1 + items.length) % items.length);
          } else if (
            e.key === "Enter" &&
            safeIndex >= 0 &&
            !(e.target instanceof HTMLButtonElement)
          ) {
            e.preventDefault();
            const chosen = items[safeIndex];
            if ((e.ctrlKey || e.metaKey) && chosen.onLaunch) {
              chosen.onLaunch();
            } else {
              chosen.onSelect();
            }
          }
        }}
      >
        <div className="flex items-center gap-2.5 border-b border-oled-border px-4 py-3">
          <Search className="h-4 w-4 shrink-0 text-accent" />
          <input
            ref={inputRef}
            id="command-palette-input"
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("palette.placeholder")}
            autoComplete="off"
            spellCheck={false}
            className="min-w-0 flex-1 bg-transparent text-sm text-zinc-100 placeholder-zinc-500 focus:outline-none"
          />
          {query && (
            <button
              type="button"
              onClick={() => setQuery("")}
              aria-label={t("common.close")}
              className="rounded p-1 text-zinc-500 hover:bg-oled-elevated hover:text-zinc-200"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
          <kbd className="hidden rounded border border-oled-border bg-oled-bg px-1.5 py-0.5 font-mono text-3xs text-zinc-500 sm:inline-block">
            ESC
          </kbd>
        </div>

        <div ref={listRef} className="scroll-area min-h-0 flex-1 overflow-y-auto p-2">
          {items.length === 0 ? (
            <p className="px-4 py-8 text-center text-xs text-zinc-500">
              {t("palette.empty")}
            </p>
          ) : (
            items.map((item, idx) => {
              const showGroupHeader = idx === 0 || items[idx - 1].group !== item.group;
              const selected = idx === safeIndex;
              return (
                <div key={item.id}>
                  {showGroupHeader && (
                    <div className="px-2.5 pb-1 pt-2 text-3xs font-semibold uppercase tracking-[0.12em] text-zinc-500">
                      {groupLabels[item.group]}
                    </div>
                  )}
                  <div
                    data-palette-index={idx}
                    // Only a pointer that really moves selects a row: when the list scrolls or
                    // changes under a still pointer the keyboard keeps the selection
                    onMouseMove={(e) => {
                      if ((e.movementX !== 0 || e.movementY !== 0) && idx !== activeIndex) {
                        setActiveIndex(idx);
                      }
                    }}
                    className={`group flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 transition-colors ${
                      selected ? "bg-oled-elevated text-zinc-100" : "text-zinc-300"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={item.onSelect}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left focus:outline-none"
                    >
                      {item.coverUrl && !brokenCovers.has(item.coverUrl) ? (
                        <img
                          src={item.coverUrl}
                          alt=""
                          loading="lazy"
                          decoding="async"
                          onError={() =>
                            setBrokenCovers((prev) => new Set(prev).add(item.coverUrl!))
                          }
                          className="h-8 w-6 shrink-0 rounded object-cover"
                        />
                      ) : (
                        <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-oled-border bg-oled-bg">
                          {item.icon}
                        </span>
                      )}
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-xs font-medium text-zinc-100">
                          {item.title}
                        </span>
                        {item.subtitle && (
                          <span className="block truncate text-2xs text-zinc-500">
                            {item.subtitle}
                          </span>
                        )}
                      </span>
                      {item.isCurrent && (
                        <Check className="h-3.5 w-3.5 shrink-0 text-accent" />
                      )}
                    </button>
                    {item.canLaunch && item.onLaunch && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          item.onLaunch?.();
                        }}
                        title={t("palette.hintLaunch")}
                        aria-label={t("palette.hintLaunch")}
                        className="inline-flex shrink-0 items-center gap-1 rounded-md bg-accent/15 px-2 py-1 text-2xs font-medium text-accent transition-colors hover:bg-accent hover:text-zinc-950"
                      >
                        <Play className="h-3 w-3 fill-current" />
                      </button>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-oled-border bg-oled-bg/50 px-4 py-2 text-3xs text-zinc-500">
          <div className="flex items-center gap-3">
            <span>{t("palette.hintNavigate")}</span>
            <span>{t("palette.hintSelect")}</span>
            <span>{t("palette.hintLaunch")}</span>
          </div>
          <span className="inline-flex items-center gap-1 font-mono">
            <Palette className="h-3 w-3 text-accent" />
            <span>{isMac ? "⌘K" : "Ctrl+K"}</span>
          </span>
        </div>
      </div>
    </div>
  );
}
