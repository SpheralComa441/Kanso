import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Flame, Calendar, TrendingDown, TrendingUp } from "lucide-react";
import { useI18n } from "../i18n";
import { getPlaySessions } from "../lib/backend";
import { GAME_STATUSES, genreKey } from "../lib/library";
import { PLATFORM_ORDER, platformLabel, sourceGroupLabel, sourceOf } from "../lib/platforms";
import {
  filterSessionsByLibrary,
  niceCeiling,
  secondsWithin,
  sessionYears,
  summarizeLibrary,
  summarizeYearStats,
  weeklyBuckets,
  type DayHeatmapCell,
  type WeekBucket,
  type YearStatsSummary,
} from "../lib/stats";
import type { DetectedGame, GameSource, PlaySession, ThemeStats } from "../types/game";
import { STATUS_LABEL_KEYS, StatusIcon } from "./StatusIcon";

const WEEKS = 12;
const DAY_MS = 24 * 60 * 60 * 1000;

interface StatsViewProps {
  games: DetectedGame[];
  statsTheme?: ThemeStats;
  onOpenGame: (game: DetectedGame) => void;
  onError: (message: string) => void;
}

function Card({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section className="rounded-xl border border-oled-border bg-oled-surface/50 p-5">
      <h2 className="text-sm font-semibold text-zinc-100">{title}</h2>
      {hint && <p className="mt-0.5 text-2xs leading-relaxed text-zinc-500">{hint}</p>}
      <div className="mt-4">{children}</div>
    </section>
  );
}

function StatTile({ id, label, value, detail }: { id: string; label: string; value: string; detail?: string }) {
  return (
    <div id={id} className="rounded-xl border border-oled-border bg-oled-surface/50 px-4 py-3.5">
      <p className="text-2xs text-zinc-500">{label}</p>
      <p className="mt-1 text-2xl font-semibold leading-none text-zinc-50">{value}</p>
      <p className="mt-1.5 min-h-[1em] text-2xs text-zinc-500">{detail}</p>
    </div>
  );
}

interface BarRow {
  key: string;
  label: string;
  value: number;
  valueLabel: string;
  icon?: ReactNode;
  onClick?: () => void;
}

/**
 * Ranked horizontal bars: one hue (magnitude, not identity), every row named and valued in
 * text, bars growing from a shared baseline with only the data end rounded.
 */
function BarList({ rows, total, unitLabel }: { rows: BarRow[]; total: number; unitLabel: string }) {
  const { t } = useI18n();
  const max = Math.max(...rows.map((row) => row.value), 0);
  return (
    <table
      aria-label={unitLabel}
      className="-my-1.5 w-full border-separate border-spacing-y-1.5 text-xs"
    >
      <tbody>
        {rows.map((row) => {
          const share = total > 0 ? Math.round((row.value / total) * 100) : 0;
          const name = (
            <span className="flex min-w-0 items-center gap-1.5">
              {row.icon}
              <span className="truncate">{row.label}</span>
            </span>
          );
          return (
            <tr
              key={row.key}
              title={`${row.label}: ${row.valueLabel} · ${t("stats.share", { percent: share })}`}
              className="group"
            >
              <th scope="row" className="w-[38%] max-w-0 pr-3 text-left font-normal text-zinc-300">
                {row.onClick ? (
                  <button
                    type="button"
                    onClick={row.onClick}
                    className="block w-full truncate text-left underline-offset-2 hover:text-zinc-100 hover:underline"
                  >
                    {name}
                  </button>
                ) : (
                  name
                )}
              </th>
              <td className="border-l border-oled-border">
                <div
                  className="h-2.5 min-w-[2px] rounded-r-[4px] bg-accent transition-colors group-hover:bg-accent-hover"
                  style={{ width: max > 0 ? `${(row.value / max) * 100}%` : 0 }}
                />
              </td>
              <td className="w-px whitespace-nowrap pl-3 text-right text-2xs tabular-nums text-zinc-400">
                {row.valueLabel}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

/** Hours per week as columns, with a tooltip on hover and keyboard focus and a table for screen readers. */
function WeeklyChart({ buckets }: { buckets: WeekBucket[] }) {
  const { t, shortDate, duration, number } = useI18n();
  const [active, setActive] = useState<number | null>(null);
  const maxHours = Math.max(...buckets.map((bucket) => bucket.seconds / 3600), 0);
  const top = niceCeiling(maxHours);
  const ticks = [top, top / 2, 0];
  const describe = (bucket: WeekBucket) => duration(Math.round(bucket.seconds / 60));
  const activeBucket = active === null ? null : buckets[active];

  return (
    <div id="stats-weekly-chart">
      <div className="flex">
        {/* Scale */}
        <div className="flex h-40 w-10 shrink-0 flex-col justify-between pr-2 text-right text-3xs tabular-nums text-zinc-500">
          {ticks.map((tick) => (
            <span key={tick} className="-translate-y-1/2 first:translate-y-0 last:translate-y-1/2">
              {t("time.hours", { count: number(tick, 1) })}
            </span>
          ))}
        </div>

        <div className="relative h-40 min-w-0 flex-1">
          {ticks.map((tick, index) => (
            <div
              key={tick}
              className="absolute inset-x-0 border-t border-oled-border/70"
              style={{ top: `${(index / (ticks.length - 1)) * 100}%` }}
            />
          ))}

          <div className="absolute inset-0 flex">
            {buckets.map((bucket, index) => {
              const hours = bucket.seconds / 3600;
              return (
                // The whole slot is the target, not just the painted column
                <div
                  key={bucket.start}
                  tabIndex={0}
                  role="img"
                  aria-label={`${t("stats.weekOf", { date: shortDate(bucket.start) })}: ${describe(bucket)}`}
                  onPointerEnter={() => setActive(index)}
                  onPointerLeave={() => setActive((current) => (current === index ? null : current))}
                  onFocus={() => setActive(index)}
                  onBlur={() => setActive((current) => (current === index ? null : current))}
                  className="flex h-full min-w-0 flex-1 items-end justify-center px-px outline-none focus-visible:bg-oled-elevated/60"
                >
                  <div
                    className={`w-full max-w-[24px] rounded-t-[4px] transition-colors ${
                      active === index ? "bg-accent-hover" : "bg-accent"
                    }`}
                    style={{ height: `${(hours / top) * 100}%`, minHeight: hours > 0 ? 2 : 0 }}
                  />
                </div>
              );
            })}
          </div>

          {activeBucket && active !== null && (
            <div
              role="status"
              className="pointer-events-none absolute -top-2 z-10 -translate-x-1/2 -translate-y-full whitespace-nowrap rounded-lg border border-oled-border bg-oled-elevated px-2.5 py-1.5 text-center shadow-xl"
              style={{ left: `${((active + 0.5) / buckets.length) * 100}%` }}
            >
              <p className="text-xs font-semibold text-zinc-50">{describe(activeBucket)}</p>
              <p className="text-3xs text-zinc-400">
                {t("stats.weekOf", { date: shortDate(activeBucket.start) })}
              </p>
            </div>
          )}
        </div>
      </div>

      {/* Week labels: every third one, ending on the current week */}
      <div className="ml-10 mt-1.5 flex text-3xs text-zinc-500" aria-hidden="true">
        {buckets.map((bucket, index) => (
          <span key={bucket.start} className="min-w-0 flex-1 text-center">
            {(buckets.length - 1 - index) % 3 === 0 ? shortDate(bucket.start) : ""}
          </span>
        ))}
      </div>

      <table className="sr-only">
        <caption>{t("stats.activity")}</caption>
        <thead>
          <tr>
            <th scope="col">{t("stats.week")}</th>
            <th scope="col">{t("stats.hours")}</th>
          </tr>
        </thead>
        <tbody>
          {buckets.map((bucket) => (
            <tr key={bucket.start}>
              <th scope="row">{shortDate(bucket.start)}</th>
              <td>{describe(bucket)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const HEATMAP_OPACITY: Record<number, string> = {
  1: "28%",
  2: "52%",
  3: "76%",
  4: "100%",
};

function YearHeatmap({
  summary,
  locale,
}: {
  summary: YearStatsSummary;
  locale: string;
}) {
  const { t, duration } = useI18n();
  const monthFormatter = useMemo(
    () => new Intl.DateTimeFormat(locale, { month: "short" }),
    [locale]
  );

  return (
    <div id="stats-year-heatmap" className="space-y-3">
      <div className="scroll-area overflow-x-auto pb-1">
        <div className="min-w-[640px] space-y-1.5">
          <div
            className="grid gap-1 text-3xs text-zinc-500"
            style={{ gridTemplateColumns: `repeat(${summary.weeksCount}, minmax(0, 1fr))` }}
          >
            {summary.monthLabels.map((m) => (
              <span
                key={`${m.month}-${m.weekIndex}`}
                style={{ gridColumnStart: m.weekIndex + 1 }}
                className="overflow-visible whitespace-nowrap"
              >
                {monthFormatter.format(new Date(summary.year, m.month, 1))}
              </span>
            ))}
          </div>

          <div
            role="grid"
            aria-label={t("stats.heatmapLabel", { year: summary.year })}
            className="grid grid-rows-7 gap-1"
            style={{ gridTemplateColumns: `repeat(${summary.weeksCount}, minmax(0, 1fr))` }}
          >
            {summary.cells.map((cell: DayHeatmapCell) => {
              const mins = Math.round(cell.seconds / 60);
              const tip =
                cell.seconds > 0
                  ? `${cell.dateKey} · ${duration(Math.max(1, mins))}`
                  : `${cell.dateKey} · ${duration(0)}`;
              const pct = HEATMAP_OPACITY[cell.level];
              return (
                <div
                  key={cell.dateKey}
                  role="gridcell"
                  title={tip}
                  aria-label={tip}
                  data-level={cell.level}
                  style={{
                    gridColumnStart: cell.weekIndex + 1,
                    gridRowStart: cell.weekday + 1,
                    ...(pct
                      ? {
                          backgroundColor: `color-mix(in srgb, var(--stats-heatmap-color) ${pct}, transparent)`,
                        }
                      : undefined),
                  }}
                  className={`aspect-square w-full rounded-[2px] border border-oled-border/40 ${
                    cell.level === 0 ? "bg-oled-elevated/50" : ""
                  }`}
                />
              );
            })}
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 text-3xs text-zinc-500">
        <span>{t("stats.activeDaysCount", { count: summary.activeDays })}</span>
        <div className="flex items-center gap-1.5">
          <span>{t("stats.heatmapLess")}</span>
          {[0, 1, 2, 3, 4].map((lvl) => (
            <span
              key={lvl}
              aria-hidden="true"
              style={
                HEATMAP_OPACITY[lvl]
                  ? {
                      backgroundColor: `color-mix(in srgb, var(--stats-heatmap-color) ${HEATMAP_OPACITY[lvl]}, transparent)`,
                    }
                  : undefined
              }
              className={`h-2.5 w-2.5 rounded-[2px] border border-oled-border/40 ${
                lvl === 0 ? "bg-oled-elevated/50" : ""
              }`}
            />
          ))}
          <span>{t("stats.heatmapMore")}</span>
        </div>
      </div>
    </div>
  );
}

/** Numbers about the library: how much was played, when, of what. */
export function StatsView({ games, statsTheme, onOpenGame, onError }: StatsViewProps) {
  const { t, plural, duration, number, lang } = useI18n();
  const [sessions, setSessions] = useState<PlaySession[]>([]);
  const [now] = useState(() => Date.now());
  const themeDefaultRange = statsTheme?.defaultRange ?? "weeks";
  const lastThemeDefaultRef = useRef(themeDefaultRange);
  const [range, setRange] = useState<"weeks" | "year">(themeDefaultRange);
  const [selectedYear, setSelectedYear] = useState<number>(() => new Date(now).getFullYear());
  const [platformFilter, setPlatformFilter] = useState<GameSource | null>(null);
  const [genreFilter, setGenreFilter] = useState<string | null>(null);

  useEffect(() => {
    if (themeDefaultRange !== lastThemeDefaultRef.current) {
      lastThemeDefaultRef.current = themeDefaultRange;
      setRange(themeDefaultRange);
    }
  }, [themeDefaultRange]);

  useEffect(() => {
    let alive = true;
    // Load all logged sessions so multi-year history, streaks, and YoY comparison work cleanly
    getPlaySessions(0)
      .then((loaded) => alive && setSessions(loaded))
      .catch((error) => {
        if (alive) onError(typeof error === "string" ? error : t("stats.loadError"));
      });
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [now]);

  const platformOptions = useMemo(() => {
    const present = new Set<GameSource>();
    for (const g of games) {
      if (!g.isHidden) present.add(sourceOf(g));
    }
    const ordered: GameSource[] = [];
    for (const p of PLATFORM_ORDER) {
      if (present.delete(p)) ordered.push(p);
    }
    const rest = [...present].sort((a, b) => platformLabel(a, t).localeCompare(platformLabel(b, t), lang));
    return [...ordered, ...rest];
  }, [games, lang, t]);

  const genreOptions = useMemo(() => {
    const map = new Map<string, string>();
    for (const g of games) {
      if (g.isHidden) continue;
      for (const raw of [...g.genres, ...(g.customGenres ?? [])]) {
        const key = genreKey(raw);
        if (key && !map.has(key)) map.set(key, raw);
      }
    }
    return [...map.entries()]
      .map(([key, label]) => ({ key, label }))
      .sort((a, b) => a.label.localeCompare(b.label, lang));
  }, [games, lang]);

  const filteredGames = useMemo(() => {
    if (!platformFilter && !genreFilter) return games;
    return games.filter((g) => {
      if (platformFilter && sourceOf(g) !== platformFilter) return false;
      if (
        genreFilter &&
        ![...g.genres, ...(g.customGenres ?? [])].some((raw) => genreKey(raw) === genreFilter)
      ) {
        return false;
      }
      return true;
    });
  }, [games, platformFilter, genreFilter]);

  const filteredSessions = useMemo(
    () =>
      filterSessionsByLibrary(sessions, games, {
        platform: platformFilter,
        genre: genreFilter,
      }),
    [sessions, games, platformFilter, genreFilter]
  );

  const stats = useMemo(() => summarizeLibrary(filteredGames), [filteredGames]);
  const buckets = useMemo(() => weeklyBuckets(filteredSessions, WEEKS, now), [filteredSessions, now]);
  const availableYears = useMemo(
    () => sessionYears(filteredSessions, now),
    [filteredSessions, now]
  );
  const yearSummary = useMemo(
    () => summarizeYearStats(filteredSessions, selectedYear, now),
    [filteredSessions, selectedYear, now]
  );

  useEffect(() => {
    if (!availableYears.includes(selectedYear)) {
      setSelectedYear(availableYears[0] ?? new Date(now).getFullYear());
    }
  }, [availableYears, selectedYear, now]);

  const last30Minutes = useMemo(
    () => Math.round(secondsWithin(filteredSessions, now - 30 * DAY_MS, now + DAY_MS) / 60),
    [filteredSessions, now]
  );
  const hasHistory = buckets.some((bucket) => bucket.seconds > 0);
  const showStreaks = statsTheme?.showStreaks !== false;
  const showHeatmap = statsTheme?.showHeatmap !== false;

  /** Long times in whole hours, short ones with their minutes. */
  const compact = (minutes: number) =>
    minutes >= 600 ? t("time.hours", { count: number(Math.round(minutes / 60)) }) : duration(minutes);

  const statusRows: BarRow[] = [
    ...GAME_STATUSES.map((status) => ({
      key: status,
      label: t(STATUS_LABEL_KEYS[status]),
      value: stats.byStatus[status],
      valueLabel: plural("games", stats.byStatus[status]),
      icon: <StatusIcon status={status} className="h-3 w-3 shrink-0 text-zinc-500" />,
    })),
    {
      key: "none",
      label: t("stats.noStatus"),
      value: stats.withoutStatus,
      valueLabel: plural("games", stats.withoutStatus),
    },
  ];

  const selectClass =
    "rounded-md border border-oled-border bg-oled-surface px-2.5 py-1 text-2xs text-zinc-200 transition-colors hover:border-zinc-700 focus:border-accent/60 focus:outline-none";

  return (
    <div id="stats-view" className="space-y-4">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-zinc-50">{t("stats.title")}</h1>
          <p className="mt-0.5 text-xs text-zinc-500">{t("stats.subtitle")}</p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <select
            id="stats-platform-filter"
            aria-label={t("stats.filterPlatform")}
            value={platformFilter ?? ""}
            onChange={(e) => setPlatformFilter((e.target.value || null) as GameSource | null)}
            className={selectClass}
          >
            <option value="">{t("stats.allPlatforms")}</option>
            {platformOptions.map((src) => (
              <option key={src} value={src}>
                {platformLabel(src, t)}
              </option>
            ))}
          </select>

          <select
            id="stats-genre-filter"
            aria-label={t("stats.filterGenre")}
            value={genreFilter ?? ""}
            onChange={(e) => setGenreFilter(e.target.value || null)}
            className={selectClass}
          >
            <option value="">{t("stats.allGenres")}</option>
            {genreOptions.map((g) => (
              <option key={g.key} value={g.key}>
                {g.label}
              </option>
            ))}
          </select>

          <div
            role="group"
            aria-label={t("stats.rangeToggle")}
            className="inline-flex rounded-md border border-oled-border bg-oled-surface p-0.5 text-2xs"
          >
            <button
              id="stats-range-weeks"
              type="button"
              onClick={() => setRange("weeks")}
              aria-pressed={range === "weeks"}
              className={`rounded px-2.5 py-1 font-medium transition-colors ${
                range === "weeks"
                  ? "bg-accent text-zinc-950"
                  : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {t("stats.rangeWeeks")}
            </button>
            <button
              id="stats-range-year"
              type="button"
              onClick={() => setRange("year")}
              aria-pressed={range === "year"}
              className={`rounded px-2.5 py-1 font-medium transition-colors ${
                range === "year"
                  ? "bg-accent text-zinc-950"
                  : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {t("stats.rangeYear")}
            </button>
          </div>

          {range === "year" && (
            <select
              id="stats-year-select"
              aria-label={t("stats.yearSelect")}
              value={selectedYear}
              onChange={(e) => setSelectedYear(Number(e.target.value))}
              className={selectClass}
            >
              {availableYears.map((yr) => (
                <option key={yr} value={yr}>
                  {yr}
                </option>
              ))}
            </select>
          )}
        </div>
      </header>

      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <StatTile
          id="stat-total-hours"
          label={t("stats.totalHours")}
          value={t("time.hours", { count: number(Math.round(stats.totalMinutes / 60)) })}
        />
        <StatTile
          id="stat-last-30"
          label={range === "year" ? t("stats.yearHours", { year: selectedYear }) : t("stats.last30")}
          value={
            range === "year"
              ? duration(Math.round(yearSummary.totalSeconds / 60))
              : duration(last30Minutes)
          }
          detail={
            range === "year" && yearSummary.yoyDeltaPercent !== null
              ? t("stats.yoyDelta", {
                  delta: `${yearSummary.yoyDeltaPercent > 0 ? "+" : ""}${yearSummary.yoyDeltaPercent}%`,
                  prevYear: selectedYear - 1,
                })
              : undefined
          }
        />
        <StatTile
          id="stat-games-played"
          label={t("stats.gamesPlayed")}
          value={number(stats.played)}
          detail={t("stats.ofTotal", { total: number(stats.games) })}
        />
        <StatTile
          id="stat-achievements"
          label={t("stats.achievements")}
          value={number(stats.achievementsUnlocked)}
          detail={
            stats.achievementsTotal > 0
              ? `${t("stats.ofTotal", { total: number(stats.achievementsTotal) })} · ${plural(
                  "stats.perfect",
                  stats.perfectGames
                )}`
              : undefined
          }
        />
      </div>

      {range === "year" && showStreaks && (
        <div id="stats-streaks-row" className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="flex items-center gap-3 rounded-xl border border-oled-border bg-oled-surface/50 px-4 py-3">
            <Flame className="h-4 w-4 shrink-0 text-accent" />
            <div className="min-w-0">
              <p className="text-2xs text-zinc-500">{t("stats.currentStreak")}</p>
              <p className="text-base font-semibold text-zinc-100">
                {t("stats.daysCount", { count: yearSummary.currentStreak })}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-3 rounded-xl border border-oled-border bg-oled-surface/50 px-4 py-3">
            <Calendar className="h-4 w-4 shrink-0 text-accent" />
            <div className="min-w-0">
              <p className="text-2xs text-zinc-500">{t("stats.longestStreak")}</p>
              <p className="text-base font-semibold text-zinc-100">
                {t("stats.daysCount", { count: yearSummary.longestStreak })}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-3 rounded-xl border border-oled-border bg-oled-surface/50 px-4 py-3">
            {yearSummary.yoyDeltaPercent !== null && yearSummary.yoyDeltaPercent < 0 ? (
              <TrendingDown className="h-4 w-4 shrink-0 text-zinc-400" />
            ) : yearSummary.yoyDeltaPercent === null && yearSummary.prevYearSeconds < 60 ? (
              <Calendar className="h-4 w-4 shrink-0 text-zinc-500" />
            ) : (
              <TrendingUp className="h-4 w-4 shrink-0 text-accent" />
            )}
            <div className="min-w-0">
              <p className="text-2xs text-zinc-500">
                {t("stats.vsPrevYear", { prevYear: selectedYear - 1 })}
              </p>
              <p className="text-base font-semibold text-zinc-100">
                {yearSummary.yoyDeltaPercent === null
                  ? yearSummary.prevYearSeconds >= 60
                    ? duration(Math.round(yearSummary.prevYearSeconds / 60))
                    : "—"
                  : `${yearSummary.yoyDeltaPercent > 0 ? "+" : ""}${yearSummary.yoyDeltaPercent}%`}
              </p>
            </div>
          </div>
        </div>
      )}

      {stats.totalMinutes === 0 && !hasHistory && yearSummary.totalSeconds === 0 ? (
        <p className="rounded-xl border border-oled-border bg-oled-surface/40 px-6 py-10 text-center text-sm leading-relaxed text-zinc-400">
          {t("stats.empty")}
        </p>
      ) : (
        <>
          {range === "year" ? (
            showHeatmap && (
              <Card
                title={t("stats.heatmapTitle", { year: selectedYear })}
                hint={t("stats.heatmapHint")}
              >
                <YearHeatmap summary={yearSummary} locale={lang} />
              </Card>
            )
          ) : (
            <Card title={t("stats.activity")} hint={t("stats.activityHint")}>
              {hasHistory ? (
                <WeeklyChart buckets={buckets} />
              ) : (
                <p className="py-6 text-center text-xs text-zinc-500">{t("stats.noHistory")}</p>
              )}
            </Card>
          )}

          <div className="grid items-start gap-4 xl:grid-cols-2">
            {stats.mostPlayed.length > 0 && (
              <Card title={t("stats.mostPlayed")}>
                <BarList
                  unitLabel={t("stats.hours")}
                  total={stats.totalMinutes}
                  rows={stats.mostPlayed.map(({ game, minutes }) => ({
                    key: game.id,
                    label: game.title,
                    value: minutes,
                    valueLabel: compact(minutes),
                    onClick: () => onOpenGame(game),
                  }))}
                />
              </Card>
            )}

            <div className="space-y-4">
              {stats.byPlatform.length > 0 && (
                <Card title={t("stats.byPlatform")}>
                  <BarList
                    unitLabel={t("stats.hours")}
                    total={stats.totalMinutes}
                    rows={stats.byPlatform.map(({ platform, minutes }) => ({
                      key: platform,
                      label: sourceGroupLabel(platform, t),
                      value: minutes,
                      valueLabel: compact(minutes),
                    }))}
                  />
                </Card>
              )}
              <Card title={t("stats.byStatus")}>
                <BarList unitLabel={t("stats.byStatus")} total={stats.games} rows={statusRows} />
              </Card>
            </div>

            {stats.byGenre.length > 0 && (
              <Card title={t("stats.byGenre")} hint={t("stats.byGenreHint")}>
                <BarList
                  unitLabel={t("stats.hours")}
                  total={stats.totalMinutes}
                  rows={stats.byGenre.map(({ key, label, minutes }) => ({
                    key,
                    label,
                    value: minutes,
                    valueLabel: compact(minutes),
                  }))}
                />
              </Card>
            )}
          </div>
        </>
      )}
    </div>
  );
}
