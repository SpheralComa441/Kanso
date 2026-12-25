import { Fragment, useEffect, useRef, useState, type ReactNode } from "react";
import { CircleCheck, CircleDashed, Download, Heart, ListCheck, ListPlus, Lock, Rocket, Trophy } from "lucide-react";
import { useI18n } from "../../i18n";
import { getGameAchievements } from "../../lib/backend";
import { achievementHighlights } from "../../lib/bigPicture";
import { GAME_STATUSES } from "../../lib/library";
import { canInstall, platformLabel, sourceOf } from "../../lib/platforms";
import type { Achievement, DetectedGame, GameStatus, PluginInfo } from "../../types/game";
import { panelTitle, usePluginPanels, type PluginPanelData } from "../GameExtras";
import { STATUS_LABEL_KEYS, StatusIcon } from "../StatusIcon";
import { roundPlaytime, useBigPicture } from "./bigContext";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigBlocks, BigPanel, haveButtons, sofaSections } from "./BigPanels";
import { BigFacts, BigFooter, BigHero, BigNext, BigScroll, BigTitle, PlayButton } from "./BigParts";
import { findSpatialNext } from "../../lib/spatialFocus";

const NO_STATUS = "none";
const STANDARD_LAUNCH = "";
/** Genres and tags on the sheet: one line of them. */
const NAMES_MOST = 6;
/** Unlocked achievements shown before anyone asks for the whole list. */
const ACHIEVEMENTS_FIRST = 6;

/** `highlight`: what is special about it, told over it; then its share says why. */
function AchievementRow({ achievement, highlight }: { achievement: Achievement; highlight?: string }) {
  const { t, relativePast, number } = useI18n();
  const [iconFailed, setIconFailed] = useState(false);
  const { unlocked, unlockedAt, globalPercent } = achievement;
  return (
    // Each row takes the focus: it is how the list is read with a controller
    <li
      tabIndex={0}
      className="big-achievement"
      data-locked={unlocked || highlight ? undefined : ""}
      data-highlight={highlight ? "" : undefined}
    >
      <span className="big-achievement-icon">
        {achievement.iconUrl && !iconFailed ? (
          <img src={achievement.iconUrl} alt="" loading="lazy" draggable={false} onError={() => setIconFailed(true)} />
        ) : unlocked ? (
          <CircleCheck aria-hidden="true" />
        ) : (
          <Lock aria-hidden="true" />
        )}
      </span>
      <span className="big-achievement-text">
        {highlight && <em>{highlight}</em>}
        <strong>{achievement.name}</strong>
        {achievement.description && <span>{achievement.description}</span>}
      </span>
      <small>
        {unlocked && unlockedAt && !highlight
          ? t("achievements.unlocked", { when: relativePast(unlockedAt) })
          : globalPercent !== null
            ? t("achievements.global", { percent: number(globalPercent, 1) })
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
  const { easiest, rarest } = achievementHighlights(items);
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
      {(easiest || rarest) && (
        <ul className="big-highlights">
          {easiest && <AchievementRow achievement={easiest} highlight={t("big.easiest")} />}
          {rarest && <AchievementRow achievement={rarest} highlight={t("big.rarest")} />}
        </ul>
      )}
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

/** The figures of a game: Kanso's own, then the one each plugin has for it. */
function Figures({ game, panels }: { game: DetectedGame; panels: PluginPanelData[] }) {
  const { t, duration, relativePast, number } = useI18n();
  const minutes = game.playtimeMinutes ?? 0;
  const figures: { id: string; label: string; value: string }[] = [];
  if (minutes > 0) figures.push({ id: "playtime", label: t("detail.playtime"), value: duration(roundPlaytime(minutes)) });
  if (game.lastPlayedAt) {
    figures.push({ id: "last", label: t("detail.lastPlayed"), value: relativePast(game.lastPlayedAt) });
  }
  if ((game.achievementsTotal ?? 0) > 0) {
    figures.push({
      id: "achievements",
      label: t("achievements.title"),
      value: `${number(game.achievementsUnlocked ?? 0)}/${number(game.achievementsTotal ?? 0)}`,
    });
  }
  for (const { plugin, state } of panels) {
    const badge = state.phase === "done" ? state.answer.data?.badge : null;
    if (badge) figures.push({ id: `plugin:${plugin.id}`, label: badge.label ?? plugin.name, value: badge.text });
  }
  if (figures.length === 0) return null;
  return (
    <dl className="big-figures">
      {figures.map(({ id, label, value }) => (
        <div key={id}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

/** What the plugins say of the game beyond a figure, and which of them did not answer. */
function PluginPanels({ panels }: { panels: PluginPanelData[] }) {
  const { t, shortDate } = useI18n();
  const silent: PluginPanelData[] = [];
  const cards = panels.flatMap((panel) => {
    if (panel.state.phase !== "done") return [];
    const { answer } = panel.state;
    const sections = sofaSections(answer.data?.sections ?? []);
    if (sections.length === 0) {
      if (answer.error && !answer.data) silent.push(panel);
      return [];
    }
    const title = panelTitle(panel);
    return (
      <BigPanel
        key={panel.plugin.id}
        title={title}
        note={answer.error ? t("plugins.stale", { date: shortDate(answer.fetchedAt) }) : undefined}
        hasButtons={sections.some((section) => haveButtons(section.blocks))}
      >
        {sections.map((section, index) => (
          <Fragment key={index}>
            {section.title && section.title !== title && <h4>{section.title}</h4>}
            <BigBlocks blocks={section.blocks} />
          </Fragment>
        ))}
      </BigPanel>
    );
  });
  return (
    <>
      {cards.length > 0 && <div className="big-section big-panels">{cards}</div>}
      {silent.length > 0 && (
        <div className="big-section big-silent">
          <p className="big-note">{t("news.failedSources", { sources: silent.map(({ plugin }) => plugin.name).join(", ") })}</p>
          <button type="button" className="big-button" onClick={() => silent.forEach((panel) => panel.refresh())}>
            {t("plugins.retry")}
          </button>
        </div>
      )}
    </>
  );
}

/** A button with a picture alone: its name comes up over it while it has the focus. */
function IconButton({ label, pressed, onClick, children }: {
  label: string;
  pressed?: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button type="button" className="big-button big-icon" aria-label={label} aria-pressed={pressed} onClick={onClick}>
      {children}
      <span className="big-tip" aria-hidden="true">
        {label}
      </span>
    </button>
  );
}

/** Everything Big Picture tells about a game, and what can be done with it. */
export function BigGameSheet({ game, plugins, onClose }: {
  game: DetectedGame;
  /** The plugins that have something to say of a game. */
  plugins: PluginInfo[];
  onClose: () => void;
}) {
  const { t } = useI18n();
  const { install, toggleFavorite, setStatus, selectLaunchProfile, isUpNext, toggleUpNext, pick, still } = useBigPicture();
  const panels = usePluginPanels(game, plugins);
  const stageRef = useRef<HTMLElement>(null);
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
      // Back at the buttons, the first screen is whole again: its end, where it is a tall one
      if (next.closest(".big-actions")) {
        const top = Math.max(0, (stageRef.current?.offsetHeight ?? 0) - scroller.clientHeight);
        scroller.scrollTo({ top, behavior });
      }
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

  /** What comes first under the first screen, if anything. */
  const told = panels.find((panel) => panel.state.phase === "done" && sofaSections(panel.state.answer.data?.sections ?? []).length > 0);
  const more = (game.achievementsTotal ?? 0) > 0 ? t("achievements.title") : told ? panelTitle(told) : null;
  const names = [...game.genres, ...game.tags.filter((tag) => !game.genres.includes(tag))].slice(0, NAMES_MOST);

  return (
    <BigLayer layer={LAYER.sheet} label={game.title} className="big-sheet">
      <BigScroll className="big-sheet-body">
        <BigHero game={game} />
        <header ref={stageRef} className="big-stage">
          <BigTitle game={game} />
          <BigFacts game={game} brief />
          <div className="big-lead">
            {game.shortDescription && <p className="big-about">{game.shortDescription}</p>}
            {names.length > 0 && (
              <p className="big-genres">
                {names.map((name) => (
                  <span key={name}>{name}</span>
                ))}
              </p>
            )}
          </div>
          <div className="big-band">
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
              {profiles.length > 0 && (
                <button type="button" className="big-button" onClick={pickProfile}>
                  <Rocket aria-hidden="true" />
                  <span>{profile?.name ?? t("big.standardLaunch")}</span>
                </button>
              )}
              <IconButton
                label={t(game.isFavorite ? "detail.inFavorites" : "detail.favorite")}
                pressed={game.isFavorite}
                onClick={() => toggleFavorite(game)}
              >
                <Heart aria-hidden="true" className={game.isFavorite ? "fill-current" : ""} />
              </IconButton>
              <IconButton
                label={game.status ? t(STATUS_LABEL_KEYS[game.status]) : t("big.setStatus")}
                onClick={pickStatus}
              >
                {game.status ? <StatusIcon status={game.status} className="" /> : <CircleDashed aria-hidden="true" />}
              </IconButton>
              <IconButton
                label={t(isUpNext(game) ? "big.inNext" : "big.addNext")}
                pressed={isUpNext(game)}
                onClick={() => toggleUpNext(game)}
              >
                {isUpNext(game) ? <ListCheck aria-hidden="true" /> : <ListPlus aria-hidden="true" />}
              </IconButton>
            </div>
            <Figures game={game} panels={panels} />
          </div>
          {!game.isInstalled && (
            <p className="big-note">
              {canInstall(game) ? t("detail.installVia", { client }) : t("detail.installManually", { client })}
            </p>
          )}
          {more && <BigNext label={more} />}
        </header>
        <Achievements game={game} />
        <PluginPanels panels={panels} />
      </BigScroll>
      <BigFooter
        hints={[
          { name: "confirm", label: t("big.hintSelect") },
          { name: "back", label: t("big.hintBack") },
        ]}
      />
    </BigLayer>
  );
}
