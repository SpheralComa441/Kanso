import type { MessageKey } from "../i18n";
import type { DealStore, LikedDeal } from "../types/game";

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

/** A liked deal is "about to end" from this long before its end. */
export const ENDING_SOON_MS = 48 * 60 * 60 * 1000;

/** The liked deals that end within two days and have not ended yet. */
export function likedEndingSoon(liked: LikedDeal[], now = Date.now()): LikedDeal[] {
  return liked.filter(
    (deal) => deal.endsAt !== null && deal.endsAt > now && deal.endsAt - now <= ENDING_SOON_MS
  );
}
