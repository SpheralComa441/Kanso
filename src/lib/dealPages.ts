/**
 * What the Store page does with the pages of deals it reads: one list per store, each deal
 * once, the filters only the page can apply, the order, the counts on the tabs, and when the
 * end of the list reads another page. No React and no Tauri here: plain functions, tested on
 * their own (tests/web/dealPages.test.ts).
 */
import type { Deal, DealQuery, DealSort, DealsPage, DealStore } from "../types/game";

/** The deepest page the backend reads (it says there is no more past it). */
export const MAX_PAGE = 100;
/** Pages read in a row that add nothing the page shows, before the end of the list stops reading by itself. */
export const MAX_IDLE_LOADS = 3;

/** Steam, Epic, GOG and the Microsoft Store are read a page at a time; the other shops are read whole. */
export function isPaged(store: DealStore): boolean {
  return store === "steam" || store === "epic" || store === "gog" || store === "microsoft";
}

/**
 * Steam and GOG are asked the search, the highest price and the order, and say how many deals
 * they have for it. Epic and the Microsoft Store list their deals in their own order and take
 * no search: the page filters and sorts the pages it has read of them, as it does the stores
 * read whole.
 */
export function isSearched(store: DealStore): boolean {
  return store === "steam" || store === "gog";
}

/** What the page has read of a store. */
export interface StorePages {
  /** What the pages depend on: the language and the query as the store is asked it. */
  key: string;
  /** Its deals in the store's order, each once. */
  deals: Deal[];
  /** The last page read, 0 before the first. */
  page: number;
  hasMore: boolean;
  /** What the store says it has for the query; null while unknown. */
  total: number | null;
  /** A page is being read; or the last one could not be (the pages read before stay). */
  status: "idle" | "loading" | "failed";
  /** Pages read in a row that added nothing the page shows. */
  idleLoads: number;
  /** When the store was asked for the last page read (ms since the epoch), 0 before the first. */
  fetchedAt: number;
}

/** A store not read yet, for `key`. */
export function noPages(key: string): StorePages {
  return { key, deals: [], page: 0, hasMore: true, total: null, status: "idle", idleLoads: 0, fetchedAt: 0 };
}

/**
 * The pages read with one more. A first page starts the list again. A deal already listed is
 * not listed twice: between two pages the store's order can move, and a game seen on one page
 * comes again on the next. `shown` says whether a deal makes it to the screen (filters, hidden
 * deals), to count the pages that add nothing.
 */
export function withPage(current: StorePages, page: DealsPage, shown: (deal: Deal) => boolean = () => true): StorePages {
  const before = page.page <= 1 ? [] : current.deals;
  const seen = new Set(before.map((deal) => deal.id));
  const fresh = page.deals.filter((deal) => !seen.has(deal.id) && Boolean(seen.add(deal.id)));
  return {
    key: current.key,
    deals: [...before, ...fresh],
    page: page.page,
    hasMore: page.hasMore && page.page < MAX_PAGE,
    total: page.total,
    status: "idle",
    idleLoads: page.page > 1 && !fresh.some(shown) ? current.idleLoads + 1 : 0,
    fetchedAt: page.fetchedAt,
  };
}

/**
 * None of these stores answered. A list of theirs with nothing in it is empty for that, not
 * because no deal matches: a store that answered, even with nothing, makes it a real answer.
 */
export function noneAnswered(stores: readonly DealStore[], pages: Partial<Record<DealStore, StorePages>>): boolean {
  return stores.length > 0 && stores.every((store) => pages[store]?.status === "failed");
}

/** The end of the list may read the store's next page: it has more and is not being read. */
export function canLoadMore(pages: StorePages | undefined): boolean {
  return pages !== undefined && pages.status === "idle" && pages.page >= 1 && pages.hasMore;
}

/** The end of the list reads the next page by itself, until pages stop adding anything. */
export function loadsByItself(pages: StorePages | undefined): boolean {
  return canLoadMore(pages) && (pages?.idleLoads ?? 0) < MAX_IDLE_LOADS;
}

/**
 * The query as a store is asked it: Steam sorts only by price and by title, GOG also by
 * discount; for the rest each is asked in its own order (the page sorts what it has), so that
 * choosing an order the store cannot do does not read the same pages again. The stores not
 * searched take no query.
 */
export function storeQuery(store: DealStore, query: DealQuery): DealQuery {
  if (!isSearched(store)) return { text: "", sort: "featured", maxPrice: null };
  const asked: DealSort[] = store === "steam" ? ["price", "title"] : ["price", "title", "discount"];
  return {
    text: query.text.split(/\s+/).filter(Boolean).join(" ").slice(0, 80),
    sort: asked.includes(query.sort) ? query.sort : "featured",
    maxPrice: query.maxPrice !== null && query.maxPrice > 0 ? query.maxPrice : null,
  };
}

/** What a store's pages depend on, as one string. */
export function pagesKey(lang: string, store: DealStore, query: DealQuery): string {
  return JSON.stringify([lang, store, storeQuery(store, query)]);
}

/** Text as compared: lower case, without accents. */
function folded(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/** The words of a search, as compared. */
export function searchWords(text: string): string[] {
  return folded(text).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}

/** The title has every word of the search (in any order, accents and case aside). */
export function titleHasWords(title: string, words: string[]): boolean {
  if (words.length === 0) return true;
  const have = folded(title);
  return words.every((word) => have.includes(word));
}

/** What only the page can filter. */
export interface DealFilters {
  /** Words to look for. Steam and GOG were searched by the store: only the others are searched here. */
  words: string[];
  /** Lowest discount, in percent: no store filters by it. */
  minDiscount: number | null;
  /** Highest final price, in each deal's own currency (the other shops' are in USD). */
  maxPrice: number | null;
}

export const NO_FILTERS: DealFilters = { words: [], minDiscount: null, maxPrice: null };

/** The page filters more than the stores did: the counts the stores give no longer hold. */
export function filtersHere(filters: DealFilters): boolean {
  return filters.minDiscount !== null;
}

/** Whether a deal passes the filters. A free game upcoming on Epic has no discount yet: a lowest discount leaves it out. */
export function passesFilters(deal: Deal, filters: DealFilters): boolean {
  if (!isSearched(deal.store) && !titleHasWords(deal.title, filters.words)) return false;
  if (filters.minDiscount !== null && (deal.upcoming || deal.discountPercent < filters.minDiscount)) return false;
  if (filters.maxPrice !== null && !deal.upcoming && deal.finalPrice > filters.maxPrice) return false;
  return true;
}

/**
 * The deals in `sort` order; what has not started yet comes after what can be had now.
 * "featured" keeps each store's own order and takes turns between the stores (the first of
 * each, then the second of each...), so that a page read later goes after what is shown. With
 * a search, the titles that have every word come first: the stores also find games by their
 * tags and by similar words.
 */
export function sortDeals(deals: Deal[], sort: DealSort, words: string[] = []): Deal[] {
  const rank = new Map<string, number>();
  const perStore = new Map<DealStore, number>();
  for (const deal of deals) {
    const next = perStore.get(deal.store) ?? 0;
    rank.set(deal.id, next);
    perStore.set(deal.store, next + 1);
  }
  const match = (deal: Deal) => (titleHasWords(deal.title, words) ? 0 : 1);
  const byTitle = (a: Deal, b: Deal) => a.title.localeCompare(b.title);
  return [...deals].sort((a, b) => {
    if (a.upcoming !== b.upcoming) return a.upcoming ? 1 : -1;
    const matched = match(a) - match(b);
    if (matched !== 0) return matched;
    switch (sort) {
      case "featured":
        return (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0);
      case "price":
        return a.finalPrice - b.finalPrice || byTitle(a, b);
      case "ending":
        return (a.endsAt ?? Number.MAX_SAFE_INTEGER) - (b.endsAt ?? Number.MAX_SAFE_INTEGER) || byTitle(a, b);
      case "title":
        return byTitle(a, b);
      default:
        return b.discountPercent - a.discountPercent || byTitle(a, b);
    }
  });
}

/** What a tab counts: a number, and whether there is more than that. */
export interface TabCount {
  value: number;
  more: boolean;
}

/**
 * What a store's tab counts. For Steam and GOG, the number the store gives for the search,
 * while the page filters nothing more; otherwise (Epic and the Microsoft Store, which give no
 * number, and the stores read whole) what the page shows, with "more" while the store has pages not
 * read yet (once one is read).
 */
export function storeCount(store: DealStore, pages: StorePages | undefined, shown: number, filters: DealFilters): TabCount {
  if (isSearched(store) && !filtersHere(filters) && pages?.total != null) {
    return { value: pages.total, more: false };
  }
  // Before the store's first page, nothing is known of what it has
  return { value: shown, more: isPaged(store) && pages !== undefined && pages.page >= 1 && pages.hasMore };
}

/** The counts of several tabs, added up. */
export function addCounts(counts: TabCount[]): TabCount {
  return counts.reduce((sum, count) => ({ value: sum.value + count.value, more: sum.more || count.more }), { value: 0, more: false });
}
