//! The pages of deals already read, kept for a while: the Home page, the Store page and a
//! page scrolled back to are not asked of the stores again.

use super::{DealQuery, DealStore, DealsPage};
use crate::i18n::Lang;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// What a page of deals depends on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PageKey {
    pub store: DealStore,
    /// From 1.
    pub page: u32,
    pub query: DealQuery,
    pub lang: Lang,
    /// ISO 3166 code, as [`super::normalize_country`] gives it.
    pub country: String,
}

/// Pages of deals by what they depend on, each for `ttl`, at most `capacity` of them.
#[derive(Debug)]
pub struct DealPageCache {
    ttl_ms: u64,
    capacity: usize,
    pages: Mutex<HashMap<PageKey, DealsPage>>,
}

impl Default for DealPageCache {
    /// Half an hour, and two hundred pages (some ten thousand deals).
    fn default() -> Self {
        Self::new(Duration::from_secs(30 * 60), 200)
    }
}

impl DealPageCache {
    pub fn new(ttl: Duration, capacity: usize) -> Self {
        Self {
            ttl_ms: u64::try_from(ttl.as_millis()).unwrap_or(u64::MAX),
            capacity: capacity.max(1),
            pages: Mutex::new(HashMap::new()),
        }
    }

    /// The page, if it was read less than `ttl` before `now_ms`.
    pub fn get(&self, key: &PageKey, now_ms: u64) -> Option<DealsPage> {
        let pages = self.pages.lock().unwrap_or_else(|p| p.into_inner());
        pages
            .get(key)
            .filter(|page| now_ms.saturating_sub(page.fetched_at) < self.ttl_ms)
            .cloned()
    }

    /// Keeps a page; past the capacity, the pages that are too old go, then the oldest.
    pub fn put(&self, key: PageKey, page: DealsPage, now_ms: u64) {
        let mut pages = self.pages.lock().unwrap_or_else(|p| p.into_inner());
        pages.insert(key, page);
        if pages.len() > self.capacity {
            pages.retain(|_, page| now_ms.saturating_sub(page.fetched_at) < self.ttl_ms);
        }
        while pages.len() > self.capacity {
            let Some(oldest) = pages.iter().min_by_key(|(_, page)| page.fetched_at).map(|(key, _)| key.clone()) else {
                break;
            };
            pages.remove(&oldest);
        }
    }

    /// Forgets every page of a store: asked again, its pages are read afresh, the later ones
    /// too, so that they follow the first.
    pub fn forget_store(&self, store: DealStore) {
        self.pages
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|key, _| key.store != store);
    }

    pub fn len(&self) -> usize {
        self.pages.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(store: DealStore, page: u32) -> PageKey {
        PageKey { store, page, query: DealQuery::default(), lang: Lang::It, country: "IT".into() }
    }

    fn page(store: DealStore, number: u32, fetched_at: u64) -> DealsPage {
        DealsPage { store, page: number, deals: Vec::new(), has_more: true, total: Some(10), fetched_at }
    }

    #[test]
    fn a_page_is_kept_for_a_while() {
        let cache = DealPageCache::new(Duration::from_millis(1000), 10);
        cache.put(key(DealStore::Steam, 1), page(DealStore::Steam, 1, 5_000), 5_000);
        assert!(cache.get(&key(DealStore::Steam, 1), 5_999).is_some());
        assert!(cache.get(&key(DealStore::Steam, 1), 6_000).is_none(), "too old");
        assert!(cache.get(&key(DealStore::Steam, 2), 5_100).is_none(), "another page");
        let mut other_language = key(DealStore::Steam, 1);
        other_language.lang = Lang::En;
        assert!(cache.get(&other_language, 5_100).is_none());
        let mut searched = key(DealStore::Steam, 1);
        searched.query.text = "witcher".into();
        assert!(cache.get(&searched, 5_100).is_none(), "another search");
    }

    #[test]
    fn the_oldest_pages_go_first() {
        let cache = DealPageCache::new(Duration::from_secs(60), 2);
        cache.put(key(DealStore::Gog, 1), page(DealStore::Gog, 1, 1_000), 1_000);
        cache.put(key(DealStore::Gog, 2), page(DealStore::Gog, 2, 2_000), 2_000);
        cache.put(key(DealStore::Gog, 3), page(DealStore::Gog, 3, 3_000), 3_000);
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&key(DealStore::Gog, 1), 3_000).is_none());
        assert!(cache.get(&key(DealStore::Gog, 3), 3_000).is_some());
    }

    #[test]
    fn a_store_can_be_forgotten_alone() {
        let cache = DealPageCache::default();
        cache.put(key(DealStore::Steam, 1), page(DealStore::Steam, 1, 1), 1);
        cache.put(key(DealStore::Steam, 2), page(DealStore::Steam, 2, 1), 1);
        cache.put(key(DealStore::Gog, 1), page(DealStore::Gog, 1, 1), 1);
        cache.forget_store(DealStore::Steam);
        assert_eq!(cache.len(), 1);
        assert!(cache.get(&key(DealStore::Gog, 1), 2).is_some());
    }
}
