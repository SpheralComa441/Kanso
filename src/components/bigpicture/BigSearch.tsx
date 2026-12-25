import { useMemo, useRef, useState } from "react";
import { CaseSensitive, Delete, Languages, Search, Space, X } from "lucide-react";
import { useI18n } from "../../i18n";
import { KEYBOARD_ROWS, type KeyboardLayout } from "../../lib/bigPicture";
import { applyLibraryFilters, EMPTY_FILTERS } from "../../lib/library";
import type { Direction } from "../../lib/gamepad";
import type { DetectedGame } from "../../types/game";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigFooter } from "./BigParts";

const MAX_QUERY = 60;

interface BigTypingProps {
  /** The name of the search, for who cannot see it. */
  label: string;
  /** What is said while nothing is typed. */
  hint: string;
  /** The words the page is searched for already: they are gone on from. */
  first: string;
  /** What is known of these words before searching for them. */
  note?: (query: string) => string;
  /** Searches for them, and the page shows what it finds; with no words, everything again. */
  onSearch: (query: string) => void;
  /** Leaves the page as it was. */
  onClose: () => void;
}

/**
 * Types with the controller, on a keyboard drawn on screen, or with a real one. What is found is
 * shown by the page itself, once Enter or the menu button says that the words are all there.
 */
export function BigTyping({ label, hint, first, note, onSearch, onClose }: BigTypingProps) {
  const { t, lang } = useI18n();
  const [query, setQuery] = useState(first);
  const [layout, setLayout] = useState<KeyboardLayout>(lang === "ru" ? "cyrillic" : "latin");

  const type = (text: string) => setQuery((before) => (before + text).replace(/^\s+/, "").slice(0, MAX_QUERY));
  const erase = () => setQuery((before) => [...before].slice(0, -1).join(""));
  const search = () => onSearch(query.trim());

  const keysRef = useRef<HTMLDivElement>(null);
  /** Where across the keyboard one is: going over the long keys does not lose the column. */
  const column = useRef<number | null>(null);
  const middle = (key: Element) => {
    const { left, width } = key.getBoundingClientRect();
    return left + width / 2;
  };
  /** To the key beside, round the end of the row, or to the one above or below. */
  const step = (direction: Direction): boolean => {
    const rows = [...(keysRef.current?.children ?? [])].map((row) => [...row.children] as HTMLElement[]);
    const at = document.activeElement as HTMLElement;
    const row = rows.findIndex((keys) => keys.includes(at));
    if (row < 0) return false;
    if (direction === "left" || direction === "right") {
      const next = rows[row].indexOf(at) + (direction === "right" ? 1 : -1) + rows[row].length;
      const key = rows[row][next % rows[row].length];
      column.current = middle(key);
      return focusBig(key);
    }
    const keys = rows[row + (direction === "down" ? 1 : -1)];
    if (!keys) return true;
    const x = column.current ?? middle(at);
    column.current = x;
    // The key that is there, or the nearest one
    const away = (key: Element) => {
      const { left, right } = key.getBoundingClientRect();
      return Math.max(left - x, x - right, 0);
    };
    return focusBig(keys.reduce((best, key) => (away(key) < away(best) ? key : best)));
  };

  useBigCommands(
    LAYER.search,
    (command) => {
      if (command.type === "back") onClose();
      else if (command.type === "menu") search();
      else if (command.type === "search") erase();
      else if (command.type === "details") type(" ");
      else if (command.type === "move") return step(command.direction);
      else return command.type !== "confirm";
      return true;
    },
    (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return false;
      if (event.key === "Backspace") {
        erase();
        return true;
      }
      // Whoever types on a real keyboard ends with Enter; on a key on screen it presses that one
      if (event.key === "Enter") {
        if (document.activeElement?.closest("[data-typed]")) return false;
        search();
        return true;
      }
      if ([...event.key].length !== 1) return false;
      // The focus leaves the keys on screen: Enter is no longer meant for the one it was on
      (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-typed]")?.blur();
      type(event.key);
      return true;
    }
  );

  return (
    <BigLayer layer={LAYER.search} label={label} className="big-search">
      <div className="big-search-body">
        <p className="big-query" aria-live="polite">
          <Search aria-hidden="true" />
          {query ? <span>{query}</span> : <span data-empty="">{hint}</span>}
          {note && query.trim() !== "" && <small>{note(query.trim())}</small>}
        </p>
        <div ref={keysRef} className="big-keyboard">
          {KEYBOARD_ROWS[layout].map((row, rowIndex) => (
            <div key={row}>
              {[...row].map((character, index) => (
                <button
                  key={character}
                  type="button"
                  data-typed=""
                  data-big-first={!first && rowIndex === 1 && index === 0 ? "" : undefined}
                  onClick={() => type(character)}
                >
                  {character}
                </button>
              ))}
            </div>
          ))}
          <div>
            {lang === "ru" && (
              <button
                type="button"
                data-typed=""
                aria-label={t("big.otherAlphabet")}
                onClick={() => setLayout(layout === "latin" ? "cyrillic" : "latin")}
              >
                {layout === "latin" ? <Languages aria-hidden="true" /> : <CaseSensitive aria-hidden="true" />}
              </button>
            )}
            <button type="button" data-typed="" data-wide="" aria-label={t("big.space")} onClick={() => type(" ")}>
              <Space aria-hidden="true" />
            </button>
            <button type="button" data-typed="" aria-label={t("common.delete")} onClick={erase}>
              <Delete aria-hidden="true" />
            </button>
            <button type="button" data-typed="" aria-label={t("big.clear")} onClick={() => setQuery("")}>
              <X aria-hidden="true" />
            </button>
            <button type="button" data-typed="" data-search="" data-big-first={first ? "" : undefined} onClick={search}>
              <Search aria-hidden="true" />
              <span>{t("common.search")}</span>
            </button>
          </div>
        </div>
      </div>
      <BigFooter
        hints={[
          { name: "menu", label: t("common.search"), keys: "↵" },
          { name: "confirm", label: t("big.hintSelect"), keys: "" },
          { name: "search", label: t("common.delete"), keys: "⌫" },
          { name: "details", label: t("big.space"), keys: "" },
          { name: "back", label: t("big.hintBack") },
        ]}
      />
    </BigLayer>
  );
}

interface BigSearchProps {
  /** The games that are not hidden. */
  games: DetectedGame[];
  first: string;
  onSearch: (query: string) => void;
  onClose: () => void;
}

/** Looks for the games of the library: how many there are is known while one types. */
export function BigSearch({ games, first, onSearch, onClose }: BigSearchProps) {
  const { t, plural } = useI18n();
  const all = useMemo(() => games.filter((game) => !game.isHidden), [games]);
  return (
    <BigTyping
      label={t("common.search")}
      hint={t("big.searchHint", { games: plural("games", all.length) })}
      first={first}
      note={(query) => plural("games", applyLibraryFilters(all, EMPTY_FILTERS, query, false).length)}
      onSearch={onSearch}
      onClose={onClose}
    />
  );
}
