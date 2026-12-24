import { useEffect, useLayoutEffect, useRef } from "react";
import { Info } from "lucide-react";
import { useI18n, type MessageKey } from "../../i18n";
import type { HomeEntry, HomeGroup } from "../../lib/bigPicture";
import { useBigPicture } from "./bigContext";
import { focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigCover, BigFacts, BigHero, BigTitle, PlayButton } from "./BigParts";

const GROUP_LABELS: Record<HomeGroup, MessageKey> = {
  recent: "collection.recent",
  upNext: "home.upNext",
  favorites: "collection.favorites",
  library: "big.library",
};

/** How many games on each side of the selected one get their pictures ahead of time. */
const ART_AHEAD = 4;

interface BigHomeProps {
  entries: HomeEntry[];
  selectedId: string | null;
  onSelect: (gameId: string) => void;
}

/** One game fills the screen; the others wait in a row at the bottom. */
export function BigHome({ entries, selectedId, onSelect }: BigHomeProps) {
  const { t } = useI18n();
  const { play, openSheet, wantArt } = useBigPicture();
  const rowRef = useRef<HTMLDivElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const pressedSelected = useRef(false);
  const index = Math.max(
    0,
    entries.findIndex((entry) => entry.game.id === selectedId)
  );
  const selected = entries[index] ?? null;
  const cardAt = (at: number) => trackRef.current?.children[at] as HTMLElement | undefined;

  useBigCommands(LAYER.page, (command) => {
    if (!selected) return false;
    if (command.type === "details") {
      openSheet(selected.game);
      return true;
    }
    if (command.type !== "move") return false;
    const active = document.activeElement;
    const { direction } = command;
    if (trackRef.current?.contains(active)) {
      if (direction === "left") return focusBig(cardAt(index - 1)) || true;
      if (direction === "right") return focusBig(cardAt(index + 1)) || true;
      if (direction === "up") return focusBig(document.querySelector<HTMLElement>("[data-big-play]"));
      return true;
    }
    // From the buttons, down leads back to the selected game and not to the nearest cover
    return direction === "down" && active?.closest(".big-actions") ? focusBig(cardAt(index)) : false;
  });

  // The pictures of the neighbours, nearest first: going along the row finds them ready
  useEffect(() => {
    const near: string[] = [];
    for (let step = 1; step <= ART_AHEAD; step += 1) {
      for (const at of [index + step, index - step]) if (entries[at]) near.push(entries[at].game.id);
    }
    const timer = window.setTimeout(() => wantArt(near), 600);
    return () => window.clearTimeout(timer);
  }, [entries, index, wantArt]);

  // The row slides so that the selected game is always whole, with one before it in sight
  useLayoutEffect(() => {
    const row = rowRef.current;
    const track = trackRef.current;
    if (!row || !track) return;
    const place = () => {
      const card = track.children[index] as HTMLElement | undefined;
      const before = (track.children[index - 1] as HTMLElement | undefined) ?? card;
      const most = Math.max(0, track.scrollWidth - row.clientWidth);
      track.style.transform = `translateX(${-Math.min(most, before?.offsetLeft ?? 0)}px)`;
    };
    place();
    const observer = new ResizeObserver(place);
    observer.observe(row);
    observer.observe(track);
    return () => observer.disconnect();
  }, [index, entries]);

  return (
    <section className="big-home">
      <BigHero game={selected?.game ?? null} />
      {selected ? (
        <>
          <div className="big-stage" key={selected.game.id}>
            <BigTitle game={selected.game} />
            <BigFacts game={selected.game} />
            <div className="big-actions">
              {selected.game.isInstalled && <PlayButton game={selected.game} />}
              <button
                type="button"
                className="big-button"
                data-big-play={selected.game.isInstalled ? undefined : ""}
                onClick={() => openSheet(selected.game)}
              >
                <Info aria-hidden="true" />
                <span>{t("big.details")}</span>
              </button>
            </div>
          </div>
          <div className="big-shelf">
            <h2>{t(GROUP_LABELS[selected.group])}</h2>
            <div ref={rowRef} className="big-row">
              <div ref={trackRef} className="big-track">
                {entries.map(({ game }, at) => (
                  <button
                    key={game.id}
                    type="button"
                    className="big-card"
                    data-big-first={at === index ? "" : undefined}
                    data-selected={at === index ? "" : undefined}
                    aria-label={game.title}
                    onFocus={() => onSelect(game.id)}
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
              </div>
            </div>
          </div>
        </>
      ) : (
        <p className="big-empty">{t("big.empty")}</p>
      )}
    </section>
  );
}
