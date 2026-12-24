import { useEffect, useState } from "react";
import { useI18n } from "../../i18n";
import { clockPlace } from "../../lib/bigPicture";
import type { DetectedGame } from "../../types/game";
import { coverOf, useBigPicture } from "./bigContext";
import { BigLayer, LAYER } from "./bigInput";
import { BigHero, useClock } from "./BigParts";

/** How long a picture stays. */
const SLIDE_MS = 20_000;

/** The pictures of the games played last, and the time: what is on screen while nobody is there. */
export function BigScreensaver({ games }: { games: DetectedGame[] }) {
  const { t } = useI18n();
  const { artOf, wantArt } = useBigPicture();
  const clock = useClock();
  const [slide, setSlide] = useState(0);

  useEffect(() => {
    const timer = window.setInterval(() => setSlide((before) => before + 1), SLIDE_MS);
    return () => window.clearInterval(timer);
  }, []);
  useEffect(() => wantArt(games.map((game) => game.id)), [games, wantArt]);

  // The games with a wide picture of their own, or the others while there are none
  const wide = games.filter((game) => artOf(game.id)?.hero);
  const shown = wide.length > 0 ? wide : games.filter((game) => coverOf(game));
  const game = shown.length > 0 ? shown[slide % shown.length] : null;
  const { left, top } = clockPlace(slide);
  return (
    <BigLayer layer={LAYER.screensaver} label={t("big.screensaver")} className="big-saver">
      <BigHero game={game} />
      <div key={slide} className="big-saver-clock" style={{ left: `${left}%`, top: `${top}%` }}>
        <time>{clock}</time>
        {game && <span>{game.title}</span>}
      </div>
    </BigLayer>
  );
}
