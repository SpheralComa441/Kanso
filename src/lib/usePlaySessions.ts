import { useEffect, useRef, useState } from "react";
import { getPlaySessions, watchPlaySessions } from "./backend";
import { followPlaySessions } from "./playSessions";
import { firstOfDays, startOfDay } from "./stats";
import type { PlaySession } from "../types/game";

const DAY_CHECK_MS = 10 * 60 * 1000;

/**
 * The play sessions, kept up to date while the component is on screen: a game may be running
 * meanwhile, or a backup may bring others. `days` is how far back to look, today included; `null`
 * is all of them. `sessions` is `null` until they are read, and `now` is when they were: what
 * "today" and "this week" are counted from.
 */
export function usePlaySessions(
  days: number | null,
  onError?: (error: unknown) => void
): { sessions: PlaySession[] | null; now: number } {
  const [state, setState] = useState<{ sessions: PlaySession[] | null; now: number }>(() => ({
    sessions: null,
    now: Date.now(),
  }));
  const report = useRef(onError);
  report.current = onError;

  useEffect(() => {
    const { readAgain, stop } = followPlaySessions(
      {
        read: () => getPlaySessions(days === null ? 0 : firstOfDays(days, Date.now())),
        watch: watchPlaySessions,
      },
      (sessions) => setState({ sessions, now: Date.now() }),
      (error) => {
        // What was read before is still better than nothing
        setState((before) => (before.sessions ? before : { ...before, sessions: [] }));
        report.current?.(error);
      }
    );

    // Kanso can stay open for days, with this page in sight and nobody playing
    let today = startOfDay(Date.now());
    const checkDay = () => {
      const day = startOfDay(Date.now());
      if (day === today) return;
      today = day;
      readAgain();
    };
    const timer = window.setInterval(checkDay, DAY_CHECK_MS);
    window.addEventListener("focus", checkDay);
    return () => {
      stop();
      window.clearInterval(timer);
      window.removeEventListener("focus", checkDay);
    };
  }, [days]);

  return state;
}
