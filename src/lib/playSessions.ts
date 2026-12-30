import type { PlaySession } from "../types/game";

/** Where the play sessions come from: the backend, or a stand-in in the tests. */
export interface PlaySessionSource {
  read: () => Promise<PlaySession[]>;
  /** Calls back whenever sessions were written; resolves to the function that stops watching. */
  watch: (onWritten: () => void) => Promise<() => void>;
}

/**
 * Reads the play sessions now and again whenever some are written, until `stop` is called.
 * `readAgain` is for a reason of the caller's own.
 */
export function followPlaySessions(
  source: PlaySessionSource,
  onRead: (sessions: PlaySession[]) => void,
  onError: (error: unknown) => void
): { readAgain: () => void; stop: () => void } {
  let stopped = false;
  let asked = 0;
  let shown = 0;
  let unwatch: (() => void) | null = null;

  const readAgain = () => {
    if (stopped) return;
    asked += 1;
    const turn = asked;
    source.read().then(
      (sessions) => {
        // An answer that comes after a newer one has nothing to add
        if (stopped || turn < shown) return;
        shown = turn;
        onRead(sessions);
      },
      (error) => {
        if (!stopped) onError(error);
      }
    );
  };

  source
    .watch(readAgain)
    .then((stopWatching) => {
      if (stopped) stopWatching();
      else unwatch = stopWatching;
    })
    // Without news of what is written there is still what was written so far
    .catch(() => {})
    // Only now, so that nothing written between the first reading and the watch is missed
    .then(readAgain);

  return {
    readAgain,
    stop: () => {
      stopped = true;
      unwatch?.();
    },
  };
}
