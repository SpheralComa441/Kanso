import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { useI18n } from "../../i18n";
import { getBigPictureArt, resolveCoverUrl, watchBigPictureArt } from "../../lib/backend";
import { platformLabel, sourceOf } from "../../lib/platforms";
import type { AppConfig, BigPictureArt, DetectedGame, GameStatus } from "../../types/game";

/** What a dialog with a list asks and what it offers. */
export interface PickerOption {
  id: string;
  label: string;
  /** Something about it on the right: how many games, a state. */
  note?: string;
  chosen?: boolean;
}

export interface PickerSpec {
  title: string;
  options: PickerOption[];
  onPick: (id: string) => void;
}

export interface ConfirmSpec {
  title: string;
  text?: string;
  /** A second paragraph, smaller. */
  note?: string;
  confirmLabel: string;
  /** Nothing is lost by saying yes: it is the first choice, and not the second. */
  isHarmless?: boolean;
  onConfirm: () => void;
}

/** A page that can only be read in the browser. */
export interface BrowserSpec {
  title: string;
  text?: string;
  open: () => Promise<void>;
  /** What to say when it does not open. */
  failure: string;
}

/** What every part of Big Picture can read and do. */
export interface BigPictureValue {
  config: AppConfig;
  /** The wide picture and the logo of a game, as far as they are known. */
  artOf: (gameId: string) => BigPictureArt | null;
  /** Looks for the pictures of these games, the most urgent first. */
  wantArt: (gameIds: string[]) => void;
  isRunning: (gameId: string) => boolean;
  /** Starts a game, or opens its sheet when there is nothing to start. */
  play: (game: DetectedGame, profileId?: string | null) => void;
  install: (game: DetectedGame) => void;
  openSheet: (game: DetectedGame) => void;
  toggleFavorite: (game: DetectedGame) => void;
  setStatus: (game: DetectedGame, status: GameStatus | null) => void;
  selectLaunchProfile: (game: DetectedGame, profileId: string | null) => void;
  /** The games lined up to play next, and the way in and out of there. */
  isUpNext: (game: DetectedGame) => boolean;
  toggleUpNext: (game: DetectedGame) => void;
  pick: (spec: PickerSpec) => void;
  confirm: (spec: ConfirmSpec) => void;
  /** Opens a page in the browser, after saying that the controller does not reach there. */
  openInBrowser: (spec: BrowserSpec) => void;
  /** Nothing moves: the user asked for it, or a game is in front. */
  still: boolean;
  /** Where a page draws what goes over everything (`null` for the instant before it is there). */
  overlay: HTMLElement | null;
}

export const BigPictureContext = createContext<BigPictureValue | null>(null);

export function useBigPicture(): BigPictureValue {
  const value = useContext(BigPictureContext);
  if (!value) throw new Error("useBigPicture outside Big Picture");
  return value;
}

/** From this height in real pixels up, the smaller wide pictures (620 lines) look soft. */
const LARGE_ART_FROM = 1000;

/**
 * After how long a game that lacks a picture is worth asking for again: a little more than the
 * backend waits when a service did not answer, as with a network that was not up yet.
 */
const ASK_AGAIN_MS = 200_000;

/**
 * The pictures found so far, and the way to ask for more. A game is asked for once, or again
 * now and then while it lacks something: whether to look for it is up to the backend.
 */
export function useBigArt(): Pick<BigPictureValue, "artOf" | "wantArt"> {
  const [art, setArt] = useState<ReadonlyMap<string, BigPictureArt>>(new Map());
  const asked = useRef(new Map<string, number>());
  const complete = useRef(new Set<string>());
  const add = useCallback((found: BigPictureArt[]) => {
    for (const one of found) {
      if (one.hero && one.logo) complete.current.add(one.gameId);
      // A logo kept until now may turn out to be an empty one
      else complete.current.delete(one.gameId);
    }
    if (found.length > 0) setArt((known) => new Map([...known, ...found.map((one) => [one.gameId, one] as const)]));
  }, []);

  useEffect(() => {
    let stop: (() => void) | null = null;
    let gone = false;
    watchBigPictureArt((one) => add([one]))
      .then((stopWatching) => {
        if (gone) stopWatching();
        else stop = stopWatching;
      })
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  }, [add]);

  const wantArt = useCallback(
    (gameIds: string[]) => {
      const now = Date.now();
      const missing = gameIds.filter(
        (id) => !complete.current.has(id) && now - (asked.current.get(id) ?? 0) > ASK_AGAIN_MS
      );
      if (missing.length === 0) return;
      missing.forEach((id) => asked.current.set(id, now));
      const large = window.screen.height * window.devicePixelRatio > LARGE_ART_FROM;
      getBigPictureArt(missing, large)
        .then(add)
        // Without them the cover stands in; the next time they are wanted they are asked for again
        .catch(() => missing.forEach((id) => asked.current.delete(id)));
    },
    [add]
  );
  const artOf = useCallback((gameId: string) => art.get(gameId) ?? null, [art]);
  return useMemo(() => ({ artOf, wantArt }), [artOf, wantArt]);
}

export function coverOf(game: DetectedGame): string | null {
  return resolveCoverUrl(game.coverPath, game.updatedAt);
}

/** How long a game was played. From ten hours up the minutes say nothing from the sofa. */
export function roundPlaytime(minutes: number): number {
  return minutes >= 600 ? Math.round(minutes / 60) * 60 : minutes;
}

/**
 * The line about a game: where it is from, how long and when it was played, what was unlocked.
 * `brief`: only where it is from, and that it is not on disk.
 */
export function useFacts(): (game: DetectedGame, brief?: boolean) => string[] {
  const { t, duration, relativePast, number } = useI18n();
  return (game, brief = false) => {
    const facts = [platformLabel(sourceOf(game), t)];
    if (!game.isInstalled) facts.push(t("game.notInstalled"));
    if (brief) return facts;
    const minutes = game.playtimeMinutes ?? 0;
    if (minutes > 0) facts.push(duration(roundPlaytime(minutes)));
    if (game.lastPlayedAt) facts.push(t("big.played", { when: relativePast(game.lastPlayedAt) }));
    if ((game.achievementsTotal ?? 0) > 0) {
      facts.push(
        t("big.achievements", {
          unlocked: number(game.achievementsUnlocked ?? 0),
          total: number(game.achievementsTotal ?? 0),
        })
      );
    }
    return facts;
  };
}
