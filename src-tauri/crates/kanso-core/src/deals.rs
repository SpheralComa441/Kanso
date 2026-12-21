//! Current discounts from the public, key-less endpoints of Steam, the Epic Games Store, GOG and
//! the Microsoft Store, and, for the other shops (Fanatical, GreenManGaming…), from CheapShark's
//! public list.
//!
//! Steam, Epic, GOG and the Microsoft Store are read a page at a time, as the user scrolls:
//! their discounts run into the hundreds or thousands. Steam's store search lists a page of
//! discounted games, and its store service then says their prices, discounts, end dates,
//! pictures and genres; Epic's store search (GraphQL) and GOG's catalog say it all at once,
//! Epic's free games coming first from the list of its giveaways; the Microsoft Store's list of
//! deals says prices, pictures and genres, and its product catalog the currency and the end
//! dates. CheapShark is read whole, as before.
//!
//! What reaches the stores: a language and a country for the prices, and, for Steam and GOG,
//! what the user types in the Store page's search (Epic and the Microsoft Store are not
//! searched: the page looks among what it read). Nothing at all goes to CheapShark. A store
//! the user left out in Settings is not asked. Requests to one site are spaced out, and a store
//! that is busy or does not answer is asked again a couple of times before it is reported.

mod cache;
mod net;

pub use cache::{DealPageCache, PageKey};
pub use net::FetchError;
use net::{Pacer, Retries};

use crate::i18n::Lang;
use crate::metadata::{
    decode_basic_html_entities, percent_encode_path_segment, steam_genres_of_item, DEFAULT_STEAM_API_BASE_URL,
    DEFAULT_STEAM_ASSETS_BASE_URL, MAX_GAME_TAGS,
};
use crate::models::now_timestamp_ms;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const DEFAULT_STEAM_STORE_BASE_URL: &str = "https://store.steampowered.com";
const DEFAULT_EPIC_BASE_URL: &str = "https://store-site-backend-static.ak.epicgames.com";
/// Epic's store, whose GraphQL search lists the games on sale.
const DEFAULT_EPIC_STORE_BASE_URL: &str = "https://store.epicgames.com";
const DEFAULT_GOG_CATALOG_BASE_URL: &str = "https://catalog.gog.com";
const DEFAULT_CHEAPSHARK_BASE_URL: &str = "https://www.cheapshark.com";
const DEFAULT_MICROSOFT_STORE_BASE_URL: &str = "https://apps.microsoft.com";
const DEFAULT_MICROSOFT_CATALOG_BASE_URL: &str = "https://displaycatalog.mp.microsoft.com";
/// Where the Microsoft Store's pictures are, which its server scales to the size asked.
const MICROSOFT_IMAGES: &str = "https://store-images.s-microsoft.com/";
/// Where a CheapShark deal is opened: its own redirect, as its terms ask of who uses the list.
const CHEAPSHARK_REDIRECT: &str = "https://www.cheapshark.com/redirect?dealID=";
/// How many deals to ask CheapShark for; the same game at several shops is listed once.
const CHEAPSHARK_DEALS_LIMIT: usize = 60;
/// CheapShark's numbers for Steam, GOG and Epic, which Kanso asks itself.
const CHEAPSHARK_OWN_STORES: [&str; 3] = ["1", "7", "25"];

/// Games in a page of Steam's search: as many as its store service describes in one request.
pub const STEAM_PAGE_SIZE: u32 = 50;
/// Games in a page of GOG's catalog, as its own site shows them.
pub const GOG_PAGE_SIZE: u32 = 48;
/// Games in a page of the Microsoft Store's deals: two requests to its product catalog.
pub const MICROSOFT_PAGE_SIZE: u32 = 40;
/// Games in a page of Epic's games on sale, as its own store shows them.
pub const EPIC_PAGE_SIZE: u32 = 40;
/// The search Epic's store makes for its games on sale, asked as its site asks it (seen
/// answering in December 2026). Bundles come in it without a price, and are left out.
const EPIC_SALE_QUERY: &str = "query searchStoreQuery($country: String!, $locale: String, $count: Int, $start: Int, \
    $onSale: Boolean, $category: String) { Catalog { searchStore(country: $country, locale: $locale, count: $count, \
    start: $start, onSale: $onSale, category: $category) { elements { title id namespace effectiveDate productSlug \
    urlSlug keyImages { type url } categories { path } catalogNs { mappings(pageType: \"productHome\") { pageSlug \
    pageType } } offerMappings { pageSlug pageType } price(country: $country) { totalPrice { discountPrice \
    originalPrice currencyCode currencyInfo { decimals } } lineOffers { appliedRules { id endDate } } } } \
    paging { count total } } } }";
/// What Epic's search is narrowed to: games, not their add-ons.
const EPIC_SALE_CATEGORY: &str = "games/edition/base";
/// Products the Microsoft Store's product catalog describes in one request.
const MICROSOFT_PRODUCTS_PER_REQUEST: usize = 20;
/// The deepest page asked for (some five thousand deals): past it, a narrower search is the way.
pub const MAX_PAGE: u32 = 100;
/// Steam's search category for games (not their DLC, soundtracks or software).
const STEAM_GAMES_CATEGORY: &str = "998";
/// The longest search sent to a store.
const QUERY_TEXT_MAX_CHARS: usize = 80;
/// The highest "up to" price a search can ask for, in whole units of the currency.
const MAX_PRICE_LIMIT: u32 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DealStore {
    Steam,
    Epic,
    Gog,
    /// The Microsoft Store's games for Windows.
    Microsoft,
    /// Every other shop, as CheapShark lists them; [`Deal::seller`] says which one.
    Others,
}

impl DealStore {
    pub const ALL: [DealStore; 5] = [DealStore::Epic, DealStore::Steam, DealStore::Gog, DealStore::Microsoft, DealStore::Others];

    /// The name the settings and the interface know the store by.
    pub fn name(self) -> &'static str {
        match self {
            DealStore::Steam => "steam",
            DealStore::Epic => "epic",
            DealStore::Gog => "gog",
            DealStore::Microsoft => "microsoft",
            DealStore::Others => "others",
        }
    }

    /// The store is read a page at a time. The others are read whole, in one page.
    pub fn is_paged(self) -> bool {
        matches!(self, DealStore::Steam | DealStore::Epic | DealStore::Gog | DealStore::Microsoft)
    }

    /// The store itself is asked the search, the highest price and the order: Steam and GOG.
    /// The others are asked their own list, the same whatever the search.
    pub fn is_searched(self) -> bool {
        matches!(self, DealStore::Steam | DealStore::Gog)
    }
}

/// One discounted (or free) game on a store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    /// Unique across stores, e.g. `steam:2406770`.
    pub id: String,
    pub store: DealStore,
    /// The shop selling it, for [`DealStore::Others`]: "Humble Store", "Fanatical"…
    #[serde(default)]
    pub seller: Option<String>,
    pub title: String,
    /// Store page, always `https://` on the store's own domain (for the other shops, on
    /// CheapShark's redirect to it).
    pub url: String,
    /// Landscape artwork.
    pub image_url: Option<String>,
    /// Price before the discount, in `currency` units (not cents).
    pub original_price: Option<f64>,
    pub final_price: f64,
    /// ISO 4217 code the two prices are expressed in.
    pub currency: String,
    pub discount_percent: u32,
    /// The offer has not started yet (Epic announces next week's free games).
    pub upcoming: bool,
    pub starts_at: Option<u64>,
    /// When the offer ends, in milliseconds since the epoch.
    pub ends_at: Option<u64>,
    /// Steam appid, to recognise games already in the library.
    pub steam_appid: Option<String>,
    /// The game's genres where the store says them, in the language asked for: what the
    /// suggestions by genre go by. Empty when the store does not say.
    #[serde(default)]
    pub genres: Vec<String>,
}

/// The order a store is asked to list its deals in. Steam cannot list them by discount or by
/// end date: for those it is asked in its own order, and the page sorts what it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DealSort {
    /// The store's own order: what sells, what is trending.
    #[default]
    Featured,
    Discount,
    /// The cheapest first.
    Price,
    Title,
    /// The soonest to end first.
    Ending,
}

/// What the user asked of the paged stores: words in the title, an order, a highest price.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DealQuery {
    /// Words to look for; empty for every deal.
    pub text: String,
    pub sort: DealSort,
    /// Highest final price, in whole units of the store's currency.
    pub max_price: Option<u32>,
}

impl DealQuery {
    /// The same query as it is sent: one space between words, no control characters, at
    /// most [`QUERY_TEXT_MAX_CHARS`]; a price of zero is no limit.
    pub fn normalized(&self) -> DealQuery {
        let visible: String = self.text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let text: String = visible
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(QUERY_TEXT_MAX_CHARS)
            .collect();
        DealQuery {
            text: text.trim_end().to_string(),
            sort: self.sort,
            max_price: self.max_price.filter(|price| *price > 0).map(|price| price.min(MAX_PRICE_LIMIT)),
        }
    }
}

/// One page of a store's deals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DealsPage {
    pub store: DealStore,
    /// From 1.
    pub page: u32,
    pub deals: Vec<Deal>,
    /// The store has more for the same query.
    pub has_more: bool,
    /// How many deals the store has for the query: what Steam and GOG say, the length of the
    /// list for the stores read whole. `None` when the store does not say.
    pub total: Option<u64>,
    pub fetched_at: u64,
}

/// What a page of Steam's search lists, before its store service says what each game costs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamSearchListing {
    /// The games of the page, in the search's order, each once.
    pub appids: Vec<u64>,
    /// Entries in the page, games or not: what says whether there is more.
    pub rows: usize,
    pub total: Option<u64>,
}

/// The pauses kept between requests to one site, shared by every client: the Home page, the
/// Store page and the pages asked at the same time all wait their turn together.
fn shared_pacer() -> Arc<Pacer> {
    static PACER: OnceLock<Arc<Pacer>> = OnceLock::new();
    Arc::clone(PACER.get_or_init(|| Arc::new(Pacer::for_stores())))
}

/// The currency Steam prices a country in, once learnt.
type Currencies = Arc<Mutex<HashMap<String, String>>>;

fn shared_currencies() -> Currencies {
    static CURRENCIES: OnceLock<Currencies> = OnceLock::new();
    Arc::clone(CURRENCIES.get_or_init(Currencies::default))
}

#[derive(Debug, Clone)]
pub struct DealsClient {
    steam_store_base_url: String,
    steam_api_base_url: String,
    steam_assets_base_url: String,
    epic_base_url: String,
    epic_store_base_url: String,
    gog_catalog_base_url: String,
    cheapshark_base_url: String,
    microsoft_store_base_url: String,
    microsoft_catalog_base_url: String,
    agent: ureq::Agent,
    pacer: Arc<Pacer>,
    retries: Retries,
    steam_currencies: Currencies,
    /// Steam may be asked about the other shops' games (their genres): not when the user left
    /// Steam out.
    ask_steam: bool,
}

impl Default for DealsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl DealsClient {
    pub fn new() -> Self {
        let mut client = Self::with_base_urls(
            DEFAULT_STEAM_STORE_BASE_URL,
            DEFAULT_EPIC_BASE_URL,
            DEFAULT_GOG_CATALOG_BASE_URL,
        );
        client.steam_api_base_url = DEFAULT_STEAM_API_BASE_URL.to_string();
        client.epic_store_base_url = DEFAULT_EPIC_STORE_BASE_URL.to_string();
        client.steam_assets_base_url = DEFAULT_STEAM_ASSETS_BASE_URL.to_string();
        client.pacer = shared_pacer();
        client.retries = Retries::for_stores();
        client.steam_currencies = shared_currencies();
        client
    }

    /// A client for other addresses (tests): Steam's store service and pictures are asked at
    /// `steam_store` too, Epic's store search at `epic`, nothing waits its turn and a failure
    /// is tried once more, at once.
    pub fn with_base_urls(steam_store: &str, epic: &str, gog_catalog: &str) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_read(Duration::from_secs(15))
            .user_agent(crate::USER_AGENT)
            .build();
        let steam_store = steam_store.trim_end_matches('/').to_string();
        Self {
            steam_api_base_url: steam_store.clone(),
            steam_assets_base_url: format!("{steam_store}/store_item_assets"),
            steam_store_base_url: steam_store,
            epic_base_url: epic.trim_end_matches('/').to_string(),
            epic_store_base_url: epic.trim_end_matches('/').to_string(),
            gog_catalog_base_url: gog_catalog.trim_end_matches('/').to_string(),
            cheapshark_base_url: DEFAULT_CHEAPSHARK_BASE_URL.to_string(),
            microsoft_store_base_url: DEFAULT_MICROSOFT_STORE_BASE_URL.to_string(),
            microsoft_catalog_base_url: DEFAULT_MICROSOFT_CATALOG_BASE_URL.to_string(),
            agent,
            pacer: Arc::new(Pacer::unpaced()),
            retries: Retries {
                backoff: vec![Duration::from_millis(10)],
                max_retry_after: Duration::from_millis(50),
            },
            steam_currencies: Currencies::default(),
            ask_steam: true,
        }
    }

    pub fn with_cheapshark_base_url(mut self, cheapshark: &str) -> Self {
        self.cheapshark_base_url = cheapshark.trim_end_matches('/').to_string();
        self
    }

    /// The Microsoft Store's list of deals and its product catalog at one other address (tests).
    pub fn with_microsoft_base_url(mut self, microsoft: &str) -> Self {
        self.microsoft_store_base_url = microsoft.trim_end_matches('/').to_string();
        self.microsoft_catalog_base_url = self.microsoft_store_base_url.clone();
        self
    }

    /// Whether Steam may be asked about the genres of the other shops' games: not when the
    /// user left Steam out of the Store page.
    pub fn asking_steam(mut self, allowed: bool) -> Self {
        self.ask_steam = allowed;
        self
    }

    fn get_json(&self, url: &str) -> Result<Value, FetchError> {
        net::get_json(&self.agent, &self.pacer, &self.retries, url)
    }

    fn post_json(&self, url: &str, body: &Value) -> Result<Value, FetchError> {
        net::post_json(&self.agent, &self.pacer, &self.retries, url, body)
    }

    /// A page of a store's deals, from 1. `country` is an ISO 3166 code (`IT`, `US`...) that
    /// selects the regional prices. The stores read whole have only a first page, and take
    /// no query; past [`MAX_PAGE`] there is nothing.
    pub fn fetch_page(
        &self,
        store: DealStore,
        page: u32,
        query: &DealQuery,
        lang: Lang,
        country: &str,
    ) -> Result<DealsPage, FetchError> {
        let country = normalize_country(country);
        let page = page.max(1);
        if page > MAX_PAGE || (!store.is_paged() && page > 1) {
            return Ok(DealsPage {
                store,
                page,
                deals: Vec::new(),
                has_more: false,
                total: None,
                fetched_at: now_timestamp_ms(),
            });
        }
        let query = query.normalized();
        match store {
            DealStore::Steam => self.fetch_steam_page(lang, &country, page, &query),
            DealStore::Gog => self.fetch_gog_page(lang, &country, page, &query),
            DealStore::Microsoft => self.fetch_microsoft_page(lang, &country, page),
            DealStore::Epic => self.fetch_epic_page(lang, &country, page),
            DealStore::Others => Ok(whole_list(store, self.fetch_other_shops(lang, &country)?)),
        }
    }

    /// [`Self::fetch_page`], reusing a page read a short while ago. `force_refresh` reads it
    /// afresh, and forgets the store's other pages, so that the next ones follow the new first.
    #[allow(clippy::too_many_arguments)]
    pub fn fetch_page_cached(
        &self,
        cache: &DealPageCache,
        store: DealStore,
        page: u32,
        query: &DealQuery,
        lang: Lang,
        country: &str,
        force_refresh: bool,
    ) -> Result<DealsPage, FetchError> {
        let key = PageKey {
            store,
            page: page.max(1),
            // A store not searched is the same whatever the search
            query: if store.is_searched() { query.normalized() } else { DealQuery::default() },
            lang,
            country: normalize_country(country),
        };
        if force_refresh {
            cache.forget_store(store);
        } else if let Some(cached) = cache.get(&key, now_timestamp_ms()) {
            return Ok(cached);
        }
        let fetched = self.fetch_page(store, key.page, &key.query, lang, &key.country)?;
        cache.put(key, fetched.clone(), now_timestamp_ms());
        Ok(fetched)
    }

    /// A page of Steam's discounted games: its store search for the games on special, then
    /// its store service for what each one costs now, until when, what it looks like and its
    /// genres. Two requests to two sites, plus one, once a session, for the currency.
    pub fn fetch_steam_page(&self, lang: Lang, country: &str, page: u32, query: &DealQuery) -> Result<DealsPage, FetchError> {
        let start = (page.max(1) - 1) * STEAM_PAGE_SIZE;
        let mut url = format!(
            "{}/search/results/?specials=1&infinite=1&category1={STEAM_GAMES_CATEGORY}&start={start}\
             &count={STEAM_PAGE_SIZE}&cc={country}&l={}",
            self.steam_store_base_url,
            lang.steam_language()
        );
        if !query.text.is_empty() {
            url.push_str(&format!("&term={}", percent_encode_path_segment(&query.text)));
        }
        if let Some(price) = query.max_price {
            url.push_str(&format!("&maxprice={price}"));
        }
        match query.sort {
            DealSort::Price => url.push_str("&sort_by=Price_ASC"),
            DealSort::Title => url.push_str("&sort_by=Name_ASC"),
            // Steam has no order by discount or by end: its own order, sorted on the page
            DealSort::Featured | DealSort::Discount | DealSort::Ending => {}
        }
        let listing = parse_steam_search_results(&self.get_json(&url)?)
            .ok_or_else(|| FetchError::BadAnswer("Steam's search answered without its list".into()))?;
        let deals = if listing.appids.is_empty() {
            Vec::new()
        } else {
            let items = self.steam_store_items(&listing.appids, lang, country)?;
            let currency = self.steam_currency(lang, country)?;
            steam_deals_in_order(&items, &listing.appids, &currency, lang, &self.steam_assets_base_url)
        };
        let has_more = page < MAX_PAGE
            && listing.rows > 0
            && match listing.total {
                Some(total) => u64::from(start) + (listing.rows as u64) < total,
                None => listing.rows >= STEAM_PAGE_SIZE as usize,
            };
        Ok(DealsPage {
            store: DealStore::Steam,
            page,
            deals,
            has_more,
            total: listing.total,
            fetched_at: now_timestamp_ms(),
        })
    }

    /// What some Steam games are on offer at now (the liked ones not among the pages read):
    /// those no longer discounted are left out.
    pub fn fetch_steam_deals(&self, appids: &[u64], lang: Lang, country: &str) -> Result<Vec<Deal>, FetchError> {
        let country = normalize_country(country);
        let mut seen = HashSet::new();
        let appids: Vec<u64> = appids.iter().copied().filter(|id| *id > 0 && seen.insert(*id)).take(100).collect();
        if appids.is_empty() {
            return Ok(Vec::new());
        }
        let items = self.steam_store_items(&appids, lang, &country)?;
        let currency = self.steam_currency(lang, &country)?;
        Ok(steam_deals_in_order(&items, &appids, &currency, lang, &self.steam_assets_base_url))
    }

    /// Steam's store service on some apps, fifty a request: price, discount, pictures, tags.
    fn steam_store_items(&self, appids: &[u64], lang: Lang, country: &str) -> Result<Vec<Value>, FetchError> {
        let mut items = Vec::with_capacity(appids.len());
        for batch in appids.chunks(STEAM_PAGE_SIZE as usize) {
            let input = serde_json::json!({
                "ids": batch.iter().map(|appid| serde_json::json!({ "appid": appid })).collect::<Vec<_>>(),
                "context": { "language": lang.steam_language(), "country_code": country },
                "data_request": { "include_assets": true, "include_tag_count": MAX_GAME_TAGS },
            });
            let url = format!(
                "{}/IStoreBrowseService/GetItems/v1/?input_json={}",
                self.steam_api_base_url,
                percent_encode_path_segment(&input.to_string())
            );
            let root = self.get_json(&url)?;
            let answered = root
                .pointer("/response/store_items")
                .and_then(Value::as_array)
                .ok_or_else(|| FetchError::BadAnswer("Steam's store service answered without its items".into()))?;
            items.extend(answered.iter().cloned());
        }
        Ok(items)
    }

    /// The currency Steam prices `country` in. Its store service gives prices without saying
    /// in what: its featured lists say it, and are asked once a session for each country.
    /// Without them, the currency Kanso knows Steam sells in there; else an error, not a guess.
    fn steam_currency(&self, lang: Lang, country: &str) -> Result<String, FetchError> {
        if let Some(known) = self.steam_currencies.lock().unwrap_or_else(|p| p.into_inner()).get(country) {
            return Ok(known.clone());
        }
        let url = format!(
            "{}/api/featuredcategories?l={}&cc={country}",
            self.steam_store_base_url,
            lang.steam_language()
        );
        let said = self.get_json(&url).and_then(|root| {
            steam_currency_of_featured(&root)
                .ok_or_else(|| FetchError::BadAnswer("Steam did not say what currency its prices are in".into()))
        });
        match said {
            Ok(currency) => {
                self.steam_currencies
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .insert(country.to_string(), currency.clone());
                Ok(currency)
            }
            // Not kept: asked again next time
            Err(error) => known_steam_currency(country).map(str::to_string).ok_or(error),
        }
    }

    /// A page of Epic's deals. The first has the games Epic gives away this week and the ones
    /// announced for the next, then its first games on sale; the next ones, more games on sale,
    /// in the store's order. Epic's store answers some networks with a challenge for browsers
    /// (seen from a data center, December 2026), where its free games still come: a first page
    /// keeps what of the two answered, and fails only when neither did.
    pub fn fetch_epic_page(&self, lang: Lang, country: &str, page: u32) -> Result<DealsPage, FetchError> {
        let page = page.max(1);
        let sale = self.fetch_epic_sale(lang, country, page);
        let (deals, has_more) = if page == 1 {
            match (self.fetch_epic_free_games(lang, country), sale) {
                (Err(error), Err(_)) => return Err(error),
                (free, sale) => {
                    let mut deals = free.unwrap_or_default();
                    let (on_sale, has_more) = sale.unwrap_or_default();
                    // A game given away is listed once, as a gift
                    let given: HashSet<String> = deals.iter().map(|deal| deal.id.clone()).collect();
                    deals.extend(on_sale.into_iter().filter(|deal| !given.contains(&deal.id)));
                    (deals, has_more)
                }
            }
        } else {
            sale?
        };
        Ok(DealsPage {
            store: DealStore::Epic,
            page,
            deals,
            has_more: has_more && page < MAX_PAGE,
            // Each page is filtered here of the bundles without a price: the store's count is not what is listed
            total: None,
            fetched_at: now_timestamp_ms(),
        })
    }

    /// A page of Epic's games on sale, and whether its store has more.
    fn fetch_epic_sale(&self, lang: Lang, country: &str, page: u32) -> Result<(Vec<Deal>, bool), FetchError> {
        let start = (page.max(1) - 1) * EPIC_PAGE_SIZE;
        let body = serde_json::json!({
            "query": EPIC_SALE_QUERY,
            "variables": {
                "country": country,
                "locale": lang.epic_locale(),
                "count": EPIC_PAGE_SIZE,
                "start": start,
                "onSale": true,
                "category": EPIC_SALE_CATEGORY,
            }
        });
        let root = self.post_json(&format!("{}/graphql", self.epic_store_base_url), &body)?;
        let rows = root
            .pointer("/data/Catalog/searchStore/elements")
            .and_then(Value::as_array)
            .map(Vec::len)
            .ok_or_else(|| FetchError::BadAnswer("Epic's store search answered without its list".into()))?;
        let total = root.pointer("/data/Catalog/searchStore/paging/total").and_then(Value::as_u64);
        let has_more = rows > 0 && total.is_none_or(|total| u64::from(start) + (rows as u64) < total);
        Ok((parse_epic_sale(&root, lang.epic_locale(), country, now_timestamp_ms()), has_more))
    }

    /// Games Epic gives away this week and the ones announced for the next.
    pub fn fetch_epic_free_games(&self, lang: Lang, country: &str) -> Result<Vec<Deal>, FetchError> {
        let locale = lang.epic_locale();
        let url = format!(
            "{}/freeGamesPromotions?locale={locale}&country={country}&allowCountries={country}",
            self.epic_base_url
        );
        Ok(parse_epic_free_games(
            &self.get_json(&url)?,
            locale,
            now_timestamp_ms(),
        ))
    }

    /// A page of GOG's discounted games and packs, in the country's prices: its catalog says
    /// how many there are and how many pages they fill.
    pub fn fetch_gog_page(&self, lang: Lang, country: &str, page: u32, query: &DealQuery) -> Result<DealsPage, FetchError> {
        let page = page.max(1);
        let order = match query.sort {
            DealSort::Discount => "desc:discount",
            DealSort::Price => "asc:price",
            DealSort::Title => "asc:title",
            // GOG does not say when a discount ends
            DealSort::Featured | DealSort::Ending => "desc:trending",
        };
        let mut url = format!(
            "{}/v1/catalog?limit={GOG_PAGE_SIZE}&page={page}&order={order}&discounted=eq:true\
             &productType=in:game,pack&countryCode={country}&locale={}&currencyCode={}",
            self.gog_catalog_base_url,
            lang.gog_locale(),
            currency_for_country(country)
        );
        if !query.text.is_empty() {
            url.push_str(&format!("&query=like:{}", percent_encode_path_segment(&query.text)));
        }
        if let Some(price) = query.max_price {
            url.push_str(&format!("&price=between:0,{price}"));
        }
        let root = self.get_json(&url)?;
        if !root.get("products").is_some_and(Value::is_array) {
            return Err(FetchError::BadAnswer("GOG's catalog answered without its products".into()));
        }
        let mut seen = HashSet::new();
        let deals: Vec<Deal> = parse_gog_catalog(&root).into_iter().filter(|deal| seen.insert(deal.id.clone())).collect();
        let pages = root.get("pages").and_then(Value::as_u64);
        let total = root.get("productCount").and_then(Value::as_u64);
        Ok(DealsPage {
            store: DealStore::Gog,
            page,
            has_more: page < MAX_PAGE && pages.is_some_and(|pages| u64::from(page) < pages),
            deals,
            total,
            fetched_at: now_timestamp_ms(),
        })
    }

    /// A page of the Microsoft Store's discounted games for Windows, in its own order: its list
    /// of deals (prices, pictures, genres), then its product catalog for the currency and the
    /// end of each discount. Without the catalog's answer the deals are listed all the same,
    /// in the country's usual currency and without an end date.
    ///
    /// The list says it holds 500 deals and that it ends at the tenth page of 50, but it goes
    /// on past both (seen in December 2026: some 1,900 games over 39 pages): its pages are read
    /// until one comes back empty, and its total is not shown.
    pub fn fetch_microsoft_page(&self, lang: Lang, country: &str, page: u32) -> Result<DealsPage, FetchError> {
        let page = page.max(1);
        let locale = lang.microsoft_locale();
        let root = self.get_json(&format!(
            "{}/api/Reco/GetComputedProductsList?gl={country}&hl={locale}&listName=Deal&pgNo={page}\
             &noItems={MICROSOFT_PAGE_SIZE}&filteredCategories=AllProducts&mediaType=games",
            self.microsoft_store_base_url
        ))?;
        let Some(rows) = root.get("productsList").and_then(Value::as_array).map(Vec::len) else {
            return Err(FetchError::BadAnswer("the Microsoft Store answered without its products".into()));
        };
        let mut seen = HashSet::new();
        let mut deals: Vec<Deal> = parse_microsoft_deals(&root, lang, country)
            .into_iter()
            .filter(|deal| seen.insert(deal.id.clone()))
            .collect();
        let ids: Vec<&str> = deals.iter().filter_map(|deal| deal.id.strip_prefix("microsoft:")).collect();
        let mut offers: HashMap<String, Vec<MicrosoftOffer>> = HashMap::new();
        let mut unanswered = None;
        for chunk in ids.chunks(MICROSOFT_PRODUCTS_PER_REQUEST) {
            match self.get_json(&format!(
                "{}/v7.0/products?bigIds={}&market={country}&languages={locale}",
                self.microsoft_catalog_base_url,
                chunk.join(",")
            )) {
                Ok(answer) => offers.extend(parse_microsoft_offers(&answer)),
                // What was learnt stays; the rest of the page goes without
                Err(error) => {
                    unanswered = Some(error);
                    break;
                }
            }
        }
        // The list gives its prices without saying in what. A country's are all in one currency:
        // the one the catalog says of a game is that of the whole page
        let mut said: Option<String> = None;
        let mut unsaid = Vec::new();
        for deal in &mut deals {
            let found = deal.id.strip_prefix("microsoft:").and_then(|id| offers.get(id));
            // The catalog's offer at the price the list shows: the sale, not the Game Pass one
            let offer = found.into_iter().flatten().find(|offer| {
                (offer.price - deal.final_price).abs() < 0.005
                    && deal.original_price.is_some_and(|msrp| (offer.msrp - msrp).abs() < 0.005)
            });
            if let Some(offer) = offer {
                deal.currency = offer.currency.clone();
                deal.ends_at = offer.ends_at;
                said.get_or_insert_with(|| offer.currency.clone());
            } else {
                unsaid.push(deal);
            }
        }
        if !unsaid.is_empty() {
            // Not a guess: yen shown as dollars are worse than a page to ask again
            let Some(currency) = said.or_else(|| known_currency(country).map(str::to_string)) else {
                return Err(unanswered.unwrap_or_else(|| {
                    FetchError::BadAnswer("the Microsoft Store did not say what currency its prices are in".into())
                }));
            };
            for deal in unsaid {
                deal.currency.clone_from(&currency);
            }
        }
        Ok(DealsPage {
            store: DealStore::Microsoft,
            page,
            deals,
            has_more: page < MAX_PAGE && rows > 0,
            total: None,
            fetched_at: now_timestamp_ms(),
        })
    }

    /// The best rated discounts of the other shops, from CheapShark: the names of the shops,
    /// then the deals. Two requests that say nothing of the user; prices are the shops' US ones.
    /// The games that are on Steam too get their genres from Steam's store service, unless
    /// the user left Steam out; without an answer they are listed all the same.
    pub fn fetch_other_shops(&self, lang: Lang, country: &str) -> Result<Vec<Deal>, FetchError> {
        let shops = self.get_json(&format!("{}/api/1.0/stores", self.cheapshark_base_url))?;
        let deals = self.get_json(&format!(
            "{}/api/1.0/deals?onSale=1&sortBy=DealRating&pageSize={CHEAPSHARK_DEALS_LIMIT}",
            self.cheapshark_base_url
        ))?;
        let mut deals = parse_cheapshark_deals(&deals, &parse_cheapshark_shops(&shops));
        if self.ask_steam {
            let mut appids: Vec<u64> = deals.iter().filter_map(|deal| deal.steam_appid.as_deref()?.parse().ok()).collect();
            appids.sort_unstable();
            appids.dedup();
            if !appids.is_empty() {
                let items = self.steam_store_items(&appids, lang, country).unwrap_or_default();
                let genres: HashMap<String, Vec<String>> = items
                    .iter()
                    .filter(|item| item.get("success").and_then(Value::as_u64) == Some(1))
                    .filter_map(|item| Some((item.get("appid")?.as_u64()?.to_string(), steam_genres_of_item(item, lang))))
                    .collect();
                for deal in &mut deals {
                    if let Some(found) = deal.steam_appid.as_ref().and_then(|appid| genres.get(appid)) {
                        deal.genres = found.clone();
                    }
                }
            }
        }
        Ok(deals)
    }
}

/// A store read whole, as its only page.
fn whole_list(store: DealStore, deals: Vec<Deal>) -> DealsPage {
    DealsPage {
        store,
        page: 1,
        total: Some(deals.len() as u64),
        deals,
        has_more: false,
        fetched_at: now_timestamp_ms(),
    }
}

/// The shops CheapShark follows that are still open, by its number for them.
pub fn parse_cheapshark_shops(root: &Value) -> HashMap<String, String> {
    root.as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|shop| {
            let id = shop.get("storeID").and_then(Value::as_str)?;
            let name: String = shop.get("storeName").and_then(Value::as_str)?.trim().chars().filter(|c| !c.is_control()).take(40).collect();
            let open = shop.get("isActive").and_then(Value::as_i64) != Some(0);
            (open && !name.is_empty() && id.len() <= 4 && id.chars().all(|c| c.is_ascii_digit())).then(|| (id.to_string(), name))
        })
        .collect()
}

/// CheapShark's list of deals, less the stores Kanso asks itself and the shops it does not
/// know; a game on offer at several shops is listed once, where it costs the least.
pub fn parse_cheapshark_deals(root: &Value, shops: &HashMap<String, String>) -> Vec<Deal> {
    let text = |deal: &Value, key: &str| deal.get(key).and_then(Value::as_str).map(str::trim).map(str::to_string);
    let money = |deal: &Value, key: &str| text(deal, key).and_then(|amount| amount.parse::<f64>().ok()).filter(|amount| amount.is_finite());
    let digits = |value: &str, max: usize| !value.is_empty() && value.len() <= max && value.chars().all(|c| c.is_ascii_digit());

    let mut deals: Vec<Deal> = Vec::new();
    let mut by_game: HashMap<String, usize> = HashMap::new();
    for entry in root.as_array().map(Vec::as_slice).unwrap_or_default() {
        let (Some(deal_id), Some(shop_id), Some(game_id), Some(title), Some(final_price), Some(base_price)) = (
            text(entry, "dealID"),
            text(entry, "storeID"),
            text(entry, "gameID"),
            text(entry, "title"),
            money(entry, "salePrice"),
            money(entry, "normalPrice"),
        ) else {
            continue;
        };
        let Some(seller) = shops.get(&shop_id) else { continue };
        // The id goes into the address as it is: nothing but what CheapShark's ids are made of
        let plain_id = deal_id.len() <= 120 && !deal_id.is_empty() && deal_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '%');
        if CHEAPSHARK_OWN_STORES.contains(&shop_id.as_str())
            || !plain_id
            || !digits(&game_id, 12)
            || title.is_empty()
            || base_price <= 0.0
            || final_price < 0.0
            || final_price >= base_price
        {
            continue;
        }
        let deal = Deal {
            id: format!("others:{shop_id}:{game_id}"),
            store: DealStore::Others,
            seller: Some(seller.clone()),
            title: title.chars().filter(|c| !c.is_control()).take(160).collect(),
            url: format!("{CHEAPSHARK_REDIRECT}{deal_id}"),
            image_url: https_url(entry.get("thumb")),
            original_price: Some(base_price),
            final_price,
            // CheapShark follows the shops' prices in US dollars
            currency: "USD".to_string(),
            discount_percent: (((base_price - final_price) / base_price) * 100.0).round() as u32,
            upcoming: false,
            starts_at: None,
            ends_at: None,
            steam_appid: text(entry, "steamAppID")
                .filter(|appid| digits(appid, 10) && appid != "0"),
            genres: Vec::new(),
        };
        match by_game.get(&game_id) {
            Some(&index) if deals[index].final_price <= deal.final_price => {}
            Some(&index) => deals[index] = deal,
            None => {
                by_game.insert(game_id, deals.len());
                deals.push(deal);
            }
        }
    }
    deals
}

/// Upper-case two-letter country code, `US` when the input is not one.
pub fn normalize_country(raw: &str) -> String {
    let code = raw.trim().to_ascii_uppercase();
    if code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        code
    } else {
        "US".to_string()
    }
}

/// Currency GOG prices are requested in for a country (GOG requires one explicitly): the
/// country's own where Kanso knows it, else US dollars.
pub fn currency_for_country(country: &str) -> &'static str {
    known_currency(country).unwrap_or("USD")
}

/// The currency Steam sells in in a country, for those Kanso knows it of: the country's own,
/// but the euro in Sweden and Denmark (seen on all the countries of [`known_currency`],
/// December 2026).
fn known_steam_currency(country: &str) -> Option<&'static str> {
    match country {
        "SE" | "DK" => Some("EUR"),
        _ => known_currency(country),
    }
}

/// The currency of a country, for those Kanso knows it of.
fn known_currency(country: &str) -> Option<&'static str> {
    const EUROZONE: &[&str] = &[
        "AT", "BE", "BG", "HR", "CY", "EE", "FI", "FR", "DE", "GR", "IE", "IT", "LV", "LT", "LU",
        "MT", "NL", "PT", "SK", "SI", "ES",
    ];
    Some(match country {
        c if EUROZONE.contains(&c) => "EUR",
        "US" => "USD",
        "GB" => "GBP",
        "PL" => "PLN",
        "CH" => "CHF",
        "SE" => "SEK",
        "NO" => "NOK",
        "DK" => "DKK",
        "CA" => "CAD",
        "AU" => "AUD",
        "BR" => "BRL",
        "CN" => "CNY",
        _ => return None,
    })
}

/// The games of a page of Steam's store search (`infinite=1`): its answer is the HTML of the
/// rows, of which only each row's item key is read (`App_<appid>`; bundles and packages have
/// other keys and are left out), and the number of results. `None`: not the search's answer.
pub fn parse_steam_search_results(root: &Value) -> Option<SteamSearchListing> {
    let html = root.get("results_html")?.as_str()?;
    let total = match root.get("total_count") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    };
    const KEY: &str = "data-ds-itemkey=\"";
    let mut listing = SteamSearchListing { total, ..Default::default() };
    let mut seen = HashSet::new();
    let mut rest = html;
    while let Some(at) = rest.find(KEY) {
        rest = &rest[at + KEY.len()..];
        let Some(end) = rest.find('"') else { break };
        let key = &rest[..end];
        rest = &rest[end..];
        listing.rows += 1;
        let Some(appid) = key
            .strip_prefix("App_")
            .filter(|id| !id.is_empty() && id.len() <= 10 && id.chars().all(|c| c.is_ascii_digit()))
            .and_then(|id| id.parse::<u64>().ok())
            .filter(|id| *id > 0)
        else {
            continue;
        };
        if seen.insert(appid) {
            listing.appids.push(appid);
        }
    }
    Some(listing)
}

/// The currency of the prices in Steam's featured lists (`featuredcategories`).
pub fn steam_currency_of_featured(root: &Value) -> Option<String> {
    ["specials", "top_sellers", "new_releases", "coming_soon"]
        .iter()
        .filter_map(|list| root.pointer(&format!("/{list}/items")).and_then(Value::as_array))
        .flatten()
        .filter_map(|item| item.get("currency").and_then(Value::as_str))
        .map(str::trim)
        .find(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_uppercase()))
        .map(ToString::to_string)
}

/// The deals among a reply of Steam's store service, in the order of `appids`.
fn steam_deals_in_order(items: &[Value], appids: &[u64], currency: &str, lang: Lang, assets_base: &str) -> Vec<Deal> {
    let by_appid: HashMap<u64, &Value> = items
        .iter()
        .filter_map(|item| Some((item.get("appid")?.as_u64()?, item)))
        .collect();
    appids
        .iter()
        .filter_map(|appid| by_appid.get(appid))
        .filter_map(|item| parse_steam_store_item(item, currency, lang, assets_base))
        .collect()
}

/// A game as Steam's store service describes it (`IStoreBrowseService/GetItems`, asked with
/// its pictures and tags), as a deal: only a game the store lists, on a discount the store
/// shows as one. Prices are in the country's currency, which the reply does not name.
pub fn parse_steam_store_item(item: &Value, currency: &str, lang: Lang, assets_base: &str) -> Option<Deal> {
    let cents = |value: Option<&Value>| match value? {
        Value::String(s) => s.trim().parse::<u64>().ok(),
        Value::Number(n) => n.as_u64(),
        _ => None,
    };
    let appid = item.get("appid").and_then(Value::as_u64).filter(|id| *id > 0)?;
    // An app the store does not list comes back as a stub; type 0 is a game (4 is DLC...)
    if item.get("success").and_then(Value::as_u64) != Some(1)
        || item.get("visible").and_then(Value::as_bool) == Some(false)
        || item.get("type").and_then(Value::as_u64) != Some(0)
    {
        return None;
    }
    let title: String = decode_basic_html_entities(item.get("name")?.as_str()?)
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect();
    let offer = item.get("best_purchase_option")?;
    let discount = offer.get("discount_pct").and_then(Value::as_u64)?;
    let final_cents = cents(offer.get("final_price_in_cents"))?;
    let original_cents = cents(offer.get("original_price_in_cents"))?;
    let flag = |key: &str| offer.get(key).and_then(Value::as_bool) == Some(true);
    if title.is_empty()
        || discount == 0
        || original_cents == 0
        || final_cents >= original_cents
        // Where the store may not call it a discount, neither does Kanso
        || flag("price_cannot_be_displayed_as_discount")
        || flag("hide_discount_pct_for_compliance")
    {
        return None;
    }
    // Of several discounts at once, the price lasts until the first one ends
    let ends_at = offer
        .get("active_discounts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|active| active.get("discount_end_date").and_then(Value::as_u64))
        .filter(|secs| *secs > 0)
        .min()
        .and_then(|secs| secs.checked_mul(1000));
    Some(Deal {
        id: format!("steam:{appid}"),
        store: DealStore::Steam,
        seller: None,
        title,
        url: format!("https://store.steampowered.com/app/{appid}/"),
        image_url: steam_landscape_image(item, assets_base),
        original_price: Some(original_cents as f64 / 100.0),
        final_price: final_cents as f64 / 100.0,
        currency: currency.to_string(),
        discount_percent: discount.min(100) as u32,
        upcoming: false,
        starts_at: None,
        ends_at,
        steam_appid: Some(appid.to_string()),
        genres: steam_genres_of_item(item, lang),
    })
}

/// The landscape header of a store item, else its main capsule, on Steam's picture servers.
fn steam_landscape_image(item: &Value, assets_base: &str) -> Option<String> {
    let assets = item.get("assets")?;
    let format = assets.get("asset_url_format")?.as_str()?.trim();
    // Only a path under the servers' own address: nothing that could make it another one
    let plain = |part: &str| {
        !part.is_empty()
            && !part.contains("://")
            && !part.starts_with('/')
            && !part.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\'))
    };
    if !plain(format) || !format.contains("${FILENAME}") {
        return None;
    }
    ["header", "main_capsule"].iter().find_map(|key| {
        let file = assets.get(*key)?.as_str()?.trim();
        plain(file).then(|| format!("{assets_base}/{}", format.replace("${FILENAME}", file)))
    })
}

pub fn parse_epic_free_games(root: &Value, locale: &str, now_ms: u64) -> Vec<Deal> {
    let Some(elements) = root
        .pointer("/data/Catalog/searchStore/elements")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    let mut deals = Vec::new();
    for element in elements {
        let Some(title) = element.get("title").and_then(Value::as_str) else {
            continue;
        };

        // A giveaway is a non-expired promotional offer with a 0% price multiplier
        let free_offer = |list_key: &str| {
            element
                .pointer(&format!("/promotions/{list_key}"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|group| group.get("promotionalOffers").and_then(Value::as_array))
                .flatten()
                .find(|offer| {
                    offer
                        .pointer("/discountSetting/discountPercentage")
                        .and_then(Value::as_u64)
                        == Some(0)
                        && !offer
                            .get("endDate")
                            .and_then(Value::as_str)
                            .and_then(parse_iso8601_ms)
                            .is_some_and(|end| end <= now_ms)
                })
        };

        let (offer, upcoming) = match (free_offer("promotionalOffers"), free_offer("upcomingPromotionalOffers")) {
            (Some(current), _) => (current, false),
            (None, Some(next)) => (next, true),
            (None, None) => continue,
        };
        let starts_at = offer.get("startDate").and_then(Value::as_str).and_then(parse_iso8601_ms);
        let ends_at = offer.get("endDate").and_then(Value::as_str).and_then(parse_iso8601_ms);
        if ends_at.is_some_and(|end| end <= now_ms) {
            continue;
        }

        let Some(slug) = epic_page_slug(element) else {
            continue;
        };
        let decimals = element
            .pointer("/price/totalPrice/currencyInfo/decimals")
            .and_then(Value::as_u64)
            .unwrap_or(2)
            .min(4) as i32;
        let original_price = element
            .pointer("/price/totalPrice/originalPrice")
            .and_then(Value::as_u64)
            .map(|minor| minor as f64 / 10f64.powi(decimals));

        deals.push(Deal {
            id: format!(
                "epic:{}",
                element.get("id").and_then(Value::as_str).unwrap_or(&slug)
            ),
            store: DealStore::Epic,
            seller: None,
            title: title.trim().to_string(),
            url: format!("https://store.epicgames.com/{locale}/p/{slug}"),
            image_url: epic_image(element),
            original_price: original_price.filter(|price| *price > 0.0),
            final_price: 0.0,
            currency: element
                .pointer("/price/totalPrice/currencyCode")
                .and_then(Value::as_str)
                .unwrap_or("USD")
                .to_string(),
            discount_percent: 100,
            upcoming,
            starts_at,
            ends_at,
            steam_appid: None,
            genres: Vec::new(),
        });
    }

    // Available now first, then by start date
    deals.sort_by_key(|deal| (deal.upcoming, deal.starts_at.unwrap_or(0)));
    deals
}

/// Epic's games on sale, from a page of its store search: each with its price now, the one
/// before, and when the sale ends. A bundle comes without a price and an element without a
/// game page has nowhere to open: both are left out.
pub fn parse_epic_sale(root: &Value, locale: &str, country: &str, now_ms: u64) -> Vec<Deal> {
    let Some(elements) = root.pointer("/data/Catalog/searchStore/elements").and_then(Value::as_array) else {
        return Vec::new();
    };
    // A sale said to end years from now has no end worth showing
    let far = now_ms.saturating_add(2 * 365 * 24 * 3600 * 1000);
    let mut deals = Vec::new();
    for element in elements {
        let Some(title) = element.get("title").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let Some(id) = element
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric()))
        else {
            continue;
        };
        let Some(total) = element.pointer("/price/totalPrice") else {
            continue;
        };
        let decimals = total
            .pointer("/currencyInfo/decimals")
            .and_then(Value::as_u64)
            .unwrap_or(2)
            .min(4) as i32;
        let minor = |key: &str| total.get(key).and_then(Value::as_u64);
        let (Some(original), Some(now)) = (minor("originalPrice"), minor("discountPrice")) else {
            continue;
        };
        if original == 0 || now >= original {
            continue;
        }
        // When the sale ends: the first of its rules to end; one that ended has an old price
        let ends: Vec<u64> = element
            .pointer("/price/lineOffers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|line| line.get("appliedRules").and_then(Value::as_array))
            .flatten()
            .filter_map(|rule| rule.get("endDate").and_then(Value::as_str).and_then(parse_iso8601_ms))
            .collect();
        if !ends.is_empty() && ends.iter().all(|end| *end <= now_ms) {
            continue;
        }
        let ends_at = ends.into_iter().filter(|end| *end > now_ms).min().filter(|end| *end <= far);
        let Some(slug) = epic_product_slug(element) else {
            continue;
        };
        let scale = 10f64.powi(decimals);
        let (original_price, final_price) = (original as f64 / scale, now as f64 / scale);
        let currency = total
            .get("currencyCode")
            .and_then(Value::as_str)
            .filter(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_uppercase()))
            .map_or_else(|| currency_for_country(country).to_string(), ToString::to_string);
        deals.push(Deal {
            id: format!("epic:{id}"),
            store: DealStore::Epic,
            seller: None,
            title: title.to_string(),
            url: format!("https://store.epicgames.com/{locale}/p/{slug}"),
            image_url: epic_image(element),
            original_price: Some(original_price),
            final_price,
            currency,
            discount_percent: ((1.0 - final_price / original_price) * 100.0).round().clamp(1.0, 100.0) as u32,
            upcoming: false,
            starts_at: None,
            ends_at,
            steam_appid: None,
            genres: Vec::new(),
        });
    }
    deals
}

/// The slug of an element's game page (`/p/<slug>`): a bundle's or an add-on's page is
/// somewhere else, and a sale without one is not opened at a wrong address.
fn epic_product_slug(element: &Value) -> Option<String> {
    ["/catalogNs/mappings", "/offerMappings"]
        .iter()
        .filter_map(|pointer| element.pointer(pointer).and_then(Value::as_array))
        .flatten()
        .filter(|mapping| mapping.get("pageType").and_then(Value::as_str) == Some("productHome"))
        .filter_map(|mapping| mapping.get("pageSlug").and_then(Value::as_str))
        .map(str::trim)
        .find(|slug| !slug.is_empty() && slug.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        .map(ToString::to_string)
}

fn epic_page_slug(element: &Value) -> Option<String> {
    let mapped = |pointer: &str| {
        element
            .pointer(pointer)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|mapping| mapping.get("pageSlug").and_then(Value::as_str))
            .map(str::trim)
            .find(|slug| !slug.is_empty())
            .map(ToString::to_string)
    };
    mapped("/catalogNs/mappings")
        .or_else(|| mapped("/offerMappings"))
        .or_else(|| {
            element
                .get("productSlug")
                .and_then(Value::as_str)
                .map(|slug| slug.trim_end_matches("/home").trim().to_string())
                .filter(|slug| !slug.is_empty())
        })
        // Slugs go straight into a URL: accept nothing that could change its shape
        .filter(|slug| {
            slug.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        })
}

fn epic_image(element: &Value) -> Option<String> {
    let images = element.get("keyImages").and_then(Value::as_array)?;
    ["OfferImageWide", "DieselStoreFrontWide", "featuredMedia", "Thumbnail"]
        .iter()
        .find_map(|wanted| {
            images
                .iter()
                .find(|img| img.get("type").and_then(Value::as_str) == Some(wanted))
                .and_then(|img| https_url(img.get("url")))
        })
}

pub fn parse_gog_catalog(root: &Value) -> Vec<Deal> {
    let Some(products) = root.get("products").and_then(Value::as_array) else {
        return Vec::new();
    };

    let money = |product: &Value, pointer: &str| {
        product
            .pointer(pointer)
            .and_then(Value::as_str)
            .and_then(|amount| amount.trim().parse::<f64>().ok())
            .filter(|amount| amount.is_finite() && *amount >= 0.0)
    };

    let mut deals = Vec::new();
    for product in products {
        let (Some(id), Some(title), Some(link), Some(final_price), Some(base_price)) = (
            product.get("id").and_then(Value::as_str),
            product.get("title").and_then(Value::as_str),
            https_url(product.get("storeLink")),
            money(product, "/price/finalMoney/amount"),
            money(product, "/price/baseMoney/amount"),
        ) else {
            continue;
        };
        if !link.starts_with("https://www.gog.com/") || base_price <= 0.0 || final_price >= base_price {
            continue;
        }
        deals.push(Deal {
            id: format!("gog:{id}"),
            store: DealStore::Gog,
            seller: None,
            title: title.trim().to_string(),
            url: link,
            image_url: https_url(product.get("coverHorizontal")),
            original_price: Some(base_price),
            final_price,
            currency: product
                .pointer("/price/finalMoney/currency")
                .and_then(Value::as_str)
                .unwrap_or("USD")
                .to_string(),
            discount_percent: (((base_price - final_price) / base_price) * 100.0).round() as u32,
            upcoming: false,
            starts_at: None,
            ends_at: None,
            steam_appid: None,
            // GOG lists a game's genres with it
            genres: product
                .get("genres")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .filter_map(|genre| genre.get("name").and_then(Value::as_str))
                .map(|name| name.trim().chars().filter(|c| !c.is_control()).take(40).collect::<String>())
                .filter(|name| !name.is_empty())
                .take(6)
                .collect(),
        });
    }
    deals
}

/// The deals of a page of the Microsoft Store's list: games on sale for less than their usual
/// price, with the store's page, the picture that suits a tile, scaled by the store's picture
/// server, and the store's categories as genres. The list does not say the currency: it is the
/// one of [`currency_for_country`] until the product catalog says it.
pub fn parse_microsoft_deals(root: &Value, lang: Lang, country: &str) -> Vec<Deal> {
    let Some(products) = root.get("productsList").and_then(Value::as_array) else {
        return Vec::new();
    };
    products
        .iter()
        .filter_map(|product| {
            if product.get("isGame").and_then(Value::as_bool) == Some(false) {
                return None;
            }
            let id = product
                .get("productId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_alphanumeric()))?
                .to_ascii_uppercase();
            let title = product.get("title").and_then(Value::as_str).map(str::trim).filter(|title| !title.is_empty())?;
            // `price` beside it is what a Game Pass member pays: `priceInfo` is the store's price
            let info = product.get("priceInfo")?;
            let msrp = info.get("msrp").and_then(Value::as_f64).filter(|msrp| msrp.is_finite() && *msrp > 0.0)?;
            let price = info.get("price").and_then(Value::as_f64).filter(|price| price.is_finite() && *price >= 0.0 && *price < msrp)?;
            let discount = ((1.0 - price / msrp) * 100.0).round().clamp(1.0, 100.0) as u32;
            let genres = product
                .get("categories")
                .and_then(Value::as_array)
                .map(|names| {
                    names
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|name| name.replace('\u{a0}', " ").trim().to_string())
                        .filter(|name| !name.is_empty())
                        .take(MAX_GAME_TAGS)
                        .collect()
                })
                .unwrap_or_default();
            Some(Deal {
                id: format!("microsoft:{id}"),
                store: DealStore::Microsoft,
                seller: None,
                title: title.to_string(),
                url: format!(
                    "https://apps.microsoft.com/detail/{}?gl={country}&hl={}",
                    id.to_ascii_lowercase(),
                    lang.microsoft_locale()
                ),
                image_url: microsoft_tile_image(product),
                original_price: Some(msrp),
                final_price: price,
                currency: currency_for_country(country).to_string(),
                discount_percent: discount,
                upcoming: false,
                starts_at: None,
                ends_at: None,
                steam_appid: None,
                genres,
            })
        })
        .collect()
}

/// A Microsoft Store picture for a tile: the wide hero art, scaled to the tile's width; else a
/// wide tile; else the square box art, scaled. Only from the store's own picture server.
fn microsoft_tile_image(product: &Value) -> Option<String> {
    let pictures = |field: &str| -> Vec<&Value> {
        product.get(field).and_then(Value::as_array).map(|all| all.iter().collect()).unwrap_or_default()
    };
    let url_of = |picture: &Value| {
        https_url(picture.get("url")).filter(|url| url.starts_with(MICROSOFT_IMAGES) && !url.contains(['?', '#']))
    };
    let of_type = |field: &str, kind: &str| {
        pictures(field)
            .into_iter()
            .find(|picture| picture.get("imageType").and_then(Value::as_str) == Some(kind))
            .and_then(url_of)
    };
    if let Some(hero) = of_type("previews", "SuperHeroArt") {
        return Some(format!("{hero}?w=460&h=259"));
    }
    let size = |picture: &Value, side: &str| picture.get(side).and_then(Value::as_u64).unwrap_or(0);
    let wide = pictures("images")
        .into_iter()
        .filter(|picture| picture.get("imageType").and_then(Value::as_str) == Some("tile") && size(picture, "width") > size(picture, "height"))
        .max_by_key(|picture| size(picture, "width"))
        .and_then(url_of);
    wide.or_else(|| of_type("images", "BoxArt").map(|boxart| format!("{boxart}?w=460&h=460")))
}

/// What the Microsoft Store's product catalog says of one way to buy a product.
#[derive(Debug, Clone, PartialEq)]
pub struct MicrosoftOffer {
    pub price: f64,
    pub msrp: f64,
    pub currency: String,
    pub ends_at: Option<u64>,
}

/// The offers to buy each product of an answer of the Microsoft Store's product catalog, by
/// product id. The ones that need something first (Game Pass) are left out, and so is an end
/// date that only says the offer does not end.
pub fn parse_microsoft_offers(root: &Value) -> HashMap<String, Vec<MicrosoftOffer>> {
    let mut offers: HashMap<String, Vec<MicrosoftOffer>> = HashMap::new();
    let Some(products) = root.get("Products").and_then(Value::as_array) else {
        return offers;
    };
    let far = now_timestamp_ms().saturating_add(2 * 365 * 24 * 3600 * 1000);
    for product in products {
        let Some(id) = product.get("ProductId").and_then(Value::as_str).map(|id| id.trim().to_ascii_uppercase()) else {
            continue;
        };
        let availabilities = product
            .get("DisplaySkuAvailabilities")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|sku| sku.get("Availabilities").and_then(Value::as_array))
            .flatten();
        for availability in availabilities {
            let buys = availability
                .get("Actions")
                .and_then(Value::as_array)
                .is_some_and(|actions| actions.iter().any(|action| action.as_str() == Some("Purchase")));
            if !buys || availability.get("RemediationRequired").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let Some(price) = availability.pointer("/OrderManagementData/Price") else {
                continue;
            };
            let (Some(list), Some(msrp), Some(currency)) = (
                price.get("ListPrice").and_then(Value::as_f64),
                price.get("MSRP").and_then(Value::as_f64),
                price
                    .get("CurrencyCode")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|code| code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic())),
            ) else {
                continue;
            };
            let ends_at = availability
                .pointer("/Conditions/EndDate")
                .and_then(Value::as_str)
                .and_then(parse_iso8601_ms)
                .filter(|end| *end < far);
            offers.entry(id.clone()).or_default().push(MicrosoftOffer {
                price: list,
                msrp,
                currency: currency.to_ascii_uppercase(),
                ends_at,
            });
        }
    }
    offers
}

fn https_url(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
        .map(ToString::to_string)
}

/// Parses `YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)` into epoch milliseconds.
pub fn parse_iso8601_ms(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    let (date, time) = raw.split_once(['T', 't'])?;
    let mut date_parts = date.split('-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date_parts.next()??, date_parts.next()??, date_parts.next()??);
    if date_parts.next().is_some() {
        return None;
    }
    let zone_at = time.find(['Z', 'z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(zone_at);
    let clock = clock.split('.').next()?;
    let mut time_parts = clock.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (
        time_parts.next()??,
        time_parts.next()??,
        time_parts.next().flatten().unwrap_or(0),
    );
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let offset_secs = match zone.chars().next() {
        None | Some('Z' | 'z') if zone.len() <= 1 => 0i64,
        Some(sign_ch @ ('+' | '-')) => {
            let sign = if sign_ch == '+' { 1i64 } else { -1i64 };
            let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
            if digits.len() != 4 {
                return None;
            }
            let zh: i64 = digits[..2].parse().ok()?;
            let zm: i64 = digits[2..].parse().ok()?;
            if zh > 23 || zm > 59 {
                return None;
            }
            sign * (zh * 3600 + zm * 60)
        }
        _ => return None,
    };

    // Days from the civil date (Howard Hinnant's algorithm)
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_secs;
    u64::try_from(seconds).ok().and_then(|s| s.checked_mul(1000))
}

/// `true` for a store page Kanso is willing to open in the browser: `https` on one of the
/// four stores' own domains, or CheapShark's redirect to a shop's page. Deal URLs come from
/// remote JSON, so they are checked again here.
pub fn is_allowed_store_url(url: &str) -> bool {
    const ALLOWED_PREFIXES: &[&str] = &[
        "https://store.steampowered.com/",
        "https://store.epicgames.com/",
        "https://www.gog.com/",
        "https://apps.microsoft.com/detail/",
        CHEAPSHARK_REDIRECT,
    ];
    ALLOWED_PREFIXES.iter().any(|prefix| url.starts_with(prefix))
        && !url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    #[test]
    fn parses_iso_dates_from_the_store_apis() {
        assert_eq!(parse_iso8601_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso8601_ms("2026-11-19T16:00:00.000Z"), Some(1_795_104_000_000));
        assert_eq!(parse_iso8601_ms("2024-02-29T23:59:59Z"), Some(1_709_251_199_000));
        assert_eq!(parse_iso8601_ms("not a date"), None);
        assert_eq!(parse_iso8601_ms("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn parses_epic_current_and_upcoming_giveaways_only() {
        let offer = |start: &str, end: &str, pct: u64| json!({ "promotionalOffers": [
            { "startDate": start, "endDate": end, "discountSetting": { "discountType": "PERCENTAGE", "discountPercentage": pct } }
        ]});
        let price = |original: u64, discounted: u64| json!({ "totalPrice": {
            "originalPrice": original, "discountPrice": discounted, "currencyCode": "EUR", "currencyInfo": { "decimals": 2 }
        }});
        // Shape of .../freeGamesPromotions
        let root = json!({ "data": { "Catalog": { "searchStore": { "elements": [
            { "title": "Alien: Isolation", "id": "a1", "price": price(3999, 3999),
              "keyImages": [ { "type": "OfferImageTall", "url": "https://cdn1.epicgames.com/tall.jpg" },
                             { "type": "OfferImageWide", "url": "https://cdn1.epicgames.com/wide.jpg" } ],
              "catalogNs": { "mappings": [ { "pageSlug": "alien-isolation", "pageType": "productHome" } ] },
              "promotions": { "promotionalOffers": [],
                              "upcomingPromotionalOffers": [ offer("2026-11-19T16:00:00.000Z", "2026-11-26T16:00:00.000Z", 0) ] } },
            { "title": "Knightica", "id": "k1", "price": price(1349, 0),
              "keyImages": [ { "type": "Thumbnail", "url": "https://cdn1.epicgames.com/thumb.png" } ],
              "catalogNs": { "mappings": null }, "offerMappings": [ { "pageSlug": "knightica-9a3e" } ],
              "promotions": { "promotionalOffers": [ offer("2026-11-12T16:00:00.000Z", "2026-11-19T16:00:00.000Z", 0) ],
                              "upcomingPromotionalOffers": [] } },
            // A plain upcoming discount, not a giveaway
            { "title": "Ghostrunner 2", "id": "g2", "price": price(3999, 3999), "productSlug": "ghostrunner-2",
              "promotions": { "promotionalOffers": [],
                              "upcomingPromotionalOffers": [ offer("2026-12-10T16:00:00.000Z", "2027-01-07T16:00:00.000Z", 20) ] } },
            // No promotion at all
            { "title": "Eternal Threads", "id": "e1", "price": price(1799, 1799), "promotions": null },
            // Giveaway that already ended
            { "title": "Old Gift", "id": "o1", "price": price(999, 0), "productSlug": "old-gift",
              "promotions": { "promotionalOffers": [ offer("2026-01-01T16:00:00.000Z", "2026-01-08T16:00:00.000Z", 0) ] } },
            // Slug that would break out of the URL path
            { "title": "Sneaky", "id": "s1", "price": price(999, 0), "productSlug": "x/../../evil?",
              "promotions": { "promotionalOffers": [ offer("2026-11-12T16:00:00.000Z", "2026-11-19T16:00:00.000Z", 0) ] } }
        ]}}}});

        let now = parse_iso8601_ms("2026-11-14T12:00:00Z").unwrap();
        let deals = parse_epic_free_games(&root, "it", now);
        let titles: Vec<&str> = deals.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(titles, vec!["Knightica", "Alien: Isolation"], "free now first, then upcoming");

        let knightica = &deals[0];
        assert!(!knightica.upcoming);
        assert_eq!(knightica.final_price, 0.0);
        assert_eq!(knightica.original_price, Some(13.49));
        assert_eq!(knightica.discount_percent, 100);
        assert_eq!(knightica.url, "https://store.epicgames.com/it/p/knightica-9a3e");
        assert_eq!(knightica.image_url.as_deref(), Some("https://cdn1.epicgames.com/thumb.png"));
        assert_eq!(knightica.ends_at, Some(1_795_104_000_000));

        let alien = &deals[1];
        assert!(alien.upcoming);
        assert_eq!(alien.image_url.as_deref(), Some("https://cdn1.epicgames.com/wide.jpg"));
        assert_eq!(alien.starts_at, Some(1_795_104_000_000));
        assert!(deals.iter().all(|d| is_allowed_store_url(&d.url)));
    }

    #[test]
    fn parses_gog_discounted_products() {
        // Shape of https://catalog.gog.com/v1/catalog
        let root = json!({ "productCount": 4151, "products": [
            { "id": "1207658787", "slug": "heroes_3", "title": "Heroes of Might and Magic® 3: Complete",
              "coverHorizontal": "https://images.gog-statics.com/a18a.png",
              "storeLink": "https://www.gog.com/en/game/heroes_of_might_and_magic_3_complete_edition",
              "price": { "final": "€4.99", "base": "€9.99", "discount": "-50%",
                         "finalMoney": { "amount": "4.99", "currency": "EUR", "discount": "5.00" },
                         "baseMoney": { "amount": "9.99", "currency": "EUR" } } },
            // Not actually discounted
            { "id": "2", "title": "Same Price", "storeLink": "https://www.gog.com/en/game/same",
              "price": { "finalMoney": { "amount": "9.99", "currency": "EUR" }, "baseMoney": { "amount": "9.99", "currency": "EUR" } } },
            // Link outside gog.com
            { "id": "3", "title": "Elsewhere", "storeLink": "https://example.com/game",
              "price": { "finalMoney": { "amount": "1.00", "currency": "EUR" }, "baseMoney": { "amount": "9.99", "currency": "EUR" } } }
        ]});

        let deals = parse_gog_catalog(&root);
        assert_eq!(deals.len(), 1);
        let heroes = &deals[0];
        assert_eq!(heroes.id, "gog:1207658787");
        assert_eq!(heroes.store, DealStore::Gog);
        assert_eq!(heroes.original_price, Some(9.99));
        assert_eq!(heroes.final_price, 4.99);
        assert_eq!(heroes.discount_percent, 50);
        assert_eq!(heroes.currency, "EUR");
        assert!(parse_gog_catalog(&json!({ "products": null })).is_empty());
    }

    #[test]
    fn only_store_pages_on_known_https_domains_may_be_opened() {
        assert!(is_allowed_store_url("https://store.steampowered.com/app/2406770/"));
        assert!(is_allowed_store_url("https://store.epicgames.com/it/p/knightica-9a3e"));
        assert!(is_allowed_store_url("https://www.gog.com/en/game/heroes_3"));
        assert!(is_allowed_store_url("https://apps.microsoft.com/detail/9p2n57mc619k?gl=IT&hl=it-IT"));
        assert!(!is_allowed_store_url("https://apps.microsoft.com/api/Reco/GetComputedProductsList"));
        assert!(!is_allowed_store_url("http://store.steampowered.com/app/1/"));
        assert!(!is_allowed_store_url("https://store.steampowered.com.evil.example/app/1/"));
        assert!(!is_allowed_store_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_allowed_store_url("https://www.gog.com/a b"));
    }

    #[test]
    fn country_and_currency_normalisation() {
        assert_eq!(normalize_country(" it "), "IT");
        assert_eq!(normalize_country("ita"), "US");
        assert_eq!(normalize_country(""), "US");
        assert_eq!(currency_for_country("IT"), "EUR");
        assert_eq!(currency_for_country("GB"), "GBP");
        assert_eq!(currency_for_country("RU"), "USD");
        assert_eq!((known_currency("US"), known_currency("MX")), (Some("USD"), None));
    }

    #[test]
    fn parses_the_other_shops_from_cheapshark() {
        // Cut from real answers of `/api/1.0/stores` and `/api/1.0/deals`
        let shops = parse_cheapshark_shops(&json!([
            {"storeID": "1", "storeName": "Steam", "isActive": 1},
            {"storeID": "3", "storeName": "GreenManGaming", "isActive": 1},
            {"storeID": "4", "storeName": "Amazon", "isActive": 0},
            {"storeID": "21", "storeName": "WinGameStore", "isActive": 1},
            {"storeID": "27", "storeName": "Gamesplanet", "isActive": 1}
        ]));
        assert_eq!(shops.len(), 4, "a shop that closed is not one");
        let deal = |shop: &str, game: &str, id: &str, sale: &str, normal: &str| {
            json!({"internalName": "X", "title": "Ashes of the Singularity II", "dealID": id, "storeID": shop, "gameID": game,
                   "salePrice": sale, "normalPrice": normal, "isOnSale": "1", "savings": "35.508877", "steamAppID": "3499790",
                   "thumb": "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/3499790/capsule_231x87.jpg"})
        };
        let mut no_steam = deal("27", "9", "abc%3D", "6.99", "69.99");
        no_steam["steamAppID"] = Value::Null;
        no_steam["title"] = json!("Dead Island 2 Ultimate Edition");
        no_steam["thumb"] = json!("http://plain.example/x.jpg");
        let deals = parse_cheapshark_deals(
            &json!([
                deal("3", "335218", "YvAF%2BpcSCX0mc%3D", "25.91", "39.99"),
                deal("21", "335218", "Zz9%3D", "25.79", "39.99"),
                deal("1", "335218", "onSteam", "20.00", "39.99"),
                deal("4", "77", "closedShop", "1.00", "9.99"),
                deal("3", "78", "not a plain id&x=1", "1.00", "9.99"),
                deal("3", "79", "noDiscount", "9.99", "9.99"),
                no_steam,
            ]),
            &shops,
        );
        assert_eq!(deals.len(), 2, "Steam is asked directly; unknown shops and odd entries are left out");
        let ashes = &deals[0];
        assert_eq!(ashes.id, "others:21:335218", "of two shops, the cheaper one");
        assert_eq!(ashes.store, DealStore::Others);
        assert_eq!(ashes.seller.as_deref(), Some("WinGameStore"));
        assert_eq!(ashes.url, "https://www.cheapshark.com/redirect?dealID=Zz9%3D");
        assert!(is_allowed_store_url(&ashes.url));
        assert_eq!((ashes.final_price, ashes.original_price, ashes.discount_percent), (25.79, Some(39.99), 36));
        assert_eq!(ashes.currency, "USD");
        assert_eq!(ashes.steam_appid.as_deref(), Some("3499790"));
        assert_eq!(deals[1].seller.as_deref(), Some("Gamesplanet"));
        assert_eq!(deals[1].steam_appid, None);
        assert_eq!(deals[1].image_url, None, "a picture not on https is not loaded");
        assert!(parse_cheapshark_deals(&json!({"error": "rate limited"}), &shops).is_empty());
        assert!(!is_allowed_store_url("https://www.cheapshark.com/redirect?dealID=a b"));
        assert!(!is_allowed_store_url("https://www.cheapshark.com.evil.example/redirect?dealID=a"));
    }

    // ------------------------------------------------------------------ Steam and GOG pages

    /// A game as Steam's store service answers about it, with its pictures and tags.
    fn steam_item(appid: u64, final_cents: u64, original_cents: u64, pct: u64) -> Value {
        json!({
            "appid": appid, "success": 1, "visible": true, "type": 0, "name": format!("Game {appid}"),
            "assets": { "asset_url_format": format!("steam/apps/{appid}/${{FILENAME}}?t=1797596813"),
                        "header": "ff6a/header.jpg", "main_capsule": "d5f8/capsule_616x353.jpg" },
            "tags": [ { "tagid": 4182, "weight": 1300 }, { "tagid": 122, "weight": 1200 }, { "tagid": 19, "weight": 900 } ],
            "best_purchase_option": {
                "packageid": 1, "final_price_in_cents": final_cents.to_string(),
                "original_price_in_cents": original_cents.to_string(), "formatted_final_price": "x",
                "discount_pct": pct,
                "active_discounts": [ { "discount_amount": "1", "discount_end_date": 1_799_085_600u64 } ]
            }
        })
    }

    /// The answer of Steam's store search for these games.
    fn search_answer(appids: &[u64], total: Value) -> String {
        let rows: String = appids
            .iter()
            .map(|id| {
                format!(
                    "<a href=\"https://store.steampowered.com/app/{id}/x/?snr=1\" data-ds-appid=\"{id}\" \
                     data-ds-itemkey=\"App_{id}\" class=\"search_result_row\"><span class=\"title\">Game {id}</span></a>\n"
                )
            })
            .collect();
        json!({ "success": 1, "results_html": rows, "total_count": total, "start": 0 }).to_string()
    }

    fn query_value<'a>(path: &'a str, name: &str) -> Option<&'a str> {
        path.split_once('?')?
            .1
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
    }

    fn percent_decode(raw: &str) -> String {
        let bytes = raw.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let Ok(byte) = u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8(out).unwrap()
    }

    /// The JSON a request to Steam's store service carries.
    fn store_service_input(path: &str) -> Value {
        serde_json::from_str(&percent_decode(query_value(path, "input_json").unwrap())).unwrap()
    }

    type Requests = Arc<Mutex<Vec<String>>>;

    /// A Steam with `total` games on special, numbered from 1, each a little dearer than the
    /// one before; game 999 is listed but not discounted.
    fn mock_steam(total: u64, requests: Requests) -> String {
        test_http::spawn(move |request| {
            requests.lock().unwrap().push(request.path.clone());
            let path = request.path.as_str();
            if path.starts_with("/search/results/") {
                let number = |name: &str| query_value(path, name).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                let (start, count) = (number("start"), number("count"));
                let ids: Vec<u64> = (start + 1..=(start + count).min(total)).collect();
                (200, search_answer(&ids, json!(total)))
            } else if path.starts_with("/IStoreBrowseService/GetItems/v1/") {
                let input = store_service_input(path);
                let items: Vec<Value> = input["ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| id["appid"].as_u64().unwrap())
                    .map(|id| if id == 999 { steam_item(id, 4000, 4000, 0) } else { steam_item(id, 1000 + id, 4000, 75) })
                    .collect();
                (200, json!({ "response": { "store_items": items } }).to_string())
            } else if path.starts_with("/api/featuredcategories") {
                (200, json!({ "specials": { "items": [ { "id": 1, "currency": "EUR" } ] } }).to_string())
            } else {
                (404, "{}".into())
            }
        })
    }

    fn gog_product(id: u64) -> Value {
        json!({ "id": id.to_string(), "title": format!("GOG {id}"), "storeLink": format!("https://www.gog.com/en/game/g{id}"),
                "coverHorizontal": "https://images.gog-statics.com/x.png",
                "price": { "final": "€4.99", "base": "€9.99", "discount": "-50%",
                           "finalMoney": { "amount": "4.99", "currency": "EUR" }, "baseMoney": { "amount": "9.99", "currency": "EUR" } },
                "genres": [ { "name": "Role-playing", "slug": "rpg" } ] })
    }

    /// A GOG catalog with `total` discounted products; the first page lists its first one twice.
    fn mock_gog(total: u64, requests: Requests) -> String {
        test_http::spawn(move |request| {
            requests.lock().unwrap().push(request.path.clone());
            let path = request.path.as_str();
            let number = |name: &str| query_value(path, name).and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);
            let (page, limit) = (number("page"), number("limit"));
            let pages = total.div_ceil(limit);
            let mut products: Vec<Value> = ((page - 1) * limit + 1..=(page * limit).min(total)).map(gog_product).collect();
            if page == 1 {
                products.push(gog_product(1));
            }
            (200, json!({ "pages": pages, "productCount": total, "products": products }).to_string())
        })
    }

    fn closed() -> &'static str {
        // Nothing listens there: whatever is asked fails at once
        "http://127.0.0.1:9"
    }

    #[test]
    fn parses_a_page_of_steams_search() {
        let html = [
            "<a data-ds-appid=\"10\" data-ds-itemkey=\"App_10\" class=\"search_result_row\">",
            "<a data-ds-packageid=\"5\" data-ds-itemkey=\"Sub_5\" class=\"search_result_row\">",
            "<a data-ds-bundleid=\"7\" data-ds-itemkey=\"Bundle_7\" class=\"search_result_row\">",
            "<a data-ds-appid=\"10\" data-ds-itemkey=\"App_10\" class=\"search_result_row\">",
            "<a data-ds-appid=\"20\" data-ds-itemkey=\"App_20\" class=\"search_result_row\">",
            "<a data-ds-itemkey=\"App_\" class=\"search_result_row\">",
            "<a data-ds-itemkey=\"App_1x\" class=\"search_result_row\">",
        ]
        .concat();
        let listing = parse_steam_search_results(&json!({ "success": 1, "results_html": html, "total_count": "1234" })).unwrap();
        assert_eq!(listing.appids, vec![10, 20], "games only, each once, in the search's order");
        assert_eq!(listing.rows, 7);
        assert_eq!(listing.total, Some(1234));
        let empty = parse_steam_search_results(&json!({ "success": 1, "results_html": "", "total_count": 0 })).unwrap();
        assert_eq!(empty, SteamSearchListing { appids: vec![], rows: 0, total: Some(0) });
        assert_eq!(parse_steam_search_results(&json!({ "success": 2 })), None, "not the search's answer");
    }

    #[test]
    fn parses_steams_store_service_into_deals() {
        let base = "https://shared.akamai.steamstatic.com/store_item_assets";
        let mut game = steam_item(1091500, 1799, 5999, 70);
        game["name"] = json!(" Cyberpunk 2077\u{7} &amp; More ");
        game["best_purchase_option"]["active_discounts"] =
            json!([ { "discount_end_date": 1_799_085_600u64 }, { "discount_end_date": 1_798_000_000u64 } ]);
        let deal = parse_steam_store_item(&game, "EUR", Lang::It, base).unwrap();
        assert_eq!(deal.id, "steam:1091500");
        assert_eq!(deal.title, "Cyberpunk 2077 & More");
        assert_eq!(deal.url, "https://store.steampowered.com/app/1091500/");
        assert!(is_allowed_store_url(&deal.url));
        assert_eq!((deal.final_price, deal.original_price, deal.discount_percent), (17.99, Some(59.99), 70));
        assert_eq!(deal.currency, "EUR");
        assert_eq!(deal.ends_at, Some(1_798_000_000_000), "the first of two discounts to end");
        assert_eq!(deal.steam_appid.as_deref(), Some("1091500"));
        assert_eq!(
            deal.image_url.as_deref(),
            Some("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1091500/ff6a/header.jpg?t=1797596813")
        );
        assert_eq!(deal.genres, vec!["GDR", "Azione"], "the tags that are genres, most relevant first");
        assert!(!deal.upcoming);

        // Free to keep for a while: a deal at no cost
        let free = parse_steam_store_item(&steam_item(5, 0, 1999, 100), "EUR", Lang::En, base).unwrap();
        assert_eq!((free.final_price, free.discount_percent), (0.0, 100));
        assert_eq!(free.genres, vec!["RPG", "Action"]);

        let refused = |change: &dyn Fn(&mut Value)| {
            let mut item = steam_item(7, 999, 1999, 50);
            change(&mut item);
            parse_steam_store_item(&item, "EUR", Lang::It, base).is_none()
        };
        assert!(refused(&|item| item["best_purchase_option"]["discount_pct"] = json!(0)), "not discounted");
        assert!(refused(&|item| item["best_purchase_option"]["final_price_in_cents"] = json!("1999")), "same price");
        assert!(refused(&|item| item["success"] = json!(2)), "not listed");
        assert!(refused(&|item| item["visible"] = json!(false)), "hidden");
        assert!(refused(&|item| item["type"] = json!(4)), "DLC");
        assert!(refused(&|item| item["name"] = json!("  ")), "no name");
        assert!(refused(&|item| item["best_purchase_option"] = Value::Null), "nothing to buy");
        assert!(refused(&|item| item["best_purchase_option"]["price_cannot_be_displayed_as_discount"] = json!(true)));
        assert!(refused(&|item| item["best_purchase_option"]["hide_discount_pct_for_compliance"] = json!(true)));

        // Odd parts are dropped, not the deal
        let mut odd = steam_item(8, 999, 1999, 50);
        odd["assets"]["asset_url_format"] = json!("https://evil.example/${FILENAME}");
        odd["best_purchase_option"]["active_discounts"] = json!([ { "discount_end_date": u64::MAX } ]);
        odd["best_purchase_option"]["final_price_in_cents"] = json!(999);
        let odd = parse_steam_store_item(&odd, "EUR", Lang::It, base).unwrap();
        assert_eq!(odd.image_url, None, "a picture elsewhere than Steam's servers");
        assert_eq!(odd.ends_at, None, "an end date that overflows");
        assert_eq!(odd.final_price, 9.99, "cents as a number too");
    }

    #[test]
    fn reads_the_currency_off_steams_featured_lists() {
        let root = json!({ "specials": { "items": [ { "id": 1 }, { "id": 2, "currency": "pln" } ] },
                           "top_sellers": { "items": [ { "id": 3, "currency": "PLN" } ] } });
        assert_eq!(steam_currency_of_featured(&root).as_deref(), Some("PLN"));
        assert_eq!(steam_currency_of_featured(&json!({})), None);
    }

    #[test]
    fn steam_is_read_a_page_at_a_time() {
        let requests = Requests::default();
        let steam = mock_steam(120, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(&steam, closed(), closed());
        let query = DealQuery::default();

        let first = client.fetch_page(DealStore::Steam, 1, &query, Lang::It, "it").unwrap();
        assert_eq!(first.deals.len(), 50);
        assert_eq!(first.deals[0].id, "steam:1");
        assert_eq!(first.deals[49].id, "steam:50", "in the search's order");
        assert_eq!((first.page, first.has_more, first.total), (1, true, Some(120)));
        assert!(first.deals.iter().all(|deal| deal.currency == "EUR" && deal.ends_at.is_some()));

        let second = client.fetch_page(DealStore::Steam, 2, &query, Lang::It, "IT").unwrap();
        assert_eq!(second.deals.first().map(|d| d.id.as_str()), Some("steam:51"));
        assert!(second.has_more);
        let last = client.fetch_page(DealStore::Steam, 3, &query, Lang::It, "IT").unwrap();
        assert_eq!(last.deals.len(), 20);
        assert!(!last.has_more, "the last page says so");

        let paths = requests.lock().unwrap().clone();
        let searches: Vec<&String> = paths.iter().filter(|p| p.starts_with("/search/results/")).collect();
        assert_eq!(searches.len(), 3);
        for wanted in ["specials=1", "infinite=1", "category1=998", "start=50", "count=50", "cc=IT", "l=italian"] {
            assert!(searches[1].contains(wanted), "{wanted} in {}", searches[1]);
        }
        let service = paths.iter().find(|p| p.starts_with("/IStoreBrowseService/")).unwrap();
        let input = store_service_input(service);
        assert_eq!(input["context"]["country_code"], "IT");
        assert_eq!(input["ids"].as_array().unwrap().len(), 50);
        assert_eq!(
            paths.iter().filter(|p| p.starts_with("/api/featuredcategories")).count(),
            1,
            "the currency is asked once"
        );
    }

    #[test]
    fn steam_prices_are_never_in_a_guessed_currency() {
        // Its featured lists do not answer at first, then answer without a currency, then say it
        let featured = Arc::new(Mutex::new((503, json!({}))));
        let answer = Arc::clone(&featured);
        let steam = test_http::spawn(move |request| {
            if request.path.starts_with("/search/results/") {
                (200, search_answer(&[7], json!(1)))
            } else if request.path.starts_with("/IStoreBrowseService/GetItems/v1/") {
                (200, json!({ "response": { "store_items": [steam_item(7, 1000, 4000, 75)] } }).to_string())
            } else {
                let (status, body) = answer.lock().unwrap().clone();
                (status, body.to_string())
            }
        });
        let client = DealsClient::with_base_urls(&steam, closed(), closed());
        let page = |country| client.fetch_page(DealStore::Steam, 1, &DealQuery::default(), Lang::En, country);
        let liked = |country| client.fetch_steam_deals(&[7], Lang::En, country);
        // Steam sells in euro in Sweden and Denmark, whatever their own currency
        for (country, currency) in [("IT", "EUR"), ("US", "USD"), ("GB", "GBP"), ("SE", "EUR"), ("DK", "EUR"), ("NO", "NOK")] {
            assert_eq!(page(country).unwrap().deals[0].currency, currency, "{country}");
        }
        assert!(matches!(page("JP"), Err(FetchError::Status(503))));
        assert!(matches!(liked("JP"), Err(FetchError::Status(503))));

        *featured.lock().unwrap() = (200, json!({ "specials": { "items": [] } }));
        assert!(matches!(page("JP"), Err(FetchError::BadAnswer(_))));

        // What was not known is asked again, and what Steam says comes before what Kanso knows
        *featured.lock().unwrap() = (200, json!({ "specials": { "items": [ { "id": 7, "currency": "JPY" } ] } }));
        assert_eq!(page("JP").unwrap().deals[0].currency, "JPY");
        assert_eq!(liked("JP").unwrap()[0].currency, "JPY");
        assert_eq!(page("NO").unwrap().deals[0].currency, "JPY");
    }

    #[test]
    fn a_steam_search_carries_the_query() {
        let requests = Requests::default();
        let steam = mock_steam(3, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(&steam, closed(), closed());
        let query = DealQuery { text: "  the \n witcher ".into(), sort: DealSort::Price, max_price: Some(10) };
        client.fetch_page(DealStore::Steam, 1, &query, Lang::En, "US").unwrap();
        let by_discount = DealQuery { sort: DealSort::Discount, ..Default::default() };
        client.fetch_page(DealStore::Steam, 1, &by_discount, Lang::En, "US").unwrap();
        let searches: Vec<String> =
            requests.lock().unwrap().iter().filter(|p| p.starts_with("/search/results/")).cloned().collect();
        assert!(searches[0].contains("&term=the%20witcher&maxprice=10&sort_by=Price_ASC"), "{}", searches[0]);
        assert!(!searches[1].contains("sort_by") && !searches[1].contains("term="), "{}", searches[1]);
    }

    #[test]
    fn gog_is_read_a_page_at_a_time() {
        let requests = Requests::default();
        let gog = mock_gog(100, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), closed(), &gog);
        let first = client.fetch_page(DealStore::Gog, 1, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert_eq!(first.deals.len(), 48, "a product listed twice is one deal");
        assert_eq!((first.has_more, first.total), (true, Some(100)));
        assert_eq!(first.deals[0].genres, vec!["Role-playing"]);
        let last = client.fetch_page(DealStore::Gog, 3, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert_eq!(last.deals.len(), 4);
        assert!(!last.has_more);
        let searched = DealQuery { text: "witcher 3".into(), sort: DealSort::Price, max_price: Some(5) };
        client.fetch_page(DealStore::Gog, 2, &searched, Lang::It, "IT").unwrap();

        let paths = requests.lock().unwrap().clone();
        for wanted in [
            "limit=48", "page=1", "order=desc:trending", "discounted=eq:true", "productType=in:game,pack",
            "countryCode=IT", "currencyCode=EUR",
        ] {
            assert!(paths[0].contains(wanted), "{wanted} in {}", paths[0]);
        }
        assert!(paths[2].contains("page=2&order=asc:price"), "{}", paths[2]);
        assert!(paths[2].contains("&query=like:witcher%203&price=between:0,5"), "{}", paths[2]);
    }

    #[test]
    fn pages_are_kept_and_asked_again_only_when_needed() {
        let requests = Requests::default();
        let gog = mock_gog(100, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), closed(), &gog);
        let cache = DealPageCache::default();
        let asked = || requests.lock().unwrap().len();
        let plain = DealQuery::default();

        let first = client.fetch_page_cached(&cache, DealStore::Gog, 1, &plain, Lang::It, "IT", false).unwrap();
        let again = client.fetch_page_cached(&cache, DealStore::Gog, 1, &plain, Lang::It, "it", false).unwrap();
        assert_eq!(first, again);
        assert_eq!(asked(), 1, "the second time comes from the cache");
        client.fetch_page_cached(&cache, DealStore::Gog, 2, &plain, Lang::It, "IT", false).unwrap();
        assert_eq!(asked(), 2, "another page is asked");
        let spaced = DealQuery { text: "  rpg ".into(), ..Default::default() };
        let tidy = DealQuery { text: "rpg".into(), ..Default::default() };
        client.fetch_page_cached(&cache, DealStore::Gog, 1, &spaced, Lang::It, "IT", false).unwrap();
        client.fetch_page_cached(&cache, DealStore::Gog, 1, &tidy, Lang::It, "IT", false).unwrap();
        assert_eq!(asked(), 3, "another search is asked, the same search written differently is not");

        client.fetch_page_cached(&cache, DealStore::Gog, 1, &plain, Lang::It, "IT", true).unwrap();
        assert_eq!(asked(), 4, "a refresh asks again");
        client.fetch_page_cached(&cache, DealStore::Gog, 2, &plain, Lang::It, "IT", false).unwrap();
        assert_eq!(asked(), 5, "and the later pages follow the new first one");

        // A failure is not kept
        let broken = DealsClient::with_base_urls(closed(), closed(), closed());
        assert!(broken.fetch_page_cached(&cache, DealStore::Steam, 1, &plain, Lang::It, "IT", false).is_err());
        assert!(cache.get(
            &PageKey { store: DealStore::Steam, page: 1, query: plain, lang: Lang::It, country: "IT".into() },
            now_timestamp_ms()
        ).is_none());
    }

    #[test]
    fn a_failing_store_does_not_hide_the_others() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        // Steam's search answers, its store service does not
        let steam = test_http::spawn(move |request| {
            if request.path.starts_with("/search/results/") {
                (200, search_answer(&[1, 2], json!(2)))
            } else {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                (500, "{}".into())
            }
        });
        let gog = mock_gog(10, Requests::default());
        let client = DealsClient::with_base_urls(&steam, closed(), &gog).with_cheapshark_base_url(closed());
        let plain = DealQuery::default();
        assert_eq!(client.fetch_page(DealStore::Steam, 1, &plain, Lang::It, "IT").unwrap_err(), FetchError::Status(500));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2, "tried again before giving up");
        assert!(matches!(client.fetch_page(DealStore::Epic, 1, &plain, Lang::It, "IT"), Err(FetchError::Network(_))));
        assert!(client.fetch_page(DealStore::Others, 1, &plain, Lang::It, "IT").is_err());
        let gog_page = client.fetch_page(DealStore::Gog, 1, &plain, Lang::It, "IT").unwrap();
        assert_eq!(gog_page.deals.len(), 10, "GOG is listed all the same");
    }

    #[test]
    fn an_answer_that_is_not_a_list_is_an_error_not_an_empty_page() {
        let odd = test_http::spawn(|request| {
            if request.path.starts_with("/search/results/") {
                (200, r#"{"success": 2}"#.into())
            } else {
                (200, r#"{"error": "busy"}"#.into())
            }
        });
        let client = DealsClient::with_base_urls(&odd, closed(), &odd);
        let plain = DealQuery::default();
        assert!(matches!(client.fetch_page(DealStore::Steam, 1, &plain, Lang::It, "IT"), Err(FetchError::BadAnswer(_))));
        assert!(matches!(client.fetch_page(DealStore::Gog, 1, &plain, Lang::It, "IT"), Err(FetchError::BadAnswer(_))));
    }

    #[test]
    fn a_page_with_nothing_on_it_ends_the_list() {
        let steam = mock_steam(0, Requests::default());
        let client = DealsClient::with_base_urls(&steam, closed(), closed());
        let page = client.fetch_page(DealStore::Steam, 1, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert!(page.deals.is_empty());
        assert!(!page.has_more);
        assert_eq!(page.total, Some(0));
    }

    #[test]
    fn nothing_is_asked_past_the_last_page_or_of_a_store_read_whole() {
        let requests = Requests::default();
        let steam = mock_steam(10_000, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(&steam, &steam, &steam).with_cheapshark_base_url(&steam);
        let plain = DealQuery::default();
        let beyond = client.fetch_page(DealStore::Steam, MAX_PAGE + 1, &plain, Lang::It, "IT").unwrap();
        assert!(beyond.deals.is_empty() && !beyond.has_more);
        let deepest = client.fetch_page(DealStore::Steam, MAX_PAGE, &plain, Lang::It, "IT").unwrap();
        assert!(!deepest.has_more, "the deepest page is the last one asked");
        let others_two = client.fetch_page(DealStore::Others, 2, &plain, Lang::It, "IT").unwrap();
        assert!(others_two.deals.is_empty() && !others_two.has_more);
        let epic_beyond = client.fetch_page(DealStore::Epic, MAX_PAGE + 1, &plain, Lang::It, "IT").unwrap();
        assert!(epic_beyond.deals.is_empty() && !epic_beyond.has_more);
        let asked = requests.lock().unwrap().iter().filter(|p| p.starts_with("/search/results/")).count();
        assert_eq!(asked, 1, "only the deepest page");
        assert!(!requests.lock().unwrap().iter().any(|p| p.contains("freeGamesPromotions") || p.contains("/graphql") || p.contains("/api/1.0/")));
    }

    /// A game on sale in Epic's store search, as it answers (December 2026), trimmed.
    fn epic_sale_element(id: &str, original: u64, now: u64, end: &str, slug: &str) -> Value {
        json!({
            "title": format!("Game {id}"), "id": id, "namespace": "ns", "effectiveDate": "2026-12-21T16:00:00.000Z",
            "productSlug": null, "urlSlug": "c8cf914d087241f9",
            "keyImages": [ { "type": "OfferImageTall", "url": format!("https://cdn1.epicgames.com/{id}-tall.png") },
                           { "type": "OfferImageWide", "url": format!("https://cdn1.epicgames.com/{id}-wide.jpg") },
                           { "type": "heroCarouselVideo", "url": "com.epicgames.video.qs://x?cover=y" } ],
            "categories": [ { "path": "games/edition/base" }, { "path": "games" } ],
            "catalogNs": { "mappings": [ { "pageSlug": slug, "pageType": "productHome" } ] },
            "offerMappings": [ { "pageSlug": slug, "pageType": "productHome" } ],
            "price": { "totalPrice": { "discountPrice": now, "originalPrice": original, "currencyCode": "EUR", "currencyInfo": { "decimals": 2 } },
                       "lineOffers": [ { "appliedRules": [ { "id": "r1", "endDate": end } ] } ] }
        })
    }

    #[test]
    fn epics_search_for_its_sales_is_the_one_tried_on_the_store() {
        // Sent from a PC to store.epicgames.com/graphql on 21 December 2026: it answered
        assert_eq!(
            EPIC_SALE_QUERY,
            "query searchStoreQuery($country: String!, $locale: String, $count: Int, $start: Int, $onSale: Boolean, $category: String) { Catalog { searchStore(country: $country, locale: $locale, count: $count, start: $start, onSale: $onSale, category: $category) { elements { title id namespace effectiveDate productSlug urlSlug keyImages { type url } categories { path } catalogNs { mappings(pageType: \"productHome\") { pageSlug pageType } } offerMappings { pageSlug pageType } price(country: $country) { totalPrice { discountPrice originalPrice currencyCode currencyInfo { decimals } } lineOffers { appliedRules { id endDate } } } } paging { count total } } } }"
        );
    }

    #[test]
    fn parses_epics_games_on_sale() {
        let now = parse_iso8601_ms("2026-12-21T18:00:00.000Z").unwrap();
        let mut bundle = epic_sale_element("b1", 4999, 1999, "2027-01-01T00:00:00.000Z", "bundle");
        bundle["price"] = Value::Null;
        bundle["catalogNs"] = json!({ "mappings": [] });
        bundle["offerMappings"] = json!([ { "pageSlug": "mafia-trilogy-bundle", "pageType": "offer" } ]);
        let mut addon_page = epic_sale_element("o1", 999, 499, "2027-01-01T00:00:00.000Z", "x");
        addon_page["catalogNs"] = json!({ "mappings": [] });
        addon_page["offerMappings"] = json!([ { "pageSlug": "some-addon", "pageType": "offer" } ]);
        let mut far = epic_sale_element("f1", 1000, 500, "2099-12-15T03:00:00.000Z", "far-away");
        far["price"]["totalPrice"]["currencyCode"] = json!("eur");
        let mut whole_units = epic_sale_element("w1", 1500, 1000, "2027-01-01T00:00:00.000Z", "whole-units");
        whole_units["price"]["totalPrice"]["currencyInfo"]["decimals"] = json!(0);
        whole_units["price"]["totalPrice"]["currencyCode"] = json!("JPY");
        let root = json!({ "data": { "Catalog": { "searchStore": { "elements": [
            epic_sale_element("87085ffb434c46afa60463396b1a4794", 2899, 2029, "2027-01-07T16:00:00.000Z", "palworld-e691bb"),
            bundle,
            epic_sale_element("g1", 1529, 0, "2026-12-22T16:00:00.000Z", "demonic-mahjong-b2778d"),
            epic_sale_element("n1", 999, 999, "2027-01-01T00:00:00.000Z", "not-on-sale"),
            epic_sale_element("e1", 999, 499, "2026-12-20T00:00:00.000Z", "sale-over"),
            addon_page,
            epic_sale_element("../x", 999, 499, "2027-01-01T00:00:00.000Z", "bad-id"),
            epic_sale_element("s1", 999, 499, "2027-01-01T00:00:00.000Z", "bad/slug"),
            far,
            whole_units,
        ], "paging": { "count": 10, "total": 2333 } } } } });
        let deals = parse_epic_sale(&root, "it", "IT", now);
        let ids: Vec<&str> = deals.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["epic:87085ffb434c46afa60463396b1a4794", "epic:g1", "epic:f1", "epic:w1"]);

        let palworld = &deals[0];
        assert_eq!(palworld.store, DealStore::Epic);
        assert_eq!(palworld.title, "Game 87085ffb434c46afa60463396b1a4794");
        assert_eq!(palworld.url, "https://store.epicgames.com/it/p/palworld-e691bb");
        assert!(is_allowed_store_url(&palworld.url));
        assert_eq!(palworld.image_url.as_deref(), Some("https://cdn1.epicgames.com/87085ffb434c46afa60463396b1a4794-wide.jpg"));
        assert_eq!((palworld.original_price, palworld.final_price), (Some(28.99), 20.29));
        assert_eq!((palworld.currency.as_str(), palworld.discount_percent), ("EUR", 30));
        assert_eq!(palworld.ends_at, parse_iso8601_ms("2027-01-07T16:00:00.000Z"));
        assert!(!palworld.upcoming && palworld.starts_at.is_none());

        // Given away for a day: a sale like the others, at nothing
        assert_eq!((deals[1].final_price, deals[1].discount_percent), (0.0, 100));
        // An end decades away is no end; a currency not written as one is the country's
        assert_eq!((deals[2].ends_at, deals[2].currency.as_str()), (None, "EUR"));
        assert_eq!((deals[3].original_price, deals[3].final_price, deals[3].currency.as_str()), (Some(1500.0), 1000.0, "JPY"));
        assert!(parse_epic_sale(&json!({ "data": null, "errors": [ { "message": "x" } ] }), "it", "IT", now).is_empty());
    }

    /// An Epic with `count` games on sale (`sale1`, `sale2`...), giving `sale1` away this week
    /// and announcing a gift for the next; its search answers when `search_up`.
    fn mock_epic(count: usize, search_up: bool, requests: Requests) -> String {
        test_http::spawn(move |request| {
            let path = request.path.as_str();
            requests.lock().unwrap().push(format!("{} {path} {}", request.method, request.body));
            if path.starts_with("/freeGamesPromotions") {
                let offer = |start: &str, end: &str| {
                    json!([ { "promotionalOffers": [ { "startDate": start, "endDate": end,
                               "discountSetting": { "discountType": "PERCENTAGE", "discountPercentage": 0 } } ] } ])
                };
                let gift = |id: &str, slug: &str, now: bool| {
                    let window = offer("2026-01-01T00:00:00.000Z", "2999-01-01T00:00:00.000Z");
                    json!({ "title": format!("Gift {id}"), "id": id, "productSlug": slug,
                            "price": { "totalPrice": { "originalPrice": 999, "currencyCode": "EUR", "currencyInfo": { "decimals": 2 } } },
                            "promotions": if now { json!({ "promotionalOffers": window, "upcomingPromotionalOffers": [] }) }
                                          else { json!({ "promotionalOffers": [], "upcomingPromotionalOffers": window }) } })
                };
                let elements = json!([gift("sale1", "sale-1", true), gift("next", "next-gift", false)]);
                return (200, json!({ "data": { "Catalog": { "searchStore": { "elements": elements } } } }).to_string());
            }
            if path == "/graphql" && request.method == "POST" {
                if !search_up {
                    return (403, "<html>challenge</html>".into());
                }
                let asked: Value = serde_json::from_str(&request.body).unwrap_or_default();
                let start = asked.pointer("/variables/start").and_then(Value::as_u64).unwrap_or(0) as usize;
                let size = asked.pointer("/variables/count").and_then(Value::as_u64).unwrap_or(0) as usize;
                let elements: Vec<Value> = (start..count.min(start + size))
                    .map(|n| epic_sale_element(&format!("sale{}", n + 1), 2000, 1000, "2999-01-01T00:00:00.000Z", &format!("sale-{}", n + 1)))
                    .collect();
                let page = json!({ "elements": elements, "paging": { "count": size, "total": count } });
                return (200, json!({ "data": { "Catalog": { "searchStore": page } } }).to_string());
            }
            (404, "{}".into())
        })
    }

    #[test]
    fn epic_is_read_a_page_at_a_time_after_its_gifts() {
        let requests = Requests::default();
        let epic = mock_epic(85, true, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), &epic, closed());
        let plain = DealQuery::default();
        let first = client.fetch_page(DealStore::Epic, 1, &plain, Lang::It, "IT").unwrap();
        // The two gifts, then the 40 on sale but the one given away, listed once, as a gift
        assert_eq!(first.deals.len(), 41);
        assert_eq!(first.deals[0].id, "epic:sale1");
        assert_eq!(first.deals[0].discount_percent, 100);
        assert!(first.deals[1].upcoming);
        assert_eq!(first.deals.iter().filter(|d| d.id == "epic:sale1").count(), 1);
        assert_eq!(first.deals[2].id, "epic:sale2");
        assert!(first.has_more);
        assert_eq!(first.total, None);
        let second = client.fetch_page(DealStore::Epic, 2, &plain, Lang::It, "IT").unwrap();
        assert_eq!((second.deals.len(), second.has_more), (40, true));
        assert_eq!(second.deals[0].id, "epic:sale41");
        let third = client.fetch_page(DealStore::Epic, 3, &plain, Lang::It, "IT").unwrap();
        assert_eq!((third.deals.len(), third.has_more), (5, false));

        let asked = requests.lock().unwrap().clone();
        assert_eq!(asked.iter().filter(|r| r.contains("freeGamesPromotions")).count(), 1, "the gifts are on the first page only");
        let searches: Vec<Value> = asked
            .iter()
            .filter_map(|r| r.strip_prefix("POST /graphql "))
            .map(|body| serde_json::from_str(body).unwrap())
            .collect();
        assert_eq!(searches.len(), 3);
        for (n, search) in searches.iter().enumerate() {
            assert_eq!(search["query"], EPIC_SALE_QUERY);
            assert_eq!(
                search["variables"],
                json!({ "country": "IT", "locale": "it", "count": 40, "start": n * 40, "onSale": true, "category": "games/edition/base" })
            );
        }
    }

    #[test]
    fn epics_gifts_stay_when_its_search_does_not_answer() {
        let requests = Requests::default();
        let challenged = mock_epic(85, false, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), &challenged, closed());
        let plain = DealQuery::default();
        let first = client.fetch_page(DealStore::Epic, 1, &plain, Lang::It, "IT").unwrap();
        assert_eq!(first.deals.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["epic:sale1", "epic:next"]);
        assert!(!first.has_more, "nothing more to read");
        assert_eq!(client.fetch_page(DealStore::Epic, 2, &plain, Lang::It, "IT").unwrap_err(), FetchError::Status(403));
        assert_eq!(requests.lock().unwrap().iter().filter(|r| r.starts_with("POST /graphql")).count(), 2, "a refusal is not asked again");

        // The gifts not answering, the sales are listed all the same
        let search_only = test_http::spawn(|request| {
            if request.path == "/graphql" {
                let elements = json!([epic_sale_element("a1", 2000, 1000, "2999-01-01T00:00:00.000Z", "a-1")]);
                (200, json!({ "data": { "Catalog": { "searchStore": { "elements": elements, "paging": { "total": 1 } } } } }).to_string())
            } else {
                (500, "{}".into())
            }
        });
        let client = DealsClient::with_base_urls(closed(), &search_only, closed());
        let page = client.fetch_page(DealStore::Epic, 1, &plain, Lang::It, "IT").unwrap();
        assert_eq!((page.deals.len(), page.has_more), (1, false));
        // An answer that is not a list is an error; with neither, the page is one
        let odd = test_http::spawn(|request| {
            if request.path == "/graphql" { (200, r#"{"data": null, "errors": [{"message": "x"}]}"#.into()) } else { (500, "{}".into()) }
        });
        let client = DealsClient::with_base_urls(closed(), &odd, closed());
        assert!(matches!(client.fetch_page(DealStore::Epic, 2, &plain, Lang::It, "IT"), Err(FetchError::BadAnswer(_))));
        assert_eq!(client.fetch_page(DealStore::Epic, 1, &plain, Lang::It, "IT").unwrap_err(), FetchError::Status(500));
    }

    #[test]
    fn stores_not_searched_are_one_list_whatever_the_search() {
        let requests = Requests::default();
        let epic = mock_epic(3, true, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), &epic, closed());
        let cache = DealPageCache::default();
        let searched = DealQuery { text: "zzz".into(), ..Default::default() };
        let page = client.fetch_page_cached(&cache, DealStore::Epic, 1, &searched, Lang::It, "IT", false).unwrap();
        assert_eq!((page.deals.len(), page.total, page.has_more), (4, None, false));
        assert!(page.deals.iter().all(|d| !d.title.contains("zzz")), "the search is the page's to apply");
        // Kept under no search at all: any search finds it
        let again = client.fetch_page_cached(&cache, DealStore::Epic, 1, &DealQuery::default(), Lang::It, "IT", false).unwrap();
        assert_eq!(again, page);
        assert_eq!(requests.lock().unwrap().len(), 2, "one read of the gifts and one of the sales");
    }

    /// A product of the Microsoft Store's list of deals, as it answers (December 2026), trimmed.
    fn microsoft_product(id: &str, msrp: f64, price: f64) -> Value {
        let picture = |kind: &str, n: u32, w: u32, h: u32| {
            json!({ "imageType": kind, "url": format!("https://store-images.s-microsoft.com/image/apps.{n}.{id}"), "width": w, "height": h })
        };
        json!({
            "productId": id.to_ascii_lowercase(), "title": format!("Game {id}"),
            "categories": ["Azione e avventura", "A\u{a0}piattaforme"],
            "images": [picture("logo", 1, 300, 300), picture("tile", 2, 465, 225), picture("BoxArt", 3, 1080, 1080)],
            "previews": [picture("SuperHeroArt", 4, 3840, 2160)],
            // What a Game Pass member pays, beside the store's price
            "price": 0, "displayPrice": "Incluso", "isGame": true,
            "priceInfo": { "msrp": msrp, "price": price, "badgeText": "-75%", "displayPrice": format!("{price} €") },
        })
    }

    /// An answer of the Microsoft Store's product catalog for a product on sale until `end`,
    /// with the Game Pass offer beside it.
    fn microsoft_catalog_product(id: &str, msrp: f64, price: f64, end: &str) -> Value {
        let availability = |list: f64, msrp: f64, remediation: bool, end: &str| {
            json!({ "Actions": ["Details", "Fulfill", "Purchase"], "RemediationRequired": remediation,
                    "Conditions": { "StartDate": "2026-12-17T10:00:00.0000000Z", "EndDate": end },
                    "OrderManagementData": { "Price": { "ListPrice": list, "MSRP": msrp, "CurrencyCode": "EUR" } } })
        };
        json!({ "ProductId": id.to_ascii_uppercase(), "DisplaySkuAvailabilities": [ { "Availabilities": [
            availability(price, msrp, false, end),
            availability(0.0, 0.0, true, end),
            { "Actions": ["Details", "License"], "Conditions": { "EndDate": "9998-12-30T00:00:00.0000000Z" } },
        ] } ] })
    }

    #[test]
    fn parses_the_microsoft_stores_deals() {
        let mut app = microsoft_product("9CCCCCCCCCCC", 5.0, 1.0);
        app["isGame"] = json!(false);
        let mut odd = microsoft_product("9DDDDDDDDDDD", 5.0, 1.0);
        odd["productId"] = json!("../x");
        let mut nameless = microsoft_product("9EEEEEEEEEEE", 5.0, 1.0);
        nameless["title"] = json!(" ");
        let root = json!({ "productsList": [
            microsoft_product("9P2N57MC619K", 39.99, 9.99),
            // Not on sale, at no price, an app, a broken id, no title
            microsoft_product("9AAAAAAAAAAA", 10.0, 10.0),
            { "productId": "9bbbbbbbbbbb", "title": "No price" },
            app, odd, nameless,
        ] });
        let deals = parse_microsoft_deals(&root, Lang::It, "IT");
        assert_eq!(deals.len(), 1, "{deals:?}");
        let sea = &deals[0];
        assert_eq!(sea.id, "microsoft:9P2N57MC619K");
        assert_eq!(sea.store, DealStore::Microsoft);
        assert_eq!(sea.url, "https://apps.microsoft.com/detail/9p2n57mc619k?gl=IT&hl=it-IT");
        assert!(is_allowed_store_url(&sea.url));
        assert_eq!((sea.original_price, sea.final_price, sea.discount_percent), (Some(39.99), 9.99, 75));
        assert_eq!(sea.currency, "EUR", "the country's until the catalog says it");
        assert_eq!(sea.image_url.as_deref(), Some("https://store-images.s-microsoft.com/image/apps.4.9P2N57MC619K?w=460&h=259"));
        assert_eq!(sea.genres, vec!["Azione e avventura", "A piattaforme"]);
        assert_eq!(sea.ends_at, None);

        // Without hero art, the wide tile; without that, the box art, scaled
        let mut plain = microsoft_product("9FFFFFFFFFFF", 4.0, 2.0);
        plain["previews"] = json!([]);
        let tile = parse_microsoft_deals(&json!({ "productsList": [plain.clone()] }), Lang::En, "US");
        assert_eq!(tile[0].image_url.as_deref(), Some("https://store-images.s-microsoft.com/image/apps.2.9FFFFFFFFFFF"));
        assert_eq!(tile[0].currency, "USD");
        assert!(tile[0].url.ends_with("?gl=US&hl=en-US"));
        plain["images"] = json!([{ "imageType": "BoxArt", "url": "https://store-images.s-microsoft.com/image/box", "width": 1080, "height": 1080 }]);
        let boxed = parse_microsoft_deals(&json!({ "productsList": [plain.clone()] }), Lang::En, "US");
        assert_eq!(boxed[0].image_url.as_deref(), Some("https://store-images.s-microsoft.com/image/box?w=460&h=460"));
        // A picture from anywhere else is not used
        plain["images"] = json!([{ "imageType": "BoxArt", "url": "https://example.com/box", "width": 1, "height": 1 }]);
        assert_eq!(parse_microsoft_deals(&json!({ "productsList": [plain] }), Lang::En, "US")[0].image_url, None);
    }

    #[test]
    fn reads_the_end_of_a_microsoft_sale_off_its_catalog() {
        let root = json!({ "Products": [microsoft_catalog_product("9p2n57mc619k", 39.99, 9.99, "2027-01-07T09:59:59.0000000Z")] });
        let offers = parse_microsoft_offers(&root);
        let found = &offers["9P2N57MC619K"];
        assert_eq!(found.len(), 1, "the Game Pass offer and the one with no price are left out: {found:?}");
        assert_eq!((found[0].price, found[0].msrp, found[0].currency.as_str()), (9.99, 39.99, "EUR"));
        assert_eq!(found[0].ends_at, parse_iso8601_ms("2027-01-07T09:59:59Z"));
        // An offer that does not end has no end date
        let lasting = json!({ "Products": [microsoft_catalog_product("9x", 5.0, 5.0, "9998-12-30T00:00:00.0000000Z")] });
        assert_eq!(parse_microsoft_offers(&lasting)["9X"][0].ends_at, None);
        assert!(parse_microsoft_offers(&json!({ "nothing": true })).is_empty());
    }

    /// The Microsoft Store: `count` deals in its list, 3 of them per product request; its catalog
    /// answers only while `catalog_up`. The list never says it goes on, as the real one.
    fn mock_microsoft(count: usize, catalog_up: bool, requests: Requests) -> String {
        test_http::spawn(move |request| {
            requests.lock().unwrap().push(request.path.clone());
            let path = request.path.as_str();
            let id = |n: usize| format!("9N{n:010}");
            if path.starts_with("/api/Reco/GetComputedProductsList") {
                let number = |name: &str| query_value(path, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                let (page, size) = (number("pgNo"), number("noItems"));
                let mut products: Vec<Value> = ((page - 1) * size..(page * size).min(count)).map(|n| microsoft_product(&id(n), 20.0, 5.0)).collect();
                if page == 1 && !products.is_empty() {
                    products.push(microsoft_product(&id(0), 20.0, 5.0));
                }
                (200, json!({ "productsList": products, "totalCount": 500, "hasMorePages": false, "nextPageNumber": -1 }).to_string())
            } else if path.starts_with("/v7.0/products?bigIds=") && catalog_up {
                let ids = query_value(path, "bigIds").unwrap_or_default();
                let products: Vec<Value> = ids.split(',').map(|id| microsoft_catalog_product(id, 20.0, 5.0, "2027-01-02T23:59:59.0000000Z")).collect();
                (200, json!({ "Products": products }).to_string())
            } else {
                (503, "{}".to_string())
            }
        })
    }

    #[test]
    fn the_microsoft_store_is_read_a_page_at_a_time() {
        let requests = Requests::default();
        let microsoft = mock_microsoft(90, true, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), closed(), closed()).with_microsoft_base_url(&microsoft);
        let first = client.fetch_page(DealStore::Microsoft, 1, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert_eq!(first.deals.len(), 40, "a product listed twice is one deal");
        assert_eq!((first.has_more, first.total), (true, None), "the list goes on past what it says");
        assert!(first.deals.iter().all(|deal| deal.ends_at == parse_iso8601_ms("2027-01-02T23:59:59Z") && deal.currency == "EUR"));
        let last = client.fetch_page(DealStore::Microsoft, 3, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert_eq!(last.deals.len(), 10);
        assert!(last.has_more, "only an empty page ends the list");
        let past = client.fetch_page(DealStore::Microsoft, 4, &DealQuery::default(), Lang::It, "IT").unwrap();
        assert_eq!((past.deals.len(), past.has_more), (0, false));

        let paths = requests.lock().unwrap().clone();
        for wanted in ["gl=IT", "hl=it-IT", "listName=Deal", "pgNo=1", "noItems=40", "filteredCategories=AllProducts", "mediaType=games"] {
            assert!(paths[0].contains(wanted), "{wanted} in {}", paths[0]);
        }
        // Forty products, in two requests to the catalog
        assert!(paths[1].starts_with("/v7.0/products?bigIds=9N0000000000,") && paths[1].contains("&market=IT&languages=it-IT"), "{}", paths[1]);
        assert_eq!(paths.iter().filter(|path| path.starts_with("/v7.0/products")).count(), 2 + 1);
    }

    #[test]
    fn the_microsoft_store_is_listed_without_its_catalog_and_not_searched() {
        let requests = Requests::default();
        let microsoft = mock_microsoft(5, false, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(closed(), closed(), closed()).with_microsoft_base_url(&microsoft);
        let cache = DealPageCache::default();
        let searched = DealQuery { text: "zzz".into(), sort: DealSort::Price, max_price: Some(1) };
        let page = client.fetch_page_cached(&cache, DealStore::Microsoft, 1, &searched, Lang::It, "IT", false).unwrap();
        assert_eq!(page.deals.len(), 5, "the search and the price are the page's to apply");
        assert!(page.deals.iter().all(|deal| deal.ends_at.is_none() && deal.currency == "EUR"));
        assert!(!requests.lock().unwrap()[0].contains("zzz"));
        // Kept under no search at all: any search finds it
        let again = client.fetch_page_cached(&cache, DealStore::Microsoft, 1, &DealQuery::default(), Lang::It, "IT", false).unwrap();
        assert_eq!(again, page);
        // The list does not say its currency: where Kanso does not know the country's, there is
        // nothing to show, and nothing to keep either
        for _ in 0..2 {
            let unknown = client.fetch_page_cached(&cache, DealStore::Microsoft, 1, &DealQuery::default(), Lang::Es, "MX", false);
            assert!(matches!(unknown, Err(FetchError::Status(503))), "{unknown:?}");
        }
        // Past the end there is no price to say the currency of
        let past = client.fetch_page(DealStore::Microsoft, 2, &DealQuery::default(), Lang::Es, "MX").unwrap();
        assert_eq!((past.deals.len(), past.has_more), (0, false));
        // A list that is not one is an error, not an empty page
        let broken = test_http::spawn(|_| (200, json!({ "title": "Deal" }).to_string()));
        let client = DealsClient::with_base_urls(closed(), closed(), closed()).with_microsoft_base_url(&broken);
        assert!(matches!(client.fetch_page(DealStore::Microsoft, 1, &DealQuery::default(), Lang::It, "IT"), Err(FetchError::BadAnswer(_))));
    }

    #[test]
    fn a_microsoft_page_is_in_the_one_currency_its_catalog_says() {
        // The catalog knows one game of the page, in pesos; of another it has only another price
        let microsoft = test_http::spawn(|request| {
            if request.path.starts_with("/api/Reco/GetComputedProductsList") {
                let products: Vec<Value> = ["9A", "9B", "9C"].iter().map(|id| microsoft_product(id, 1399.0, 979.3)).collect();
                return (200, json!({ "productsList": products }).to_string());
            }
            let known = microsoft_catalog_product("9B", 1399.0, 979.3, "2027-01-02T23:59:59.0000000Z");
            let other = microsoft_catalog_product("9C", 70.0, 60.0, "2027-01-02T23:59:59.0000000Z");
            let answer = json!({ "Products": [known, other] }).to_string();
            (200, answer.replace("\"EUR\"", if request.path.contains("market=MX") { "\"MXN\"" } else { "\"PLN\"" }))
        });
        let client = DealsClient::with_base_urls(closed(), closed(), closed()).with_microsoft_base_url(&microsoft);
        for (country, currency) in [("MX", "MXN"), ("IT", "PLN")] {
            let page = client.fetch_page(DealStore::Microsoft, 1, &DealQuery::default(), Lang::Es, country).unwrap();
            let read: Vec<_> = page.deals.iter().map(|deal| (deal.id.as_str(), deal.currency.as_str(), deal.ends_at.is_some())).collect();
            assert_eq!(
                read,
                vec![("microsoft:9A", currency, false), ("microsoft:9B", currency, true), ("microsoft:9C", currency, false)],
                "what the catalog says comes before what Kanso knows of the country"
            );
        }

        // It answers, and has none of the page's prices: the currency stays unknown
        let silent = test_http::spawn(|request| {
            if request.path.starts_with("/api/Reco/GetComputedProductsList") {
                return (200, json!({ "productsList": [microsoft_product("9A", 1399.0, 979.3)] }).to_string());
            }
            (200, json!({ "Products": [] }).to_string())
        });
        let client = DealsClient::with_base_urls(closed(), closed(), closed()).with_microsoft_base_url(&silent);
        let read = |country| client.fetch_page(DealStore::Microsoft, 1, &DealQuery::default(), Lang::En, country);
        assert!(matches!(read("MX"), Err(FetchError::BadAnswer(_))));
        assert_eq!(read("US").unwrap().deals[0].currency, "USD");
    }

    #[test]
    fn the_other_shops_get_their_genres_from_steam_unless_steam_is_left_out() {
        let cheapshark = test_http::spawn(|request| {
            if request.path.starts_with("/api/1.0/stores") {
                (200, json!([ { "storeID": "3", "storeName": "GreenManGaming", "isActive": 1 } ]).to_string())
            } else {
                (200, json!([ { "title": "Ashes", "dealID": "abc", "storeID": "3", "gameID": "9", "salePrice": "5.00",
                               "normalPrice": "10.00", "steamAppID": "42" } ]).to_string())
            }
        });
        let requests = Requests::default();
        let steam = mock_steam(0, Arc::clone(&requests));
        let plain = DealQuery::default();
        let with_steam = DealsClient::with_base_urls(&steam, closed(), closed()).with_cheapshark_base_url(&cheapshark);
        let page = with_steam.fetch_page(DealStore::Others, 1, &plain, Lang::En, "IT").unwrap();
        assert_eq!(page.deals[0].genres, vec!["RPG", "Action"]);
        assert_eq!(page.deals[0].currency, "USD");
        assert_eq!(requests.lock().unwrap().len(), 1, "one request to Steam's store service");

        requests.lock().unwrap().clear();
        let without = DealsClient::with_base_urls(&steam, closed(), closed())
            .with_cheapshark_base_url(&cheapshark)
            .asking_steam(false);
        let page = without.fetch_page(DealStore::Others, 1, &plain, Lang::En, "IT").unwrap();
        assert!(page.deals[0].genres.is_empty());
        assert!(requests.lock().unwrap().is_empty(), "Steam is not asked");
    }

    #[test]
    fn liked_steam_games_are_looked_up_by_appid() {
        let requests = Requests::default();
        let steam = mock_steam(0, Arc::clone(&requests));
        let client = DealsClient::with_base_urls(&steam, closed(), closed());
        let deals = client.fetch_steam_deals(&[30, 999, 30, 0, 12], Lang::It, "IT").unwrap();
        let ids: Vec<&str> = deals.iter().map(|deal| deal.id.as_str()).collect();
        assert_eq!(ids, vec!["steam:30", "steam:12"], "the ones still discounted, in the order asked");
        assert!(client.fetch_steam_deals(&[], Lang::It, "IT").unwrap().is_empty());
        assert_eq!(requests.lock().unwrap().iter().filter(|p| p.contains("GetItems")).count(), 1);
    }

    #[test]
    fn queries_are_sent_tidy() {
        let query = DealQuery {
            text: format!("  half\tlife \u{0}  {}", "x".repeat(200)),
            sort: DealSort::Title,
            max_price: Some(0),
        };
        let tidy = query.normalized();
        assert!(tidy.text.starts_with("half life x"));
        assert_eq!(tidy.text.chars().count(), QUERY_TEXT_MAX_CHARS);
        assert_eq!(tidy.max_price, None, "no limit");
        assert_eq!(DealQuery { max_price: Some(1_000_000), ..Default::default() }.normalized().max_price, Some(MAX_PRICE_LIMIT));
        // What the interface sends
        let sent: DealQuery = serde_json::from_value(json!({ "text": "rpg", "sort": "price", "maxPrice": 20 })).unwrap();
        assert_eq!(sent, DealQuery { text: "rpg".into(), sort: DealSort::Price, max_price: Some(20) });
        assert_eq!(serde_json::from_value::<DealQuery>(json!({})).unwrap(), DealQuery::default());
    }
}
