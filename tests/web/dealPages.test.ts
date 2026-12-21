// What the Store page does with the pages of deals: run with `npm run test:web` (Node 22 reads
// TypeScript as it is, without building).
import { strict as assert } from "node:assert";
import { describe, it } from "node:test";
import {
  MAX_IDLE_LOADS,
  MAX_PAGE,
  NO_FILTERS,
  addCounts,
  canLoadMore,
  isPaged,
  isSearched,
  loadsByItself,
  noPages,
  noneAnswered,
  pagesKey,
  passesFilters,
  searchWords,
  sortDeals,
  storeCount,
  storeQuery,
  titleHasWords,
  withPage,
  type StorePages,
} from "../../src/lib/dealPages.ts";
import type { Deal, DealQuery, DealsPage, DealStore } from "../../src/types/game.ts";

function deal(id: string, more: Partial<Deal> = {}): Deal {
  const store = (more.store ?? id.split(":")[0]) as DealStore;
  return {
    id,
    store,
    title: id,
    url: `https://example.com/${id}`,
    imageUrl: null,
    originalPrice: 20,
    finalPrice: 10,
    discountPercent: 50,
    currency: "EUR",
    startsAt: null,
    endsAt: null,
    upcoming: false,
    steamAppid: null,
    genres: [],
    seller: null,
    ...more,
  };
}

function page(store: DealStore, number: number, ids: string[], more: Partial<DealsPage> = {}): DealsPage {
  return {
    store,
    page: number,
    deals: ids.map((id) => deal(id)),
    hasMore: true,
    total: 1000,
    fetchedAt: 1_000 + number,
    ...more,
  };
}

const QUERY: DealQuery = { text: "", sort: "featured", maxPrice: null };

describe("pages of a store", () => {
  it("adds a later page after the ones read", () => {
    let pages = withPage(noPages("k"), page("steam", 1, ["steam:1", "steam:2"]));
    pages = withPage(pages, page("steam", 2, ["steam:3", "steam:4"]));
    assert.deepEqual(
      pages.deals.map((d) => d.id),
      ["steam:1", "steam:2", "steam:3", "steam:4"]
    );
    assert.equal(pages.page, 2);
    assert.equal(pages.total, 1000);
    assert.equal(pages.status, "idle");
    assert.equal(pages.fetchedAt, 1_002);
  });

  it("lists a deal once when the store's order moves between two pages", () => {
    let pages = withPage(noPages("k"), page("steam", 1, ["steam:1", "steam:2", "steam:3"]));
    pages = withPage(pages, page("steam", 2, ["steam:3", "steam:4", "steam:4", "steam:1"]));
    assert.deepEqual(
      pages.deals.map((d) => d.id),
      ["steam:1", "steam:2", "steam:3", "steam:4"]
    );
  });

  it("lists a deal once when a page has it twice", () => {
    const pages = withPage(noPages("k"), page("gog", 1, ["gog:1", "gog:1", "gog:2"]));
    assert.deepEqual(
      pages.deals.map((d) => d.id),
      ["gog:1", "gog:2"]
    );
  });

  it("starts again from a first page", () => {
    let pages = withPage(noPages("k"), page("steam", 1, ["steam:1", "steam:2"]));
    pages = withPage(pages, page("steam", 2, ["steam:3"]));
    pages = withPage(pages, page("steam", 1, ["steam:9", "steam:1"]));
    assert.deepEqual(
      pages.deals.map((d) => d.id),
      ["steam:9", "steam:1"]
    );
    assert.equal(pages.page, 1);
    assert.equal(pages.idleLoads, 0);
  });

  it("stops at the last page, and at the deepest one the backend reads", () => {
    const last = withPage(noPages("k"), page("steam", 1, ["steam:1"], { hasMore: false }));
    assert.equal(last.hasMore, false);
    assert.equal(canLoadMore(last), false);
    const deepest = withPage({ ...noPages("k"), page: MAX_PAGE - 1 }, page("steam", MAX_PAGE, ["steam:1"]));
    assert.equal(deepest.hasMore, false);
  });

  it("reads more only once the first page is in, while it has more and is not being read", () => {
    assert.equal(canLoadMore(undefined), false);
    assert.equal(canLoadMore(noPages("k")), false);
    const read = withPage(noPages("k"), page("steam", 1, ["steam:1"]));
    assert.equal(canLoadMore(read), true);
    assert.equal(canLoadMore({ ...read, status: "loading" }), false);
  });

  it("does not read on by itself past a page that could not be read; the pages read stay", () => {
    const read = withPage(noPages("k"), page("steam", 1, ["steam:1", "steam:2"]));
    const failed: StorePages = { ...read, status: "failed" };
    assert.equal(canLoadMore(failed), false);
    assert.equal(loadsByItself(failed), false);
    assert.equal(failed.deals.length, 2);
    // The page asked again counts as the next one
    const after = withPage({ ...failed, status: "loading" }, page("steam", 2, ["steam:3"]));
    assert.deepEqual(
      after.deals.map((d) => d.id),
      ["steam:1", "steam:2", "steam:3"]
    );
    assert.equal(after.status, "idle");
  });

  it("stops reading by itself after pages that add nothing shown", () => {
    const hidden = (d: Deal) => d.id !== "steam:hidden";
    let pages = withPage(noPages("k"), page("steam", 1, ["steam:1"]), hidden);
    for (let number = 2; number < 2 + MAX_IDLE_LOADS; number += 1) {
      assert.equal(loadsByItself(pages), true, `before page ${number}`);
      // Only a deal already listed, or one the user hid
      pages = withPage(pages, page("steam", number, ["steam:1", "steam:hidden"]), hidden);
    }
    assert.equal(pages.idleLoads, MAX_IDLE_LOADS);
    assert.equal(loadsByItself(pages), false);
    // The button can still read on
    assert.equal(canLoadMore(pages), true);
    // A page with something shown starts the count again
    pages = withPage(pages, page("steam", 2 + MAX_IDLE_LOADS, ["steam:new"]), hidden);
    assert.equal(pages.idleLoads, 0);
    assert.equal(loadsByItself(pages), true);
  });

  it("an empty page ends nothing by itself: the store says whether there is more", () => {
    const pages = withPage(noPages("k"), page("gog", 1, [], { hasMore: false, total: 0 }));
    assert.equal(pages.deals.length, 0);
    assert.equal(pages.total, 0);
    assert.equal(canLoadMore(pages), false);
  });

  it("tells no answer from an answer with nothing in it", () => {
    const failed: StorePages = { ...noPages("k"), status: "failed" };
    const nothing = withPage(noPages("k"), page("gog", 1, [], { hasMore: false, total: 0 }));
    assert.equal(noneAnswered(["steam", "epic"], { steam: failed, epic: failed }), true);
    assert.equal(noneAnswered(["steam"], { steam: failed, gog: nothing }), true);
    // GOG has nothing for the search: that no deal matches is true, though Steam did not answer
    assert.equal(noneAnswered(["steam", "gog"], { steam: failed, gog: nothing }), false);
    assert.equal(noneAnswered(["steam", "epic"], { steam: failed, epic: { ...failed, status: "loading" } }), false);
    assert.equal(noneAnswered(["steam", "epic"], { steam: failed }), false);
    assert.equal(noneAnswered([], {}), false);
  });
});

describe("what each store is asked", () => {
  it("asks Steam only the orders it can do", () => {
    assert.equal(storeQuery("steam", { ...QUERY, sort: "price" }).sort, "price");
    assert.equal(storeQuery("steam", { ...QUERY, sort: "title" }).sort, "title");
    assert.equal(storeQuery("steam", { ...QUERY, sort: "discount" }).sort, "featured");
    assert.equal(storeQuery("steam", { ...QUERY, sort: "ending" }).sort, "featured");
    assert.equal(storeQuery("gog", { ...QUERY, sort: "discount" }).sort, "discount");
  });

  it("asks the stores read whole nothing", () => {
    for (const store of ["epic", "others"] as DealStore[]) {
      assert.deepEqual(storeQuery(store, { text: "witcher", sort: "price", maxPrice: 10 }), QUERY);
    }
  });

  it("reads Epic and the Microsoft Store a page at a time but asks them nothing", () => {
    for (const store of ["epic", "microsoft"] as DealStore[]) {
      assert.equal(isPaged(store), true);
      assert.equal(isSearched(store), false);
    }
    assert.equal(isPaged("others"), false);
    assert.deepEqual(storeQuery("microsoft", { text: "forza", sort: "price", maxPrice: 10 }), QUERY);
    // A search, a price or an order does not read its pages again
    assert.equal(pagesKey("it", "microsoft", { text: "forza", sort: "title", maxPrice: 5 }), pagesKey("it", "microsoft", QUERY));
    assert.notEqual(pagesKey("en", "microsoft", QUERY), pagesKey("it", "microsoft", QUERY));
  });

  it("sends a search tidy, and no price limit of zero", () => {
    const asked = storeQuery("gog", { text: "  the   witcher\t3 ", sort: "featured", maxPrice: 0 });
    assert.equal(asked.text, "the witcher 3");
    assert.equal(asked.maxPrice, null);
    assert.equal(storeQuery("steam", { ...QUERY, text: "x".repeat(200) }).text.length, 80);
  });

  it("reads a store's pages again only when what it is asked changes", () => {
    const base = pagesKey("it", "steam", QUERY);
    // Steam cannot sort by discount: the same pages
    assert.equal(pagesKey("it", "steam", { ...QUERY, sort: "discount" }), base);
    assert.notEqual(pagesKey("it", "steam", { ...QUERY, sort: "price" }), base);
    assert.notEqual(pagesKey("en", "steam", QUERY), base);
    assert.notEqual(pagesKey("it", "steam", { ...QUERY, text: "doom" }), base);
    // A search does not read Epic again
    assert.equal(pagesKey("it", "epic", { ...QUERY, text: "doom" }), pagesKey("it", "epic", QUERY));
  });
});

describe("filters", () => {
  it("searches here only the stores read whole", () => {
    const words = searchWords("Witcher");
    // Steam and GOG were searched by the store, which also finds games by their tags
    assert.equal(passesFilters(deal("steam:1", { title: "Gwent" }), { ...NO_FILTERS, words }), true);
    assert.equal(passesFilters(deal("others:1", { title: "Gwent" }), { ...NO_FILTERS, words }), false);
    assert.equal(passesFilters(deal("others:2", { title: "The Witcher 3" }), { ...NO_FILTERS, words }), true);
  });

  it("searches here what was read of the Microsoft Store, which takes no search", () => {
    const words = searchWords("forza");
    assert.equal(passesFilters(deal("microsoft:9A", { title: "Forza Horizon 5" }), { ...NO_FILTERS, words }), true);
    assert.equal(passesFilters(deal("microsoft:9B", { title: "Halo Infinite" }), { ...NO_FILTERS, words }), false);
    assert.equal(passesFilters(deal("microsoft:9C", { finalPrice: 30 }), { ...NO_FILTERS, maxPrice: 20 }), false);
  });

  it("finds words in any order, case and accents aside", () => {
    assert.equal(titleHasWords("Pokémon Légendes", searchWords("legendes POKEMON")), true);
    assert.equal(titleHasWords("Half-Life 2", searchWords("half life")), true);
    assert.equal(titleHasWords("Half-Life 2", searchWords("half life 3")), false);
    assert.equal(titleHasWords("Anything", []), true);
  });

  it("leaves out what is below the lowest discount, and free games not started yet", () => {
    const filters = { ...NO_FILTERS, minDiscount: 50 };
    assert.equal(passesFilters(deal("steam:1", { discountPercent: 50 }), filters), true);
    assert.equal(passesFilters(deal("steam:2", { discountPercent: 49 }), filters), false);
    assert.equal(passesFilters(deal("epic:1", { upcoming: true, discountPercent: 0 }), filters), false);
  });

  it("leaves out what costs more than the highest price", () => {
    const filters = { ...NO_FILTERS, maxPrice: 10 };
    assert.equal(passesFilters(deal("gog:1", { finalPrice: 10 }), filters), true);
    assert.equal(passesFilters(deal("gog:2", { finalPrice: 10.01 }), filters), false);
    assert.equal(passesFilters(deal("epic:1", { finalPrice: 0 }), filters), true);
  });
});

describe("order", () => {
  it("takes turns between the stores in their own order", () => {
    const deals = ["steam:a", "steam:b", "steam:c", "gog:a", "gog:b", "epic:a"].map((id) => deal(id));
    assert.deepEqual(
      sortDeals(deals, "featured").map((d) => d.id),
      ["steam:a", "gog:a", "epic:a", "steam:b", "gog:b", "steam:c"]
    );
  });

  it("puts the titles with every word first, then the rest in order", () => {
    const deals = [
      deal("steam:1", { title: "Smash Bros-like", finalPrice: 1 }),
      deal("steam:2", { title: "The Witcher 3", finalPrice: 9 }),
      deal("gog:1", { title: "Butcher", finalPrice: 2 }),
      deal("gog:2", { title: "The Witcher 2", finalPrice: 5 }),
    ];
    assert.deepEqual(
      sortDeals(deals, "price", searchWords("witcher")).map((d) => d.id),
      ["gog:2", "steam:2", "steam:1", "gog:1"]
    );
  });

  it("puts what has not started yet last, whatever the order", () => {
    const deals = [deal("epic:soon", { upcoming: true, finalPrice: 0 }), deal("steam:1", { finalPrice: 30 })];
    for (const sort of ["featured", "price", "discount", "title", "ending"] as const) {
      assert.equal(sortDeals(deals, sort)[1].id, "epic:soon", sort);
    }
  });

  it("sorts by discount, price, end and title", () => {
    const deals = [
      deal("steam:b", { title: "B", discountPercent: 30, finalPrice: 5, endsAt: 300 }),
      deal("steam:a", { title: "A", discountPercent: 90, finalPrice: 20, endsAt: null }),
      deal("steam:c", { title: "C", discountPercent: 60, finalPrice: 1, endsAt: 100 }),
    ];
    const ids = (sort: Parameters<typeof sortDeals>[1]) => sortDeals(deals, sort).map((d) => d.id);
    assert.deepEqual(ids("discount"), ["steam:a", "steam:c", "steam:b"]);
    assert.deepEqual(ids("price"), ["steam:c", "steam:b", "steam:a"]);
    assert.deepEqual(ids("ending"), ["steam:c", "steam:b", "steam:a"]);
    assert.deepEqual(ids("title"), ["steam:a", "steam:b", "steam:c"]);
  });
});

describe("counts on the tabs", () => {
  const read = withPage(noPages("k"), page("steam", 1, ["steam:1", "steam:2"], { total: 68_000 }));

  it("gives the store's own total while the page filters nothing more", () => {
    assert.deepEqual(storeCount("steam", read, 2, NO_FILTERS), { value: 68_000, more: false });
    // The search and the highest price were the store's
    assert.deepEqual(storeCount("steam", read, 2, { ...NO_FILTERS, words: ["doom"], maxPrice: 10 }), {
      value: 68_000,
      more: false,
    });
  });

  it("counts what is shown, and that there is more, once the page filters by discount", () => {
    assert.deepEqual(storeCount("steam", read, 1, { ...NO_FILTERS, minDiscount: 75 }), { value: 1, more: true });
  });

  it("counts what is shown of the stores read whole", () => {
    assert.deepEqual(storeCount("others", undefined, 2, NO_FILTERS), { value: 2, more: false });
    const whole = withPage(noPages("k"), page("others", 1, ["others:1", "others:2"], { hasMore: false, total: 2 }));
    assert.deepEqual(storeCount("others", whole, 2, NO_FILTERS), { value: 2, more: false });
  });

  it("claims nothing more of a store not read yet, or that did not answer", () => {
    assert.deepEqual(storeCount("gog", noPages("k"), 0, NO_FILTERS), { value: 0, more: false });
    assert.deepEqual(storeCount("gog", { ...noPages("k"), status: "failed" }, 0, NO_FILTERS), { value: 0, more: false });
  });

  it("counts what is shown, and that there is more, while the store has said no total", () => {
    const untold = withPage(noPages("k"), page("gog", 1, ["gog:1"], { total: null }));
    assert.deepEqual(storeCount("gog", untold, 1, NO_FILTERS), { value: 1, more: true });
  });

  it("counts what is shown of the Microsoft Store, which gives no total, with more while it has pages", () => {
    const listed = withPage(noPages("k"), page("microsoft", 1, ["microsoft:9A", "microsoft:9B"], { total: null }));
    assert.deepEqual(storeCount("microsoft", listed, 2, NO_FILTERS), { value: 2, more: true });
    // A total it said would not stand for a search done here
    const told = withPage(noPages("k"), page("microsoft", 1, ["microsoft:9A"], { total: 500 }));
    assert.deepEqual(storeCount("microsoft", told, 1, { ...NO_FILTERS, words: ["halo"] }), { value: 1, more: true });
    const ended = withPage(listed, page("microsoft", 2, [], { hasMore: false, total: null }));
    assert.deepEqual(storeCount("microsoft", ended, 2, NO_FILTERS), { value: 2, more: false });
  });

  it("adds the counts up, with more if one has more", () => {
    assert.deepEqual(
      addCounts([
        { value: 68_000, more: false },
        { value: 3, more: true },
        { value: 2, more: false },
      ]),
      { value: 68_005, more: true }
    );
    assert.deepEqual(addCounts([]), { value: 0, more: false });
  });
});
