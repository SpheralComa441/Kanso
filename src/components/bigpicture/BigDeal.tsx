import { useState, type ReactNode } from "react";
import { ExternalLink, EyeOff, Heart } from "lucide-react";
import { useI18n } from "../../i18n";
import { storeLabel } from "../../lib/deals";
import { useDealWords } from "../../lib/useDeals";
import type { Deal, LikedDeal } from "../../types/game";
import { BigLayer, LAYER, useBigCommands } from "./bigInput";

/** A place of the grid: a deal, or one the user liked that the stores no longer list. */
export interface StoreItem {
  id: string;
  deal: Deal | null;
  entry: Pick<LikedDeal, "store" | "title" | "url">;
  /** Something to say about it that is not in the deal. */
  note?: string;
}

export const itemOf = (deal: Deal, note?: string): StoreItem => ({ id: deal.id, deal, entry: deal, note });

export function DealPicture({ item, children }: { item: StoreItem; children?: ReactNode }) {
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

export function DealPrice({ deal }: { deal: Deal }) {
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
export function DealEnding({ deal }: { deal: Deal }) {
  const { endsSoon, timing } = useDealWords(deal);
  return endsSoon || deal.upcoming ? timing && <span className="big-ending">{timing}</span> : null;
}

export function DealDiscount({ deal }: { deal: Deal }) {
  const { t } = useI18n();
  if (deal.upcoming) return null;
  return <span className="big-discount">{deal.finalPrice === 0 ? t("deals.free") : `-${deal.discountPercent}%`}</span>;
}

/** Who sells it and until when. */
export function DealWhere({ deal }: { deal: Deal }) {
  const { store, endsSoon, timing } = useDealWords(deal);
  return (
    <>
      {store}
      {timing && <span data-soon={endsSoon ? "" : undefined}>{timing}</span>}
    </>
  );
}

/** A deal on a line, over the picture of Home. */
export function DealFacts({ deal, owned }: { deal: Deal; owned: boolean }) {
  const { t } = useI18n();
  const { store, timing } = useDealWords(deal);
  return (
    <p className="big-facts">
      <span>
        <DealPrice deal={deal} />
      </span>
      <span>{store}</span>
      {timing && <span>{timing}</span>}
      {owned && <span>{t("deals.owned")}</span>}
    </p>
  );
}

/** A deal up close: what it is, what it costs, and the way to the store's page. */
export function BigDeal({ item, owned, liked, onOpen, onToggleLike, onHide, onClose }: {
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
        <p className="big-note">{t(entry.store === "others" ? "big.browserNote" : "big.dealNote")}</p>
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
