import { useEffect, useMemo, useRef, useState, type FocusEvent } from "react";
import { useI18n } from "../../i18n";
import { getPlaySessions } from "../../lib/backend";
import { platformLabel } from "../../lib/platforms";
import { filterSessionsByLibrary, niceCeiling, secondsWithin, summarizeLibrary, weeklyBuckets, type WeekBucket } from "../../lib/stats";
import type { DetectedGame, PlaySession } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { focusFirst } from "./bigInput";
import { BigPanel } from "./BigPanels";
import { BigCover, BigScroll } from "./BigParts";

const WEEKS = 12;
const DAY_MS = 24 * 60 * 60 * 1000;
/** How many of each ranking: as many as are read at a glance. */
const TOP = 6;

/** The hours of each week. A week takes the focus, and then says its own. */
function Weeks({ buckets }: { buckets: WeekBucket[] }) {
  const { t, shortDate, duration, number } = useI18n();
  const top = niceCeiling(Math.max(...buckets.map((bucket) => bucket.seconds / 3600)));
  return (
    <div className="big-weeks" role="group" aria-label={t("stats.activity")}>
      {[top, top / 2].map((hours) => (
        <span key={hours} aria-hidden="true" className="big-scale" style={{ bottom: `${(hours / top) * 100}%` }}>
          {t("time.hours", { count: number(hours, 1) })}
        </span>
      ))}
      {buckets.map((bucket, index) => {
        const share = (bucket.seconds / 3600 / top) * 100;
        const time = duration(Math.round(bucket.seconds / 60));
        return (
          <div
            key={bucket.start}
            role="img"
            tabIndex={0}
            className="big-week"
            data-big-first={index === buckets.length - 1 ? "" : undefined}
            aria-label={`${t("stats.weekOf", { date: shortDate(bucket.start) })}: ${time}`}
          >
            <i style={{ height: `${share}%` }} />
            <strong style={{ bottom: `${share}%` }}>{time}</strong>
            <span>{shortDate(bucket.start)}</span>
          </div>
        );
      })}
    </div>
  );
}

/** What was played the most of something, with its hours: the bars start from the same place. */
function Ranking({ rows, format }: { rows: { id: string; label: string; minutes: number }[]; format: (minutes: number) => string }) {
  const most = Math.max(...rows.map((row) => row.minutes), 1);
  return (
    <dl className="big-ranking">
      {rows.map((row) => (
        <div key={row.id}>
          <dt>{row.label}</dt>
          <dd>{format(row.minutes)}</dd>
          <dd className="big-bar" aria-hidden="true" style={{ width: `${(row.minutes / most) * 100}%` }} />
        </div>
      ))}
    </dl>
  );
}

/**
 * How much was played, when and of what, to be read from the sofa: few figures, large. The
 * filters, the calendar of the year and the streaks are in the desktop view.
 */
export function BigStats({ games, onError }: { games: DetectedGame[]; onError: (message: string) => void }) {
  const { t, plural, duration, number } = useI18n();
  const { openSheet, still } = useBigPicture();
  const [now] = useState(() => Date.now());
  /** `null` until they are read. */
  const [sessions, setSessions] = useState<PlaySession[] | null>(null);
  useEffect(() => {
    let gone = false;
    getPlaySessions(0)
      .then((read) => {
        if (!gone) setSessions(read);
      })
      .catch((err) => {
        if (gone) return;
        setSessions([]);
        onError(typeof err === "string" ? err : t("stats.loadError"));
      });
    return () => {
      gone = true;
    };
    // The text of the error is not a reason to read again
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The page is drawn once it is all there: nothing moves under who has already begun to read
  const pageRef = useRef<HTMLElement>(null);
  const isReady = sessions !== null;
  useEffect(() => {
    if (isReady && document.activeElement === document.body && !document.querySelector("[role=dialog]")) focusFirst(pageRef.current);
  }, [isReady]);

  const stats = useMemo(() => summarizeLibrary(games, TOP), [games]);
  const counted = useMemo(() => filterSessionsByLibrary(sessions ?? [], games, {}), [sessions, games]);
  const buckets = useMemo(() => weeklyBuckets(counted, WEEKS, now), [counted, now]);
  const last30 = Math.round(secondsWithin(counted, now - 30 * DAY_MS, now + DAY_MS) / 60);
  /** Long times in whole hours, short ones with their minutes. */
  const compact = (minutes: number) =>
    minutes >= 600 ? t("time.hours", { count: number(Math.round(minutes / 60)) }) : duration(minutes);

  const figures = [
    { label: t("stats.totalHours"), value: compact(stats.totalMinutes) },
    { label: t("stats.last30"), value: compact(last30) },
    { label: t("stats.gamesPlayed"), value: number(stats.played), hint: t("stats.ofTotal", { total: number(stats.games) }) },
    ...(stats.achievementsTotal > 0
      ? [
          {
            label: t("stats.achievements"),
            value: number(stats.achievementsUnlocked),
            hint: stats.perfectGames > 0 ? plural("stats.perfect", stats.perfectGames) : undefined,
          },
        ]
      : []),
  ];
  /** The figures at the top cannot be selected: coming back to what is under them shows them too. */
  const toTop = (event: FocusEvent) => {
    const scroller = event.currentTarget.closest(".scroll-area");
    // After the week itself has been brought into view, which would stop it halfway
    requestAnimationFrame(() => scroller?.scrollTo({ top: 0, behavior: still ? "instant" : "smooth" }));
  };

  if (!isReady) return <section className="big-stats" aria-label={t("stats.title")} />;
  return (
    <section ref={pageRef} className="big-stats" aria-label={t("stats.title")}>
      <BigScroll className="big-scroll">
        <dl className="big-numbers">
          {figures.map((figure) => (
            <div key={figure.label}>
              <dt>{figure.label}</dt>
              <dd>{figure.value}</dd>
              {figure.hint && <dd className="big-hint">{figure.hint}</dd>}
            </div>
          ))}
        </dl>
        <div className="big-part" onFocus={toTop}>
          <h2>{t("stats.activity")}</h2>
          {buckets.some((bucket) => bucket.seconds > 0) ? (
            <Weeks buckets={buckets} />
          ) : (
            <p tabIndex={0} className="big-note" data-big-first="">
              {t("stats.noHistory")}
            </p>
          )}
        </div>
        {stats.mostPlayed.length > 0 && (
          <div className="big-part">
            <h2>{t("stats.mostPlayed")}</h2>
            <ul className="big-podium">
              {stats.mostPlayed.map(({ game, minutes }) => (
                <li key={game.id}>
                  <button type="button" className="big-cell" aria-label={`${game.title}: ${compact(minutes)}`} onClick={() => openSheet(game)}>
                    <BigCover game={game} />
                  </button>
                  <strong>{compact(minutes)}</strong>
                </li>
              ))}
            </ul>
          </div>
        )}
        <div className="big-part big-panels">
          {stats.byGenre.length > 0 && (
            <BigPanel title={t("stats.byGenre")}>
              <Ranking rows={stats.byGenre.map(({ key, label, minutes }) => ({ id: key, label, minutes }))} format={compact} />
            </BigPanel>
          )}
          {stats.byPlatform.length > 1 && (
            <BigPanel title={t("stats.byPlatform")}>
              <Ranking
                rows={stats.byPlatform.slice(0, TOP).map(({ platform, minutes }) => ({ id: platform, label: platformLabel(platform, t), minutes }))}
                format={compact}
              />
            </BigPanel>
          )}
        </div>
      </BigScroll>
    </section>
  );
}
