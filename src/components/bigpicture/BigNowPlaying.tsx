import { useEffect, useRef, useState } from "react";
import { LoaderCircle, Undo2, X } from "lucide-react";
import { useI18n } from "../../i18n";
import { closeGame, returnToGame } from "../../lib/backend";
import type { DetectedGame } from "../../types/game";
import { BigFooter, BigHero, BigTitle } from "./BigParts";
import { useBigPicture } from "./bigContext";
import { BigLayer, LAYER, useBigCommands } from "./bigInput";

/** The game that is open: going back to it, closing it, or staying in Kanso with it behind. */
export function BigNowPlaying({ game, onClosed, onError, onClose }: {
  game: DetectedGame;
  /** The game has closed. */
  onClosed: (gameId: string) => void;
  onError: (message: string) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const { confirm } = useBigPicture();
  const [isBusy, setIsBusy] = useState(false);
  /** It was asked to close, and it is still there. */
  const [isStubborn, setIsStubborn] = useState(false);
  const isHere = useRef(true);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);

  useBigCommands(LAYER.dialog, (command) => {
    if (command.type === "back") onClose();
    // The rest of the page is behind the game: here one moves, and chooses
    return command.type !== "move" && command.type !== "confirm";
  });

  const goBack = () => {
    returnToGame(game.id).catch(() => isHere.current && onError(t("big.returnError")));
  };
  const close = (byForce: boolean) => {
    setIsBusy(true);
    closeGame(game.id, byForce)
      .then((hasClosed) => {
        if (hasClosed) onClosed(game.id);
        else setIsStubborn(true);
      })
      .catch(() => {
        setIsStubborn(true);
        onError(t("big.closeError", { title: game.title }));
      })
      .finally(() => setIsBusy(false));
  };
  const askToClose = () => {
    if (isBusy) return;
    confirm({
      title: t("big.closeGameAsk", { title: game.title }),
      text: t("big.closeGameNote"),
      confirmLabel: t("big.closeGame"),
      onConfirm: () => close(false),
    });
  };
  const askToForce = () => {
    if (isBusy) return;
    confirm({
      title: t("big.forceCloseAsk", { title: game.title }),
      text: t("big.forceCloseNote"),
      confirmLabel: t("big.forceClose"),
      onConfirm: () => close(true),
    });
  };

  return (
    <BigLayer layer={LAYER.dialog} label={`${t("big.nowPlaying")}: ${game.title}`} className="big-sheet big-now">
      <BigHero game={game} />
      <div className="big-stage">
        <BigTitle game={game} />
        <p className="big-now-label">{t("big.nowPlaying")}</p>
        <p className="big-now-note" role="status">
          {isBusy ? (
            <>
              <LoaderCircle aria-hidden="true" />
              {t("big.closing")}
            </>
          ) : (
            isStubborn && t("big.stillOpen")
          )}
        </p>
        <div className="big-actions">
          <button type="button" className="big-button" data-primary="" data-big-first="" onClick={goBack}>
            <Undo2 aria-hidden="true" />
            <span>{t("big.returnToGame")}</span>
          </button>
          <button type="button" className="big-button" aria-disabled={isBusy} onClick={askToClose}>
            <X aria-hidden="true" />
            <span>{t("big.closeGame")}</span>
          </button>
          {isStubborn && (
            <button type="button" className="big-button" aria-disabled={isBusy} onClick={askToForce}>
              <span>{t("big.forceClose")}</span>
            </button>
          )}
        </div>
      </div>
      <BigFooter
        hints={[
          { name: "confirm", label: t("big.hintSelect") },
          { name: "back", label: t("big.stayInKanso") },
        ]}
      />
    </BigLayer>
  );
}
