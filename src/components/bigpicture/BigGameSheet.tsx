import { useEffect, useState } from "react";
import { CircleCheck, Download, Heart, Lock, Rocket, Trophy } from "lucide-react";
import { useI18n } from "../../i18n";
import { getGameAchievements } from "../../lib/backend";
import { GAME_STATUSES } from "../../lib/library";
import { canInstall, platformLabel, sourceOf } from "../../lib/platforms";
import type { Achievement, DetectedGame, GameStatus } from "../../types/game";
import { STATUS_LABEL_KEYS, StatusIcon } from "../StatusIcon";
import { useBigPicture } from "./bigContext";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigFacts, BigFooter, BigHero, BigTitle, PlayButton } from "./BigParts";
import { findSpatialNext } from "../../lib/spatialFocus";

const NO_STATUS = "none";
const STANDARD_LAUNCH = "";
/** Unlocked achievements shown before anyone asks for the whole list. */
const ACHIEVEMENTS_FIRST = 6;

function AchievementRow({ achievement }: { achievement: Achievement }) {
  const { t, relativePast, number } = useI18n();
  const [iconFailed, setIconFailed] = useState(false);
  return (
    // Each row takes the focus: it is how the list is read with a controller
    <li tabIndex={0} className="big-achievement" data-locked={achievement.unlocked ? undefined : ""}>
      <span className="big-achievement-icon">
        {achievement.iconUrl && !iconFailed ? (
          <img src={achievement.iconUrl} alt="" loading="lazy" draggable={false} onError={() => setIconFailed(true)} />
        ) : achievement.unlocked ? (
          <CircleCheck aria-hidden="true" />
        ) : (
          <Lock aria-hidden="true" />
        )}
      </span>
      <span className="big-achievement-text">
        <strong>{achievement.name}</strong>
        {achievement.description && <span>{achievement.description}</span>}
      </span>
      <small>
        {achievement.unlocked && achievement.unlockedAt
          ? t("achievements.unlocked", { when: relativePast(achievement.unlockedAt) })
          : achievement.globalPercent !== null
            ? t("achievements.global", { percent: number(achievement.globalPercent, 1) })
            : ""}
      </small>
    </li>
  );
}

function Achievements({ game }: { game: DetectedGame }) {
  const { t, number } = useI18n();
  const [items, setItems] = useState<Achievement[]>([]);
  const [showAll, setShowAll] = useState(false);
  const total = game.achievementsTotal ?? 0;
  const unlocked = Math.min(game.achievementsUnlocked ?? 0, total);
  useEffect(() => {
    let gone = false;
    setItems([]);
    if (total > 0) {
      getGameAchievements(game)
        .then((found) => !gone && setItems(found?.items ?? []))
        .catch(() => {});
    }
    return () => {
      gone = true;
    };
    // The list belongs to the game, not to each update of its counts
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game.id, total > 0]);
  if (total === 0) return null;

  const latest = items
    .filter((one) => one.unlocked)
    .sort((a, b) => (b.unlockedAt ?? 0) - (a.unlockedAt ?? 0))
    .slice(0, ACHIEVEMENTS_FIRST);
  const shown = showAll ? items : latest;
  return (
    <section className="big-section">
      <h2>
        <Trophy aria-hidden="true" />
        {t("achievements.title")}
        <small>
          {t("achievements.count", { unlocked: number(unlocked), total: number(total) })} ·{" "}
          {Math.round((unlocked / total) * 100)}%
        </small>
      </h2>
      <div className="big-meter">
        <div style={{ width: `${(unlocked / total) * 100}%` }} />
      </div>
      <ul className="big-achievements">
        {shown.map((one) => (
          <AchievementRow key={one.id} achievement={one} />
        ))}
      </ul>
      {items.length > latest.length && (
        <button type="button" className="big-button" onClick={() => setShowAll(!showAll)}>
          {showAll ? t("achievements.showLatest") : t("achievements.showAll", { total: number(items.length) })}
        </button>
      )}
    </section>
  );
}

/** Everything Big Picture tells about a game, and what can be done with it. */
export function BigGameSheet({ game, onClose }: { game: DetectedGame; onClose: () => void }) {
  const { t } = useI18n();
  const { install, toggleFavorite, setStatus, selectLaunchProfile, pick, still } = useBigPicture();
  const client = platformLabel(sourceOf(game), t);
  const profiles = game.isInstalled ? (game.launchProfiles ?? []) : [];
  const profile = profiles.find((one) => one.id === game.activeLaunchProfile) ?? null;

  useBigCommands(LAYER.sheet, (command) => {
    if (command.type === "back") {
      onClose();
      return true;
    }
    if (command.type !== "move" || command.direction === "left" || command.direction === "right") return false;
    // Text with nothing to press is reached by scrolling
    const scope = document.querySelector<HTMLElement>(".big-sheet");
    const scroller = scope?.querySelector<HTMLElement>(".scroll-area");
    const active = document.activeElement as HTMLElement | null;
    if (!scope || !scroller || !active || !scope.contains(active)) return false;
    const next = findSpatialNext(scope, active, command.direction);
    const behavior = still ? "instant" : "smooth";
    if (next) {
      focusBig(next);
      if (next.closest(".big-actions")) scroller.scrollTo({ top: 0, behavior });
    } else {
      scroller.scrollBy({ top: (command.direction === "down" ? 0.4 : -0.4) * scroller.clientHeight, behavior });
    }
    return true;
  });

  const pickStatus = () =>
    pick({
      title: t("detail.status"),
      options: [
        { id: NO_STATUS, label: t("big.noStatus"), chosen: game.status === null },
        ...GAME_STATUSES.map((status) => ({
          id: status,
          label: t(STATUS_LABEL_KEYS[status]),
          chosen: game.status === status,
        })),
      ],
      onPick: (id) => setStatus(game, id === NO_STATUS ? null : (id as GameStatus)),
    });
  const pickProfile = () =>
    pick({
      title: t("edit.launchProfiles"),
      options: [
        { id: STANDARD_LAUNCH, label: t("big.standardLaunch"), chosen: profile === null },
        ...profiles.map((one) => ({ id: one.id, label: one.name, chosen: profile?.id === one.id })),
      ],
      onPick: (id) => selectLaunchProfile(game, id === STANDARD_LAUNCH ? null : id),
    });

  return (
    <BigLayer layer={LAYER.sheet} label={game.title} className="big-sheet">
      <div className="big-sheet-body scroll-area">
        <BigHero game={game} />
        <header className="big-stage">
          <BigTitle game={game} />
          <BigFacts game={game} />
          <div className="big-actions">
            {game.isInstalled ? (
              <PlayButton game={game} first />
            ) : (
              canInstall(game) && (
                <button type="button" className="big-button" data-primary="" data-big-first="" onClick={() => install(game)}>
                  <Download aria-hidden="true" />
                  <span>{t("common.install")}</span>
                </button>
              )
            )}
            <button type="button" className="big-button" aria-pressed={game.isFavorite} onClick={() => toggleFavorite(game)}>
              <Heart aria-hidden="true" className={game.isFavorite ? "fill-current" : ""} />
              <span>{t(game.isFavorite ? "detail.inFavorites" : "detail.favorite")}</span>
            </button>
            <button type="button" className="big-button" onClick={pickStatus}>
              {game.status && <StatusIcon status={game.status} className="" />}
              <span>{game.status ? t(STATUS_LABEL_KEYS[game.status]) : t("big.setStatus")}</span>
            </button>
            {profiles.length > 0 && (
              <button type="button" className="big-button" onClick={pickProfile}>
                <Rocket aria-hidden="true" />
                <span>{profile?.name ?? t("big.standardLaunch")}</span>
              </button>
            )}
          </div>
          {!game.isInstalled && (
            <p className="big-note">
              {canInstall(game) ? t("detail.installVia", { client }) : t("detail.installManually", { client })}
            </p>
          )}
        </header>
        {(game.shortDescription || game.genres.length > 0) && (
          <section className="big-section">
            {game.shortDescription && <p className="big-about">{game.shortDescription}</p>}
            <p className="big-genres">
              {[...game.genres, ...game.tags.filter((tag) => !game.genres.includes(tag)).slice(0, 6)].map((name) => (
                <span key={name}>{name}</span>
              ))}
            </p>
          </section>
        )}
        <Achievements game={game} />
      </div>
      <BigFooter
        hints={[
          { name: "confirm", label: t("big.hintSelect") },
          { name: "back", label: t("big.hintBack") },
        ]}
      />
    </BigLayer>
  );
}
