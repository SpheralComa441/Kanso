import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ExternalLink, LoaderCircle } from "lucide-react";
import { useI18n } from "../../i18n";
import { fetchNews, openNewsLink } from "../../lib/backend";
import type { NewsItem, NewsReport, NewsTopic } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { useBigGrid } from "./bigGrid";
import { BigLayer, LAYER, useBigCommands } from "./bigInput";
import { BigScroll } from "./BigParts";

/** What is listed: everything, one topic or one site. */
export type NewsChoice = "all" | NewsTopic | `site:${string}`;
const TOPICS = ["all", "gaming", "hardware"] as const;

function belongs(item: NewsItem, choice: NewsChoice): boolean {
  return choice === "all" || item.topic === choice || `site:${item.source}` === choice;
}

function NewsPicture({ item }: { item: NewsItem }) {
  const [failed, setFailed] = useState(false);
  return (
    <span className="big-news-art">
      {item.imageUrl && !failed ? (
        <img src={item.imageUrl} alt="" draggable={false} referrerPolicy="no-referrer" onError={() => setFailed(true)} />
      ) : (
        <span className="big-cover-blank">{item.sourceName}</span>
      )}
    </span>
  );
}

/** Where a piece of news comes from, and since when it is there. */
function NewsWhere({ item }: { item: NewsItem }) {
  const { relativePast } = useI18n();
  return (
    <span className="big-deal-where">
      {item.sourceName}
      {item.publishedAt !== null && <span>{relativePast(item.publishedAt)}</span>}
    </span>
  );
}

/** A piece of news up close: what the feed tells of it, and the way to the article. */
function BigArticle({ item, onOpen, onClose }: { item: NewsItem; onOpen: () => void; onClose: () => void }) {
  const { t } = useI18n();
  useBigCommands(LAYER.sheet, (command) => {
    if (command.type === "back") onClose();
    return command.type !== "move" && command.type !== "confirm";
  });
  return (
    <BigLayer layer={LAYER.sheet} label={item.title} className="big-veil">
      <div className="big-dialog big-article">
        {item.imageUrl && <NewsPicture item={item} />}
        <p className="big-note">
          <NewsWhere item={item} />
        </p>
        <h2>{item.title}</h2>
        {item.summary && <p className="big-summary">{item.summary}</p>}
        <p className="big-note">{t("big.browserNote")}</p>
        <div className="big-actions">
          <button type="button" className="big-button" data-primary="" data-big-first="" onClick={onOpen}>
            <ExternalLink aria-hidden="true" />
            <span>{t("big.openIn", { store: item.sourceName })}</span>
          </button>
        </div>
      </div>
      <button type="button" tabIndex={-1} aria-hidden="true" className="big-veil-close" onClick={onClose} />
    </BigLayer>
  );
}

/**
 * The news seen from the sofa: large pictures and titles, and nothing else. What is listed is
 * chosen in a dialog of its own; the articles are read in the browser.
 */
export function BigNews({ sourcesKey, onChoice, onError }: {
  /** Changes when the user's choice of sources does: the page reads again. */
  sourcesKey: string;
  /** Told what is listed: its name, or none for everything. */
  onChoice: (label: string | null) => void;
  onError: (message: string) => void;
}) {
  const { t } = useI18n();
  const { pick, overlay } = useBigPicture();
  const [report, setReport] = useState<NewsReport | null>(null);
  const [isLoading, setIsLoading] = useState(true);
  const [hasFailed, setHasFailed] = useState(false);
  const [chosen, setChosen] = useState<NewsChoice>("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [opened, setOpened] = useState<NewsItem | null>(null);

  /** Only the answer to the latest request counts. */
  const ticket = useRef(0);
  const load = useCallback((forceRefresh: boolean) => {
    const mine = (ticket.current += 1);
    setIsLoading(true);
    setHasFailed(false);
    fetchNews(forceRefresh)
      .then((answer) => {
        if (mine === ticket.current) setReport(answer);
      })
      .catch(() => {
        if (mine === ticket.current) setHasFailed(true);
      })
      .finally(() => {
        if (mine === ticket.current) setIsLoading(false);
      });
  }, []);
  useEffect(() => {
    load(false);
    return () => {
      ticket.current += 1;
    };
  }, [load, sourcesKey]);

  const all = useMemo(() => report?.items ?? [], [report]);
  const sites = useMemo(() => [...new Map(all.map((item) => [item.source, item.sourceName]))], [all]);
  // A site may have no news any more, or not be read any more
  const choice: NewsChoice = all.some((item) => belongs(item, chosen)) ? chosen : "all";
  const items = useMemo(() => all.filter((item) => belongs(item, choice)), [all, choice]);
  const ids = useMemo(() => items.map((item) => item.id), [items]);
  const { containerRef, start, end, style, selectedAt, focusedAt, goTo, move, screenful } = useBigGrid({
    ids,
    selectedId,
    onSelect: setSelectedId,
    listKey: choice,
    above: ".big-top nav",
  });

  const labelOf = (one: NewsChoice): string =>
    one === "all"
      ? t("news.all")
      : one === "gaming" || one === "hardware"
        ? t(`news.${one}`)
        : (sites.find(([id]) => `site:${id}` === one)?.[1] ?? "");
  const label = choice === "all" ? null : labelOf(choice);
  useLayoutEffect(() => onChoice(label), [label, onChoice]);
  const choose = () => {
    const choices: NewsChoice[] = [...TOPICS, ...sites.map(([id]) => `site:${id}` as const)];
    pick({
      title: t("news.topics"),
      options: choices
        .map((one) => ({ one, count: all.filter((item) => belongs(item, one)).length }))
        .filter(({ one, count }) => one === "all" || count > 0)
        .map(({ one, count }) => ({ id: one, label: labelOf(one), note: String(count), chosen: one === choice })),
      onPick: (id) => {
        setSelectedId(null);
        setChosen(id as NewsChoice);
      },
    });
  };

  useBigCommands(LAYER.page, (command) => {
    if (command.type === "filters") {
      if (all.length > 0) choose();
      return true;
    }
    if (command.type === "jump") {
      const at = focusedAt();
      if (items.length > 0) goTo(Math.max(0, Math.min(items.length - 1, (at ?? selectedAt) + command.delta * screenful())), true);
      return true;
    }
    // Back is for leaving the page, also from its name at the top
    if (command.type === "back") return false;
    return move(command);
  });

  const isOffline = hasFailed || (report !== null && report.failedSources.length > 0);
  return (
    <section className="big-news" aria-label={t("sidebar.news")}>
      <BigScroll className="big-scroll">
        {items.length === 0 && (
          <div className="big-empty">
            <p>
              {isLoading && <LoaderCircle aria-hidden="true" className="big-spinner" />}
              {t(isLoading ? "news.loading" : isOffline ? "news.offline" : "news.empty")}
            </p>
            {!isLoading && (
              <button type="button" className="big-button" data-big-first="" onClick={() => load(true)}>
                {t(isOffline ? "store.retry" : "deals.refresh")}
              </button>
            )}
          </div>
        )}
        <div ref={containerRef} className="big-grid big-articles" style={style}>
          {items.slice(start, end).map((item, offset) => {
            const index = start + offset;
            return (
              <button
                key={item.id}
                type="button"
                className="big-cell"
                data-index={index}
                data-big-first={index === selectedAt ? "" : undefined}
                aria-label={item.title}
                onFocus={() => setSelectedId(item.id)}
                onClick={() => setOpened(item)}
              >
                <NewsPicture item={item} />
                <span className="big-news-title">{item.title}</span>
                <NewsWhere item={item} />
              </button>
            );
          })}
        </div>
        {items.length > 0 && report !== null && report.failedSources.length > 0 && (
          <p className="big-more">{t("news.failedSources", { sources: report.failedSources.join(", ") })}</p>
        )}
      </BigScroll>
      {opened &&
        overlay &&
        createPortal(
          <BigArticle
            item={opened}
            onOpen={() => {
              setOpened(null);
              openNewsLink(opened.url).catch((err) => onError(typeof err === "string" ? err : t("news.openError")));
            }}
            onClose={() => setOpened(null)}
          />,
          overlay
        )}
    </section>
  );
}
