import type { MessageKey } from "../i18n";
import type { Deal, DealStore, LikedDeal, StoreConfig } from "../types/game";

const STORE_NAMES: Record<Exclude<DealStore, "others">, string> = {
  steam: "Steam",
  epic: "Epic Games",
  gog: "GOG",
  microsoft: "Microsoft Store",
};

/** A store's name; the "others" are a group, named in the user's language. */
export function storeLabel(store: DealStore, t: (key: MessageKey) => string): string {
  return store === "others" ? t("store.others") : STORE_NAMES[store];
}

/** Puts a deal among the ones the user likes, or takes it off them. */
export function withLikeToggled(store: StoreConfig, deal: Deal): StoreConfig {
  const others = store.liked.filter((entry) => entry.id !== deal.id);
  const { id, title, url, endsAt } = deal;
  return {
    ...store,
    liked: others.length < store.liked.length ? others : [...others, { id, store: deal.store, title, url, endsAt }],
  };
}

/** Puts a deal among the ones the user does not want to see: then it is not one they like. */
export function withDealHidden(store: StoreConfig, deal: Deal): StoreConfig {
  return {
    ...store,
    hiddenDeals: [...store.hiddenDeals.filter((id) => id !== deal.id), deal.id],
    liked: store.liked.filter((entry) => entry.id !== deal.id),
  };
}

/** A liked deal is "about to end" from this long before its end. */
export const ENDING_SOON_MS = 48 * 60 * 60 * 1000;

/** The liked deals that end within two days and have not ended yet. */
export function likedEndingSoon(liked: LikedDeal[], now = Date.now()): LikedDeal[] {
  return liked.filter(
    (deal) => deal.endsAt !== null && deal.endsAt > now && deal.endsAt - now <= ENDING_SOON_MS
  );
}
