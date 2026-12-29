/**
 * What the path of a program says: whether it can be one, what the game is called, which folder
 * is its own. The backend decides again when a game is added, by the same rules
 * (kanso-core/src/scanner/standalone.rs). On a Mac a program is mostly an app, a folder that
 * ends in `.app`. The system is a parameter, so that the tests run the rules of both.
 */
import { isMac } from "./platform.ts";

export function isUncPath(path: string): boolean {
  return /^[\\/]{2}/.test(path.trim());
}

/** A path as either system writes them: settings travel between a PC and a Mac in a backup. */
export function isAbsoluteLocalPath(path: string): boolean {
  const t = path.trim();
  if (!t || isUncPath(t) || /[\u0000-\u001F\u007F]/.test(t)) return false;
  if (/^[A-Za-z]:[\\/]/.test(t)) return true;
  return t.startsWith("/");
}

/** Whether a path the user typed can lead somewhere on this system. */
export function isLocalPathHere(path: string, mac = isMac): boolean {
  return isAbsoluteLocalPath(path) && (!mac || path.trim().startsWith("/"));
}

/**
 * Whether the user can mean a game's program by it: an `.exe`, or on a Mac an app or any program
 * but those of Windows. What the file really is, only the backend can tell.
 */
export function isProgramPath(path: string, mac = isMac): boolean {
  const trimmed = path.trim();
  if (trimmed.length > 520 || !isLocalPathHere(trimmed, mac)) return false;
  if (mac) return trimmed.replace(/\/+$/, "") !== "" && !/\.exe\/*$/i.test(trimmed);
  const fileName = trimmed.split(/[\\/]/).pop() ?? "";
  return /\.exe$/i.test(fileName) && fileName.slice(0, -4).trim().length > 0;
}

const GENERIC_BIN_DIRS = new Set([
  "bin",
  "binaries",
  "win64",
  "win32",
  "x64",
  "x86",
  "release",
  "game",
  "retail",
]);

const CONTAINER_DIRS = new Set([
  "desktop",
  "downloads",
  "documents",
  "games",
  "giochi",
  "juegos",
  "program files",
  "program files (x86)",
  "programs",
  "apps",
  "software",
  "portable",
  "indie",
  "users",
  "home",
  "public",
  "tmp",
  "temp",
  "roms",
]);

/** The same for the folders macOS keeps its apps in. */
const MAC_CONTAINER_DIRS = new Set(["applications", "utilities", "volumes"]);

const GENERIC_EXE_STEMS = new Set([
  "game",
  "launcher",
  "play",
  "start",
  "run",
  "main",
  "client",
  "shipping",
  "application",
  "app",
  "bin",
  "win64",
  "win32",
]);

/** How the builds for each system may end their name, which is not part of the game's. */
const BUILD_SUFFIXES = ["-Win64-Shipping", "-Win32-Shipping", "_Win64_Shipping"];
const MAC_BUILD_SUFFIXES = ["-Mac-Shipping", "-macOS", "_macOS", "-Mac", "_Mac", "-OSX", "_OSX"];

function prettifyName(name: string): string {
  const replaced = !name.includes(" ") && name.includes("_") ? name.replace(/_/g, " ") : name;
  return replaced.trim().split(/\s+/).filter(Boolean).join(" ");
}

function prettifyStem(stem: string, mac: boolean): string {
  const suffix = (mac ? MAC_BUILD_SUFFIXES : BUILD_SUFFIXES).find(
    (end) => stem.length > end.length && stem.toLowerCase().endsWith(end.toLowerCase())
  );
  return prettifyName(suffix ? stem.slice(0, -suffix.length) : stem);
}

interface ProgramPath {
  parts: string[];
  /** Where the program is among them: on a Mac, the app it is inside of. */
  at: number;
}

function programIn(path: string, mac: boolean): ProgramPath {
  const parts = path.trim().split(/[\\/]+/).filter(Boolean);
  const app = mac ? parts.findIndex((part) => /.\.app$/i.test(part)) : -1;
  return { parts, at: app >= 0 ? app : parts.length - 1 };
}

/** The name of the program, or of the app it is in, without `.exe` or `.app`. */
export function programName(path: string, mac = isMac): string {
  const { parts, at } = programIn(path, mac);
  return (parts[at] ?? "").replace(mac ? /\.app$/i : /\.exe$/i, "");
}

/** The folder of the program that can only be its game's, by its place in `parts`; -1 if none. */
function ownFolder({ parts, at }: ProgramPath, mac: boolean): number {
  let dir = at - 1;
  while (dir >= 0 && GENERIC_BIN_DIRS.has(parts[dir].toLowerCase())) dir -= 1;
  if (dir < 0) return -1;
  const name = parts[dir].toLowerCase();
  if (/^[a-z]:$/.test(name) || CONTAINER_DIRS.has(name)) return -1;
  if (!mac) return dir;
  // A home folder and a whole disk hold everybody's: /Users/name, /Volumes/Games
  const isShared = dir === 1 && ["users", "volumes"].includes(parts[0].toLowerCase());
  return isShared || MAC_CONTAINER_DIRS.has(name) ? -1 : dir;
}

export function suggestTitle(path: string, mac = isMac): string {
  const program = programIn(path, mac);
  const stem = prettifyStem(programName(path, mac), mac);
  const dir = ownFolder(program, mac);
  const folder = dir >= 0 ? program.parts[dir] : "";
  if (!stem || GENERIC_EXE_STEMS.has(stem.toLowerCase())) {
    return prettifyName(folder) || stem || folder;
  }
  return stem;
}

/** The folder a game added by its program is in, or its app; empty when other games are there too. */
export function gameFolder(path: string, mac = isMac): string {
  const program = programIn(path, mac);
  const { parts, at } = program;
  const isApp = mac && /\.app$/i.test(parts[at] ?? "");
  const last = isApp ? at : ownFolder(program, mac);
  if (last < 0) return "";
  const prefix = /^[\\/]/.test(path.trim()) ? "/" : "";
  return prefix + parts.slice(0, last + 1).join(path.includes("\\") ? "\\" : "/");
}
