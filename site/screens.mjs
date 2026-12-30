// Takes the pictures of Kanso at the top of the site, site/screens/<theme>-<language>.webp.
//
//   npm install --no-save playwright && npx playwright install chromium
//   node site/screens.mjs
//
// They are the interface of the app itself, in the window it opens with: this script starts its
// browser preview with an invented library, and photographs it in every theme of Kanso. To be run
// again when the look of the library changes; the pictures are kept in the repository.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { createServer } from "vite";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "site/screens");
/** Pixels of the picture for each one of the window. */
const SCALE = 1.5;

const GENRES = {
  en: { action: "Action", adventure: "Adventure", indie: "Indie", rpg: "RPG", simulation: "Simulation", strategy: "Strategy", racing: "Racing", puzzle: "Puzzle" },
  it: { action: "Azione", adventure: "Avventura", indie: "Indie", rpg: "GDR", simulation: "Simulazione", strategy: "Strategia", racing: "Corse", puzzle: "Rompicapo" },
};

/** Title, store, genres, hours played, days since it was last played, and the rest. */
const LIBRARY = [
  ["Aether Ward", "steam", ["action", "rpg"], 88, 1, { status: "playing", isFavorite: true }],
  ["Alloy Horizon", "amazon", ["racing", "indie"], 0, null, { status: "backlog" }],
  ["Amber Blade", "ubisoft", ["action", "adventure"], 21, 12],
  ["Ashen Vale", "Battle.net", ["rpg"], 36, 40],
  ["Celestial Echo", "hoyoplay", ["rpg", "adventure"], 47, 6],
  ["Chrono Bastion", "steam", ["strategy"], 31, 90, { status: "finished" }],
  ["Cloudline", "ea", ["simulation"], 9, 200, { status: "abandoned" }],
  ["Driftwood", "epic", ["adventure", "indie"], 14, 25],
  ["Dust & Rust", "steam", ["simulation", "adventure"], 23, 4],
  ["Ember Road", "steam", ["adventure", "rpg"], 142, 0, { status: "playing", isFavorite: true }],
  ["Glass Garden", "gog", ["simulation", "indie"], 58, 2, { isFavorite: true }],
  ["Iron Tide", "rockstar", ["action", "strategy"], 26, 60],
  ["Kingdom of Salt", "gog", ["strategy", "rpg"], 64, 33, { status: "finished" }],
  ["Lanterne", "epic", ["puzzle", "indie"], 6, 8],
  ["Midnight Freight", "xbox", ["simulation"], 12, 15],
  ["Moss and Gears", "epic", ["puzzle", "indie"], 17, 21],
  ["Neon Alley", "riot", ["action"], 40, 3],
  ["Starlight Courier", "steam", ["adventure", "indie"], 71, 1, { status: "playing" }],
  ["Tidebound", "steam", ["adventure"], 0, null, { status: "backlog" }],
  ["Verdant Pact", "gog", ["strategy", "rpg"], 49, 18],
];

function library(language) {
  return LIBRARY.map(([title, platform, genres, hours, days, more]) => {
    const slug = title.toLowerCase().replace("&", "and").replaceAll(" ", "-");
    const cover = readFileSync(join(ROOT, "site/covers", `${slug}.webp`)).toString("base64");
    return {
      id: `${platform}:${slug}`,
      title,
      cleanTitle: title,
      platform,
      platformAppId: slug,
      installDir: `D:\\Games\\${title}`,
      executablePath: null,
      launchUri: null,
      steamgriddbId: null,
      coverPath: `data:image/webp;base64,${cover}`,
      shortDescription: null,
      genres: genres.map((genre) => GENRES[language][genre]),
      tags: [],
      customGenres: [],
      isFavorite: false,
      isHidden: false,
      isInstalled: true,
      isFamilyShared: false,
      metadataSynced: true,
      metadataAttemptedAt: Date.now(),
      metadataLang: language,
      tagsLang: language,
      customOverride: false,
      titleProvisional: false,
      appType: "game",
      status: null,
      playCount: 0,
      playtimeMinutes: hours * 60 || null,
      lastPlayedAt: days === null ? null : Date.now() - (days * 24 + 2) * 3_600_000,
      achievementsUnlocked: null,
      achievementsTotal: null,
      steamStoreAppid: null,
      version: null,
      notes: null,
      launchArgs: null,
      launchProfiles: [],
      activeLaunchProfile: null,
      updatedAt: Date.now(),
      ...more,
    };
  });
}

/**
 * What only the desktop window has, the three buttons that Kanso draws there (`WindowControls` in
 * src/components/Header.tsx), and what only the preview has, the line that says it is one.
 */
function asOnTheDesktop() {
  const buttons = [
    ["minimize", "M1 5.5h8"],
    ["maximize", "M1.5 1.5h7v7h-7z"],
    ["close", "M1.5 1.5l7 7M8.5 1.5l-7 7"],
  ];
  document.querySelector(".app-header").insertAdjacentHTML(
    "beforeend",
    `<div class="window-controls">${buttons
      .map(
        ([action, glyph]) =>
          `<button class="window-control" data-action="${action}"><svg viewBox="0 0 10 10" fill="none" stroke="currentColor"><path d="${glyph}"/></svg></button>`
      )
      .join("")}</div>`
  );
  const notice = document.querySelector(".app-main > .rounded-lg:first-child");
  if (!notice) throw new Error("The notice of the browser preview is not where it was");
  notice.remove();
}

mkdirSync(OUT, { recursive: true });
const vite = await createServer({ root: ROOT, logLevel: "warn", server: { port: 0, strictPort: false } });
await vite.listen();
const address = vite.resolvedUrls.local[0];
const { BUILTIN_THEMES } = await vite.ssrLoadModule("/src/lib/themes.ts");
const browser = await chromium.launch();
try {
  const { width, height } = JSON.parse(readFileSync(join(ROOT, "src-tauri/tauri.conf.json"), "utf8")).app.windows[0];
  const photograph = async (language) => {
    const games = library(language);
    for (const { id } of BUILTIN_THEMES) {
      const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: SCALE, locale: language });
      await context.addInitScript(
        ([games, config]) => {
          window.__KANSO_PREVIEW_GAMES__ = games;
          localStorage.setItem("kanso.browser_preview.config", JSON.stringify(config));
        },
        // A key for the covers, or the library opens with the invitation to add one
        [games, { language, themeId: id, checkForUpdates: false, steamgriddbApiKey: "0".repeat(32) }]
      );
      const page = await context.newPage();
      await page.goto(`${address}?platform=windows`);
      await page.locator(".game-card").nth(7).waitFor();
      await page.evaluate(asOnTheDesktop);
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(1500);
      const picture = (await page.screenshot()).toString("base64");
      // The browser is also what turns the picture into a WebP
      const webp = await page.evaluate(async (picture) => {
        const image = new Image();
        image.src = `data:image/png;base64,${picture}`;
        await image.decode();
        const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
        canvas.getContext("2d").drawImage(image, 0, 0);
        return canvas.toDataURL("image/webp", 0.84).split(",")[1];
      }, picture);
      const name = `${id.split(":")[1]}-${language}.webp`;
      writeFileSync(join(OUT, name), Buffer.from(webp, "base64"));
      console.log(name, `${Math.round((webp.length * 0.75) / 1024)} KB`);
      await context.close();
    }
  };
  await Promise.all(["en", "it"].map(photograph));
} finally {
  await browser.close();
  await vite.close();
}
