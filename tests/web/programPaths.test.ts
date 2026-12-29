// What Kanso reads in the path of a program, by the rules of Windows and by those of the Mac:
// run with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import {
  gameFolder,
  isLocalPathHere,
  isProgramPath,
  programName,
  suggestTitle,
} from "../../src/lib/programPaths.ts";

const WINDOWS = false;
const MAC = true;

describe("a path the user types", () => {
  it("is a full path of this system", () => {
    assert.equal(isLocalPathHere("D:\\Games\\Celeste", WINDOWS), true);
    assert.equal(isLocalPathHere("/Users/name/Games", MAC), true);
    assert.equal(isLocalPathHere("D:\\Games\\Celeste", MAC), false);
    for (const system of [WINDOWS, MAC]) {
      assert.equal(isLocalPathHere("Games/Celeste", system), false);
      assert.equal(isLocalPathHere("", system), false);
      assert.equal(isLocalPathHere("/Games/Cel\u0000este", system), false);
    }
  });

  it("is never one of the network", () => {
    for (const system of [WINDOWS, MAC]) {
      assert.equal(isLocalPathHere("\\\\nas\\games\\celeste.exe", system), false);
      assert.equal(isLocalPathHere("//nas/games/Celeste.app", system), false);
      assert.equal(isProgramPath("//nas/games/Celeste.app", system), false);
    }
  });
});

describe("a game's program", () => {
  it("is an .exe on Windows", () => {
    assert.equal(isProgramPath("D:\\Games\\Celeste\\Celeste.exe", WINDOWS), true);
    assert.equal(isProgramPath("D:\\Games\\Celeste\\CELESTE.EXE", WINDOWS), true);
    assert.equal(isProgramPath("D:\\Games\\Celeste", WINDOWS), false);
    assert.equal(isProgramPath("D:\\Games\\.exe", WINDOWS), false);
    assert.equal(isProgramPath("/Applications/Celeste.app", WINDOWS), false);
  });

  it("is an app on a Mac, or a program with no ending, never an .exe", () => {
    assert.equal(isProgramPath("/Applications/Celeste.app", MAC), true);
    assert.equal(isProgramPath("/Applications/Celeste.app/", MAC), true);
    assert.equal(isProgramPath("/Users/name/Games/nethack", MAC), true);
    assert.equal(isProgramPath("/Users/name/Games/Celeste.exe", MAC), false);
    assert.equal(isProgramPath("/", MAC), false);
    assert.equal(isProgramPath(`/${"a".repeat(521)}`, MAC), false);
  });

  it("is called without its ending", () => {
    assert.equal(programName("C:\\Tools\\Dolphin.exe", WINDOWS), "Dolphin");
    assert.equal(programName("/Applications/Dolphin.app", MAC), "Dolphin");
    assert.equal(programName("/Applications/Dolphin.app/Contents/MacOS/dolphin-emu", MAC), "Dolphin");
    assert.equal(programName("/opt/homebrew/bin/mgba", MAC), "mgba");
  });
});

describe("the title suggested for a game", () => {
  it("comes from the .exe, or from its folder when the name says nothing", () => {
    assert.equal(suggestTitle("D:\\Games\\Celeste\\Celeste.exe", WINDOWS), "Celeste");
    assert.equal(suggestTitle("D:\\Games\\Hollow_Knight\\hollow_knight.exe", WINDOWS), "hollow knight");
    assert.equal(suggestTitle("D:\\Games\\Tunic\\Binaries\\Win64\\Game.exe", WINDOWS), "Tunic");
    assert.equal(suggestTitle("D:\\Games\\Stray\\Stray-Win64-Shipping.exe", WINDOWS), "Stray");
    assert.equal(suggestTitle("D:\\Games\\launcher.exe", WINDOWS), "launcher");
  });

  it("comes from the app, without .app", () => {
    assert.equal(suggestTitle("/Applications/Hollow Knight.app", MAC), "Hollow Knight");
    assert.equal(suggestTitle("/Applications/Hollow Knight.app/", MAC), "Hollow Knight");
    assert.equal(suggestTitle("/Applications/Stray-Mac-Shipping.app", MAC), "Stray");
    assert.equal(suggestTitle("/Applications/Celeste.app/Contents/MacOS/Celeste", MAC), "Celeste");
  });

  it("comes from the folder of an app whose name says nothing, unless everything is kept there", () => {
    assert.equal(suggestTitle("/Users/name/Games/Tunic/Game.app", MAC), "Tunic");
    assert.equal(suggestTitle("/Applications/Tunic/Launcher.app", MAC), "Tunic");
    assert.equal(suggestTitle("/Applications/Launcher.app", MAC), "Launcher");
    assert.equal(suggestTitle("/Users/name/Launcher.app", MAC), "Launcher");
    assert.equal(suggestTitle("/Volumes/Backup/Launcher.app", MAC), "Launcher");
  });
});

describe("the folder of a game added by its program", () => {
  it("is the one that holds the .exe, not its bin folder and not the one of every game", () => {
    assert.equal(gameFolder("D:\\Games\\Tunic\\Binaries\\Win64\\Tunic.exe", WINDOWS), "D:\\Games\\Tunic");
    assert.equal(gameFolder("D:\\Games\\Tunic.exe", WINDOWS), "");
    assert.equal(gameFolder("D:\\Tunic.exe", WINDOWS), "");
  });

  it("is the app itself on a Mac", () => {
    assert.equal(gameFolder("/Applications/Celeste.app", MAC), "/Applications/Celeste.app");
    assert.equal(gameFolder("/Applications/Celeste.app/Contents/MacOS/Celeste", MAC), "/Applications/Celeste.app");
    assert.equal(gameFolder("/Users/name/Games/nethack/bin/nethack", MAC), "/Users/name/Games/nethack");
    assert.equal(gameFolder("/Users/name/nethack", MAC), "");
  });
});
