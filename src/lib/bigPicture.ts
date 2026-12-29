/**
 * What Big Picture decides without drawing: which command a button or a key is, which games
 * are on its Home and in which rows, where a jump by letter lands, the keys of its on-screen
 * keyboard. No React and no Tauri here: plain functions, tested on their own
 * (tests/web/bigPicture.test.ts).
 */
import type { Achievement, Deal, DetectedGame, PcVolume } from "../types/game";
import type { Direction, PadButton, PadEvent } from "./gamepad";

export type BigCommand =
  | { type: "move"; direction: Direction; repeat: boolean }
  /**
   * `details`: more about what is selected. `search`: look for a game. `filters`: from anywhere
   * in a list to the controls over it, and back.
   */
  | { type: "confirm" | "back" | "search" | "details" | "filters" | "menu" }
  /** The page before or after (Home, Library, Store). */
  | { type: "page"; delta: -1 | 1 }
  /** The next letter of a list, or a screenful. */
  | { type: "jump"; delta: -1 | 1 };

const PAD_COMMANDS: Partial<Record<PadButton, BigCommand>> = {
  a: { type: "confirm" },
  b: { type: "back" },
  x: { type: "search" },
  y: { type: "details" },
  lb: { type: "page", delta: -1 },
  rb: { type: "page", delta: 1 },
  lt: { type: "jump", delta: -1 },
  rt: { type: "jump", delta: 1 },
  view: { type: "filters" },
  menu: { type: "menu" },
};

export function commandOfPad(event: PadEvent): BigCommand | null {
  if (event.type === "direction") return { type: "move", direction: event.direction, repeat: event.repeat };
  return event.type === "press" ? (PAD_COMMANDS[event.button] ?? null) : null;
}

/** The part of a keyboard event that decides. */
export interface KeyPress {
  key: string;
  code: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  repeat: boolean;
}

// Letters by their place on the keyboard, so that they work on layouts with other letters
const KEY_COMMANDS: Record<string, BigCommand> = {
  KeyF: { type: "search" },
  KeyI: { type: "details" },
  KeyM: { type: "menu" },
  KeyR: { type: "filters" },
  KeyQ: { type: "page", delta: -1 },
  KeyE: { type: "page", delta: 1 },
};

const NAMED_KEYS: Record<string, BigCommand> = {
  ArrowUp: { type: "move", direction: "up", repeat: false },
  ArrowDown: { type: "move", direction: "down", repeat: false },
  ArrowLeft: { type: "move", direction: "left", repeat: false },
  ArrowRight: { type: "move", direction: "right", repeat: false },
  Enter: { type: "confirm" },
  " ": { type: "confirm" },
  Escape: { type: "back" },
  ContextMenu: { type: "menu" },
  PageUp: { type: "jump", delta: -1 },
  PageDown: { type: "jump", delta: 1 },
};

/**
 * Keys Big Picture leaves alone: the full-screen one belongs to who opened it, the ones with Alt
 * to the system. On a Mac so do the ones with Cmd (⌘Q, ⌘H): the menu bar gets them only when
 * nobody here takes them. ⌘K is the search.
 */
export function isKeyOfOthers(press: KeyPress, mac: boolean): boolean {
  return press.key === "F11" || press.altKey || (mac && press.metaKey && press.code !== "KeyK");
}

export function commandOfKey(press: KeyPress): BigCommand | null {
  if (press.altKey) return null;
  if (press.ctrlKey || press.metaKey) return press.code === "KeyK" && !press.repeat ? { type: "search" } : null;
  const command = NAMED_KEYS[press.key] ?? KEY_COMMANDS[press.code] ?? null;
  if (!command || !press.repeat) return command;
  // A key kept down moves on; it does not confirm, go back or open anything twice
  if (command.type === "move") return { ...command, repeat: true };
  return command.type === "jump" ? command : null;
}

/** Says that two commands are the same one, whatever they came from. */
export function commandKey(command: BigCommand): string {
  if (command.type === "move") return command.direction;
  return "delta" in command ? `${command.type}${command.delta}` : command.type;
}

/* ------------------------------------------------------------------- home */

/** The rows of Home, in the order they are in. */
export type HomeRowId = "recent" | "upNext" | "favorites" | "mostPlayed" | "library" | "deals";

/** A row has games or deals in it: one with nothing is not there. */
export interface HomeRow {
  id: HomeRowId;
  games: DetectedGame[];
  deals: Deal[];
}

/** The rows that are also a part of the desktop's Home, by the name of that part. */
const DESKTOP_PARTS: Partial<Record<HomeRowId, string>> = {
  recent: "resume",
  upNext: "upNext",
  mostPlayed: "mostPlayed",
  deals: "recommendations",
};
/** As many as one goes through without tiring; the Library has them all. */
const ROW_MAX = 12;
/** With fewer different games than this on Home, a last row lists others from the library. */
const HOME_FILL = 12;

/**
 * The rows of Home: the games played last that are still on disk, the ones the user lined up to
 * play next, the favourites, the ones played most; then, while these show few games, others that
 * are on disk; last, the deals the stores have for the user. A game can be in more than one row.
 * `games`: the ones not hidden. `hidden`: the parts the user left out of Home.
 */
export function homeRows(
  games: readonly DetectedGame[],
  upNext: readonly string[],
  hidden: readonly string[] = [],
  deals: readonly Deal[] = []
): HomeRow[] {
  const byLastPlayed = (a: DetectedGame, b: DetectedGame) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0);
  const byId = new Map(games.map((game) => [game.id, game]));
  const rows: HomeRow[] = [];
  const isLeftOut = (id: HomeRowId) => hidden.includes(DESKTOP_PARTS[id] ?? "");
  const add = (id: HomeRowId, list: DetectedGame[]) => {
    if (list.length > 0 && !isLeftOut(id)) rows.push({ id, games: list.slice(0, ROW_MAX), deals: [] });
  };
  add("recent", games.filter((game) => game.isInstalled && game.lastPlayedAt !== null).sort(byLastPlayed));
  add("upNext", upNext.flatMap((id) => byId.get(id) ?? []));
  add(
    "favorites",
    games.filter((game) => game.isFavorite).sort((a, b) => Number(b.isInstalled) - Number(a.isInstalled) || byLastPlayed(a, b))
  );
  add(
    "mostPlayed",
    games
      .filter((game) => (game.playtimeMinutes ?? 0) > 0)
      .sort((a, b) => (b.playtimeMinutes ?? 0) - (a.playtimeMinutes ?? 0))
  );
  const shown = new Set(rows.flatMap((row) => row.games.map((game) => game.id)));
  if (shown.size < HOME_FILL) {
    const others = games.filter((game) => game.isInstalled && !shown.has(game.id));
    // Nothing on disk at all: what there is in the library is still worth showing
    add("library", (others.length > 0 || rows.length > 0 ? others : [...games]).slice(0, HOME_FILL - shown.size));
  }
  if (deals.length > 0 && !isLeftOut("deals")) rows.push({ id: "deals", games: [], deals: deals.slice(0, ROW_MAX) });
  return rows;
}

/** The games on Home, each once, in the order one meets them. */
export function homeGames(rows: readonly HomeRow[]): DetectedGame[] {
  return [...new Map(rows.flatMap((row) => row.games.map((game) => [game.id, game] as const))).values()];
}

/** Where one is on Home, and where one was in each of its rows. */
export interface HomePlace {
  row: HomeRowId | null;
  /** What was selected, a game, a deal or one of the things that close the row, and its place. */
  at: Partial<Record<HomeRowId, { id: string; index: number }>>;
}

export const FIRST_HOME_PLACE: HomePlace = { row: null, at: {} };

/**
 * The place in a row: what was selected wherever it is now, or what took its place. `closing`:
 * what comes after the games of the row, by id.
 */
export function placeInRow({ id, games, deals }: HomeRow, place: HomePlace, closing: readonly string[]): number {
  const spot = place.at[id];
  if (!spot) return 0;
  const listed = [...games, ...deals].map((one) => one.id);
  const found = [...listed, ...closing].indexOf(spot.id);
  return found >= 0 ? found : Math.min(spot.index, listed.length - 1);
}

/** The row one is in; the first one when that row is gone. */
export function rowOfPlace(rows: readonly HomeRow[], place: HomePlace): number {
  return Math.max(0, rows.findIndex((row) => row.id === place.row));
}

/** After how many minutes the screensaver can be told to start; 0 for never. */
export const SCREENSAVER_CHOICES: readonly number[] = [0, 2, 5, 10, 20, 30];

/**
 * Where the clock of the screensaver is during a slide, in percent of the screen: it goes
 * around all of it, so that nothing is burned into an OLED screen.
 */
export function clockPlace(slide: number): { left: number; top: number } {
  return { left: 6 + ((slide * 37) % 54), top: 9 + ((slide * 23) % 61) };
}

/* ---------------------------------------------------------------- library */

/** The letter a title is filed under; "#" for digits and signs. */
export function letterOf(title: string): string {
  const first = title.trim().normalize("NFD").replace(/\p{M}/gu, "").charAt(0).toUpperCase();
  return /\p{L}/u.test(first) ? first : "#";
}

/**
 * Where a jump by letter lands in a list sorted by title: on the first title of the next
 * letter, or on the first of this letter and then of the one before, as in a dictionary.
 */
export function jumpByLetter(titles: readonly string[], from: number, delta: -1 | 1): number {
  if (titles.length === 0) return 0;
  const at = Math.min(Math.max(from, 0), titles.length - 1);
  const letter = letterOf(titles[at]);
  if (delta === 1) {
    for (let i = at + 1; i < titles.length; i += 1) if (letterOf(titles[i]) !== letter) return i;
    return titles.length - 1;
  }
  let start = at;
  while (start > 0 && letterOf(titles[start - 1]) === letter) start -= 1;
  if (start < at || start === 0) return start;
  const before = letterOf(titles[start - 1]);
  start -= 1;
  while (start > 0 && letterOf(titles[start - 1]) === before) start -= 1;
  return start;
}

/**
 * Where a step lands in a grid read by rows: `null` when it leaves the grid. Going down from
 * the row before last lands on the last game when the last row is shorter.
 */
export function stepInGrid(index: number, count: number, columns: number, direction: Direction): number | null {
  const column = index % columns;
  switch (direction) {
    case "left":
      return column > 0 ? index - 1 : null;
    case "right":
      return column < columns - 1 && index + 1 < count ? index + 1 : null;
    case "up":
      return index >= columns ? index - columns : null;
    case "down": {
      if (index + columns < count) return index + columns;
      const lastRow = Math.floor((count - 1) / columns);
      return Math.floor(index / columns) < lastRow ? count - 1 : null;
    }
  }
}

/**
 * What a search found, by how likely it is what one was after: the titles that begin with the
 * words, those that have them further on, then the games found by genre, tag or notes. In each
 * group the order stays the one of the list.
 */
export function likeliestFirst<T extends { title: string }>(games: readonly T[], query: string): T[] {
  const wanted = query.trim().toLowerCase();
  if (!wanted) return [...games];
  const groups: [T[], T[], T[]] = [[], [], []];
  for (const game of games) {
    const title = game.title.toLowerCase();
    groups[title.startsWith(wanted) ? 0 : title.includes(wanted) ? 1 : 2].push(game);
  }
  return groups.flat();
}

/* ------------------------------------------------------------ achievements */

/**
 * The two achievements worth pointing out: the locked one that most players have, and among the
 * unlocked ones the one that fewest have. Only those whose share is known count.
 */
export function achievementHighlights(items: readonly Achievement[]): {
  easiest: Achievement | null;
  rarest: Achievement | null;
} {
  const known = items.filter((one) => one.globalPercent !== null);
  const share = (one: Achievement) => one.globalPercent ?? 0;
  const first = (list: Achievement[], order: (a: Achievement, b: Achievement) => number) => list.sort(order)[0] ?? null;
  return {
    // As easy as another, the one that is further along
    easiest: first(known.filter((one) => !one.unlocked), (a, b) => share(b) - share(a) || (b.progress ?? 0) - (a.progress ?? 0)),
    rarest: first(known.filter((one) => one.unlocked), (a, b) => share(a) - share(b) || (b.unlockedAt ?? 0) - (a.unlockedAt ?? 0)),
  };
}

/* --------------------------------------------------------------- keyboard */

export type KeyboardLayout = "latin" | "cyrillic";

/** The rows of the on-screen keyboard, one character per key. */
export const KEYBOARD_ROWS: Record<KeyboardLayout, readonly string[]> = {
  latin: ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-:."],
  cyrillic: ["1234567890-", "йцукенгшщзх", "фывапролджэ", "ячсмитьбюъё"],
};

/* ----------------------------------------------------------------- volume */

const VOLUME_STEP = 5;

/**
 * The volume one step up or down, on the round numbers. Turning it up is also how one hears
 * again; turning it down is not.
 */
export function stepVolume({ percent, muted }: PcVolume, direction: "left" | "right"): PcVolume {
  const step = percent / VOLUME_STEP;
  return direction === "right"
    ? { percent: Math.min(100, (Math.floor(step) + 1) * VOLUME_STEP), muted: false }
    : { percent: Math.max(0, (Math.ceil(step) - 1) * VOLUME_STEP), muted };
}
