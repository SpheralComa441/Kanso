//! How the stores are asked for their deals: requests to one site spaced out, a few more tries
//! when a store is busy or the network hiccups, and an answer that says what went wrong.

use serde_json::Value;
use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Why a store could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The store answered with this HTTP status, also after the tries it is worth.
    Status(u16),
    /// The store could not be reached, or the answer was cut short or was not JSON.
    Network(String),
    /// The store answered, but not with what its list looks like.
    BadAnswer(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::Status(code) => write!(f, "HTTP {code}"),
            FetchError::Network(reason) | FetchError::BadAnswer(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for FetchError {}

/// Keeps a pause between two requests to the same site. The turns are handed out in order,
/// also to requests made at the same time from different threads (the Store page asks Steam
/// and GOG at once, and the Home page may ask too).
#[derive(Debug)]
pub(crate) struct Pacer {
    default_gap: Duration,
    gaps: Vec<(&'static str, Duration)>,
    /// When each site may be asked next.
    next_turn: Mutex<HashMap<String, Instant>>,
}

impl Pacer {
    pub(crate) fn new(default_gap: Duration, gaps: Vec<(&'static str, Duration)>) -> Self {
        Self {
            default_gap,
            gaps,
            next_turn: Mutex::new(HashMap::new()),
        }
    }

    /// No pause at all: for tests against a local server.
    pub(crate) fn unpaced() -> Self {
        Self::new(Duration::ZERO, Vec::new())
    }

    /// The pauses Kanso keeps with the stores: a request every half second to a site, and a
    /// little more for the Steam store's search and for CheapShark, which ask for it.
    pub(crate) fn for_stores() -> Self {
        Self::new(
            Duration::from_millis(500),
            vec![
                ("store.steampowered.com", Duration::from_millis(750)),
                ("www.cheapshark.com", Duration::from_millis(1000)),
            ],
        )
    }

    fn gap_for(&self, host: &str) -> Duration {
        self.gaps
            .iter()
            .find(|(name, _)| *name == host)
            .map_or(self.default_gap, |(_, gap)| *gap)
    }

    /// Waits for this request's turn at its site.
    pub(crate) fn wait_turn(&self, url: &str) {
        let host = host_of(url);
        let gap = self.gap_for(host);
        if gap.is_zero() {
            return;
        }
        let wait = {
            let mut turns = self.next_turn.lock().unwrap_or_else(|p| p.into_inner());
            let now = Instant::now();
            let turn = turns.get(host).copied().filter(|turn| *turn > now).unwrap_or(now);
            turns.insert(host.to_string(), turn + gap);
            turn.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

/// The site of an address, with its port when it has one.
fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// How many times a request is tried, and how long to wait in between.
#[derive(Debug, Clone)]
pub(crate) struct Retries {
    /// The pause before each further try: one try more than there are pauses.
    pub(crate) backoff: Vec<Duration>,
    /// The longest wait a store's own `Retry-After` is followed for.
    pub(crate) max_retry_after: Duration,
}

impl Retries {
    /// Three tries at most, one second and then three apart (or what the store asks, up to ten).
    pub(crate) fn for_stores() -> Self {
        Self {
            backoff: vec![Duration::from_secs(1), Duration::from_secs(3)],
            max_retry_after: Duration::from_secs(10),
        }
    }
}

/// `GET`s a JSON document, at the site's turn, trying again when the network fails, the
/// answer is cut short or broken, or the store says it is busy (429) or in trouble (5xx).
/// Any other refusal (404, 403...) is final: asking again would get the same.
pub(crate) fn get_json(agent: &ureq::Agent, pacer: &Pacer, retries: &Retries, url: &str) -> Result<Value, FetchError> {
    ask_json(agent, pacer, retries, url, None)
}

/// [`get_json`] for a store that is asked with a JSON document (`POST`), such as a GraphQL
/// query: only questions that change nothing at the store, so asking again is harmless.
pub(crate) fn post_json(
    agent: &ureq::Agent,
    pacer: &Pacer,
    retries: &Retries,
    url: &str,
    body: &Value,
) -> Result<Value, FetchError> {
    ask_json(agent, pacer, retries, url, Some(body))
}

/// Asks `url` for a JSON document: with `body`, posting it; without, a plain `GET`.
fn ask_json(
    agent: &ureq::Agent,
    pacer: &Pacer,
    retries: &Retries,
    url: &str,
    body: Option<&Value>,
) -> Result<Value, FetchError> {
    let mut tries = 0;
    loop {
        pacer.wait_turn(url);
        let request = agent.request(if body.is_some() { "POST" } else { "GET" }, url).set("Accept", "application/json");
        let answer = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        let (error, asked_wait) = match answer {
            Ok(response) => match response.into_json::<Value>() {
                Ok(value) => return Ok(value),
                Err(e) => (FetchError::Network(e.to_string()), None),
            },
            Err(ureq::Error::Status(code, response)) if code == 429 || code >= 500 => {
                (FetchError::Status(code), retry_after(&response))
            }
            Err(ureq::Error::Status(code, _)) => return Err(FetchError::Status(code)),
            Err(ureq::Error::Transport(e)) => (FetchError::Network(e.to_string()), None),
        };
        let Some(pause) = retries.backoff.get(tries) else {
            return Err(error);
        };
        tries += 1;
        let wait = asked_wait.map_or(*pause, |asked| asked.min(retries.max_retry_after).max(*pause));
        std::thread::sleep(wait);
    }
}

/// The wait a store asks for, when it says it in seconds.
fn retry_after(response: &ureq::Response) -> Option<Duration> {
    response
        .header("Retry-After")?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn quick(tries: usize) -> Retries {
        Retries {
            backoff: vec![Duration::from_millis(5); tries.saturating_sub(1)],
            max_retry_after: Duration::from_millis(200),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build()
    }

    #[test]
    fn the_site_of_an_address() {
        assert_eq!(host_of("https://store.steampowered.com/search/results/?a=1"), "store.steampowered.com");
        assert_eq!(host_of("http://127.0.0.1:4000/v1/catalog"), "127.0.0.1:4000");
        assert_eq!(host_of("https://www.cheapshark.com?x"), "www.cheapshark.com");
    }

    #[test]
    fn requests_to_one_site_are_spaced_out_and_other_sites_do_not_wait() {
        let pacer = Pacer::new(Duration::from_millis(60), Vec::new());
        let started = Instant::now();
        for _ in 0..3 {
            pacer.wait_turn("https://a.example/x");
        }
        assert!(started.elapsed() >= Duration::from_millis(120), "three turns at one site, two pauses");
        let other = Instant::now();
        pacer.wait_turn("https://b.example/x");
        assert!(other.elapsed() < Duration::from_millis(40), "another site has its own turns");
    }

    #[test]
    fn turns_are_kept_across_threads() {
        let pacer = Arc::new(Pacer::new(Duration::from_millis(50), Vec::new()));
        let started = Instant::now();
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let pacer = Arc::clone(&pacer);
                std::thread::spawn(move || pacer.wait_turn("https://a.example/"))
            })
            .collect();
        threads.into_iter().for_each(|thread| thread.join().unwrap());
        assert!(started.elapsed() >= Duration::from_millis(150), "four requests at once still go one at a time");
    }

    #[test]
    fn a_busy_or_failing_store_is_asked_again() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let base = test_http::spawn(move |_| match seen.fetch_add(1, Ordering::SeqCst) {
            0 => (500, "{}".into()),
            1 => (503, "{}".into()),
            _ => (200, r#"{"ok":true}"#.into()),
        });
        let answer = get_json(&agent(), &Pacer::unpaced(), &quick(3), &format!("{base}/x")).unwrap();
        assert_eq!(answer["ok"], true);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn the_tries_have_an_end() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let base = test_http::spawn(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            (502, "{}".into())
        });
        let error = get_json(&agent(), &Pacer::unpaced(), &quick(3), &format!("{base}/x")).unwrap_err();
        assert_eq!(error, FetchError::Status(502));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_refusal_is_not_asked_again() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let base = test_http::spawn(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            (404, "{}".into())
        });
        let error = get_json(&agent(), &Pacer::unpaced(), &quick(3), &format!("{base}/x")).unwrap_err();
        assert_eq!(error, FetchError::Status(404));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_broken_answer_is_asked_again_then_reported() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let base = test_http::spawn(move |_| match seen.fetch_add(1, Ordering::SeqCst) {
            0 => (200, "<html>busy</html>".into()),
            _ => (200, r#"{"products":[]}"#.into()),
        });
        assert!(get_json(&agent(), &Pacer::unpaced(), &quick(2), &format!("{base}/x")).is_ok());

        let broken = test_http::spawn(|_| (200, r#"{"products": ["#.into()));
        let error = get_json(&agent(), &Pacer::unpaced(), &quick(2), &format!("{broken}/x")).unwrap_err();
        assert!(matches!(error, FetchError::Network(_)), "{error:?}");
    }

    #[test]
    fn the_wait_a_store_asks_for_is_followed_up_to_a_limit() {
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        let base = test_http::spawn_with_headers(move |_| match seen.fetch_add(1, Ordering::SeqCst) {
            0 => (429, vec![("Retry-After".into(), "30".into())], "{}".into()),
            _ => (200, Vec::new(), "[]".into()),
        });
        let started = Instant::now();
        assert!(get_json(&agent(), &Pacer::unpaced(), &quick(2), &format!("{base}/x")).is_ok());
        let waited = started.elapsed();
        assert!(waited >= Duration::from_millis(200), "the store's wait, cut to the limit: {waited:?}");
        assert!(waited < Duration::from_secs(5), "not the thirty seconds asked: {waited:?}");
    }

    #[test]
    fn a_store_that_cannot_be_reached_fails_after_its_tries() {
        let error = get_json(&agent(), &Pacer::unpaced(), &quick(2), "http://127.0.0.1:9/x").unwrap_err();
        assert!(matches!(error, FetchError::Network(_)));
    }
}
