// How the statistics follow what is played while they are open: run with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import { followPlaySessions } from "../../src/lib/playSessions.ts";
import { firstOfDays, startOfDay } from "../../src/lib/stats.ts";
import type { PlaySession } from "../../src/types/game.ts";

const played = (seconds: number): PlaySession[] => [{ gameId: "steam:620", startedAt: 1_000, seconds, source: "kanso" }];
/** Lets the promises already settled say so. */
const settle = () => new Promise((done) => setImmediate(done));

/** A backend whose answers come when the test says. */
function backend() {
  const answers: { resolve: (sessions: PlaySession[]) => void; reject: (error: unknown) => void }[] = [];
  const watching = new Set<() => void>();
  return {
    answers,
    watching,
    write: () => watching.forEach((onWritten) => onWritten()),
    read: () => new Promise<PlaySession[]>((resolve, reject) => answers.push({ resolve, reject })),
    watch: async (onWritten: () => void) => {
      watching.add(onWritten);
      return () => void watching.delete(onWritten);
    },
  };
}

function follow(source: Parameters<typeof followPlaySessions>[0]) {
  const shown: number[] = [];
  const errors: unknown[] = [];
  const following = followPlaySessions(
    source,
    (sessions) => shown.push(sessions[0].seconds),
    (error) => errors.push(error)
  );
  return { ...following, shown, errors };
}

describe("play sessions on screen", () => {
  it("are read at once, and again whenever some are written", async () => {
    const source = backend();
    const { shown } = follow(source);
    await settle();
    assert.equal(source.answers.length, 1);
    source.answers[0].resolve(played(60));
    await settle();
    assert.deepEqual(shown, [60]);

    source.write();
    source.answers[1].resolve(played(120));
    await settle();
    assert.deepEqual(shown, [60, 120]);
  });

  it("are watched before they are read, so that none is missed in between", async () => {
    const source = backend();
    let watchedFirst = false;
    follow({ ...source, read: () => ((watchedFirst = source.watching.size === 1), source.read()) });
    await settle();
    assert.ok(watchedFirst);
  });

  it("never go back to an older answer that arrives late", async () => {
    const source = backend();
    const { shown } = follow(source);
    await settle();
    source.write();
    source.answers[1].resolve(played(120));
    await settle();
    source.answers[0].resolve(played(60));
    await settle();
    assert.deepEqual(shown, [120]);
  });

  it("are left alone once the page is closed", async () => {
    const source = backend();
    const { shown, errors, stop, readAgain } = follow(source);
    await settle();
    stop();
    assert.equal(source.watching.size, 0);
    source.answers[0].resolve(played(60));
    readAgain();
    await settle();
    assert.equal(source.answers.length, 1);
    assert.deepEqual([shown, errors], [[], []]);

    // Closed while the watch was still being set up
    const late = backend();
    follow(late).stop();
    await settle();
    assert.equal(late.watching.size, 0);
    assert.equal(late.answers.length, 0);
  });

  it("are read also when they cannot be watched, and an error does not stop the next reading", async () => {
    const source = backend();
    const { shown, errors, readAgain } = follow({ ...source, watch: () => Promise.reject(new Error("no events")) });
    await settle();
    source.answers[0].reject("locked");
    await settle();
    assert.deepEqual([shown, errors], [[], ["locked"]]);
    readAgain();
    source.answers[1].resolve(played(60));
    await settle();
    assert.deepEqual(shown, [60]);
  });
});

describe("the last days", () => {
  it("begin at a midnight, today included, also across a change of the clock", () => {
    const evening = new Date(2026, 3, 10, 21, 30).getTime();
    assert.equal(startOfDay(evening), new Date(2026, 3, 10).getTime());
    assert.equal(firstOfDays(1, evening), new Date(2026, 3, 10).getTime());
    assert.equal(firstOfDays(30, evening), new Date(2026, 2, 12).getTime());
  });
});
