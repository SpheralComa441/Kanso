// What Big Picture decides without drawing: run with `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import {
  achievementHighlights,
  clockPlace,
  commandKey,
  commandOfKey,
  commandOfPad,
  FIRST_HOME_PLACE,
  homeGames,
  homeRows,
  isKeyOfOthers,
  jumpByLetter,
  KEYBOARD_ROWS,
  letterOf,
  likeliestFirst,
  placeInRow,
  rowOfPlace,
  SCREENSAVER_CHOICES,
  stepInGrid,
  stepVolume,
  type HomePlace,
  type KeyPress,
} from "../../src/lib/bigPicture.ts";
import { SOUND_NOTES } from "../../src/lib/bigPictureSounds.ts";
import type { Achievement, Deal, DetectedGame } from "../../src/types/game.ts";

function key(code: string, name = code, more: Partial<KeyPress> = {}): KeyPress {
  return { key: name, code, ctrlKey: false, metaKey: false, altKey: false, repeat: false, ...more };
}

function game(id: string, more: Partial<DetectedGame> = {}): DetectedGame {
  return { id, title: id, isInstalled: true, isFavorite: false, lastPlayedAt: null, playtimeMinutes: null, ...more } as DetectedGame;
}

describe("commands", () => {
  it("gives the same command from the pad and from the keyboard", () => {
    const pairs: [Parameters<typeof commandOfPad>[0], KeyPress][] = [
      [{ type: "press", button: "a", pad: 0 }, key("Enter")],
      [{ type: "press", button: "b", pad: 0 }, key("Escape")],
      [{ type: "press", button: "menu", pad: 0 }, key("KeyM", "m")],
      [{ type: "press", button: "view", pad: 0 }, key("KeyR", "r")],
      [{ type: "press", button: "rb", pad: 0 }, key("KeyE", "e")],
      [{ type: "press", button: "lt", pad: 0 }, key("PageUp")],
      [{ type: "direction", direction: "left", repeat: false, pad: 0 }, key("ArrowLeft")],
    ];
    for (const [pad, press] of pairs) {
      const fromPad = commandOfPad(pad);
      const fromKey = commandOfKey(press);
      assert.ok(fromPad && fromKey);
      assert.equal(commandKey(fromPad), commandKey(fromKey));
    }
  });

  it("knows the letters by their place, whatever the layout writes", () => {
    assert.deepEqual(commandOfKey(key("KeyF", "а")), { type: "search" });
  });

  it("leaves the shortcuts of others alone", () => {
    assert.equal(commandOfKey(key("KeyF", "f", { ctrlKey: true })), null);
    assert.equal(commandOfKey(key("ArrowLeft", "ArrowLeft", { altKey: true })), null);
    assert.deepEqual(commandOfKey(key("KeyK", "k", { ctrlKey: true })), { type: "search" });
  });

  it("lets the ones of the menu bar through on a Mac, and only there", () => {
    const quit = key("KeyQ", "q", { metaKey: true });
    assert.equal(isKeyOfOthers(quit, true), true);
    assert.equal(isKeyOfOthers(quit, false), false);
    assert.equal(isKeyOfOthers(key("KeyF", "f", { metaKey: true }), true), true);
    assert.equal(isKeyOfOthers(key("KeyK", "k", { metaKey: true }), true), false, "the search is Kanso's");
    for (const mac of [false, true]) {
      assert.equal(isKeyOfOthers(key("F11"), mac), true);
      assert.equal(isKeyOfOthers(key("Tab", "Tab", { altKey: true }), mac), true);
      assert.equal(isKeyOfOthers(key("ArrowDown"), mac), false);
      assert.equal(isKeyOfOthers(key("KeyQ", "q"), mac), false);
    }
  });

  it("moves again while a key is kept down, but confirms once", () => {
    assert.deepEqual(commandOfKey(key("ArrowDown", "ArrowDown", { repeat: true })), {
      type: "move",
      direction: "down",
      repeat: true,
    });
    assert.equal(commandOfKey(key("Enter", "Enter", { repeat: true })), null);
    assert.equal(commandOfKey(key("Escape", "Escape", { repeat: true })), null);
    assert.deepEqual(commandOfKey(key("Space", " ")), { type: "confirm" });
    assert.equal(commandOfKey(key("Space", " ", { repeat: true })), null);
  });

  it("has nothing for a button held", () => {
    assert.equal(commandOfPad({ type: "hold", button: "menu", pad: 0 }), null);
    assert.equal(commandOfPad({ type: "hold", button: "view", pad: 0 }), null);
  });
});

describe("the rows of Home", () => {
  const listed = (rows: ReturnType<typeof homeRows>) => rows.map((row) => [row.id, row.games.map((one) => one.id)]);
  const games = [
    game("old", { lastPlayedAt: 1, playtimeMinutes: 900 }),
    game("new", { lastPlayedAt: 9, playtimeMinutes: 30, isFavorite: true }),
    game("gone", { lastPlayedAt: 20, playtimeMinutes: 60, isInstalled: false }),
    game("queued"),
    game("loved", { isFavorite: true }),
    game("other"),
  ];

  it("lists each game in every row it belongs to, and the others last", () => {
    assert.deepEqual(listed(homeRows(games, ["queued", "new", "missing"])), [
      ["recent", ["new", "old"]],
      ["upNext", ["queued", "new"]],
      ["favorites", ["new", "loved"]],
      ["mostPlayed", ["old", "gone", "new"]],
      ["library", ["other"]],
    ]);
  });

  it("leaves out what the user left out of Home, and never says it twice", () => {
    const rows = homeRows(games, ["queued"], ["resume", "upNext", "mostPlayed", "plugin:daily-pick"]);
    assert.deepEqual(listed(rows), [
      ["favorites", ["new", "loved"]],
      ["library", ["old", "queued", "other"]],
    ]);
    assert.deepEqual(
      homeGames(homeRows(games, ["queued", "new"])).map((one) => one.id),
      ["new", "old", "queued", "loved", "gone", "other"]
    );
  });

  it("is not empty when nothing is on disk, and stays short when a lot is", () => {
    assert.deepEqual(listed(homeRows([game("a", { isInstalled: false })], [])), [["library", ["a"]]]);
    assert.deepEqual(homeRows([], ["a"]), []);
    const many = Array.from({ length: 300 }, (_, i) => game(`g${i}`, { lastPlayedAt: i + 1 }));
    const [recent, ...more] = homeRows(many, []);
    assert.equal(recent.games.length, 12);
    assert.equal(recent.games[0].id, "g299");
    assert.equal(more.length, 0);
  });

  it("finds the place in each row again, also when its game moved or left", () => {
    const row = { id: "recent" as const, games: ["a", "b", "c"].map((id) => game(id)), deals: [] };
    const at = (id: string, index: number): HomePlace => ({ row: "recent", at: { recent: { id, index } } });
    const closing = ["all", "cards"];
    assert.equal(placeInRow(row, FIRST_HOME_PLACE, closing), 0);
    assert.equal(placeInRow(row, at("c", 0), closing), 2);
    assert.equal(placeInRow(row, at("gone", 1), closing), 1);
    // The last game, and not what comes after the games
    assert.equal(placeInRow(row, at("gone", 7), closing), 2);
    assert.equal(placeInRow(row, at("all", 9), closing), 3);
    assert.equal(placeInRow(row, at("cards", 0), closing), 4);
    const rows = [row, { ...row, id: "favorites" as const }];
    assert.equal(rowOfPlace(rows, { row: "favorites", at: {} }), 1);
    assert.equal(rowOfPlace(rows, { row: "upNext", at: {} }), 0);
    assert.equal(rowOfPlace(rows, FIRST_HOME_PLACE), 0);
  });
});

describe("jumping by letter", () => {
  const titles = ["1942", "Älmar", "Avowed", "Bastion", "Braid", "Celeste"];

  it("files a title under its plain letter", () => {
    assert.deepEqual(titles.map(letterOf), ["#", "A", "A", "B", "B", "C"]);
    assert.equal(letterOf("  ёлка"), "Е");
    assert.equal(letterOf(""), "#");
  });

  it("goes to the first title of the next letter, and stops at the end", () => {
    assert.equal(jumpByLetter(titles, 0, 1), 1);
    assert.equal(jumpByLetter(titles, 1, 1), 3);
    assert.equal(jumpByLetter(titles, 5, 1), 5);
  });

  it("goes back to the first of this letter, then to the one before", () => {
    assert.equal(jumpByLetter(titles, 4, -1), 3);
    assert.equal(jumpByLetter(titles, 3, -1), 1);
    assert.equal(jumpByLetter(titles, 0, -1), 0);
    assert.equal(jumpByLetter([], 3, -1), 0);
  });
});

describe("steps in the grid", () => {
  // 0 1 2 / 3 4 5 / 6
  it("stays in its row going sideways", () => {
    assert.equal(stepInGrid(1, 7, 3, "right"), 2);
    assert.equal(stepInGrid(2, 7, 3, "right"), null);
    assert.equal(stepInGrid(3, 7, 3, "left"), null);
    assert.equal(stepInGrid(6, 7, 3, "right"), null);
  });

  it("reaches the last row even when it is shorter", () => {
    assert.equal(stepInGrid(5, 7, 3, "down"), 6);
    assert.equal(stepInGrid(6, 7, 3, "down"), null);
    assert.equal(stepInGrid(1, 7, 3, "up"), null);
  });
});

describe("the on-screen keyboard", () => {
  it("has every letter of its alphabet once, in rows as long as each other", () => {
    for (const [layout, letters] of [
      ["latin", "abcdefghijklmnopqrstuvwxyz"],
      ["cyrillic", "абвгдеёжзийклмнопрстуфхцчшщъыьэюя"],
    ] as const) {
      const keys = KEYBOARD_ROWS[layout].join("");
      for (const letter of letters) assert.equal(keys.split(letter).length, 2, letter);
      assert.equal(new Set(KEYBOARD_ROWS[layout].map((row) => [...row].length)).size, 1);
    }
  });
});

describe("screensaver and sounds", () => {
  it("never leaves the clock where it was, and always whole on the screen", () => {
    const places = Array.from({ length: 200 }, (_, slide) => clockPlace(slide));
    places.forEach(({ left, top }, slide) => {
      // The clock takes up to 34% of the width and some 17% of the height; a TV may cut 5% off
      assert.ok(left >= 5 && left + 34 <= 95, `left ${left}`);
      assert.ok(top >= 5 && top + 17 <= 95, `top ${top}`);
      const next = places[slide + 1];
      if (next) assert.ok(Math.abs(next.left - left) + Math.abs(next.top - top) > 20, `slide ${slide}`);
    });
    assert.equal(new Set(places.map(({ left, top }) => `${left},${top}`)).size, places.length);
  });

  it("offers the default among the choices, and never", () => {
    assert.ok(SCREENSAVER_CHOICES.includes(0));
    assert.ok(SCREENSAVER_CHOICES.includes(5));
    assert.ok(SCREENSAVER_CHOICES.every((minutes) => minutes >= 0 && minutes <= 60));
  });

  it("keeps every sound short and quiet", () => {
    for (const [name, notes] of Object.entries(SOUND_NOTES)) {
      const lasts = Math.max(...notes.map((note) => note.at + note.lasts));
      assert.ok(lasts <= 0.4, `${name} lasts ${lasts}`);
      assert.ok(notes.reduce((sum, note) => sum + note.volume, 0) <= 0.15, name);
    }
    // Repeated by a held direction: done before the next step
    assert.ok(SOUND_NOTES.move[0].lasts <= 0.06);
  });
});

describe("what a search found", () => {
  const titles = (query: string, list: string[]) => likeliestFirst(list.map((id) => game(id)), query).map((one) => one.title);

  it("puts the titles that begin with the words first, then those that have them, then the rest", () => {
    assert.deepEqual(titles("ark", ["Batman: Arkham City", "Dark Souls", "Ark", "Hades", "Arkanoid"]), [
      "Ark",
      "Arkanoid",
      "Batman: Arkham City",
      "Dark Souls",
      "Hades",
    ]);
  });

  it("keeps the order of the list in each group, whatever the case and the spaces around", () => {
    assert.deepEqual(titles("  HA ", ["Hades II", "Shadow", "Hades"]), ["Hades II", "Hades", "Shadow"]);
  });

  it("changes nothing with no words", () => {
    assert.deepEqual(titles(" ", ["B", "A"]), ["B", "A"]);
  });
});

describe("the achievements worth pointing out", () => {
  const achievement = (id: string, more: Partial<Achievement>): Achievement => ({
    id,
    name: id,
    description: null,
    iconUrl: null,
    unlocked: false,
    unlockedAt: null,
    globalPercent: null,
    progress: null,
    ...more,
  });

  it("are the locked one most players have and the unlocked one fewest have", () => {
    const { easiest, rarest } = achievementHighlights([
      achievement("common", { unlocked: true, globalPercent: 90 }),
      achievement("rare", { unlocked: true, globalPercent: 1.4 }),
      achievement("hard", { globalPercent: 0.3 }),
      achievement("near", { globalPercent: 41, progress: 0.8 }),
      achievement("far", { globalPercent: 41 }),
    ]);
    assert.equal(easiest?.id, "near");
    assert.equal(rarest?.id, "rare");
  });

  it("are not guessed where the share of the players is not known", () => {
    assert.deepEqual(achievementHighlights([achievement("a", {}), achievement("b", { unlocked: true })]), {
      easiest: null,
      rarest: null,
    });
    assert.deepEqual(achievementHighlights([]), { easiest: null, rarest: null });
  });
});

describe("the deals on Home", () => {
  const deals = Array.from({ length: 20 }, (_, i) => ({ id: `steam:${i}`, title: `Deal ${i}` }) as Deal);

  it("are the last row, no longer than the others", () => {
    const rows = homeRows([game("a", { lastPlayedAt: 1 })], [], [], deals);
    assert.deepEqual(rows.map((row) => row.id), ["recent", "deals"]);
    assert.equal(rows[1].deals.length, 12);
    assert.equal(rows[1].games.length, 0);
    assert.deepEqual(homeGames(rows).map((one) => one.id), ["a"]);
  });

  it("are left out with the part of the desktop's Home that has them", () => {
    assert.deepEqual(homeRows([game("a", { lastPlayedAt: 1 })], [], ["recommendations"], deals).map((row) => row.id), ["recent"]);
  });
});

describe("the volume in the menu", () => {
  const from = (percent: number, muted = false) => ({ percent, muted });

  it("goes by round numbers, wherever it was", () => {
    assert.deepEqual(stepVolume(from(40), "right"), from(45));
    assert.deepEqual(stepVolume(from(40), "left"), from(35));
    assert.deepEqual(stepVolume(from(43), "right"), from(45));
    assert.deepEqual(stepVolume(from(43), "left"), from(40));
  });

  it("stops at the ends", () => {
    assert.deepEqual(stepVolume(from(98), "right"), from(100));
    assert.deepEqual(stepVolume(from(100), "right"), from(100));
    assert.deepEqual(stepVolume(from(2), "left"), from(0));
    assert.deepEqual(stepVolume(from(0), "left"), from(0));
  });

  it("is heard again when it is turned up, and not when it is turned down", () => {
    assert.deepEqual(stepVolume(from(100, true), "right"), from(100));
    assert.deepEqual(stepVolume(from(30, true), "right"), from(35));
    assert.deepEqual(stepVolume(from(30, true), "left"), from(25, true));
  });
});
