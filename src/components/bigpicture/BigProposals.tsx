import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { useI18n } from "../../i18n";
import { runPluginCommand } from "../../lib/backend";
import { platformLabel, sourceOf } from "../../lib/platforms";
import type { DetectedGame, PluginView } from "../../types/game";
import type { PluginCommandEntry } from "../Header";
import { resolvePicks, usePickReveal } from "../PluginPicks";
import { useBigPicture } from "./bigContext";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigBlocks, sofaSections } from "./BigPanels";
import { BigCover, BigFooter, BigHero, type Hint } from "./BigParts";

/**
 * What a command of a plugin answers, on the whole screen: "What should I play tonight?" and its
 * cards, face down until each is turned. Behind them is the picture of the game one is on.
 */
export function BigProposals({ command, games, onClose }: {
  command: PluginCommandEntry;
  games: DetectedGame[];
  onClose: () => void;
}) {
  const { t } = useI18n();
  const { play, openSheet, artOf, wantArt } = useBigPicture();
  const [view, setView] = useState<PluginView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isAsking, setIsAsking] = useState(true);
  const [at, setAt] = useState(0);
  const listRef = useRef<HTMLUListElement>(null);
  const picks = useMemo(() => resolvePicks(view, games), [view, games]);
  const { deal, revealed, reveal } = usePickReveal(view);
  const isMystery = view?.gamesStyle === "mystery";
  const isTurned = (index: number) => picks[index] !== undefined && (!isMystery || revealed.has(picks[index].game.id));

  /** Only the answer to the latest request counts. */
  const ticket = useRef(0);
  const ask = useCallback(() => {
    const mine = (ticket.current += 1);
    setIsAsking(true);
    runPluginCommand(command.pluginId, command.commandId)
      .then((answer) => {
        if (ticket.current !== mine) return;
        setView(answer);
        setError(null);
      })
      .catch((err) => {
        if (ticket.current === mine) setError(typeof err === "string" ? err : t("plugins.actionError"));
      })
      .finally(() => {
        if (ticket.current === mine) setIsAsking(false);
      });
  }, [command.pluginId, command.commandId, t]);
  useEffect(() => {
    ask();
    return () => {
      ticket.current += 1;
    };
  }, [ask]);

  // Their pictures are ready before the cards are turned
  useEffect(() => wantArt(picks.map(({ game }) => game.id)), [picks, wantArt]);

  // New cards on the table: the first one, whatever the last deal was left on
  const hasPicks = picks.length > 0;
  useLayoutEffect(() => {
    if (!hasPicks) return;
    setAt(0);
    focusBig(listRef.current?.querySelector<HTMLElement>("button"));
  }, [deal, hasPicks]);

  const current = picks[at];
  const isOpen = isTurned(at);
  useBigCommands(LAYER.proposals, (given) => {
    if (given.type === "back") onClose();
    else if (given.type === "search") ask();
    else if (given.type === "details") {
      if (current && isOpen) openSheet(current.game);
      else reveal(picks.map(({ game }) => game.id));
    } else return given.type !== "move" && given.type !== "confirm";
    return true;
  });
  const act = (index: number) => {
    const { game } = picks[index];
    if (!isTurned(index)) {
      reveal([game.id]);
      return;
    }
    // Its sheet, where there is nothing to start, is over the cards and leads back to them
    if (game.isInstalled) onClose();
    play(game);
  };

  const hints: Hint[] = [
    ...(current
      ? isOpen
        ? ([
            { name: "confirm", label: t(current.game.isInstalled ? "big.play" : "big.details") },
            ...(current.game.isInstalled ? [{ name: "details", label: t("big.details") } as const] : []),
          ] as const)
        : ([
            { name: "confirm", label: t("big.turnCard") },
            { name: "details", label: t("plugins.revealAll") },
          ] as const)
      : []),
    { name: "search", label: t(error ? "plugins.retry" : "plugins.again") },
    { name: "back", label: t("big.hintBack") },
  ];
  const sections = sofaSections(view?.sections ?? []);
  const isEmpty = !hasPicks && sections.length === 0;

  return (
    <BigLayer layer={LAYER.proposals} label={view?.title ?? command.title} className="big-proposals">
      {/* A game without its picture has nothing to put there but its cover, which is on the table */}
      <BigHero game={current && isOpen && artOf(current.game.id)?.hero ? current.game : null} />
      <h1>{view?.title ?? command.title}</h1>
      <div className="big-table scroll-area" data-asking={isAsking && view ? "" : undefined}>
        {(isEmpty || error) && (
          <p className="big-empty">
            {isAsking && <LoaderCircle aria-hidden="true" className="big-spinner" />}
            {isAsking ? t("plugins.working") : (error ?? t("plugins.noResult"))}
          </p>
        )}
        {sections.map((section, index) => (
          <section key={index} className="big-words" tabIndex={hasPicks ? undefined : 0}>
            {section.title && <h2>{section.title}</h2>}
            <BigBlocks blocks={section.blocks} />
          </section>
        ))}
        {hasPicks && (
          <ul ref={listRef} key={deal} className="big-hand">
            {picks.map(({ game, note, hint }, index) => {
              const isUp = isTurned(index);
              return (
                <li key={game.id}>
                  <button
                    type="button"
                    className="big-turning"
                    data-covered={isUp ? undefined : ""}
                    aria-label={isUp ? game.title : [t("plugins.reveal", { n: index + 1 }), hint].filter(Boolean).join(": ")}
                    onFocus={(event) => {
                      setAt(index);
                      const card = event.currentTarget.parentElement;
                      // With its name, and as much as fits of what the plugin wrote above
                      requestAnimationFrame(() => card?.scrollIntoView({ block: "end", inline: "nearest" }));
                    }}
                    onClick={() => act(index)}
                  >
                    <span className="big-faces">
                      <BigCover game={game} />
                      {isMystery && (
                        <span className="big-cover big-back">
                          <span>?</span>
                        </span>
                      )}
                    </span>
                  </button>
                  <p aria-live="polite">
                    <strong>{isUp ? game.title : hint}</strong>
                    <span>{isUp && (note ?? platformLabel(sourceOf(game), t))}</span>
                  </p>
                </li>
              );
            })}
          </ul>
        )}
      </div>
      <BigFooter hints={hints} />
    </BigLayer>
  );
}
