import { useMemo, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { CaseSensitive, Delete, Languages, Search, Space, X } from "lucide-react";
import { useI18n } from "../../i18n";
import { KEYBOARD_ROWS, type KeyboardLayout } from "../../lib/bigPicture";
import { applyLibraryFilters, EMPTY_FILTERS } from "../../lib/library";
import type { DetectedGame } from "../../types/game";
import { useBigPicture, useFacts } from "./bigContext";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigCover, BigFooter } from "./BigParts";

const MAX_RESULTS = 40;
const MAX_QUERY = 60;

interface BigTypingProps {
  /** The name of the search, for who cannot see it. */
  label: string;
  /** What is said while nothing is typed. */
  hint: string;
  query: string;
  onChange: Dispatch<SetStateAction<string>>;
  onClose: () => void;
  /** What was found: buttons, one per line. */
  children: ReactNode;
}

/** Types with the controller, on a keyboard drawn on screen, or with a real one; what is found is beside. */
export function BigTyping({ label, hint, query, onChange, onClose, children }: BigTypingProps) {
  const { t, lang } = useI18n();
  const [layout, setLayout] = useState<KeyboardLayout>(lang === "ru" ? "cyrillic" : "latin");
  const resultsRef = useRef<HTMLDivElement>(null);

  const type = (text: string) => onChange((before) => (before + text).replace(/^\s+/, "").slice(0, MAX_QUERY));
  const erase = () => onChange((before) => [...before].slice(0, -1).join(""));
  const firstResult = () => resultsRef.current?.querySelector<HTMLElement>("button");

  useBigCommands(
    LAYER.search,
    (command) => {
      if (command.type === "back") onClose();
      else if (command.type === "search") erase();
      else if (command.type === "details") type(" ");
      else return command.type !== "move" && command.type !== "confirm";
      return true;
    },
    (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return false;
      if (event.key === "Backspace") {
        erase();
        return true;
      }
      // Whoever types on a real keyboard ends with Enter: that leads to the results, or
      // nowhere while there are none
      if (event.key === "Enter" && query && !resultsRef.current?.contains(document.activeElement)) {
        const onScreenKey = (document.activeElement as HTMLElement | null)?.closest("[data-typed]");
        if (onScreenKey) return false;
        focusBig(firstResult());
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
        <div className="big-keyboard-side">
          <p className="big-query" aria-live="polite">
            <Search aria-hidden="true" />
            {query ? <span>{query}</span> : <span data-empty="">{hint}</span>}
          </p>
          <div className="big-keyboard">
            {KEYBOARD_ROWS[layout].map((row, rowIndex) => (
              <div key={row}>
                {[...row].map((character, index) => (
                  <button
                    key={character}
                    type="button"
                    data-typed=""
                    data-big-first={rowIndex === 1 && index === 0 ? "" : undefined}
                    onClick={() => type(character)}
                  >
                    {character}
                  </button>
                ))}
              </div>
            ))}
            <div>
              <button type="button" data-typed="" data-wide="" aria-label={t("big.space")} onClick={() => type(" ")}>
                <Space aria-hidden="true" />
              </button>
              <button type="button" data-typed="" aria-label={t("common.delete")} onClick={erase}>
                <Delete aria-hidden="true" />
              </button>
              <button type="button" data-typed="" aria-label={t("big.clear")} onClick={() => onChange("")}>
                <X aria-hidden="true" />
              </button>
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
            </div>
          </div>
        </div>
        <div ref={resultsRef} className="big-results scroll-area">
          {children}
        </div>
      </div>
      <BigFooter
        hints={[
          { name: "confirm", label: t("big.hintSelect") },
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
  onClose: () => void;
}

/** Looks for a game of the library. */
export function BigSearch({ games, onClose }: BigSearchProps) {
  const { t, lang, plural } = useI18n();
  const { openSheet } = useBigPicture();
  const factsOf = useFacts();
  const [query, setQuery] = useState("");

  const results = useMemo(() => {
    const wanted = query.trim().toLowerCase();
    if (!wanted) return [];
    // The titles that begin so, then those that have it further on, then the genres and the tags
    const place = (game: DetectedGame) => {
      const title = game.title.toLowerCase();
      return title.startsWith(wanted) ? 0 : title.includes(wanted) ? 1 : 2;
    };
    return applyLibraryFilters(games, EMPTY_FILTERS, wanted, false, "title", lang)
      .map((game, index) => ({ game, index, place: place(game) }))
      .sort((a, b) => a.place - b.place || a.index - b.index)
      .slice(0, MAX_RESULTS)
      .map(({ game }) => game);
  }, [games, query, lang]);

  return (
    <BigTyping
      label={t("common.search")}
      hint={t("big.searchHint", { games: plural("games", games.length) })}
      query={query}
      onChange={setQuery}
      onClose={onClose}
    >
      {query.trim() && results.length === 0 && <p className="big-empty">{t("big.noResults", { query: query.trim() })}</p>}
      {results.map((game) => (
        <button key={game.id} type="button" className="big-result" onClick={() => openSheet(game)}>
          <BigCover game={game} />
          <span>
            <strong>{game.title}</strong>
            <small>{factsOf(game).slice(0, 3).join(" · ")}</small>
          </span>
        </button>
      ))}
    </BigTyping>
  );
}
