import { useLayoutEffect, useMemo, useRef } from "react";
import { ArrowDownAZ, HardDrive, Layers, Library, Tags } from "lucide-react";
import type { ReactNode } from "react";
import { useI18n } from "../../i18n";
import { jumpByLetter, stepInGrid } from "../../lib/bigPicture";
import {
  applyLibraryFilters,
  COLLECTION_KEYS,
  EMPTY_FILTERS,
  evaluateSmartCollection,
  isInScope,
  LIBRARY_SORTS,
  libraryScope,
  SORT_LABEL_KEYS,
  summarizeGenres,
  type LibraryCollection,
} from "../../lib/library";
import { offeredPlatforms, sourceGroupLabel, sourceOf } from "../../lib/platforms";
import { useWindowedItems } from "../../lib/useWindowedItems";
import type { CustomCollection, DetectedGame, GameSource, LibrarySort } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigCover } from "./BigParts";

/** Hidden games stay out of here: what is hidden is hidden from who is on the sofa too. */
const COLLECTIONS: readonly LibraryCollection[] = ["all", "favorites", "recent", "notInstalled"];
const CUSTOM = "custom:";
const ANY = "";

/** What the Library page lists; kept by Big Picture, so that it is found again as it was. */
export interface BigLibraryView {
  collection: LibraryCollection;
  /** One of the user's own collections, in place of `collection`. */
  customId: string | null;
  platform: GameSource | null;
  genre: string | null;
  installedOnly: boolean;
  sort: LibrarySort;
  selectedId: string | null;
}

export const FIRST_LIBRARY_VIEW: BigLibraryView = {
  collection: "all",
  customId: null,
  platform: null,
  genre: null,
  installedOnly: false,
  sort: "title",
  selectedId: null,
};

interface BigLibraryProps {
  /** The library, the games of the emulators and the two together: hidden games included. */
  games: DetectedGame[];
  emulatedGames: DetectedGame[];
  allGames: DetectedGame[];
  view: BigLibraryView;
  onChange: (patch: Partial<BigLibraryView>) => void;
}

function Filter({ icon, label, value, isSet, onClick }: {
  icon: ReactNode;
  label: string;
  value: string;
  isSet: boolean;
  onClick: () => void;
}) {
  return (
    <button type="button" className="big-filter" data-set={isSet ? "" : undefined} aria-label={`${label}: ${value}`} onClick={onClick}>
      {icon}
      <span>{value}</span>
    </button>
  );
}

export function BigLibrary({ games, emulatedGames, allGames, view, onChange }: BigLibraryProps) {
  const { t, lang, plural } = useI18n();
  const { config, openSheet, pick } = useBigPicture();
  const custom = config.collections.find((one) => one.id === view.customId) ?? null;

  // What the platforms and the genres are counted on: the collection alone
  const pool = useMemo(() => {
    if (custom) {
      return evaluateSmartCollection(games, emulatedGames, allGames, custom, view.installedOnly, view.sort, "", lang);
    }
    return applyLibraryFilters(
      allGames,
      { ...EMPTY_FILTERS, collection: view.collection },
      "",
      view.installedOnly,
      view.sort,
      lang
    );
  }, [custom, games, emulatedGames, allGames, view.collection, view.installedOnly, view.sort, lang]);
  const shown = useMemo(() => {
    if (!view.platform && !view.genre) return pool;
    // The rest is decided already; hidden games are here only if the user's collection wants them
    const filters = { ...EMPTY_FILTERS, platform: view.platform, genre: view.genre };
    const visible = applyLibraryFilters(pool.filter((game) => !game.isHidden), filters, "", false, view.sort, lang);
    const hidden = pool.filter((game) => game.isHidden);
    return hidden.length === 0
      ? visible
      : [...visible, ...applyLibraryFilters(hidden, { ...filters, collection: "hidden" }, "", false, view.sort, lang)];
  }, [pool, view.platform, view.genre, view.sort, lang]);

  const { containerRef, start, end, style } = useWindowedItems<HTMLDivElement>(shown.length, "big");
  const selectedAt = Math.max(0, shown.findIndex((game) => game.id === view.selectedId));
  /** The game to give the focus to as soon as it is drawn. */
  const wanted = useRef<number | null>(null);

  const focusWanted = () => {
    if (wanted.current === null) return;
    const cell = containerRef.current?.querySelector<HTMLElement>(`[data-index="${wanted.current}"]`);
    if (!cell) return;
    wanted.current = null;
    cell.focus({ preventScroll: true });
  };
  useLayoutEffect(focusWanted);

  /** Selects the game at `index`, with its row in the middle of the page. */
  const goTo = (index: number, smooth: boolean) => {
    const grid = containerRef.current;
    const scroller = grid?.closest<HTMLElement>(".scroll-area");
    const cell = grid?.firstElementChild;
    if (!grid || !scroller || !cell || !shown[index]) return;
    const gridStyle = getComputedStyle(grid);
    const columns = gridStyle.gridTemplateColumns.split(" ").filter(Boolean).length;
    const pitch = cell.getBoundingClientRect().height + (parseFloat(gridStyle.rowGap) || 0);
    const gridTop = grid.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
    const top = gridTop + Math.floor(index / columns) * pitch - (scroller.clientHeight - pitch) / 2;
    wanted.current = index;
    onChange({ selectedId: shown[index].id });
    scroller.scrollTo({ top, behavior: smooth ? "smooth" : "instant" });
    focusWanted();
  };

  useBigCommands(LAYER.page, (command) => {
    const grid = containerRef.current;
    const cell = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-index]");
    const inGrid = Boolean(grid && cell && grid.contains(cell));
    const at = inGrid ? Number(cell?.dataset.index) : selectedAt;
    if (command.type === "jump") {
      if (shown.length === 0) return true;
      // Only a list in order of title has letters to jump to; the others go by a screenful
      goTo(
        view.sort === "title" && view.collection !== "recent"
          ? jumpByLetter(shown.map((game) => game.title), at, command.delta)
          : Math.min(shown.length - 1, Math.max(0, at + command.delta * 14)),
        false
      );
      return true;
    }
    if (command.type === "details" && inGrid && shown[at]) {
      openSheet(shown[at]);
      return true;
    }
    if (command.type !== "move" || !grid) return false;
    if (!inGrid) {
      // From the filters down to the game that was selected, not to the one below the button
      if (command.direction !== "down" || !document.activeElement?.closest(".big-filters") || shown.length === 0) return false;
      goTo(selectedAt, true);
      return true;
    }
    const columns = getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean).length;
    const next = stepInGrid(at, shown.length, columns, command.direction);
    if (next !== null) goTo(next, true);
    else if (command.direction === "up") return focusBig(document.querySelector<HTMLElement>(".big-filters button"));
    return true;
  });

  // Back on the page, or with other games in it: the selected one is brought into view
  const listKey = `${view.collection}|${view.customId}|${view.platform}|${view.genre}|${view.installedOnly}|${view.sort}`;
  useLayoutEffect(() => {
    const scroller = containerRef.current?.closest<HTMLElement>(".scroll-area");
    if (!scroller) return;
    if (selectedAt === 0) scroller.scrollTop = 0;
    else goTo(selectedAt, false);
    // Only when the list becomes another one: not at every step in it
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [listKey]);

  const platformCounts = useMemo(() => {
    const counts: Record<string, number> = {};
    for (const game of pool) counts[sourceOf(game)] = (counts[sourceOf(game)] ?? 0) + 1;
    return counts;
  }, [pool]);
  const genres = useMemo(() => summarizeGenres(pool, "all", undefined, lang), [pool, lang]);

  const pickCollection = () => {
    const scope = libraryScope("all", view.installedOnly);
    const visible = allGames.filter((game) => !game.isHidden);
    pick({
      title: t("big.collection"),
      options: [
        ...COLLECTIONS.map((id) => ({
          id,
          label: t(COLLECTION_KEYS[id]),
          note: id === "all" ? String(visible.filter((game) => isInScope(game, scope)).length) : undefined,
          chosen: !custom && view.collection === id,
        })),
        ...config.collections.map((one: CustomCollection) => ({
          id: `${CUSTOM}${one.id}`,
          label: one.name,
          chosen: custom?.id === one.id,
        })),
      ],
      onPick: (id) =>
        onChange(
          id.startsWith(CUSTOM)
            ? { customId: id.slice(CUSTOM.length), collection: "all", platform: null, genre: null, selectedId: null }
            : { customId: null, collection: id as LibraryCollection, platform: null, genre: null, selectedId: null }
        ),
    });
  };
  const pickPlatform = () =>
    pick({
      title: t("big.platform"),
      options: [
        { id: ANY, label: t("big.allPlatforms"), chosen: view.platform === null },
        ...[
          ...offeredPlatforms(platformCounts, view.platform === "emulator" ? null : view.platform, t),
          ...(platformCounts.emulator || view.platform === "emulator" ? (["emulator"] as const) : []),
        ].map((source) => ({
          id: source,
          label: sourceGroupLabel(source, t),
          note: String(platformCounts[source] ?? 0),
          chosen: view.platform === source,
        })),
      ],
      onPick: (id) => onChange({ platform: id === ANY ? null : (id as GameSource), selectedId: null }),
    });
  const pickGenre = () =>
    pick({
      title: t("big.genre"),
      options: [
        { id: ANY, label: t("big.allGenres"), chosen: view.genre === null },
        ...genres.map((genre) => ({
          id: genre.key,
          label: genre.label,
          note: String(genre.count),
          chosen: view.genre === genre.key,
        })),
      ],
      onPick: (id) => onChange({ genre: id === ANY ? null : id, selectedId: null }),
    });
  const pickSort = () =>
    pick({
      title: t("sort.label"),
      options: LIBRARY_SORTS.map((sort) => ({ id: sort, label: t(SORT_LABEL_KEYS[sort]), chosen: view.sort === sort })),
      onPick: (id) => onChange({ sort: id as LibrarySort, selectedId: null }),
    });

  return (
    <section className="big-library">
      <div className="big-filters">
        <Filter
          icon={<Library aria-hidden="true" />}
          label={t("big.collection")}
          value={custom?.name ?? t(COLLECTION_KEYS[view.collection])}
          isSet={custom !== null || view.collection !== "all"}
          onClick={pickCollection}
        />
        <Filter
          icon={<Layers aria-hidden="true" />}
          label={t("big.platform")}
          value={view.platform ? sourceGroupLabel(view.platform, t) : t("big.allPlatforms")}
          isSet={view.platform !== null}
          onClick={pickPlatform}
        />
        <Filter
          icon={<Tags aria-hidden="true" />}
          label={t("big.genre")}
          value={genres.find((genre) => genre.key === view.genre)?.label ?? view.genre ?? t("big.allGenres")}
          isSet={view.genre !== null}
          onClick={pickGenre}
        />
        <button
          type="button"
          className="big-filter"
          data-set={view.installedOnly ? "" : undefined}
          aria-pressed={view.installedOnly}
          disabled={!custom && view.collection === "notInstalled"}
          onClick={() => onChange({ installedOnly: !view.installedOnly, selectedId: null })}
        >
          <HardDrive aria-hidden="true" />
          <span>{t("big.installed")}</span>
        </button>
        <Filter
          icon={<ArrowDownAZ aria-hidden="true" />}
          label={t("sort.label")}
          value={t(SORT_LABEL_KEYS[view.sort])}
          isSet={false}
          onClick={pickSort}
        />
        <p className="big-count">{plural("games", shown.length)}</p>
      </div>
      <div className="big-scroll scroll-area">
        {shown.length === 0 && <p className="big-empty">{t("big.noneHere")}</p>}
        <div ref={containerRef} className="big-grid" style={style}>
          {shown.slice(start, end).map((game, offset) => {
            const index = start + offset;
            return (
              <button
                key={game.id}
                type="button"
                className="big-cell"
                data-index={index}
                data-big-first={index === selectedAt ? "" : undefined}
                aria-label={game.title}
                onFocus={() => {
                  if (view.selectedId !== game.id) onChange({ selectedId: game.id });
                }}
                onClick={() => openSheet(game)}
              >
                <BigCover game={game} />
                <span className="big-cell-title">{game.title}</span>
              </button>
            );
          })}
        </div>
      </div>
    </section>
  );
}
