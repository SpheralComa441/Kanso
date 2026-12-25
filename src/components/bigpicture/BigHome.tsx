import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { ChevronUp, Heart, LayoutGrid, Sparkles, Store } from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import { openStorePage } from "../../lib/backend";
import { placeInRow, rowOfPlace, type HomePlace, type HomeRow, type HomeRowId } from "../../lib/bigPicture";
import { withDealHidden, withLikeToggled } from "../../lib/deals";
import { useDeals, type DealsOptions } from "../../lib/useDeals";
import type { Deal, DetectedGame, StoreConfig } from "../../types/game";
import type { PluginCommandEntry } from "../Header";
import { useBigPicture } from "./bigContext";
import { BigDeal, DealDiscount, DealFacts, DealPicture, itemOf } from "./BigDeal";
import { focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigCover, BigFacts, BigHero, BigTitle } from "./BigParts";

export const ROW_LABELS: Record<HomeRowId, MessageKey> = {
  recent: "collection.recent",
  upNext: "home.upNext",
  favorites: "collection.favorites",
  mostPlayed: "home.mostPlayed",
  library: "big.library",
  deals: "big.dealsForYou",
};

/** How many games on each side of the selected one get their pictures ahead of time. */
const ART_AHEAD = 4;

/** What a row ends with, by id: the ways to other places, after its games or its deals. */
export function waysOf(row: HomeRow, commands: readonly PluginCommandEntry[]): string[] {
  return row.id === "deals" ? ["store"] : ["all", ...commands.map((one) => `${one.pluginId}:${one.commandId}`)];
}

/**
 * Reads the first pages of the stores for the last row of Home. It draws nothing, and is there
 * whatever the page: the row is found as it was left.
 */
export function BigHomeDeals({ onDeals, ...options }: Omit<DealsOptions, "firstPagesOnly" | "firstTab"> & {
  onDeals: (deals: Deal[]) => void;
}) {
  const { picks } = useDeals({ ...options, firstPagesOnly: true });
  useEffect(() => onDeals([...picks.alike, ...picks.different]), [picks, onDeals]);
  return null;
}

interface BigHomeProps {
  rows: HomeRow[];
  place: HomePlace;
  onPlace: (place: HomePlace) => void;
  /** How many games there are in all, and the way to them. */
  total: number;
  onOpenLibrary: () => void;
  /** What the plugins can be asked: "What should I play tonight?" */
  commands: PluginCommandEntry[];
  onCommand: (command: PluginCommandEntry) => void;
  ownedSteamAppIds: ReadonlySet<string>;
  onChangeStore: (next: StoreConfig) => void;
  /** To the deals the Store has for the user. */
  onOpenStore: () => void;
  onError: (message: string) => void;
}

interface Tile {
  id: string;
  label: string;
  content: ReactNode;
  open: () => void;
  game?: DetectedGame;
  deal?: Deal;
}

/**
 * One game fills the screen; the others wait in a row at the bottom. The other rows are above
 * and below, one in sight at a time.
 */
export function BigHome(props: BigHomeProps) {
  const { rows, place, onPlace, total, onOpenLibrary, commands, onCommand, ownedSteamAppIds, onChangeStore } = props;
  const { t, plural } = useI18n();
  const { config, play, openSheet, wantArt, overlay } = useBigPicture();
  const [opened, setOpened] = useState<Deal | null>(null);
  const rowRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const pressedSelected = useRef(false);
  const rowAt = rowOfPlace(rows, place);
  const row = rows[rowAt] as HomeRow | undefined;
  const placeIn = (one: HomeRow) => placeInRow(one, place, waysOf(one, commands));
  const index = row ? placeIn(row) : 0;
  const likedIds = useMemo(() => new Set(config.store.liked.map((one) => one.id)), [config.store.liked]);
  const toggleLike = (deal: Deal) => onChangeStore(withLikeToggled(config.store, deal));

  /** A tile that leads elsewhere. */
  const way = (id: string, icon: ReactNode, label: string, open: () => void): Tile => ({
    id,
    label,
    open,
    content: (
      <span className="big-cover big-all">
        {icon}
        <span>{label}</span>
      </span>
    ),
  });
  const tiles: Tile[] = !row
    ? []
    : row.id === "deals"
      ? [
          ...row.deals.map((deal) => ({
            id: deal.id,
            label: deal.title,
            deal,
            open: () => setOpened(deal),
            content: (
              <DealPicture item={itemOf(deal)}>
                <DealDiscount deal={deal} />
                {likedIds.has(deal.id) && (
                  <span className="big-liked">
                    <Heart role="img" aria-label={t("store.liked")} className="favorite-on-cover" />
                  </span>
                )}
              </DealPicture>
            ),
          })),
          way("store", <Store aria-hidden="true" />, t("big.openStore"), props.onOpenStore),
        ]
      : [
          ...row.games.map((game) => ({
            id: game.id,
            label: game.title,
            game,
            open: () => play(game),
            content: <BigCover game={game} />,
          })),
          way("all", <LayoutGrid aria-hidden="true" />, t("collection.all"), onOpenLibrary),
          ...commands.map((command) =>
            way(`${command.pluginId}:${command.commandId}`, <Sparkles aria-hidden="true" />, command.title, () => onCommand(command))
          ),
        ];
  const selected = tiles[index] as Tile | undefined;
  /** What is behind: where a tile leads elsewhere, the picture of the last thing in the row. */
  const behind = selected?.game || selected?.deal ? selected : tiles.filter((tile) => tile.game ?? tile.deal).pop();
  const cardAt = (at: number) => trackRef.current?.children[at] as HTMLElement | undefined;

  const select = (at: number) => {
    if (row && tiles[at]) onPlace({ row: row.id, at: { ...place.at, [row.id]: { id: tiles[at].id, index: at } } });
  };
  /** Another row takes the place of this one, with the focus where it was in it. */
  const goToRow = (at: number) => {
    const next = rows[at] as HomeRow | undefined;
    if (!next) return;
    // Drawn at once: the focus never stays on nothing, and the step is heard
    flushSync(() => onPlace({ ...place, row: next.id }));
    focusBig(cardAt(placeIn(next)));
  };

  useBigCommands(LAYER.page, (command) => {
    if (!row) return false;
    if (command.type === "details") {
      if (selected?.game) openSheet(selected.game);
      else if (selected?.deal) toggleLike(selected.deal);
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

  // What had the focus left the row (a deal hidden, or one that ended): its place takes it
  useEffect(() => {
    if (document.activeElement === document.body && !document.querySelector("[role=dialog]")) focusBig(cardAt(index));
  }, [row, index]);

  // The pictures of the neighbours, nearest first, then what waits in the rows above and below:
  // going along finds them ready
  useEffect(() => {
    if (!row) return;
    const near: (DetectedGame | undefined)[] = [];
    for (let step = 1; step <= ART_AHEAD; step += 1) near.push(row.games[index + step], row.games[index - step]);
    for (const other of [rows[rowAt + 1], rows[rowAt - 1]]) {
      if (other) near.push(other.games[placeInRow(other, place, waysOf(other, commands))]);
    }
    const timer = window.setTimeout(() => wantArt(near.flatMap((game) => game?.id ?? [])), 600);
    return () => window.clearTimeout(timer);
  }, [rows, row, rowAt, index, place, commands, wantArt]);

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

  if (!row || !selected) {
    return (
      <section className="big-home">
        <p className="big-empty">{t("big.empty")}</p>
      </section>
    );
  }
  const { game, deal } = selected;
  return (
    <section className="big-home">
      <BigHero game={behind?.game ?? null} picture={behind?.deal?.imageUrl ?? null} />
      <div className="big-stage" key={selected.id}>
        {game ? (
          <>
            <BigTitle game={game} />
            <BigFacts game={game} />
          </>
        ) : deal ? (
          <>
            <h1 className="big-title">{deal.title}</h1>
            <DealFacts deal={deal} owned={deal.steamAppid !== null && ownedSteamAppIds.has(deal.steamAppid)} />
          </>
        ) : (
          <>
            <h1 className="big-title">{selected.label}</h1>
            {selected.id === "all" && <p className="big-facts">{plural("games", total)}</p>}
          </>
        )}
      </div>
      <div className="big-shelf" key={row.id} data-row={row.id} data-from={from.current}>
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
            {tiles.map((tile, at) => (
              <button
                key={tile.id}
                type="button"
                className="big-card"
                data-big-first={at === index ? "" : undefined}
                data-selected={at === index ? "" : undefined}
                aria-label={tile.label}
                onFocus={() => {
                  if (at !== index) select(at);
                }}
                onMouseDown={() => {
                  pressedSelected.current = at === index;
                }}
                onClick={(event) => {
                  // With the mouse the first click on a game selects it and the second one starts it
                  const isThing = tile.game !== undefined || tile.deal !== undefined;
                  if (!isThing || event.detail === 0 || pressedSelected.current) tile.open();
                }}
              >
                {tile.content}
              </button>
            ))}
          </div>
        </div>
      </div>
      {opened &&
        overlay &&
        createPortal(
          <BigDeal
            item={itemOf(opened)}
            owned={opened.steamAppid !== null && ownedSteamAppIds.has(opened.steamAppid)}
            liked={likedIds.has(opened.id)}
            onOpen={() => {
              setOpened(null);
              openStorePage(opened.url).catch((err) => props.onError(typeof err === "string" ? err : t("deals.openError")));
            }}
            onToggleLike={() => toggleLike(opened)}
            onHide={() => {
              setOpened(null);
              onChangeStore(withDealHidden(config.store, opened));
            }}
            onClose={() => setOpened(null)}
          />,
          overlay
        )}
    </section>
  );
}
