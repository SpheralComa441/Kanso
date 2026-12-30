import type { DetectedGame, GameSource, GameStatus, PlaySession } from "../types/game";
import { GAME_STATUSES, genreKey } from "./library.ts";
import { PLATFORM_ORDER, pluginOfSource, sourceOf } from "./platforms.ts";

/** Local midnight of the Monday that starts the week containing `timestampMs`. */
export function weekStart(timestampMs: number): number {
  const date = new Date(timestampMs);
  date.setHours(0, 0, 0, 0);
  date.setDate(date.getDate() - ((date.getDay() + 6) % 7));
  return date.getTime();
}

/** Local midnight of the day `timestampMs` is in. */
export function startOfDay(timestampMs: number): number {
  const day = new Date(timestampMs);
  day.setHours(0, 0, 0, 0);
  return day.getTime();
}

/** Local midnight that starts the last `days` days, today included. */
export function firstOfDays(days: number, now: number): number {
  return addDays(startOfDay(now), -(days - 1));
}

export function addDays(timestampMs: number, days: number): number {
  const date = new Date(timestampMs);
  // Through the calendar, so a daylight-saving change does not shift the boundary
  date.setDate(date.getDate() + days);
  return date.getTime();
}

/** Seconds of the sessions that fall between `from` and `to`; sessions are cut at the edges. */
export function secondsWithin(sessions: PlaySession[], from: number, to: number): number {
  let total = 0;
  for (const session of sessions) {
    const end = session.startedAt + session.seconds * 1000;
    const overlap = Math.min(end, to) - Math.max(session.startedAt, from);
    if (overlap > 0) total += overlap / 1000;
  }
  return total;
}

export interface WeekBucket {
  /** Monday 00:00 local time. */
  start: number;
  seconds: number;
}

/** Play time of each of the last `weeks` weeks, oldest first; the last one is the current week. */
export function weeklyBuckets(sessions: PlaySession[], weeks: number, now: number): WeekBucket[] {
  const current = weekStart(now);
  return Array.from({ length: weeks }, (_, index) => {
    const start = addDays(current, -7 * (weeks - 1 - index));
    return { start, seconds: secondsWithin(sessions, start, addDays(start, 7)) };
  });
}

/** First week boundary the statistics need sessions from. */
export function historyStart(weeks: number, now: number): number {
  return addDays(weekStart(now), -7 * (weeks - 1));
}

export interface LibraryStats {
  /** Games counted: the visible library. */
  games: number;
  played: number;
  totalMinutes: number;
  achievementsUnlocked: number;
  achievementsTotal: number;
  /** Games with every achievement unlocked. */
  perfectGames: number;
  mostPlayed: { game: DetectedGame; minutes: number }[];
  /** By store, and by plugin library, most played first. */
  byPlatform: { platform: GameSource; minutes: number }[];
  /** A game counts towards each of its genres. */
  byGenre: { key: string; label: string; minutes: number }[];
  byStatus: Record<GameStatus, number>;
  withoutStatus: number;
}

/** Totals and rankings over the visible library (hidden entries are soundtracks, tools...). */
export function summarizeLibrary(games: DetectedGame[], top = 8): LibraryStats {
  const visible = games.filter((game) => !game.isHidden);
  const platformMinutes = new Map<GameSource, number>();
  const genreMinutes = new Map<string, { key: string; label: string; minutes: number }>();
  const byStatus = Object.fromEntries(GAME_STATUSES.map((status) => [status, 0])) as Record<
    GameStatus,
    number
  >;

  const stats: LibraryStats = {
    games: visible.length,
    played: 0,
    totalMinutes: 0,
    achievementsUnlocked: 0,
    achievementsTotal: 0,
    perfectGames: 0,
    mostPlayed: [],
    byPlatform: [],
    byGenre: [],
    byStatus,
    withoutStatus: 0,
  };

  for (const game of visible) {
    const minutes = game.playtimeMinutes ?? 0;
    stats.totalMinutes += minutes;
    if (minutes > 0 || game.lastPlayedAt !== null) stats.played += 1;
    if (game.status) byStatus[game.status] += 1;
    else stats.withoutStatus += 1;

    if (game.achievementsTotal) {
      const unlocked = Math.min(game.achievementsUnlocked ?? 0, game.achievementsTotal);
      stats.achievementsTotal += game.achievementsTotal;
      stats.achievementsUnlocked += unlocked;
      if (unlocked === game.achievementsTotal) stats.perfectGames += 1;
    }

    if (minutes <= 0) continue;
    const source = sourceOf(game);
    platformMinutes.set(source, (platformMinutes.get(source) ?? 0) + minutes);
    const seen = new Set<string>();
    for (const genre of [...game.genres, ...(game.customGenres ?? [])]) {
      const key = genreKey(genre);
      if (!key || seen.has(key)) continue;
      seen.add(key);
      const entry = genreMinutes.get(key);
      if (entry) entry.minutes += minutes;
      else genreMinutes.set(key, { key, label: genre.trim(), minutes });
    }
  }

  stats.mostPlayed = visible
    .filter((game) => (game.playtimeMinutes ?? 0) > 0)
    .map((game) => ({ game, minutes: game.playtimeMinutes as number }))
    .sort((a, b) => b.minutes - a.minutes || a.game.title.localeCompare(b.game.title))
    .slice(0, top);
  // The stores in their usual order, then the plugins' libraries; the sort keeps that order
  // among equals
  const sources: GameSource[] = [
    ...PLATFORM_ORDER.filter((platform) => platformMinutes.has(platform)),
    ...(platformMinutes.has("emulator") ? (["emulator"] as GameSource[]) : []),
    ...[...platformMinutes.keys()].filter((source) => pluginOfSource(source) !== null).sort(),
  ];
  stats.byPlatform = sources
    .map((platform) => ({ platform, minutes: platformMinutes.get(platform) as number }))
    .sort((a, b) => b.minutes - a.minutes);
  stats.byGenre = [...genreMinutes.values()]
    .sort((a, b) => b.minutes - a.minutes || a.label.localeCompare(b.label))
    .slice(0, top);
  return stats;
}

/** The smallest "round" number of hours that is not below `hours`: the top of the scale. */
export function niceCeiling(hours: number): number {
  if (hours <= 1) return 1;
  const magnitude = 10 ** Math.floor(Math.log10(hours));
  for (const step of [1, 2, 4, 5, 10]) {
    if (step * magnitude >= hours) return step * magnitude;
  }
  return 10 * magnitude;
}

export interface DayHeatmapCell {
  dateKey: string;
  timestampMs: number;
  month: number;
  dayOfMonth: number;
  /** 0 = Monday .. 6 = Sunday */
  weekday: number;
  /** 0-based column index inside the selected calendar year grid (0..=52). */
  weekIndex: number;
  seconds: number;
  level: 0 | 1 | 2 | 3 | 4;
}

export interface YearStatsSummary {
  year: number;
  totalSeconds: number;
  prevYearSeconds: number;
  yoyDeltaPercent: number | null;
  activeDays: number;
  /** Days in a row up to today, or to yesterday until something is played; the same for any `year`. */
  currentStreak: number;
  /** The longest streak with a day in `year`, with its days of the years beside it. */
  longestStreak: number;
  maxDailySeconds: number;
  cells: DayHeatmapCell[];
  weeksCount: number;
  monthLabels: { month: number; weekIndex: number }[];
}

export function localDateKey(timestampMs: number): string {
  const d = new Date(timestampMs);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

/** Filters sessions by selected platform (`sourceOf`) and/or genre (`genreKey`). */
export function filterSessionsByLibrary(
  sessions: PlaySession[],
  games: DetectedGame[],
  filters: { platform?: GameSource | null; genre?: string | null }
): PlaySession[] {
  const { platform = null, genre = null } = filters;
  const targetGenre = genre ? genreKey(genre) : null;
  const allowedIds = new Set<string>();
  const hiddenIds = new Set<string>();
  for (const game of games) {
    if (game.isHidden) {
      hiddenIds.add(game.id);
      continue;
    }
    if (platform && sourceOf(game) !== platform) continue;
    if (targetGenre) {
      const hasGenre = game.genres
        .concat(game.customGenres)
        .some((g) => genreKey(g) === targetGenre);
      if (!hasGenre) continue;
    }
    allowedIds.add(game.id);
  }
  if (!platform && !genre) {
    return sessions.filter((s) => !hiddenIds.has(s.gameId));
  }
  return sessions.filter((s) => allowedIds.has(s.gameId));
}

/** Distinct calendar years present in `sessions`, always including the current year, newest-first. */
export function sessionYears(sessions: PlaySession[], now: number): number[] {
  const years = new Set<number>([new Date(now).getFullYear()]);
  for (const s of sessions) {
    if (s.seconds > 0 && s.startedAt > 0) {
      years.add(new Date(s.startedAt).getFullYear());
    }
  }
  return [...years].sort((a, b) => b - a);
}

/** Accumulates `sessions` into local YYYY-MM-DD buckets by slicing overlaps across midnights. */
function dailySecondsMap(sessions: PlaySession[]): Map<string, number> {
  const byDay = new Map<string, number>();
  for (const session of sessions) {
    if (session.seconds <= 0) continue;
    let cursor = session.startedAt;
    const end = session.startedAt + session.seconds * 1000;
    while (cursor < end) {
      const d = new Date(cursor);
      const nextMidnight = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1).getTime();
      const sliceEnd = Math.min(end, nextMidnight);
      const overlapSec = Math.max(0, (sliceEnd - cursor) / 1000);
      if (overlapSec > 0) {
        const key = localDateKey(cursor);
        byDay.set(key, (byDay.get(key) ?? 0) + overlapSec);
      }
      cursor = nextMidnight;
    }
  }
  return byDay;
}

/** How many days in a row were played, counting `from` and going back (`step` -1) or forward (1). */
function daysInARow(byDay: Map<string, number>, from: Date, step: 1 | -1): number {
  let days = 0;
  let counted = "";
  for (let offset = 0; ; offset += step) {
    const day = new Date(from.getFullYear(), from.getMonth(), from.getDate() + offset);
    const key = localDateKey(day.getTime());
    // A country that crosses the date line skips a day, and asking for it gives the one after
    if (key === counted) continue;
    if ((byDay.get(key) ?? 0) <= 0) return days;
    counted = key;
    days += 1;
  }
}

/** Summarizes a full calendar `year` for the 53×7 activity heatmap, daily streaks, and YoY comparison. */
export function summarizeYearStats(
  sessions: PlaySession[],
  year: number,
  now: number
): YearStatsSummary {
  const byDay = dailySecondsMap(sessions);
  const yearStart = new Date(year, 0, 1);
  const nextYearStart = new Date(year + 1, 0, 1);
  const firstWeekday = (yearStart.getDay() + 6) % 7; // 0 = Monday .. 6 = Sunday

  const cells: DayHeatmapCell[] = [];
  const monthLabels: { month: number; weekIndex: number }[] = [];
  let lastMonth = -1;
  let totalSeconds = 0;
  let activeDays = 0;
  let maxDailySeconds = 0;
  let longestStreak = 0;
  // A streak is one also across New Year: it begins with its days of the year before...
  let runStreak = daysInARow(byDay, new Date(year - 1, 11, 31), -1);

  for (
    let day = new Date(year, 0, 1), dayOffset = 0;
    day.getTime() < nextYearStart.getTime();
    day = new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1), dayOffset += 1
  ) {
    const ms = day.getTime();
    const key = localDateKey(ms);
    const seconds = byDay.get(key) ?? 0;
    const weekday = (day.getDay() + 6) % 7;
    const weekIndex = Math.floor((firstWeekday + dayOffset) / 7);
    const month = day.getMonth();
    if (month !== lastMonth) {
      monthLabels.push({ month, weekIndex });
      lastMonth = month;
    }
    if (seconds > 0) {
      totalSeconds += seconds;
      activeDays += 1;
      if (seconds > maxDailySeconds) maxDailySeconds = seconds;
      runStreak += 1;
      if (runStreak > longestStreak) longestStreak = runStreak;
    } else {
      runStreak = 0;
    }
    cells.push({
      dateKey: key,
      timestampMs: ms,
      month,
      dayOfMonth: day.getDate(),
      weekday,
      weekIndex,
      seconds,
      level: 0,
    });
  }

  // ...and ends with those of the year after
  if (runStreak > 0) {
    longestStreak = Math.max(longestStreak, runStreak + daysInARow(byDay, nextYearStart, 1));
  }

  const ceiling = Math.max(maxDailySeconds, 1800);
  for (const cell of cells) {
    if (cell.seconds <= 0) {
      cell.level = 0;
    } else {
      const ratio = cell.seconds / ceiling;
      if (ratio <= 0.25) cell.level = 1;
      else if (ratio <= 0.5) cell.level = 2;
      else if (ratio <= 0.75) cell.level = 3;
      else cell.level = 4;
    }
  }

  // Current streak up to `now` (starts today if active, else yesterday if active)
  const nowDate = new Date(now);
  const currentYear = nowDate.getFullYear();
  const today = new Date(currentYear, nowDate.getMonth(), nowDate.getDate());
  const yesterday = new Date(currentYear, nowDate.getMonth(), nowDate.getDate() - 1);
  const currentStreak = daysInARow(byDay, today, -1) || daysInARow(byDay, yesterday, -1);
  // On January 1st, until something is played, the streak still going has no day in this year yet
  if (year === currentYear) longestStreak = Math.max(longestStreak, currentStreak);

  // YoY comparison against the equivalent span of (year - 1) when viewing the current year
  const prevStartMs = new Date(year - 1, 0, 1).getTime();
  const prevMonthDays = new Date(year - 1, nowDate.getMonth() + 1, 0).getDate();
  const prevDay = Math.min(nowDate.getDate(), prevMonthDays);
  const prevEndMs = year === currentYear
    ? new Date(year - 1, nowDate.getMonth(), prevDay + 1).getTime()
    : new Date(year, 0, 1).getTime();
  const prevYearSeconds = secondsWithin(sessions, prevStartMs, prevEndMs);
  const yoyDeltaPercent =
    prevYearSeconds >= 60
      ? Math.round(((totalSeconds - prevYearSeconds) / prevYearSeconds) * 100)
      : null;

  const weeksCount = cells.length > 0 ? cells[cells.length - 1].weekIndex + 1 : 53;

  return {
    year,
    totalSeconds,
    prevYearSeconds,
    yoyDeltaPercent,
    activeDays,
    currentStreak,
    longestStreak,
    maxDailySeconds,
    cells,
    weeksCount,
    monthLabels,
  };
}
