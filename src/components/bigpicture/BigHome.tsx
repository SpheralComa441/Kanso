import { useEffect, useLayoutEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { ChevronUp, LayoutGrid } from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import { placeInRow, rowOfPlace, type HomePlace, type HomeRow, type HomeRowId } from "../../lib/bigPicture";
import type { DetectedGame } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigCover, BigFacts, BigHero, BigTitle } from "./BigParts";

export const ROW_LABELS: Record<HomeRowId, MessageKey> = {
  recent: "collection.recent",
  upNext: "home.upNext",
  favorites: "collection.favorites",
  mostPlayed: "home.mostPlayed",
  library: "big.library",
};

/** How many games on each side of the selected one get their pictures ahead of time. */
const ART_AHEAD = 4;

interface BigHomeProps {
  rows: HomeRow[];
  place: HomePlace;
  onPlace: (place: HomePlace) => void;
  /** How many games there are in all, and the way to them. */
  total: number;
  onOpenLibrary: () => void;
}

/**
 * One game fills the screen; the others wait in a row at the bottom. The other rows are above
 * and below, one in sight at a time.
 */
export function BigHome({ rows, place, onPlace, total, onOpenLibrary }: BigHomeProps) {
  const { t, plural } = useI18n();
  const { play, openSheet, wantArt } = useBigPicture();
  const rowRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const pressedSelected = useRef(false);
  const rowAt = rowOfPlace(rows, place);
  const row = rows[rowAt] as HomeRow | undefined;
  const index = row ? placeInRow(row, place) : 0;
  /** `null` on what closes the row, the way to all the games. */
  const selected = row?.games[index] ?? null;
  /** The game whose picture is behind: there, the last of the row. */
  const behind: DetectedGame | null = selected ?? row?.games[row.games.length - 1] ?? null;
  const cardAt = (at: number) => trackRef.current?.children[at] as HTMLElement | undefined;

  const select = (at: number) => {
    if (row) onPlace({ row: row.id, at: { ...place.at, [row.id]: { gameId: row.games[at]?.id ?? null, index: at } } });
  };
  /** Another row takes the place of this one, with the focus where it was in it. */
  const goToRow = (at: number) => {
    const next = rows[at] as HomeRow | undefined;
    if (!next) return;
    // Drawn at once: the focus never stays on nothing, and the step is heard
    flushSync(() => onPlace({ ...place, row: next.id }));
    focusBig(cardAt(placeInRow(next, place)));
  };

  useBigCommands(LAYER.page, (command) => {
    if (!row) return false;
    if (command.type === "details") {
      if (selected) openSheet(selected);
      return true;
    }
    if (command.type !== "move") return false;
    const { direction } = command;
    if (!trackRef.current?.contains(document.activeElement)) {
      // From the top of the page, down leads back to the selected game and not to the nearest
      return direction === "down" && focusBig(cardAt(index));
    }
    if (direction === "left") focusBig(cardAt(index - 1));
    else if (direction === "right") focusBig(cardAt(index + 1));
    else if (direction === "down") goToRow(rowAt + 1);
    else if (rowAt > 0) goToRow(rowAt - 1);
    else focusBig(document.querySelector<HTMLElement>("[data-big-tab][aria-current]"));
    return true;
  });

  // The pictures of the neighbours, nearest first, then what waits in the rows above and below:
  // going along finds them ready
  useEffect(() => {
    if (!row) return;
    const near: (DetectedGame | undefined)[] = [];
    for (let step = 1; step <= ART_AHEAD; step += 1) near.push(row.games[index + step], row.games[index - step]);
    for (const other of [rows[rowAt + 1], rows[rowAt - 1]]) if (other) near.push(other.games[placeInRow(other, place)]);
    const timer = window.setTimeout(() => wantArt(near.flatMap((game) => game?.id ?? [])), 600);
    return () => window.clearTimeout(timer);
  }, [rows, row, rowAt, index, place, wantArt]);

  // The row slides so that the selected game is always whole, with one before it in sight
  useLayoutEffect(() => {
    const box = rowRef.current;
    const track = trackRef.current;
    if (!box || !track) return;
    const slide = () => {
      const card = track.children[index] as HTMLElement | undefined;
      const before = (track.children[index - 1] as HTMLElement | undefined) ?? card;
      const most = Math.max(0, track.scrollWidth - box.clientWidth);
      track.style.transform = `translateX(${-Math.min(most, before?.offsetLeft ?? 0)}px)`;
    };
    slide();
    const observer = new ResizeObserver(slide);
    observer.observe(box);
    observer.observe(track);
    return () => observer.disconnect();
  }, [index, row]);

  // Where the row on screen comes from: under the one before, or over it
  const lastRowAt = useRef(rowAt);
  const from = useRef<"below" | "above" | undefined>(undefined);
  if (lastRowAt.current !== rowAt) {
    from.current = rowAt > lastRowAt.current ? "below" : "above";
    lastRowAt.current = rowAt;
  }

  if (!row) {
    return (
      <section className="big-home">
        <p className="big-empty">{t("big.empty")}</p>
      </section>
    );
  }
  const card = (at: number) => ({
    type: "button" as const,
    className: "big-card",
    "data-big-first": at === index ? "" : undefined,
    "data-selected": at === index ? "" : undefined,
    onFocus: () => {
      if (at !== index) select(at);
    },
  });
  return (
    <section className="big-home">
      <BigHero game={behind} />
      <div className="big-stage" key={selected?.id ?? "all"}>
        {selected ? (
          <>
            <BigTitle game={selected} />
            <BigFacts game={selected} />
          </>
        ) : (
          <>
            <h1 className="big-title">{t("collection.all")}</h1>
            <p className="big-facts">{plural("games", total)}</p>
          </>
        )}
      </div>
      <div className="big-shelf" key={row.id} data-from={from.current}>
        <h2>
          {rowAt > 0 && (
            // For the mouse: the controller has its own way up
            <button
              type="button"
              tabIndex={-1}
              aria-label={t(ROW_LABELS[rows[rowAt - 1].id])}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => goToRow(rowAt - 1)}
            >
              <ChevronUp aria-hidden="true" />
            </button>
          )}
          {t(ROW_LABELS[row.id])}
        </h2>
        <div ref={rowRef} className="big-row">
          <div ref={trackRef} className="big-track">
            {row.games.map((game, at) => (
              <button
                key={game.id}
                {...card(at)}
                aria-label={game.title}
                onMouseDown={() => {
                  pressedSelected.current = at === index;
                }}
                onClick={(event) => {
                  // With the mouse the first click selects and the second one starts
                  if (event.detail === 0 || pressedSelected.current) play(game);
                }}
              >
                <BigCover game={game} />
              </button>
            ))}
            <button {...card(row.games.length)} aria-label={t("collection.all")} onClick={onOpenLibrary}>
              <span className="big-cover big-all">
                <LayoutGrid aria-hidden="true" />
                <span>{t("collection.all")}</span>
              </span>
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
