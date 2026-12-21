// GG.deals prices: the lowest price now and the historical low of a Steam game, on the official
// stores and, if the user wants, on keyshops, from the GG.deals Prices API (v1). The user's own
// API key is a setting of the plugin; it is sent to api.gg.deals only. GG.deals asks for the key
// in the address (`key=`), and for a link to it wherever its prices are shown: the section has one.

const API = "https://api.gg.deals/v1/prices/by-steam-app-id/";

const TEXT = {
  section: { en: "Prices · GG.deals", it: "Prezzi · GG.deals", es: "Precios · GG.deals", ru: "Цены · GG.deals" },
  needKey: {
    en: "Add your free GG.deals API key in Settings → Plugins → GG.deals prices to see prices.",
    it: "Aggiungi la tua chiave API gratuita di GG.deals in Impostazioni → Plugin → Prezzi da GG.deals per vedere i prezzi.",
    es: "Añade tu clave API gratuita de GG.deals en Ajustes → Plugins → Precios de GG.deals para ver los precios.",
    ru: "Добавьте бесплатный ключ API GG.deals в «Настройки → Плагины → Цены GG.deals», чтобы видеть цены.",
  },
  badKey: {
    en: "GG.deals refused the API key: check it in the plugin's settings.",
    it: "GG.deals ha rifiutato la chiave API: controllala nelle impostazioni del plugin.",
    es: "GG.deals rechazó la clave API: revísala en los ajustes del plugin.",
    ru: "GG.deals отклонил ключ API: проверьте его в настройках плагина.",
  },
  confirmEmail: {
    en: "GG.deals asks you to confirm your account's email address before the key works.",
    it: "GG.deals chiede di confermare l'indirizzo email dell'account prima che la chiave funzioni.",
    es: "GG.deals pide confirmar el correo de tu cuenta antes de que la clave funcione.",
    ru: "GG.deals просит подтвердить email аккаунта, прежде чем ключ заработает.",
  },
  refused: {
    en: "GG.deals did not answer the request: ",
    it: "GG.deals non ha accettato la richiesta: ",
    es: "GG.deals no aceptó la solicitud: ",
    ru: "GG.deals не принял запрос: ",
  },
  getKey: { en: "Get an API key", it: "Ottieni una chiave API", es: "Obtener una clave API", ru: "Получить ключ API" },
  retailNow: { en: "Official stores, now", it: "Store ufficiali, ora", es: "Tiendas oficiales, ahora", ru: "Официальные магазины, сейчас" },
  retailLow: { en: "Official stores, lowest ever", it: "Store ufficiali, minimo storico", es: "Tiendas oficiales, mínimo histórico", ru: "Официальные магазины, минимум" },
  keyshopsNow: { en: "Keyshops, now", it: "Keyshop, ora", es: "Keyshops, ahora", ru: "Продавцы ключей, сейчас" },
  keyshopsLow: { en: "Keyshops, lowest ever", it: "Keyshop, minimo storico", es: "Keyshops, mínimo histórico", ru: "Продавцы ключей, минимум" },
  free: { en: "Free", it: "Gratis", es: "Gratis", ru: "Бесплатно" },
  open: { en: "Prices on GG.deals", it: "Prezzi su GG.deals", es: "Precios en GG.deals", ru: "Цены на GG.deals" },
};

const ZERO_DECIMAL = { JPY: 1, KRW: 1, CLP: 1, VND: 1, ISK: 1, TWD: 1, HUF: 1 };

// GG.deals writes its prices as text ("17.99"); a missing price is null
function money(text, currency) {
  if (typeof text !== "string" || !/^\d{1,7}(\.\d{1,2})?$/.test(text.trim())) return null;
  const amount = Number(text);
  if (amount === 0) return kanso.t(TEXT.free);
  const decimals = ZERO_DECIMAL[currency] && Math.floor(amount) === amount ? 0 : 2;
  const shown = amount.toFixed(decimals);
  return (kanso.locale === "en" ? shown : shown.replace(".", ",")) + (currency ? " " + currency : "");
}

function notice(text, extra) {
  return {
    sections: [
      {
        title: kanso.t(TEXT.section),
        blocks: [
          { type: "notice", tone: "warning", text: kanso.t(text) + (extra || "") },
          { type: "links", items: [{ label: kanso.t(TEXT.getKey), url: "https://gg.deals/api/" }] },
        ],
      },
    ],
    // A key fixed or an email confirmed shows the prices soon after
    cacheHours: 1,
  };
}

kanso.plugin({
  gameDetails(game) {
    const appid = String(game.steamAppId || "").trim();
    if (!/^\d{1,10}$/.test(appid)) return null;
    const key = (kanso.settings.apiKey || "").trim();
    if (!key) return notice(TEXT.needKey);
    const region = /^[A-Za-z]{2}$/.test((kanso.settings.region || "").trim()) ? kanso.settings.region.trim().toLowerCase() : "us";

    const reply = kanso.http.get(API + "?ids=" + appid + "&region=" + region + "&key=" + encodeURIComponent(key));
    let answer = null;
    try {
      answer = reply.json();
    } catch (e) {
      answer = null;
    }
    if (!reply.ok) {
      const message = answer && answer.data && typeof answer.data.message === "string" ? answer.data.message : "";
      if (/confirm your email/i.test(message)) return notice(TEXT.confirmEmail);
      if (reply.status === 401 || reply.status === 403 || /invalid key/i.test(message)) return notice(TEXT.badKey);
      // Busy or in trouble: an error, so that the sheet asks again later
      if (reply.status === 429 || reply.status >= 500) throw new Error("GG.deals answered " + reply.status);
      return notice(TEXT.refused, (message || String(reply.status)).replace(/\s+/g, " ").slice(0, 160));
    }
    if (!answer || answer.success !== true || !answer.data || typeof answer.data !== "object") {
      throw new Error("GG.deals answered without its prices");
    }
    const entry = answer.data[appid];
    // A game GG.deals does not know
    if (!entry || typeof entry !== "object" || !entry.prices) return null;
    const prices = entry.prices;
    const currency = /^[A-Z]{3}$/.test(prices.currency || "") ? prices.currency : "";

    const rows = [
      [TEXT.retailNow, prices.currentRetail],
      [TEXT.retailLow, prices.historicalRetail],
    ];
    if (kanso.settings.keyshops === "true") {
      rows.push([TEXT.keyshopsNow, prices.currentKeyshops], [TEXT.keyshopsLow, prices.historicalKeyshops]);
    }
    const items = [];
    for (const [label, price] of rows) {
      const value = money(price, currency);
      if (value) items.push({ label: kanso.t(label), value: value });
    }
    if (items.length === 0) return null;

    const blocks = [{ type: "stats", items: items }];
    const page = typeof entry.url === "string" && /^https:\/\/gg\.deals\/[A-Za-z0-9\/_.-]*$/.test(entry.url) ? entry.url : "https://gg.deals/";
    blocks.push({ type: "links", items: [{ label: kanso.t(TEXT.open), url: page }] });
    return { sections: [{ title: kanso.t(TEXT.section), blocks: blocks }] };
  },
});
