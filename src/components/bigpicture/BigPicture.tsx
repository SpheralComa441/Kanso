import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { LoaderCircle } from "lucide-react";
import "./big-picture.css";
import { useI18n, type MessageKey } from "../../i18n";
import { runPowerAction } from "../../lib/backend";
import { FIRST_HOME_PLACE, homeGames, homeRows, placeInRow, rowOfPlace, type HomePlace } from "../../lib/bigPicture";
import { BigSounds } from "../../lib/bigPictureSounds";
import type {
  AppConfig,
  AppUpdateInfo,
  BigPictureConfig,
  DetectedGame,
  GameStatus,
  PluginInfo,
  StoreConfig,
  ThemeStore,
} from "../../types/game";
import { KansoMark } from "../KansoMark";
import {
  BigPictureContext,
  useBigArt,
  type BigPictureValue,
  type ConfirmSpec,
  type PickerSpec,
} from "./bigContext";
import { BigGameSheet } from "./BigGameSheet";
import { BigHome, ROW_LABELS } from "./BigHome";
import { BigInputProvider, focusFirst, LAYER } from "./bigInput";
import { BigLibrary, FIRST_LIBRARY_VIEW, type BigLibraryView } from "./BigLibrary";
import { BigMenu } from "./BigMenu";
import { BigConfirm, BigFooter, BigGlyph, BigPicker, BigStatus, type Hint } from "./BigParts";
import { BigScreensaver } from "./BigScreensaver";
import { BigSearch } from "./BigSearch";
import { BigStore, CLOSED_STORE_BAR, type StoreBar } from "./BigStore";

type Page = "home" | "library" | "store";

const ALL_PAGES: readonly { id: Page; label: MessageKey }[] = [
  { id: "home", label: "big.home" },
  { id: "library", label: "big.library" },
  { id: "store", label: "sidebar.store" },
];

/** A game that has not opened in this long is no longer waited for. */
const OPENING_MS = 25_000;
/** An error leaves by itself: from the sofa nobody presses "Close". */
const ERROR_MS = 9_000;

export interface BigPictureProps {
  config: AppConfig;
  /** The library, the games of the emulators, the two together (hidden included), the visible ones. */
  games: DetectedGame[];
  emulatedGames: DetectedGame[];
  allGames: DetectedGame[];
  visibleGames: DetectedGame[];
  installedOnly: boolean;
  isScanning: boolean;
  runningIds: ReadonlySet<string>;
  /** The game started from here that is open now. */
  playingId: string | null;
  /** The game whose sheet is open. */
  sheetGame: DetectedGame | null;
  onOpenSheet: (gameId: string | null) => void;
  update: AppUpdateInfo | null;
  onOpenUpdate: () => void;
  notice: { text: string; tone: "error" | "success" | "info" } | null;
  onDismissNotice: () => void;
  /** Nothing moves: the user or the theme asked for it. */
  motionOff: boolean;
  onLaunch: (game: DetectedGame, profileId?: string | null) => Promise<void>;
  onToggleFavorite: (game: DetectedGame) => void;
  onSetStatus: (game: DetectedGame, status: GameStatus | null) => void;
  onSelectLaunchProfile: (game: DetectedGame, profileId: string | null) => void;
  onScan: () => void;
  /** The plugins in use that have a figure for a game: how long it takes, how it is rated. */
  figurePlugins: PluginInfo[];
  /** The Store has its page: neither the user nor the theme left it out. */
  storeOffered: boolean;
  storeTheme: ThemeStore;
  ownedSteamAppIds: ReadonlySet<string>;
  onChangeStore: (next: StoreConfig) => void;
  onError: (message: string) => void;
  onChangeSettings: (next: BigPictureConfig) => void;
  onExit: () => void;
  onQuit: () => void;
}

/** How many games the screensaver goes through. */
const SAVER_GAMES = 12;

/** Whether Kanso is the window in front. */
function useInFront(): boolean {
  const [inFront, setInFront] = useState(() => document.hasFocus());
  useEffect(() => {
    const read = () => setInFront(document.hasFocus());
    window.addEventListener("focus", read);
    window.addEventListener("blur", read);
    return () => {
      window.removeEventListener("focus", read);
      window.removeEventListener("blur", read);
    };
  }, []);
  return inFront;
}

/**
 * Whether the screensaver is on: after `minutes` without a command, while it `mayStart`. The
 * function says that somebody is there, and answers `false` when that woke the screen up.
 */
function useIdle(minutes: number, mayStart: boolean): [boolean, () => boolean] {
  const [isIdle, setIsIdle] = useState(false);
  const last = useRef(Date.now());
  const idleNow = useRef(false);
  const settle = useCallback((idle: boolean) => {
    idleNow.current = idle;
    setIsIdle(idle);
  }, []);
  useEffect(() => {
    settle(false);
    if (!mayStart || minutes <= 0) return;
    last.current = Date.now();
    let timer = 0;
    // One look when the time could be up, instead of a timer started again at every command
    const look = () => {
      const left = last.current + minutes * 60_000 - Date.now();
      if (left <= 0) settle(true);
      timer = window.setTimeout(look, left <= 0 ? minutes * 60_000 : left);
    };
    look();
    return () => window.clearTimeout(timer);
  }, [minutes, mayStart, settle]);
  const onActivity = useCallback(() => {
    last.current = Date.now();
    if (!idleNow.current) return true;
    settle(false);
    return false;
  }, [settle]);
  return [isIdle, onActivity];
}

/** The full-screen view for a controller and a TV, in place of the whole desktop view. */
export default function BigPicture(props: BigPictureProps) {
  const {
    config,
    games,
    emulatedGames,
    allGames,
    visibleGames,
    installedOnly,
    isScanning,
    runningIds,
    playingId,
    sheetGame,
    onOpenSheet,
    notice,
    onDismissNotice,
    motionOff,
    onLaunch,
  } = props;
  const { t } = useI18n();
  const [chosenPage, setPage] = useState<Page>("home");
  const pages = ALL_PAGES.filter((one) => one.id !== "store" || props.storeOffered);
  const page: Page = pages.some((one) => one.id === chosenPage) ? chosenPage : "home";
  const [homePlace, setHomePlace] = useState<HomePlace>(FIRST_HOME_PLACE);
  const [libraryView, setLibraryView] = useState<BigLibraryView>({ ...FIRST_LIBRARY_VIEW, installedOnly });
  const [storeBar, setStoreBar] = useState<StoreBar>(CLOSED_STORE_BAR);
  const [isSearching, setIsSearching] = useState(false);
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  const [picker, setPicker] = useState<PickerSpec | null>(null);
  const [asking, setAsking] = useState<ConfirmSpec | null>(null);
  const [opening, setOpening] = useState<DetectedGame | null>(null);
  const [overlay, setOverlay] = useState<HTMLElement | null>(null);
  const pageRef = useRef<HTMLDivElement>(null);
  const { artOf, wantArt } = useBigArt();
  const inFront = useInFront();
  // Behind a game nothing moves and the large pictures are let go: the PC is all for the game
  const resting = !inFront && (playingId !== null || runningIds.size > 0);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.bigPicture = "";
    return () => {
      delete root.dataset.bigPicture;
    };
  }, []);

  const { upNext, hidden } = config.home;
  const rows = useMemo(() => homeRows(visibleGames, upNext, hidden), [visibleGames, upNext, hidden]);

  // The focus is never nowhere: it goes to the page when it opens, and when its games arrive
  const hasGames = visibleGames.length > 0;
  useEffect(() => {
    if (document.querySelector("[role=dialog]")) return;
    if (!document.activeElement?.closest("[data-big-tab]")) focusFirst(pageRef.current);
  }, [page, hasGames, resting]);

  /* --------------------------------------------------------- starting games */

  const openingRef = useRef(opening);
  openingRef.current = opening;
  const play = useCallback(
    (game: DetectedGame, profileId?: string | null) => {
      if (!game.isInstalled) {
        onOpenSheet(game.id);
        return;
      }
      // Pressed twice while it opens: once is enough
      if (openingRef.current?.id === game.id) return;
      setOpening(game);
      void onLaunch(game, profileId);
    },
    [onLaunch, onOpenSheet]
  );
  useEffect(() => {
    if (!opening) return;
    const timer = window.setTimeout(() => setOpening(null), OPENING_MS);
    return () => window.clearTimeout(timer);
  }, [opening]);
  const failed = notice?.tone === "error";
  useEffect(() => {
    if (failed || playingId !== null) setOpening(null);
  }, [failed, playingId]);
  useEffect(() => {
    if (!failed) return;
    const timer = window.setTimeout(onDismissNotice, ERROR_MS);
    return () => window.clearTimeout(timer);
  }, [failed, notice, onDismissNotice]);

  /* ----------------------------------------------- sounds and screensaver */

  const sounds = useRef<BigSounds | null>(null);
  useEffect(() => {
    if (!config.bigPicture.sounds) return;
    const made = new BigSounds();
    sounds.current = made;
    return () => {
      sounds.current = null;
      made.close();
    };
  }, [config.bigPicture.sounds]);
  useEffect(() => {
    if (failed) sounds.current?.play("error");
  }, [failed, notice]);

  // Never over a game, nor while one is opening: what is on the TV then is not Kanso's to cover
  const isPlaying = playingId !== null || runningIds.size > 0;
  const [isSaving, onActivity] = useIdle(config.bigPicture.screensaverMinutes, inFront && !isPlaying && !opening);
  const saverGames = useMemo(() => homeGames(rows).slice(0, SAVER_GAMES), [rows]);

  /* ---------------------------------------------------------------- search */

  /** Where one was, and what the Library listed, before searching it. */
  const beforeSearch = useRef<{ page: Page; view: BigLibraryView } | null>(null);
  const search = page === "store" ? storeBar.search : page === "library" ? libraryView.search : "";

  /* --------------------------------------------------------------- commands */

  const value = useMemo<BigPictureValue>(
    () => ({
      config,
      artOf,
      wantArt,
      isRunning: (gameId) => gameId === playingId || runningIds.has(gameId),
      play,
      install: (game) => void onLaunch(game),
      openSheet: (game) => onOpenSheet(game.id),
      toggleFavorite: props.onToggleFavorite,
      setStatus: props.onSetStatus,
      selectLaunchProfile: props.onSelectLaunchProfile,
      pick: setPicker,
      confirm: setAsking,
      still: motionOff || resting,
      overlay,
    }),
    [
      config,
      artOf,
      wantArt,
      playingId,
      runningIds,
      play,
      onLaunch,
      onOpenSheet,
      props.onToggleFavorite,
      props.onSetStatus,
      props.onSelectLaunchProfile,
      motionOff,
      resting,
      overlay,
    ]
  );

  const showPage = (next: Page) => {
    // Who goes elsewhere meanwhile, and then back, takes the search away and stays in the Library
    if (beforeSearch.current && next !== "library") beforeSearch.current.page = "library";
    setPage(next);
  };
  const goToPage = (next: Page) => {
    // The focus follows the page, also from the names at the top
    (document.activeElement as HTMLElement | null)?.blur();
    showPage(next);
  };
  const leaveSearch = () => {
    const before = beforeSearch.current;
    beforeSearch.current = null;
    setLibraryView(before?.view ?? FIRST_LIBRARY_VIEW);
    if (before && before.page !== page) goToPage(before.page);
  };
  /** The whole library is searched, whatever the page and the filters: the Library lists what is found. */
  const searchLibrary = (query: string) => {
    setIsSearching(false);
    if (!query) {
      if (search) leaveSearch();
      return;
    }
    if (!search) beforeSearch.current = { page, view: beforeSearch.current?.view ?? libraryView };
    setLibraryView({ ...FIRST_LIBRARY_VIEW, search: query });
    if (page !== "library") {
      (document.activeElement as HTMLElement | null)?.blur();
      setPage("library");
    }
  };
  const turnPage = (delta: -1 | 1) => {
    const at = pages.findIndex((one) => one.id === page);
    goToPage(pages[(at + delta + pages.length) % pages.length].id);
  };

  // The words searched for are at the top, where a click changes them
  const everywhere: Hint[] = [
    search ? { name: "back", label: t("store.clearSearch") } : { name: "search", label: t("common.search") },
    { name: "menu", label: t("big.menu") },
  ];
  const rowAt = rowOfPlace(rows, homePlace);
  const row = rows[rowAt];
  const nextRow = page === "home" && !resting ? rows[rowAt + 1] : undefined;
  const homeGame = row?.games[placeInRow(row, homePlace)];
  // What A does depends on what is selected: a game that is not on disk only has a sheet to open
  const homeHints: Hint[] = homeGame?.isInstalled
    ? [
        { name: "confirm", label: t("big.play") },
        { name: "details", label: t("big.details") },
      ]
    : [{ name: "confirm", label: t(homeGame ? "big.details" : "big.hintSelect") }];
  // They are out of sight: that they make the list shorter, or that a store is missing, is said here
  const storeFilters: Hint = {
    name: "filters",
    label: storeBar.inUse > 0 ? `${t("big.filters")} (${storeBar.inUse})` : t("big.filters"),
    isWarning: storeBar.hasFailed,
  };
  const hints: Record<Page, Hint[]> = {
    home: [...homeHints, ...everywhere],
    library: [
      { name: "confirm", label: t("big.details") },
      { name: "details", label: t("big.filters") },
      { name: "jump", label: t("big.hintJump") },
      ...everywhere,
    ],
    store: storeBar.isOpen
      ? [
          { name: "confirm", label: t("big.hintSelect") },
          { name: "back", label: t("big.hintBack") },
          { name: "jump", label: t("big.hintStore") },
        ]
      : [
          { name: "confirm", label: t("big.details") },
          { name: "details", label: t("big.like") },
          storeFilters,
          { name: "jump", label: t("big.hintStore") },
          ...everywhere,
        ],
  };

  return (
    <BigPictureContext.Provider value={value}>
      <BigInputProvider
        onActivity={onActivity}
        onSound={(sound) => sounds.current?.play(sound)}
        pageCommands={(command) => {
          if (command.type === "page") turnPage(command.delta);
          else if (command.type === "search") setIsSearching(true);
          else if (command.type === "back" && page === "library" && search) leaveSearch();
          else if (command.type === "menu" || (command.type === "back" && page === "home")) setIsMenuOpen(true);
          else if (command.type === "back") goToPage("home");
          else return false;
          return true;
        }}
      >
        <div className="big" data-page={page} data-resting={resting ? "" : undefined} data-still={value.still ? "" : undefined}>
          <div data-big-layer={LAYER.page} className="big-page">
            <header className="big-top">
              <KansoMark className="big-mark" />
              <nav>
                <BigGlyph name="before" />
                {pages.map((one) => (
                  <button
                    key={one.id}
                    type="button"
                    data-big-tab=""
                    aria-current={one.id === page ? "page" : undefined}
                    onClick={() => showPage(one.id)}
                  >
                    {t(one.label)}
                  </button>
                ))}
                <BigGlyph name="after" />
              </nav>
              <BigStatus search={search} />
            </header>
            <div ref={pageRef} className="big-main">
              {resting ? (
                <p className="big-empty">{t("big.resting")}</p>
              ) : page === "home" ? (
                <BigHome
                  rows={rows}
                  place={homePlace}
                  onPlace={setHomePlace}
                  total={visibleGames.length}
                  onOpenLibrary={() => {
                    beforeSearch.current = null;
                    setLibraryView((view) => ({ ...FIRST_LIBRARY_VIEW, sort: view.sort }));
                    goToPage("library");
                  }}
                />
              ) : page === "store" ? (
                <BigStore
                  games={visibleGames}
                  ownedSteamAppIds={props.ownedSteamAppIds}
                  theme={props.storeTheme}
                  onChangeStore={props.onChangeStore}
                  onError={props.onError}
                  onBar={setStoreBar}
                />
              ) : (
                <BigLibrary
                  games={games}
                  emulatedGames={emulatedGames}
                  allGames={allGames}
                  view={libraryView}
                  onChange={(patch) => setLibraryView((view) => ({ ...view, ...patch }))}
                />
              )}
            </div>
            <BigFooter hints={hints[page]} next={nextRow && t(ROW_LABELS[nextRow.id])} />
          </div>

          <div ref={setOverlay} className="big-overlay" />
          {isSearching && !resting && (
            <BigSearch games={allGames} first={search} onSearch={searchLibrary} onClose={() => setIsSearching(false)} />
          )}
          {sheetGame && !resting && (
            <BigGameSheet
              key={sheetGame.id}
              game={sheetGame}
              plugins={props.figurePlugins}
              onClose={() => onOpenSheet(null)}
            />
          )}
          {isMenuOpen && (
            <BigMenu
              update={props.update}
              isScanning={isScanning}
              onScan={() => {
                setIsMenuOpen(false);
                props.onScan();
              }}
              openGame={allGames.find((game) => value.isRunning(game.id)) ?? null}
              onOpenUpdate={props.onOpenUpdate}
              onPower={(action) => {
                setIsMenuOpen(false);
                runPowerAction(action).catch((err) =>
                  props.onError(typeof err === "string" ? err : t("big.powerError"))
                );
              }}
              onExit={props.onExit}
              onQuit={props.onQuit}
              onChange={(patch) => props.onChangeSettings({ ...config.bigPicture, ...patch })}
              onClose={() => setIsMenuOpen(false)}
            />
          )}
          {picker && <BigPicker spec={picker} onClose={() => setPicker(null)} />}
          {asking && <BigConfirm spec={asking} onClose={() => setAsking(null)} />}

          {notice ? (
            <div className="big-toast" role={failed ? "alert" : "status"} data-tone={notice.tone} onClick={onDismissNotice}>
              {notice.text}
            </div>
          ) : (
            (opening || isScanning) && (
              <div className="big-toast" role="status">
                <LoaderCircle aria-hidden="true" />
                {opening ? t("big.opening", { title: opening.title }) : t("header.scanning")}
              </div>
            )
          )}
          {isSaving && <BigScreensaver games={saverGames} />}
        </div>
      </BigInputProvider>
    </BigPictureContext.Provider>
  );
}
