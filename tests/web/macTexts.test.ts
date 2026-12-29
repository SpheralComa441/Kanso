// The texts of the interface in the four languages, on Windows and on a Mac: run with
// `npm run test:web`.
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import { en } from "../../src/i18n/en.ts";
import { es } from "../../src/i18n/es.ts";
import { it as italian, type MessageKey } from "../../src/i18n/it.ts";
import { MAC_TEXTS } from "../../src/i18n/mac.ts";
import { ru } from "../../src/i18n/ru.ts";

const LANGUAGES = { it: italian, en, es, ru };
type Language = keyof typeof LANGUAGES;
const languages = Object.keys(LANGUAGES) as Language[];

const placeholders = (text: string) => [...new Set(text.match(/\{\w+\}/g) ?? [])].sort();

/** What names Windows, one of its keys or its files; "PC" stays where it is a kind of game. */
const OF_WINDOWS =
  /windows|\.exe|\bexe\b|\bctrl\b|\bF11\b|\binvio\b|[A-Z]:\\|\\\\|appdata|explorer|esplora file|проводник|area di notifica|system tray|bandeja|трей|\b(this|your|the|del|questo|tuo|sul|al|il|este|tu|el|этом|этот) (pc|пк)\b/i;

const RIGHTLY_OF_WINDOWS: string[] = [
  // Not shown on a Mac: DLSS, the Guide button and the stores that have no client for it
  "settings.dlssDownloaded",
  "settings.guideButtonHelp",
  "detail.uninstallInWindows",
  "accounts.browser.kept",
  "accounts.window.kept.ubisoft",
  // What Microsoft's store sells, on either system
  "settings.storeFrom.microsoft",
];

describe("the texts of the interface", () => {
  it("are the same in number, and ask for the same values, in every language", () => {
    for (const language of languages) {
      const texts = LANGUAGES[language];
      assert.deepEqual(Object.keys(texts).sort(), Object.keys(italian).sort(), language);
      for (const key of Object.keys(italian) as MessageKey[]) {
        assert.ok(texts[key].trim(), `${language} ${key} is empty`);
        assert.deepEqual(placeholders(texts[key]), placeholders(italian[key]), `${language} ${key}`);
      }
    }
  });
});

describe("the texts of a Mac", () => {
  it("take the place of existing ones, in every language, asking for the same values", () => {
    for (const language of languages) {
      const mac = MAC_TEXTS[language];
      assert.deepEqual(Object.keys(mac).sort(), Object.keys(MAC_TEXTS.it).sort(), language);
      for (const [key, text] of Object.entries(mac)) {
        const usual = LANGUAGES[language][key as MessageKey];
        assert.ok(text.trim(), `${language} ${key} is empty`);
        assert.deepEqual(placeholders(text), placeholders(usual), `${language} ${key}`);
      }
    }
  });

  it("are written only where they differ in at least one language", () => {
    for (const key of Object.keys(MAC_TEXTS.it) as (keyof typeof MAC_TEXTS.it)[]) {
      assert.ok(
        languages.some((language) => MAC_TEXTS[language][key] !== LANGUAGES[language][key]),
        `${key} is the same as on Windows`
      );
    }
  });

  it("call sleep what the Apple menu calls it", () => {
    const APPLE = { it: "Standby", en: "Sleep", es: "Reposo", ru: "Режим сна" };
    for (const language of languages) {
      const shown = { ...LANGUAGES[language], ...MAC_TEXTS[language] };
      assert.equal(shown["big.sleep"], APPLE[language]);
      assert.ok(shown["big.sleepAsk"].toLowerCase().includes(APPLE[language].toLowerCase()), shown["big.sleepAsk"]);
    }
  });

  it("never name Windows, its keys or its files", () => {
    for (const language of languages) {
      const shown = { ...LANGUAGES[language], ...MAC_TEXTS[language] };
      for (const [key, text] of Object.entries(shown)) {
        if (RIGHTLY_OF_WINDOWS.includes(key)) continue;
        assert.doesNotMatch(text.replace(/\{\w+\}/g, ""), OF_WINDOWS, `${language} ${key}`);
      }
    }
  });
});
