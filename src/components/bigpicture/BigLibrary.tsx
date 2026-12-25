import { useMemo } from "react";
import { ArrowDownAZ, HardDrive, Layers, Library, Tags } from "lucide-react";
import { useI18n } from "../../i18n";
import { jumpByLetter } from "../../lib/bigPicture";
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
import type { CustomCollection, DetectedGame, GameSource, LibrarySort } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { useBigGrid } from "./bigGrid";
import { LAYER, useBigCommands } from "./bigInput";
import { BigCover, BigFilter, BigScroll } from "./BigParts";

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

  const ids = useMemo(() => shown.map((game) => game.id), [shown]);
  const { containerRef, start, end, style, selectedAt, focusedAt, goTo, move, toggleAbove, screenful } = useBigGrid({
    ids,
    selectedId: view.selectedId,
    onSelect: (selectedId) => onChange({ selectedId }),
    listKey: `${view.collection}|${view.customId}|${view.platform}|${view.genre}|${view.installedOnly}|${view.sort}`,
    above: ".big-filters",
  });

  useBigCommands(LAYER.page, (command) => {
    const at = focusedAt();
    if (command.type === "jump") {
      if (shown.length === 0) return true;
      const from = at ?? selectedAt;
      // Only a list in order of title has letters to jump to; the others go by a screenful
      goTo(
        view.sort === "title" && view.collection !== "recent"
          ? jumpByLetter(shown.map((game) => game.title), from, command.delta)
          : Math.min(shown.length - 1, Math.max(0, from + command.delta * screenful())),
        false
      );
      return true;
    }
    // The details of a game are what A opens already
    if (command.type === "filters" || command.type === "details") {
      toggleAbove();
      return true;
    }
    return move(command);
  });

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

  // The heading says which games these are. A filter says what it is about until it is set, and
  // then what to: a line full of "all of this" and "all of that" is long and tells nothing
  return (
    <section className="big-library" data-compact={config.bigPicture.compactLibrary ? "" : undefined}>
      <div className="big-head">
        <div className="big-head-name">
          <h1>{custom?.name ?? t(COLLECTION_KEYS[view.collection])}</h1>
          <p className="big-count">{plural("games", shown.length)}</p>
        </div>
        <div className="big-filters scroll-area">
          <BigFilter
            icon={<Library aria-hidden="true" />}
            label={t("big.collection")}
            value={custom?.name ?? t(COLLECTION_KEYS[view.collection])}
            text={t("big.collection")}
            isSet={custom !== null || view.collection !== "all"}
            onClick={pickCollection}
          />
          <BigFilter
            icon={<Layers aria-hidden="true" />}
            label={t("big.platform")}
            value={view.platform ? sourceGroupLabel(view.platform, t) : t("big.allPlatforms")}
            text={view.platform ? undefined : t("big.platform")}
            isSet={view.platform !== null}
            onClick={pickPlatform}
          />
          <BigFilter
            icon={<Tags aria-hidden="true" />}
            label={t("big.genre")}
            value={genres.find((genre) => genre.key === view.genre)?.label ?? view.genre ?? t("big.allGenres")}
            text={view.genre ? undefined : t("big.genre")}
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
          <BigFilter
            icon={<ArrowDownAZ aria-hidden="true" />}
            label={t("sort.label")}
            value={t(SORT_LABEL_KEYS[view.sort])}
            text={view.sort === FIRST_LIBRARY_VIEW.sort ? t("sort.label") : undefined}
            isSet={false}
            onClick={pickSort}
          />
        </div>
      </div>
      <BigScroll className="big-scroll">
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
      </BigScroll>
    </section>
  );
}
