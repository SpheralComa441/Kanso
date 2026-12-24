/**
 * What Big Picture decides without drawing: which command a button or a key is, which games
 * are on its Home and in which order, where a jump by letter lands, the keys of its on-screen
 * keyboard. No React and no Tauri here: plain functions, tested on their own
 * (tests/web/bigPicture.test.ts).
 */
import type { DetectedGame } from "../types/game";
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

/** Why a game is on the row of Home. */
export type HomeGroup = "recent" | "upNext" | "favorites" | "library";

export interface HomeEntry {
  game: DetectedGame;
  group: HomeGroup;
}

const MAX_RECENT = 10;
const MAX_FAVORITES = 10;
/** With fewer games than this, the row is filled from the library. */
const HOME_FILL = 12;

/**
 * The games on the row of Home, each once: the ones played last that are still on disk, the
 * ones the user lined up to play next, the favourites; then, while there are few, the others
 * that are on disk. `games`: the ones not hidden.
 */
export function homeEntries(games: readonly DetectedGame[], upNext: readonly string[]): HomeEntry[] {
  const entries: HomeEntry[] = [];
  const seen = new Set<string>();
  const add = (group: HomeGroup, list: readonly (DetectedGame | undefined)[], most: number) => {
    let added = 0;
    for (const game of list) {
      if (!game || seen.has(game.id)) continue;
      if (added >= most) return;
      seen.add(game.id);
      entries.push({ game, group });
      added += 1;
    }
  };
  const byLastPlayed = (a: DetectedGame, b: DetectedGame) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0);
  const byId = new Map(games.map((game) => [game.id, game]));
  add("recent", games.filter((game) => game.isInstalled && game.lastPlayedAt !== null).sort(byLastPlayed), MAX_RECENT);
  add("upNext", upNext.map((id) => byId.get(id)), upNext.length);
  add(
    "favorites",
    games.filter((game) => game.isFavorite).sort((a, b) => Number(b.isInstalled) - Number(a.isInstalled) || byLastPlayed(a, b)),
    MAX_FAVORITES
  );
  add("library", games.filter((game) => game.isInstalled), Math.max(0, HOME_FILL - entries.length));
  // Nothing on disk at all: what there is in the library is still worth showing
  if (entries.length === 0) add("library", games, HOME_FILL);
  return entries;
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

/* --------------------------------------------------------------- keyboard */

export type KeyboardLayout = "latin" | "cyrillic";

/** The rows of the on-screen keyboard, one character per key. */
export const KEYBOARD_ROWS: Record<KeyboardLayout, readonly string[]> = {
  latin: ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-:."],
  cyrillic: ["1234567890-", "йцукенгшщзх", "фывапролджэ", "ячсмитьбюъё"],
};
