// The streaks of the yearly statistics around New Year: run with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import { summarizeYearStats } from "../../src/lib/stats.ts";
import type { PlaySession } from "../../src/types/game.ts";

/** An hour played at nine in the evening of every day from `first` to `last`. */
function playedEveryDay(first: [number, number, number], last: [number, number, number]): PlaySession[] {
  const sessions: PlaySession[] = [];
  const [year, month, day] = first;
  const end = new Date(last[0], last[1] - 1, last[2], 21).getTime();
  for (let index = 0; ; index += 1) {
    const startedAt = new Date(year, month - 1, day + index, 21).getTime();
    if (startedAt > end) return sessions;
    sessions.push({ gameId: "epic:hades", startedAt, seconds: 3_600, source: "kanso" });
  }
}

/** The streaks shown in `year` on the evening of the day `now`: the current one and the longest. */
function streaks(sessions: PlaySession[], year: number, now: [number, number, number]) {
  const summary = summarizeYearStats(sessions, year, new Date(now[0], now[1] - 1, now[2], 23).getTime());
  return [summary.currentStreak, summary.longestStreak];
}

describe("streaks across New Year", () => {
  const overNewYear = playedEveryDay([2026, 12, 20], [2027, 1, 3]);

  it("count whole as the longest one, in both years", () => {
    assert.deepEqual(streaks(overNewYear, 2027, [2027, 1, 3]), [15, 15]);
    assert.deepEqual(streaks(overNewYear, 2026, [2027, 1, 3]), [15, 15]);
  });

  it("keep their length once they are over", () => {
    assert.deepEqual(streaks(overNewYear, 2027, [2027, 3, 1]), [0, 15]);
    assert.deepEqual(streaks(overNewYear, 2026, [2027, 3, 1]), [0, 15]);
  });

  it("are still going on January 1st before anything is played", () => {
    const sessions = playedEveryDay([2026, 12, 20], [2026, 12, 31]);
    assert.deepEqual(streaks(sessions, 2027, [2027, 1, 1]), [12, 12]);
    assert.deepEqual(streaks(sessions, 2027, [2027, 1, 2]), [0, 0], "nothing was played in 2027");
    assert.deepEqual(streaks(sessions, 2026, [2027, 1, 2]), [0, 12]);
  });

  it("can last more than a year", () => {
    const sessions = playedEveryDay([2025, 12, 30], [2027, 1, 2]);
    for (const year of [2025, 2026, 2027]) {
      assert.deepEqual(streaks(sessions, year, [2027, 1, 2]), [369, 369], String(year));
    }
  });

  it("do not count for a year they never reach", () => {
    const sessions = [...playedEveryDay([2026, 12, 20], [2026, 12, 30]), ...playedEveryDay([2027, 1, 1], [2027, 1, 2])];
    assert.deepEqual(streaks(sessions, 2027, [2027, 1, 2]), [2, 2]);
    assert.deepEqual(streaks(sessions, 2026, [2027, 1, 2]), [2, 11]);
    const inJanuary = playedEveryDay([2027, 1, 1], [2027, 1, 5]);
    assert.deepEqual(streaks(inJanuary, 2026, [2027, 1, 5]), [5, 0]);
  });

  it("leave a longer one of the same year where it is", () => {
    const sessions = [...playedEveryDay([2026, 5, 1], [2026, 5, 31]), ...overNewYear];
    assert.deepEqual(streaks(sessions, 2026, [2027, 1, 3]), [15, 31]);
    assert.deepEqual(streaks(sessions, 2027, [2027, 1, 3]), [15, 15]);
  });

  it("go over a day that a country skipped", () => {
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    process.env.TZ = "Pacific/Apia";
    try {
      // Samoa went from December 29th to the 31st when it crossed the date line
      const sessions = playedEveryDay([2011, 12, 28], [2012, 1, 2]).filter(
        (session, index, all) => session.startedAt !== all[index - 1]?.startedAt
      );
      assert.equal(new Date(2011, 11, 30).getDate(), 31);
      assert.deepEqual(streaks(sessions, 2012, [2012, 1, 2]), [5, 5]);
      assert.deepEqual(streaks(sessions, 2011, [2012, 1, 2]), [5, 5]);
    } finally {
      // By its name: on Windows, deleting TZ leaves the zone that was set last
      process.env.TZ = zone;
    }
  });

  it("add nothing to the days and the hours of the year", () => {
    const summary = summarizeYearStats(overNewYear, 2027, new Date(2027, 0, 3, 23).getTime());
    assert.equal(summary.activeDays, 3);
    assert.equal(summary.totalSeconds, 3 * 3_600);
    assert.equal(summary.cells.length, 365);
  });
});
