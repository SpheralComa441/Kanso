import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ArrowDownWideNarrow, BadgePercent, ExternalLink, EyeOff, Heart, LoaderCircle, RotateCw, Tag, TriangleAlert, X } from "lucide-react";
import { useI18n } from "../../i18n";
import { storeLabel } from "../../lib/deals";
import { DEAL_SORTS, MAX_PRICES, MIN_DISCOUNTS, useDeals, useDealWords } from "../../lib/useDeals";
import type { Deal, DealSort, DetectedGame, LikedDeal, StoreConfig, StoreTab, ThemeStore } from "../../types/game";
import { useBigPicture } from "./bigContext";
import { useBigGrid } from "./bigGrid";
import { BigLayer, focusBig, LAYER, useBigCommands } from "./bigInput";
import { BigFilter, BigScroll } from "./BigParts";
import { BigTyping } from "./BigSearch";

const ANY = "";

/** What the line at the bottom says of the bar with the stores and the filters. */
export interface StoreBar {
  isOpen: boolean;
  /** The words searched for, or none. */
  search: string;
  /** How many filters leave something out. */
  inUse: number;
  /** A store did not answer: the bar has the way to ask it again. */
  hasFailed: boolean;
}

export const CLOSED_STORE_BAR: StoreBar = { isOpen: false, search: "", inUse: 0, hasFailed: false };

/** How long the stores stay in sight after going from one to another with the bar closed. */
const PEEK_MS = 2000;

interface BigStoreProps {
  /** The games that are not hidden, for what the user plays. */
  games: DetectedGame[];
  ownedSteamAppIds: ReadonlySet<string>;
  /** How the active theme arranges the Store: here, its tabs. */
  theme: ThemeStore;
  onChangeStore: (next: StoreConfig) => void;
  onError: (message: string) => void;
  /** Told whenever it changes: the page itself has no room for it. */
  onBar: (bar: StoreBar) => void;
}

/** A place of the grid: a deal, or one the user liked that the stores no longer list. */
interface StoreItem {
  id: string;
  deal: Deal | null;
  entry: Pick<LikedDeal, "store" | "title" | "url">;
  /** Something to say about it that is not in the deal. */
  note?: string;
}

const itemOf = (deal: Deal, note?: string): StoreItem => ({ id: deal.id, deal, entry: deal, note });

function DealPicture({ item, children }: { item: StoreItem; children?: React.ReactNode }) {
  const url = item.deal?.imageUrl ?? null;
  const [failed, setFailed] = useState<string | null>(null);
  return (
    <span className="big-deal-art">
      {url && failed !== url ? (
        <img src={url} alt="" draggable={false} onError={() => setFailed(url)} />
      ) : (
        <span className="big-cover-blank">{item.entry.title}</span>
      )}
      {children}
    </span>
  );
}

function DealPrice({ deal }: { deal: Deal }) {
  const { t, money } = useI18n();
  if (deal.upcoming) {
    return <span className="big-price">{deal.originalPrice !== null && money(deal.originalPrice, deal.currency)}</span>;
  }
  return (
    <span className="big-price">
      {deal.originalPrice !== null && deal.originalPrice > deal.finalPrice && (
        <s>{money(deal.originalPrice, deal.currency)}</s>
      )}
      <strong>{deal.finalPrice === 0 ? t("deals.free") : money(deal.finalPrice, deal.currency)}</strong>
    </span>
  );
}

/** On the picture of a tile, which has no room for every date: only what cannot wait. */
function DealEnding({ deal }: { deal: Deal }) {
  const { endsSoon, timing } = useDealWords(deal);
  return endsSoon || deal.upcoming ? timing && <span className="big-ending">{timing}</span> : null;
}

function DealDiscount({ deal }: { deal: Deal }) {
  const { t } = useI18n();
  if (deal.upcoming) return null;
  return <span className="big-discount">{deal.finalPrice === 0 ? t("deals.free") : `-${deal.discountPercent}%`}</span>;
}

/** Who sells it and until when. */
function DealWhere({ deal }: { deal: Deal }) {
  const { store, endsSoon, timing } = useDealWords(deal);
  return (
    <>
      {store}
      {timing && <span data-soon={endsSoon ? "" : undefined}>{timing}</span>}
    </>
  );
}

/** A deal up close: what it is, what it costs, and the way to the store's page. */
function BigDeal({ item, owned, liked, onOpen, onToggleLike, onHide, onClose }: {
  item: StoreItem;
  owned: boolean;
  liked: boolean;
  onOpen: () => void;
  onToggleLike: () => void;
  onHide: () => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const { deal, entry } = item;
  useBigCommands(LAYER.sheet, (command) => {
    if (command.type === "back") onClose();
    else if (command.type === "details") onToggleLike();
    else return false;
    return true;
  });
  return (
    <BigLayer layer={LAYER.sheet} label={entry.title} className="big-veil">
      <div className="big-dialog big-deal-sheet">
        <DealPicture item={item}>{deal && <DealDiscount deal={deal} />}</DealPicture>
        <div className="big-deal-head">
          <h2>{entry.title}</h2>
          {deal && <DealPrice deal={deal} />}
        </div>
        <p className="big-deal-where">
          {deal ? <DealWhere deal={deal} /> : storeLabel(entry.store, t)}
          {item.note && <span>{item.note}</span>}
          {owned && <span>{t("deals.owned")}</span>}
        </p>
        {deal && deal.genres.length > 0 && (
          <div className="big-genres">
            {deal.genres.slice(0, 5).map((genre) => (
              <span key={genre}>{genre}</span>
            ))}
          </div>
        )}
        <p className="big-note">{t("big.browserNote")}</p>
        <div className="big-actions">
          <button type="button" className="big-button" data-primary="" data-big-first="" onClick={onOpen}>
            <ExternalLink aria-hidden="true" />
            <span>{t("big.openIn", { store: deal?.seller ?? storeLabel(entry.store, t) })}</span>
          </button>
          <button type="button" className="big-button" aria-pressed={liked} onClick={onToggleLike}>
            <Heart aria-hidden="true" className={liked ? "fill-current" : ""} />
            <span>{t("big.like")}</span>
          </button>
          {deal && (
            <button type="button" className="big-button" onClick={onHide}>
              <EyeOff aria-hidden="true" />
              <span>{t("big.hide")}</span>
            </button>
          )}
        </div>
      </div>
      <button type="button" tabIndex={-1} aria-hidden="true" className="big-veil-close" onClick={onClose} />
    </BigLayer>
  );
}

/**
 * The Store seen from the sofa: the same deals, tabs and choices as the page of the desktop
 * (both are lib/useDeals.ts), in a grid. A deal is bought in the browser, where the controller
 * does not reach: the sheet of a deal says so before opening it.
 */
export function BigStore({ games, ownedSteamAppIds, theme, onChangeStore, onError, onBar }: BigStoreProps) {
  const { t, number } = useI18n();
  const { config, pick, overlay } = useBigPicture();
  const store = config.store;
  const deals = useDeals({ games, ownedSteamAppIds, store, onChangeStore, theme, onError });
  const { tabs, tab, listTab, ordered, picks, likedNow, likedIds, narrowed } = deals;
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [opened, setOpened] = useState<StoreItem | null>(null);
  const [isSearching, setIsSearching] = useState(false);

  const items: StoreItem[] =
    tab === "picks"
      ? [...picks.alike.map((deal) => itemOf(deal)), ...picks.different.map((deal) => itemOf(deal, t("store.picksDifferent")))]
      : tab === "liked"
        ? likedNow.map(({ entry, deal, state }) =>
            deal
              ? itemOf(deal)
              : { id: entry.id, deal, entry, note: t(state === "gone" ? "store.likedGone" : "store.likedUnknown") }
          )
        : ordered.map((deal) => itemOf(deal));
  const idsKey = items.map((item) => item.id).join("\n");
  const ids = useMemo(() => (idsKey === "" ? [] : idsKey.split("\n")), [idsKey]);

  const searchTab: StoreTab | undefined = listTab ? undefined : tabs.find(([name]) => name !== "picks" && name !== "liked")?.[0];
  const canSearch = listTab || searchTab !== undefined;
  const { containerRef, start, end, style, selectedAt, focusedAt, goTo, move } = useBigGrid({
    ids,
    selectedId,
    onSelect: setSelectedId,
    listKey: [tab, deals.sort, deals.minDiscount, deals.maxPrice, deals.searched].join("|"),
    above: ".big-store-bar",
    below: ".big-more button",
  });

  const isLoading = listTab ? deals.tabLoading : deals.isLoading;
  const isWaiting = isLoading && tab !== "liked";
  /**
   * Nobody chose where the focus is: it goes to the first of the deals when they arrive, or to
   * what can be done where there are none. Who came here on the pages at the top stays there.
   */
  const waiting = useRef(!document.activeElement?.closest("[data-big-tab]"));
  useEffect(() => {
    const at = document.activeElement;
    if (document.querySelector("[role=dialog]")) return;
    if (ids.length > 0) {
      if (waiting.current) goTo(selectedAt, false);
      waiting.current = false;
    } else if (at === document.body || waiting.current) {
      waiting.current = true;
      focusBig(document.querySelector<HTMLElement>(".big-store .big-empty button"));
    }
    // Only when the list becomes another one: not at every step in it
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids, tab, isWaiting]);
  /**
   * A search was just made: the stores answer one after the other, and until the last one, or
   * until somebody moves, the first of what is found so far is selected.
   */
  const settling = useRef<"no" | "asked" | "answering">("no");
  useEffect(() => {
    if (settling.current === "no" || document.querySelector("[role=dialog]")) return;
    if (ids.length > 0) goTo(0, false);
    if (isWaiting) settling.current = "answering";
    else if (settling.current === "answering") settling.current = "no";
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids, isWaiting, deals.searched]);

  /* The stores and the filters are there only while they are in use: the page is for the deals */
  const [isOpen, setIsOpen] = useState(false);
  /** The stores alone are in sight for a moment: from one to another, with the bar closed. */
  const [isPeeking, setIsPeeking] = useState(false);
  const barRef = useRef<HTMLDivElement>(null);
  /** What had the focus when the bar was opened. */
  const openedFrom = useRef<HTMLElement | null>(null);
  const openBar = () => {
    if (tabs.length === 0) return;
    openedFrom.current = document.activeElement as HTMLElement | null;
    setIsOpen(true);
  };
  const closeBar = (toDeals = false) => {
    setIsOpen(false);
    const from = toDeals ? null : openedFrom.current;
    // A deal is found again by its place: the one there was may no longer be drawn, or listed
    if (from?.isConnected && from.closest("[data-big-tab]")) focusBig(from);
    else if (ids.length > 0) goTo(selectedAt, true);
    else focusBig(document.querySelector<HTMLElement>(".big-store .big-empty button"));
  };
  useLayoutEffect(() => {
    const bar = barRef.current;
    if (!isOpen || !bar) return;
    // The suggestions and the liked ones have no filters: there, the stores
    if (!bar.contains(document.activeElement)) {
      focusBig(bar.querySelector<HTMLElement>(".big-filter:not([data-clear])") ?? bar.querySelector<HTMLElement>("[data-big-up]"));
    }
    // Whoever goes elsewhere is done with it, the mouse included; what is opened from it is its own
    const onFocus = (event: FocusEvent) => {
      const to = event.target as HTMLElement;
      if (!bar.contains(to) && !to.closest("[role=dialog]")) setIsOpen(false);
    };
    document.addEventListener("focusin", onFocus);
    return () => document.removeEventListener("focusin", onFocus);
  }, [isOpen]);
  useEffect(() => {
    if (!isPeeking) return;
    const timer = window.setTimeout(() => setIsPeeking(false), PEEK_MS);
    return () => window.clearTimeout(timer);
  }, [isPeeking, tab]);
  const inUse = [deals.minDiscount !== null, deals.maxPrice !== null].filter(Boolean).length;
  const hasFailed = deals.failedStores.length > 0;
  useLayoutEffect(() => {
    // Neither the search nor the filters touch the suggestions and the liked ones
    onBar({ isOpen, search: listTab ? deals.searched : "", inUse: listTab ? inUse : 0, hasFailed });
  }, [onBar, isOpen, listTab, deals.searched, inUse, hasFailed]);

  const showTab = (name: StoreTab) => {
    setSelectedId(null);
    deals.setTab(name);
  };
  const turnTab = (delta: -1 | 1) => {
    if (tabs.length < 2) return;
    const at = tabs.findIndex(([name]) => name === tab);
    const [next] = tabs[(at + delta + tabs.length) % tabs.length];
    // In the bar the focus goes with the stores, from the grid to the first deal of the new list
    if (isOpen) focusBig(document.getElementById(`big-store-${next}`));
    else {
      (document.activeElement as HTMLElement | null)?.blur();
      openedFrom.current = null;
      setIsPeeking(true);
    }
    showTab(next);
  };
  /** The tab and the deal one was on before searching. */
  const beforeSearch = useRef<{ tab: StoreTab | null; selectedId: string | null } | null>(null);
  const leaveSearch = () => {
    const before = beforeSearch.current;
    beforeSearch.current = null;
    (document.activeElement as HTMLElement | null)?.blur();
    waiting.current = true;
    settling.current = "no";
    deals.searchFor("");
    if (before?.tab) deals.setTab(before.tab);
    setSelectedId(before?.selectedId ?? null);
  };
  const search = (query: string) => {
    setIsSearching(false);
    if (query === deals.searched) return;
    if (!query) {
      leaveSearch();
      return;
    }
    beforeSearch.current ??= { tab, selectedId: ids[selectedAt] ?? null };
    // The liked ones and the suggestions are not searched: the lists of the stores are
    if (searchTab) deals.setTab(searchTab);
    setSelectedId(null);
    settling.current = "asked";
    waiting.current = true;
    deals.searchFor(query);
  };
  const like = (item: StoreItem) => (item.deal ? deals.toggleLike(item.deal) : deals.forgetLiked(item.id));

  useBigCommands(LAYER.page, (command) => {
    waiting.current = false;
    settling.current = "no";
    if (command.type === "jump") {
      turnTab(command.delta);
      return true;
    }
    if (command.type === "search" && canSearch) {
      setIsSearching(true);
      return true;
    }
    if (command.type === "details") {
      const at = focusedAt();
      if (at !== null && items[at]) like(items[at]);
      return true;
    }
    if (command.type === "filters") {
      if (isOpen) closeBar();
      else openBar();
      return true;
    }
    const at = document.activeElement;
    const isDown = command.type === "move" && command.direction === "down";
    if (isOpen) {
      const filter = isDown && at?.closest(".big-tabs") ? barRef.current?.querySelector<HTMLElement>(".big-filter") : null;
      if (filter) return focusBig(filter);
      if (command.type === "back" || isDown) {
        closeBar(isDown);
        return true;
      }
    }
    if (command.type === "back" && listTab && deals.searched) {
      leaveSearch();
      return true;
    }
    // From the pages at the top to the deal that was selected, not to the one below them
    if (isDown && at?.closest(".big-top") && ids.length > 0) {
      goTo(selectedAt, true);
      return true;
    }
    return move(command);
  });

  const pickNumber = (title: string, any: string, values: number[], chosen: number | null, label: (value: number) => string, onPick: (value: number | null) => void) =>
    pick({
      title,
      options: [
        { id: ANY, label: any, chosen: chosen === null },
        ...values.map((value) => ({ id: String(value), label: label(value), chosen: chosen === value })),
      ],
      onPick: (id) => {
        setSelectedId(null);
        onPick(id === ANY ? null : Number(id));
      },
    });
  const discountLabel = (percent: number) => t("store.discountAtLeast", { percent });
  const priceLabel = (price: number) => t("store.priceUpTo", { price: deals.priceLimit(price) });
  const sortLabel = t(DEAL_SORTS.find(([name]) => name === deals.sort)?.[1] ?? "store.sortFeatured");

  const emptyText =
    tab === "liked"
      ? t("store.likedEmpty")
      : deals.shownStores.length === 0 || tab === null
        ? t("big.noStores")
        : isLoading
          ? t("deals.loading")
          : tab === "picks"
            ? t("store.picksEmpty")
            : t(deals.tabFailed || deals.offline ? "deals.offline" : narrowed ? "store.noMatches" : "deals.empty");
  /** What can be done where there is nothing. */
  const whenEmpty = deals.tabFailed || deals.offline
    ? { label: "store.retry" as const, act: deals.retryFailed }
    : listTab && deals.searched
      ? { label: "common.search" as const, act: () => setIsSearching(true) }
      : { label: listTab ? ("big.filters" as const) : ("big.hintStore" as const), act: openBar };

  return (
    <section className="big-store" data-bar={isOpen && listTab ? "filters" : isOpen || isPeeking ? "stores" : undefined}>
      {(isOpen || isPeeking) && tabs.length > 0 && (
        <div ref={barRef} className="big-store-bar" onFocus={() => setIsOpen(true)}>
          <div className="big-tabs scroll-area" role="tablist" aria-label={t("store.tabs")}>
            {tabs.map(([name, label, count]) => (
              <button
                key={name}
                id={`big-store-${name}`}
                type="button"
                role="tab"
                aria-selected={tab === name}
                data-big-up={tab === name ? "" : undefined}
                onClick={() => showTab(name)}
              >
                {name === "liked" && <Heart aria-hidden="true" />}
                <span>{label}</span>
                {deals.failedStores.some((store) => store === name) ? (
                  <TriangleAlert aria-hidden="true" className="big-failed" />
                ) : (
                  <small>{count}</small>
                )}
              </button>
            ))}
          </div>
          {isOpen && listTab && (
            <div className="big-filters">
              {deals.searched.trim() !== "" && (
                <button
                  type="button"
                  className="big-filter"
                  data-set=""
                  data-clear=""
                  aria-label={`${t("store.clearSearch")}: ${deals.searched}`}
                  onClick={leaveSearch}
                >
                  <X aria-hidden="true" />
                  <span>{deals.searched}</span>
                </button>
              )}
              <BigFilter
                icon={<BadgePercent aria-hidden="true" />}
                label={t("store.minDiscount")}
                value={deals.minDiscount === null ? t("store.anyDiscount") : discountLabel(deals.minDiscount)}
                isSet={deals.minDiscount !== null}
                onClick={() =>
                  pickNumber(t("store.minDiscount"), t("store.anyDiscount"), MIN_DISCOUNTS, deals.minDiscount, discountLabel, deals.setMinDiscount)
                }
              />
              <BigFilter
                icon={<Tag aria-hidden="true" />}
                label={t("store.maxPrice")}
                value={deals.maxPrice === null ? t("store.anyPrice") : priceLabel(deals.maxPrice)}
                isSet={deals.maxPrice !== null}
                onClick={() =>
                  pickNumber(t("store.maxPrice"), t("store.anyPrice"), MAX_PRICES, deals.maxPrice, priceLabel, deals.setMaxPrice)
                }
              />
              <BigFilter
                icon={<ArrowDownWideNarrow aria-hidden="true" />}
                label={t("store.sort")}
                value={sortLabel}
                isSet={false}
                onClick={() =>
                  pick({
                    title: t("store.sort"),
                    options: DEAL_SORTS.map(([name, label]) => ({ id: name, label: t(label), chosen: deals.sort === name })),
                    onPick: (id) => {
                      setSelectedId(null);
                      deals.setSort(id as DealSort);
                    },
                  })
                }
              />
              {deals.failedStores.length > 0 && (
                <button type="button" className="big-filter" data-warning="" onClick={deals.retryFailed}>
                  <RotateCw aria-hidden="true" />
                  <span>
                    {t("store.retry")}: {deals.failedStores.map((name) => storeLabel(name, t)).join(", ")}
                  </span>
                </button>
              )}
              {ordered.length > 0 && (
                <p className="big-count">
                  {t("store.shownOf", { shown: number(ordered.length), total: deals.countLabel(deals.tabCount) })}
                </p>
              )}
            </div>
          )}
        </div>
      )}
      <BigScroll className="big-scroll">
        {items.length === 0 && (
          <div className="big-empty">
            <p>
              {isWaiting && <LoaderCircle aria-hidden="true" className="big-spinner" />}
              {emptyText}
            </p>
            {!isWaiting && tabs.length > 0 && (
              <button
                type="button"
                className="big-button"
                data-big-first=""
                onClick={whenEmpty.act}
              >
                {t(whenEmpty.label)}
              </button>
            )}
          </div>
        )}
        <div ref={containerRef} className="big-grid big-deals" style={style}>
          {items.slice(start, end).map((item, offset) => {
            const index = start + offset;
            const { deal, entry } = item;
            const owned = deal?.steamAppid != null && ownedSteamAppIds.has(deal.steamAppid);
            return (
              <button
                key={item.id}
                type="button"
                className="big-cell"
                data-index={index}
                data-big-first={index === selectedAt ? "" : undefined}
                aria-label={entry.title}
                onFocus={() => setSelectedId(item.id)}
                onClick={() => setOpened(item)}
              >
                <DealPicture item={item}>
                  {deal && <DealDiscount deal={deal} />}
                  {likedIds.has(item.id) && (
                    <span className="big-liked">
                      <Heart role="img" aria-label={t("store.liked")} className="favorite-on-cover" />
                    </span>
                  )}
                  {owned && <span className="big-owned">{t("deals.owned")}</span>}
                  {deal && <DealEnding deal={deal} />}
                </DealPicture>
                <span className="big-cell-title">{entry.title}</span>
                <span className="big-deal-line">
                  <span className="big-deal-where">
                    {item.note ?? deal?.seller ?? storeLabel(entry.store, t)}
                  </span>
                  {deal && <DealPrice deal={deal} />}
                </span>
              </button>
            );
          })}
        </div>
        {listTab && (
          <div className="big-more">
            <div ref={deals.setListEnd} aria-hidden="true" />
            {deals.loadingMore && <p role="status">{t("store.loadingMore")}</p>}
            {!deals.loadingMore && deals.stalled && (
              <button type="button" className="big-button" onClick={deals.loadMore}>
                {t("store.loadMore")}
              </button>
            )}
            {deals.capped && <p>{t("store.refine")}</p>}
          </div>
        )}
      </BigScroll>

      {overlay &&
        createPortal(
          <>
            {isSearching && (
              <BigTyping
                label={t("store.search")}
                hint={t("store.search")}
                first={listTab ? deals.searched : ""}
                onSearch={search}
                onClose={() => setIsSearching(false)}
              />
            )}
            {opened && (
              <BigDeal
                item={opened}
                owned={opened.deal?.steamAppid != null && ownedSteamAppIds.has(opened.deal.steamAppid)}
                liked={likedIds.has(opened.id)}
                onOpen={() => {
                  setOpened(null);
                  void deals.openDeal(opened.entry);
                }}
                onToggleLike={() => {
                  like(opened);
                  // One the stores no longer list was here only for being liked
                  if (!opened.deal) setOpened(null);
                }}
                onHide={() => {
                  setOpened(null);
                  if (opened.deal) deals.hideDeal(opened.deal);
                }}
                onClose={() => setOpened(null)}
              />
            )}
          </>,
          overlay
        )}
    </section>
  );
}
