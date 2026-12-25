import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { detectCountry, useI18n, type MessageKey } from "../i18n";
import type {
  Deal,
  DealQuery,
  DealSort,
  DealStore,
  DetectedGame,
  LikedDeal,
  StoreConfig,
  StoreTab,
  ThemeStore,
} from "../types/game";
import { DEAL_STORES, fetchDealsPage, fetchSteamDeals, openStorePage } from "./backend";
import {
  MAX_PAGE,
  NO_FILTERS,
  addCounts,
  canLoadMore,
  isPaged,
  loadsByItself,
  noPages,
  noneAnswered,
  pagesKey,
  passesFilters,
  searchWords,
  sortDeals,
  storeCount,
  storeQuery,
  withPage,
  type DealFilters,
  type StorePages,
  type TabCount,
} from "./dealPages";
import { ENDING_SOON_MS, storeLabel } from "./deals";
import { storePicks } from "./storePicks";

/** The orders offered: Steam and GOG are asked for the ones they can do, the page sorts the rest. */
export const DEAL_SORTS: [DealSort, MessageKey][] = [
  ["featured", "store.sortFeatured"],
  ["discount", "store.sortDiscount"],
  ["price", "store.sortPrice"],
  ["ending", "store.sortEnding"],
  ["title", "store.sortTitle"],
];

/** The lowest discounts the filter offers, in percent. */
export const MIN_DISCOUNTS = [25, 50, 75, 90];
/** The highest prices the filter offers, in whole units of the currency. */
export const MAX_PRICES = [5, 10, 20, 40];
/** How long typing waits before the stores are searched. */
const SEARCH_PAUSE_MS = 400;
/** How far below the screen the end of the list can be when the next page is read. */
const NEAR_END_PX = 900;

/** The end of the list is in view, or nearly, in the area that scrolls it. */
function nearEnd(end: HTMLElement): boolean {
  const area = end.closest(".scroll-area");
  const bottom = area ? area.getBoundingClientRect().bottom : window.innerHeight;
  return end.getBoundingClientRect().top <= bottom + NEAR_END_PX;
}

/** A liked deal as the stores list it now, or why it is not shown as a deal. */
export interface LikedNow {
  entry: LikedDeal;
  deal: Deal | null;
  /** "gone": the store's whole list was read, or Steam was asked, and the deal is not in it. */
  state: "listed" | "gone" | "unknown";
}

/** What is said of a deal in words: who sells it, and when it starts or ends. */
export function useDealWords(deal: Deal) {
  const { t, shortDate, relativeFuture } = useI18n();
  // Among the other shops, the one that sells it is the name that matters
  const store = deal.seller ?? storeLabel(deal.store, t);
  const endsSoon = deal.endsAt !== null && deal.endsAt > Date.now() && deal.endsAt - Date.now() <= ENDING_SOON_MS;
  const timing = deal.upcoming
    ? deal.startsAt !== null
      ? t("deals.freeFrom", { date: shortDate(deal.startsAt) })
      : null
    : deal.endsAt !== null
      ? endsSoon
        ? t("store.endsIn", { when: relativeFuture(deal.endsAt) })
        : t("deals.until", { date: shortDate(deal.endsAt) })
      : null;
  return { store, endsSoon, timing };
}

export interface DealsOptions {
  /** Every game of the library, for what the user plays and already owns. */
  games: DetectedGame[];
  ownedSteamAppIds: ReadonlySet<string>;
  store: StoreConfig;
  onChangeStore: (next: StoreConfig) => void;
  /** How the active theme arranges the page: here, its tabs. */
  theme: ThemeStore;
  onError: (message: string) => void;
  /** Only the stores' first pages, as they list them: what the Home page shows of the Store. */
  firstPagesOnly?: boolean;
}

/**
 * Everything the Store does but how it looks: the pages of deals read from the stores, the
 * tabs, the search, the filters and the order, the deals liked and hidden. The page of the
 * desktop (StoreView) and the one of Big Picture (BigStore) are two ways to draw it.
 */
export function useDeals({
  games,
  ownedSteamAppIds,
  store,
  onChangeStore,
  theme,
  onError,
  firstPagesOnly = false,
}: DealsOptions) {
  const { t, lang, number } = useI18n();
  const country = detectCountry(lang);
  const [pages, setPages] = useState<Partial<Record<DealStore, StorePages>>>({});
  // The tab the user picked; until then, and whenever it is no longer offered, the first one.
  // The pick is forgotten when the Liked tab a theme leaves out goes away with its last deal
  const [pickedTab, setPickedTab] = useState<StoreTab | null>(null);
  const [sort, setSort] = useState<DealSort>("featured");
  /** What is in the search box; `searched`, what the stores were asked, a moment after typing stops. */
  const [typed, setTyped] = useState("");
  const [searched, setSearched] = useState("");
  const [minDiscount, setMinDiscount] = useState<number | null>(null);
  const [maxPrice, setMaxPrice] = useState<number | null>(null);
  /** What Steam said of the liked Steam deals not among the pages read; `deals` null while asked. */
  const [likedLookup, setLikedLookup] = useState<{ key: string; deals: Deal[] | null; failed: boolean } | null>(null);
  /** The end of the list, and whether it is in view (or nearly). */
  const [listEnd, setListEnd] = useState<HTMLElement | null>(null);
  const [atEnd, setAtEnd] = useState(false);

  useEffect(() => {
    const pause = window.setTimeout(() => setSearched(typed), SEARCH_PAUSE_MS);
    return () => window.clearTimeout(pause);
  }, [typed]);

  const hiddenStoresKey = store.hiddenStores.join("|");
  const shownStores = useMemo(
    () => DEAL_STORES.filter((name) => !store.hiddenStores.includes(name)),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [hiddenStoresKey]
  );
  // The Home page shows the stores' first pages, as they list them
  const queryText = firstPagesOnly ? "" : searched;
  const querySort: DealSort = firstPagesOnly ? "featured" : sort;
  const queryPrice = firstPagesOnly ? null : maxPrice;
  /** What each store is asked, and what its pages depend on. */
  const asked = useMemo(() => {
    const query: DealQuery = { text: queryText, sort: querySort, maxPrice: queryPrice };
    return new Map(shownStores.map((name) => [name, { query: storeQuery(name, query), key: pagesKey(lang, name, query) }]));
  }, [shownStores, lang, queryText, querySort, queryPrice]);
  const filters: DealFilters = useMemo(
    () => (firstPagesOnly ? NO_FILTERS : { words: searchWords(searched), minDiscount, maxPrice }),
    [firstPagesOnly, searched, minDiscount, maxPrice]
  );
  const hiddenDeals = useMemo(() => new Set(store.hiddenDeals), [store.hiddenDeals]);
  /** A deal makes it to the screen: not hidden, not over, and it passes the filters. */
  const isShown = useCallback(
    (deal: Deal) =>
      !hiddenDeals.has(deal.id) &&
      (deal.upcoming || deal.endsAt === null || deal.endsAt > Date.now()) &&
      passesFilters(deal, filters),
    [hiddenDeals, filters]
  );

  // Read in callbacks that outlive a render
  const pagesNow = useRef(pages);
  pagesNow.current = pages;
  const isShownNow = useRef(isShown);
  isShownNow.current = isShown;
  /** Only the answer to a store's latest request counts. */
  const tickets = useRef(new Map<DealStore, number>());

  /** Reads a page of a store: the first one starts its list again, a later one adds to it. */
  const load = useCallback(
    async (name: DealStore, page: number, forceRefresh = false) => {
      const target = asked.get(name);
      if (!target) return;
      const ticket = (tickets.current.get(name) ?? 0) + 1;
      tickets.current.set(name, ticket);
      setPages((current) => {
        // Read again, a store's list stays until the answer takes its place
        const known = current[name];
        const base = !known || known.key !== target.key ? noPages(target.key) : known;
        return { ...current, [name]: { ...base, status: "loading" } };
      });
      try {
        const answer = await fetchDealsPage(name, page, target.query, country, forceRefresh, `${lang}|${hiddenStoresKey}`);
        if (tickets.current.get(name) !== ticket) return;
        setPages((current) => {
          const known = current[name];
          const base = known && known.key === target.key ? known : noPages(target.key);
          return { ...current, [name]: withPage(base, answer, isShownNow.current) };
        });
      } catch {
        if (tickets.current.get(name) !== ticket) return;
        setPages((current) => {
          const known = current[name];
          return known ? { ...current, [name]: { ...known, status: "failed" } } : current;
        });
      }
    },
    [asked, country, lang, hiddenStoresKey]
  );

  // Each store shown is read for what it is asked: at first, and again when the search, the
  // order, the price or the language change. A store left out is forgotten, and read afresh
  // if it is shown again
  useEffect(() => {
    setPages((current) => {
      const kept = Object.fromEntries(Object.entries(current).filter(([name]) => asked.has(name as DealStore)));
      return Object.keys(kept).length === Object.keys(current).length ? current : kept;
    });
    for (const [name, target] of asked) {
      if (pagesNow.current[name]?.key !== target.key) void load(name, 1);
    }
  }, [asked, load]);

  const refresh = () => {
    setLikedLookup(null);
    for (const name of asked.keys()) void load(name, 1, true);
  };

  // What the page works on: the stores the user keeps, less the deals they hid or that ended
  const read = useMemo(() => shownStores.flatMap((name) => pages[name]?.deals ?? []), [pages, shownStores]);
  const deals = useMemo(() => {
    const now = Date.now();
    return read.filter((deal) => !hiddenDeals.has(deal.id) && (deal.upcoming || deal.endsAt === null || deal.endsAt > now));
  }, [read, hiddenDeals]);
  const picks = useMemo(() => storePicks(deals, games, ownedSteamAppIds), [deals, games, ownedSteamAppIds]);
  const likedIds = useMemo(() => new Set(store.liked.map((deal) => deal.id)), [store.liked]);

  // The tabs the theme lists, in its order. A store the user hid has no tab, whatever the theme says
  const shownIn = (name: DealStore) => deals.filter((deal) => deal.store === name && passesFilters(deal, filters)).length;
  const counts = new Map(shownStores.map((name) => [name, storeCount(name, pages[name], shownIn(name), filters)]));
  const allCount = addCounts([...counts.values()]);
  const countLabel = (count: TabCount) => `${number(count.value)}${count.more ? "+" : ""}`;
  const themed: [StoreTab, string, string][] = theme.tabs.flatMap((name): [StoreTab, string, string][] => {
    switch (name) {
      case "all":
        return [[name, t("store.all"), countLabel(allCount)]];
      case "picks":
        return [[name, t("store.picks"), number(picks.alike.length + picks.different.length)]];
      case "liked":
        return [[name, t("store.liked"), number(store.liked.length)]];
      default: {
        const count = counts.get(name);
        return count ? [[name, storeLabel(name, t), countLabel(count)]] : [];
      }
    }
  });
  // The deals the user likes are theirs: while there are any, their tab is there, last,
  // also under a theme that leaves it out. It is the one place that lists them, where one
  // can be taken off the list, and what the alert about deals ending leads to
  const tabs: [StoreTab, string, string][] =
    theme.tabs.includes("liked") || store.liked.length === 0
      ? themed
      : [...themed, ["liked", t("store.liked"), number(store.liked.length)]];
  // `null` when the theme lists only stores and the user hid every one of them
  const tab: StoreTab | null = firstPagesOnly ? null : tabs.some(([name]) => name === pickedTab) ? pickedTab : (tabs[0]?.[0] ?? null);
  const likedTabGone = pickedTab === "liked" && store.liked.length === 0 && !theme.tabs.includes("liked");
  useEffect(() => {
    if (likedTabGone) setPickedTab(null);
  }, [likedTabGone]);
  /** The tab lists deals of the stores: all of them, or one. */
  const listTab = tab !== null && tab !== "liked" && tab !== "picks";
  /** The stores read a page at a time whose list the tab shows: where the end of the list reads more. */
  const tabStores: DealStore[] = !listTab
    ? []
    : tab === "all"
      ? shownStores.filter(isPaged)
      : isPaged(tab)
        ? [tab]
        : [];

  // The end of the list: in view, or nearly, the next pages are read
  useEffect(() => {
    if (!listEnd) {
      setAtEnd(false);
      return;
    }
    const observer = new IntersectionObserver(([entry]) => setAtEnd(entry.isIntersecting), {
      root: listEnd.closest(".scroll-area"),
      rootMargin: `0px 0px ${NEAR_END_PX}px 0px`,
    });
    observer.observe(listEnd);
    return () => observer.disconnect();
  }, [listEnd]);
  const byItself = tabStores.filter((name) => loadsByItself(pages[name]));
  // A page read that leaves the end in view is followed by the next one
  const byItselfKey = byItself.map((name) => `${name}:${pages[name]?.page}`).join("|");
  useEffect(() => {
    // The observer may not have seen yet that the page just read pushed the end out of view
    if (!atEnd || !listEnd || !nearEnd(listEnd)) return;
    for (const name of byItself) void load(name, (pagesNow.current[name]?.page ?? 0) + 1);
    // `byItself` is what `byItselfKey` says
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [atEnd, byItselfKey, listEnd, load]);
  const loadMore = () => {
    for (const name of tabStores.filter((name) => canLoadMore(pages[name]))) {
      setPages((current) => {
        const known = current[name];
        return known ? { ...current, [name]: { ...known, idleLoads: 0 } } : current;
      });
      void load(name, (pages[name]?.page ?? 0) + 1);
    }
  };

  // The liked deals as the stores list them now. A liked Steam deal not among the pages read
  // is asked of Steam; for Epic's, GOG's and the Microsoft Store's, that cannot be done, and
  // they are listed as not read
  const readById = useMemo(() => new Map(read.map((deal) => [deal.id, deal])), [read]);
  const lookupKey = store.liked
    .filter((entry) => entry.store === "steam" && !readById.has(entry.id))
    .map((entry) => entry.id.slice("steam:".length))
    .sort()
    .join(",");
  const steamShown = shownStores.includes("steam");
  useEffect(() => {
    if (tab !== "liked" || lookupKey === "" || !steamShown || likedLookup?.key === lookupKey) return;
    setLikedLookup({ key: lookupKey, deals: null, failed: false });
    const settle = (deals: Deal[], failed: boolean) =>
      setLikedLookup((current) => (current?.key === lookupKey ? { key: lookupKey, deals, failed } : current));
    fetchSteamDeals(lookupKey.split(","), country).then(
      (found) => settle(found, false),
      () => settle([], true)
    );
  }, [tab, lookupKey, steamShown, likedLookup?.key, country]);

  const openDeal = async (deal: { url: string }) => {
    try {
      await openStorePage(deal.url);
    } catch (err) {
      onError(typeof err === "string" ? err : t("deals.openError"));
    }
  };
  const toggleLike = (deal: Deal) =>
    onChangeStore({
      ...store,
      liked: likedIds.has(deal.id)
        ? store.liked.filter((entry) => entry.id !== deal.id)
        : [...store.liked, { id: deal.id, store: deal.store, title: deal.title, url: deal.url, endsAt: deal.endsAt }],
    });
  const forgetLiked = (id: string) => onChangeStore({ ...store, liked: store.liked.filter((liked) => liked.id !== id) });
  const hideDeal = (deal: Deal) =>
    onChangeStore({
      ...store,
      hiddenDeals: [...store.hiddenDeals.filter((id) => id !== deal.id), deal.id],
      // A deal the user no longer wants to see is not one they like
      liked: store.liked.filter((entry) => entry.id !== deal.id),
    });

  const statusOf = (name: DealStore) => pages[name]?.status;
  const isLoading = shownStores.some((name) => statusOf(name) === "loading");
  const failedStores = shownStores.filter((name) => statusOf(name) === "failed");
  const offline = deals.length === 0 && failedStores.length > 0 && !isLoading;
  const fetchedTimes = shownStores.flatMap((name) => (pages[name]?.page ? [pages[name]?.fetchedAt ?? 0] : [])).filter((time) => time > 0);
  const fetchedAt = fetchedTimes.length > 0 ? Math.min(...fetchedTimes) : null;
  const retryFailed = () => {
    for (const name of failedStores) void load(name, (pages[name]?.page ?? 0) + 1);
  };

  // The deals of a list tab, filtered and in order
  const listed = !listTab ? [] : tab === "all" ? deals : deals.filter((deal) => deal.store === tab);
  const ordered = sortDeals(listed.filter((deal) => passesFilters(deal, filters)), sort, filters.words);
  const tabCount = tab === "all" ? allCount : listTab ? (counts.get(tab) ?? { value: 0, more: false }) : allCount;
  const tabLoading = listTab && (tab === "all" ? shownStores : [tab]).some((name) => statusOf(name) === "loading");
  /** A tab with nothing in it because its store, or every store, did not answer. */
  const tabFailed = listTab && listed.length === 0 && noneAnswered(tab === "all" ? shownStores : [tab], pages);
  const loadingMore = tabStores.some((name) => statusOf(name) === "loading" && (pages[name]?.page ?? 0) >= 1);
  const stalled = tabStores.some((name) => canLoadMore(pages[name]) && !loadsByItself(pages[name]));
  const capped = tabStores.some((name) => {
    const known = pages[name];
    return known !== undefined && known.page >= MAX_PAGE && (known.total ?? 0) > known.deals.length;
  });
  const narrowed = searched.trim() !== "" || minDiscount !== null || maxPrice !== null;
  // The currency of the prices the filter speaks of: Steam's, GOG's and the Microsoft Store's, the country's
  const currency = deals.find((deal) => isPaged(deal.store))?.currency ?? deals[0]?.currency ?? "EUR";
  const priceLimit = (amount: number) => {
    try {
      return new Intl.NumberFormat(lang, { style: "currency", currency, maximumFractionDigits: 0 }).format(amount);
    } catch {
      return `${amount} ${currency}`;
    }
  };
  /** The lists as they were read before a search: without it they are found again, as long as they were. */
  const beforeSearch = useRef<typeof pages>({});
  const searchFor = (text: string) => {
    if (text.trim() !== "") {
      if (searched.trim() === "") beforeSearch.current = pages;
    } else if (searched.trim() !== "") {
      const unsearched: DealQuery = { text: "", sort: querySort, maxPrice: queryPrice };
      const kept = shownStores.flatMap((name) => {
        const known = beforeSearch.current[name];
        if (!known || known.page === 0 || known.key !== pagesKey(lang, name, unsearched)) return [];
        // What was being read for it then is no longer waited for
        tickets.current.set(name, (tickets.current.get(name) ?? 0) + 1);
        return [[name, { ...known, status: known.status === "loading" ? "idle" : known.status }] as const];
      });
      beforeSearch.current = {};
      if (kept.length > 0) setPages((current) => ({ ...current, ...Object.fromEntries(kept) }));
    }
    setTyped(text);
    setSearched(text);
  };
  const clearSearch = () => {
    setTyped("");
    setSearched("");
  };

  const lookedUp = new Map((likedLookup?.key === lookupKey ? (likedLookup.deals ?? []) : []).map((deal) => [deal.id, deal]));
  const steamAnswered = likedLookup?.key === lookupKey && likedLookup.deals !== null && !likedLookup.failed;
  const likedNow: LikedNow[] = store.liked.map((entry) => {
    const deal = readById.get(entry.id) ?? lookedUp.get(entry.id) ?? null;
    if (deal) return { entry, deal, state: "listed" };
    // That an offer is over can be said where the store's whole list was read, or Steam was asked
    const whole = !isPaged(entry.store) && statusOf(entry.store) === "idle" && (pages[entry.store]?.page ?? 0) >= 1;
    const gone = entry.store === "steam" ? steamAnswered || lookupKey === "" : whole;
    return { entry, deal: null, state: gone ? "gone" : "unknown" };
  });

  return {
    /** The deals read that can be shown, whatever the tab and the filters. */
    deals,
    picks,
    likedIds,
    likedNow,
    shownStores,
    /** The tabs, as name, label and count; `null` in `tab` when there is none to show. */
    tabs,
    tab,
    setTab: setPickedTab,
    listTab,
    tabCount,
    allCount,
    countLabel,
    /** The deals of a tab that lists the stores', filtered and in order. */
    ordered,
    /** The search as typed; the stores are asked for it a moment after. */
    typed,
    setTyped,
    /** What the stores were asked for. */
    searched,
    searchNow: () => setSearched(typed),
    /** Asks for these words at once; with none, goes back to the lists as they were. */
    searchFor,
    clearSearch,
    sort,
    setSort,
    minDiscount,
    setMinDiscount,
    maxPrice,
    setMaxPrice,
    priceLimit,
    narrowed,
    isLoading,
    tabLoading,
    tabFailed,
    loadingMore,
    /** The end of the list no longer reads by itself: `loadMore` does. */
    stalled,
    loadMore,
    /** The deepest page was read and the store has more. */
    capped,
    /** Goes on what comes after the list: in view, the next pages are read. */
    setListEnd,
    offline,
    failedStores,
    retryFailed,
    fetchedAt,
    refresh,
    openDeal,
    toggleLike,
    hideDeal,
    /** Takes a deal off the liked ones, also one the stores no longer list. */
    forgetLiked,
  };
}
