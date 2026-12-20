// News and patch notes: the developers' own announcements, from Steam's public news service.

const TEXT = {
  section: { en: "News", it: "Novità", es: "Novedades", ru: "Новости" },
  patch: { en: "Patch notes", it: "Note della patch", es: "Notas del parche", ru: "Обновление" },
  all: { en: "All news on Steam", it: "Tutte le novità su Steam", es: "Todas las novedades en Steam", ru: "Все новости в Steam" },
};

const MONTHS = {
  it: ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
  en: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
  es: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
  ru: ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."],
};

function day(seconds) {
  const date = new Date(seconds * 1000);
  const months = MONTHS[kanso.locale] || MONTHS.en;
  return date.getDate() + " " + months[date.getMonth()] + " " + date.getFullYear();
}

const ENTITIES = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", ndash: "–", mdash: "—", rsquo: "’", lsquo: "‘", rdquo: "”", ldquo: "“", hellip: "…" };

function decodeEntities(text) {
  return text.replace(/&(#x?[0-9a-fA-F]+|[a-zA-Z]+);/g, (whole, ref) => {
    if (ref.charAt(0) === "#") {
      const code = ref.charAt(1).toLowerCase() === "x" ? parseInt(ref.slice(2), 16) : parseInt(ref.slice(1), 10);
      return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : whole;
    }
    return Object.prototype.hasOwnProperty.call(ENTITIES, ref) ? ENTITIES[ref] : whole;
  });
}

// The service returns the text with leftovers of Steam's markup: keep the words only.
// A title has no [tags] of that markup: what it says in square brackets is part of it.
function plain(text, isTitle) {
  let raw = String(text || "").replace(/\{STEAM_CLAN(?:_LOC)?_IMAGE\}\S*/g, " ");
  if (!isTitle) raw = raw.replace(/\[\/?[a-z*][^\]]*\]/gi, " ");
  return decodeEntities(
    raw
      .replace(/<[^>]+>/g, " ")
      .replace(/https?:\/\/\S+/g, " ")
  )
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

kanso.plugin({
  gameDetails(game) {
    if (!game.steamAppId) return null;
    const count = Number(kanso.settings.count) || 4;
    const reply = kanso.http.getJson(
      "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=" + game.steamAppId +
        "&count=" + count + "&maxlength=220&feeds=steam_community_announcements"
    );
    const items = ((reply.appnews || {}).newsitems || []).slice(0, count);
    if (items.length === 0) return null;

    const rows = items.map((item) => {
      const isPatch = (item.tags || []).indexOf("patchnotes") !== -1;
      const summary = plain(item.contents);
      const lead = day(item.date) + (isPatch ? " · " + kanso.t(TEXT.patch) : "");
      return {
        title: plain(item.title, true) || kanso.t(TEXT.section),
        subtitle: summary ? lead + " — " + summary : lead,
        url: "https://store.steampowered.com/news/app/" + game.steamAppId + "/view/" + item.gid,
      };
    });

    return {
      sections: [
        {
          title: kanso.t(TEXT.section),
          blocks: [
            { type: "list", items: rows },
            { type: "links", items: [{ label: kanso.t(TEXT.all), url: "https://store.steampowered.com/news/app/" + game.steamAppId }] },
          ],
        },
      ],
    };
  },
});
