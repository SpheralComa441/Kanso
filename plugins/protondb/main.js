// ProtonDB & Steam Deck Verified compatibility plugin for Steam / Steam-matched games.

const TEXT = {
  section: {
    en: "ProtonDB & Steam Deck",
    it: "ProtonDB e Steam Deck",
    es: "ProtonDB y Steam Deck",
    ru: "ProtonDB и Steam Deck",
  },
  tierLabel: { en: "ProtonDB tier", it: "Livello ProtonDB", es: "Nivel ProtonDB", ru: "Рейтинг ProtonDB" },
  trendingLabel: { en: "Trending", it: "Recente", es: "Tendencia", ru: "Недавний" },
  confidenceLabel: { en: "Confidence", it: "Affidabilità", es: "Confianza", ru: "Надёжность" },
  reportsLabel: { en: "Reports", it: "Segnalazioni", es: "Informes", ru: "Отчёты" },
  deckLabel: { en: "Steam Deck", it: "Steam Deck", es: "Steam Deck", ru: "Steam Deck" },
  badgeLabel: { en: "Compatibility", it: "Compatibilità", es: "Compatibilidad", ru: "Совместимость" },
  openProton: { en: "View on ProtonDB", it: "Apri su ProtonDB", es: "Ver en ProtonDB", ru: "Открыть на ProtonDB" },
  openSteam: { en: "Steam page", it: "Pagina Steam", es: "Página de Steam", ru: "Страница Steam" },
  tiers: {
    native: { en: "Native", it: "Nativo", es: "Nativo", ru: "Нативная" },
    platinum: { en: "Platinum", it: "Platinum", es: "Platino", ru: "Платина" },
    gold: { en: "Gold", it: "Gold", es: "Oro", ru: "Золото" },
    silver: { en: "Silver", it: "Silver", es: "Plata", ru: "Серебро" },
    bronze: { en: "Bronze", it: "Bronze", es: "Bronce", ru: "Бронза" },
    borked: { en: "Borked", it: "Non funzionante", es: "Injugable", ru: "Не работает" },
    pending: { en: "Pending", it: "In attesa", es: "Pendiente", ru: "Ожидается" },
  },
  confidence: {
    strong: { en: "Strong", it: "Alta", es: "Alta", ru: "Высокая" },
    good: { en: "Good", it: "Buona", es: "Buena", ru: "Хорошая" },
    moderate: { en: "Moderate", it: "Media", es: "Media", ru: "Средняя" },
    low: { en: "Low", it: "Bassa", es: "Baja", ru: "Низкая" },
    weak: { en: "Weak", it: "Scarsa", es: "Débil", ru: "Слабая" },
    inadequate: { en: "Inadequate", it: "Insufficiente", es: "Insuficiente", ru: "Недостаточно" },
  },
  deck: {
    3: { en: "Verified", it: "Verificato", es: "Verificado", ru: "Проверено" },
    2: { en: "Playable", it: "Giocabile", es: "Jugable", ru: "Можно играть" },
    1: { en: "Unsupported", it: "Non supportato", es: "No compatible", ru: "Не поддерживается" },
    0: { en: "Unknown", it: "Sconosciuto", es: "Desconocido", ru: "Неизвестно" },
  },
};

const CONFIDENCE_RANK = {
  inadequate: 0,
  weak: 1,
  low: 2,
  moderate: 3,
  good: 4,
  strong: 5,
};

const MIN_CONFIDENCE_RANK = {
  any: 0,
  low: 2,
  good: 4,
  strong: 5,
};

function shortTier(raw, compact) {
  const key = String(raw || "").toLowerCase();
  if (key === "platinum") return "Plat";
  if (key === "gold") return "Gold";
  if (key === "silver") return compact ? "Silv" : "Silver";
  if (key === "bronze") return compact ? "Brnz" : "Bronze";
  if (key === "borked") return compact ? "Bork" : "Borked";
  if (key === "native") return compact ? "Nat" : "Native";
  return null;
}

function localizedTier(raw) {
  const key = String(raw || "").toLowerCase();
  return TEXT.tiers[key] ? kanso.t(TEXT.tiers[key]) : String(raw || "");
}

function localizedConfidence(raw) {
  const key = String(raw || "").toLowerCase();
  return TEXT.confidence[key] ? kanso.t(TEXT.confidence[key]) : String(raw || "");
}

function fetchProtonSummary(appId) {
  const res = kanso.http.get(
    "https://www.protondb.com/api/v1/reports/summaries/" + encodeURIComponent(appId) + ".json"
  );
  if (res.status === 404) return null;
  if (!res.ok) throw new Error("ProtonDB HTTP " + res.status);
  const data = res.json();
  return data && (data.tier || data.bestReportedTier || data.trendingTier) ? data : null;
}

function fetchDeckStatus(appId) {
  const res = kanso.http.get(
    "https://store.steampowered.com/saleaction/ajaxgetdeckappcompatibilityreport?nAppID=" +
      encodeURIComponent(appId)
  );
  if (res.status === 404) return null;
  if (!res.ok) throw new Error("Steam Deck HTTP " + res.status);
  const body = res.json();
  const cat =
    body && body.results && typeof body.results.resolved_category === "number"
      ? body.results.resolved_category
      : null;
  return cat !== null && cat > 0 ? cat : null;
}

kanso.plugin({
  gameDetails(game) {
    if (!game.steamAppId) return null;
    const appId = String(game.steamAppId);
    const badgeMode = String(kanso.settings.badgeMode || "both");
    const rawShowDeck = kanso.settings.showDeck;
    const showDeck =
      rawShowDeck !== false && String(rawShowDeck ?? "true").toLowerCase() !== "false";
    const minConfKey = String(kanso.settings.minConfidence || "any");
    const minRank = MIN_CONFIDENCE_RANK[minConfKey] || 0;

    const rawSummary = fetchProtonSummary(appId);
    const summaryConf = rawSummary
      ? CONFIDENCE_RANK[String(rawSummary.confidence || "").toLowerCase()] || 0
      : 0;
    const summary = rawSummary && summaryConf >= minRank ? rawSummary : null;
    const deckCategory = showDeck || badgeMode === "deck" ? fetchDeckStatus(appId) : null;

    if (!summary && !deckCategory) return null;

    const items = [];
    if (summary) {
      const tier = summary.tier || summary.bestReportedTier;
      if (tier) {
        items.push({ label: kanso.t(TEXT.tierLabel), value: localizedTier(tier) });
      }
      if (summary.trendingTier && summary.trendingTier !== tier) {
        items.push({ label: kanso.t(TEXT.trendingLabel), value: localizedTier(summary.trendingTier) });
      }
      if (summary.confidence) {
        items.push({
          label: kanso.t(TEXT.confidenceLabel),
          value: localizedConfidence(summary.confidence),
        });
      }
      if (typeof summary.total === "number" && summary.total > 0) {
        items.push({ label: kanso.t(TEXT.reportsLabel), value: String(summary.total) });
      }
    }
    if (deckCategory) {
      items.push({
        label: kanso.t(TEXT.deckLabel),
        value: kanso.t(TEXT.deck[deckCategory] || TEXT.deck[0]),
      });
    }

    const rawTier = summary ? (summary.tier || summary.bestReportedTier) : null;
    const tierShort = rawTier ? shortTier(rawTier, false) : null;
    const tierCompact = rawTier ? shortTier(rawTier, true) : null;
    const deckBadge =
      deckCategory === 3
        ? "Deck ✓"
        : deckCategory === 2
          ? "Deck ~"
          : deckCategory === 1
            ? "Deck ✕"
            : null;
    let badgeText = null;
    if (badgeMode === "tier") badgeText = tierShort;
    else if (badgeMode === "deck") badgeText = deckBadge;
    else if (tierCompact && deckBadge) badgeText = tierCompact + " · " + deckBadge;
    else badgeText = tierShort || deckBadge;

    const tooltipParts = [];
    if (summary && (summary.tier || summary.bestReportedTier)) {
      tooltipParts.push("ProtonDB: " + localizedTier(summary.tier || summary.bestReportedTier));
    }
    if (deckCategory) {
      tooltipParts.push("Steam Deck: " + kanso.t(TEXT.deck[deckCategory] || TEXT.deck[0]));
    }

    const encodedAppId = encodeURIComponent(appId);
    const links = [
      { label: kanso.t(TEXT.openProton), url: "https://www.protondb.com/app/" + encodedAppId },
      { label: kanso.t(TEXT.openSteam), url: "https://store.steampowered.com/app/" + encodedAppId },
    ];

    return {
      badge: badgeText
        ? { text: badgeText, label: kanso.t(TEXT.badgeLabel), tooltip: tooltipParts.join(" · ") }
        : undefined,
      sections: [
        {
          title: kanso.t(TEXT.section),
          blocks: [
            { type: "stats", items },
            { type: "links", items: links },
          ],
        },
      ],
    };
  },
});
