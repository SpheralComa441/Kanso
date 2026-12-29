// What Kanso takes for granted about the system it runs on, for Windows and for the Mac: run
// with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import { withMacPaths } from "../../src/lib/previewData.ts";
import { featuresOf, isMac, platformOf, SCANNABLE_PLATFORMS } from "../../src/lib/platform.ts";
import { canInstall, uninstallMode } from "../../src/lib/platforms.ts";
import type { DetectedGame } from "../../src/types/game.ts";

function game(platform: string, more: Partial<DetectedGame> = {}): DetectedGame {
  return { platform, platformAppId: "123", isInstalled: true, launchUri: null, ...more } as DetectedGame;
}

describe("the system Kanso runs on", () => {
  it("is what the webview says", () => {
    assert.equal(platformOf("MacIntel", null), "mac");
    assert.equal(platformOf("Win32", null), "windows");
    assert.equal(platformOf("Linux x86_64", null), "windows");
    assert.equal(platformOf("", null), "windows");
  });

  it("can be chosen by the address in the browser preview", () => {
    assert.equal(platformOf("Win32", "?platform=mac"), "mac");
    assert.equal(platformOf("MacIntel", "?big-picture&platform=windows"), "windows");
    assert.equal(platformOf("MacIntel", "?platform=amiga"), "mac");
    assert.equal(platformOf("Win32", ""), "windows");
  });

  it("is not a Mac outside a page, so that every test names the system it means", () => {
    assert.equal(isMac, false);
  });
});

describe("what each system can do", () => {
  it("is everything on Windows, as it always was", () => {
    const windows = featuresOf("windows");
    assert.deepEqual(windows.scanners, [...SCANNABLE_PLATFORMS]);
    assert.equal(windows.scanners.length, 14);
    assert.equal(windows.os, "windows");
    assert.ok(windows.dlss && windows.guideButton && windows.gamePass);
  });

  it("leaves out on a Mac what only Windows has", () => {
    const mac = featuresOf("mac");
    assert.deepEqual(mac.scanners, [
      "steam",
      "epic",
      "gog",
      "ea",
      "Battle.net",
      "riot",
      "emulators",
      "customFolders",
      "customExecutables",
    ]);
    assert.equal(mac.os, "macos");
    assert.ok(!mac.dlss && !mac.guideButton && !mac.gamePass);
  });
});

describe("games of a store with no client for the Mac", () => {
  it("are installed and removed on Windows only", () => {
    const xbox = game("xbox", { platformAppId: "Microsoft.Game_8wekyb3d8bbwe!App" });
    assert.notEqual(uninstallMode(xbox, false), null);
    assert.equal(uninstallMode(xbox, true), null);

    const ubisoft = game("ubisoft", { launchUri: "uplay://launch/123/0" });
    assert.notEqual(uninstallMode(ubisoft, false), null);
    assert.equal(uninstallMode(ubisoft, true), null);
    assert.equal(canInstall({ ...ubisoft, isInstalled: false }, false), true);
    assert.equal(canInstall({ ...ubisoft, isInstalled: false }, true), false);
  });

  it("do not change the others", () => {
    for (const mac of [false, true]) {
      assert.equal(uninstallMode(game("steam"), mac), "uninstall");
      assert.equal(canInstall(game("steam", { isInstalled: false }), mac), true);
    }
  });
});

describe("the samples of the browser preview", () => {
  it("have the paths of a Mac on a Mac", () => {
    assert.deepEqual(
      withMacPaths([
        { title: "PCSX2: 2.4", exePath: "C:\\Program Files\\PCSX2\\pcsx2-qt.exe", folders: [] },
        { title: "Hades", exePath: null, folders: [{ path: "D:\\Roms\\PSX" }] },
      ]),
      [
        { title: "PCSX2: 2.4", exePath: "/Applications/PCSX2/pcsx2-qt.app", folders: [] },
        { title: "Hades", exePath: null, folders: [{ path: "/Volumes/Games/Roms/PSX" }] },
      ]
    );
  });
});
