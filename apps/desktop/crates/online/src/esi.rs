use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use ureq::http::{Response, StatusCode};

const BASE_URL: &str = "https://esi.evetech.net";
const COMPATIBILITY_DATE: &str = "2026-08-18";
const RETRIES: u32 = 2;

/// ESI's price of each type on the market, in ISK.
pub type MarketPrices = Arc<HashMap<i32, f64>>;

/// An ESI client.
pub struct Esi {
    agent: ureq::Agent,
    base_url: String,
    paused_until: Mutex<Instant>,
    /// With when they expire.
    prices: Mutex<Option<(SystemTime, MarketPrices)>>,
}

impl Default for Esi {
    fn default() -> Self {
        Self::at(BASE_URL.into())
    }
}

impl Esi {
    fn at(base_url: String) -> Self {
        Self { agent: crate::agent(), base_url, paused_until: Mutex::new(Instant::now()), prices: Mutex::default() }
    }

    /// A killmail as JSON, which a fit imports from, by the `<id>/<hash>` of a `killmail:` link.
    pub fn killmail(&self, id_and_hash: &str) -> Result<String> {
        let (id, hash) = parse_killmail(id_and_hash).context("A killmail link is killmail:<id>/<hash>")?;
        Ok(self.get(&format!("/killmails/{id}/{hash}"))?.body_mut().read_to_string()?)
    }

    /// The average price of every type on the market, else its adjusted price. Kept until ESI says they expire.
    pub fn market_prices(&self) -> Result<MarketPrices> {
        // Held during the request, so they are asked for once.
        let mut cached = self.prices.lock().unwrap();
        if let Some((expires, prices)) = cached.as_ref()
            && SystemTime::now() < *expires
        {
            return Ok(prices.clone());
        }
        let mut response = self.get("/markets/prices")?;
        let expires = response.headers().get("Expires").and_then(|value| value.to_str().ok());
        let expires = expires.and_then(|date| httpdate::parse_http_date(date).ok()).unwrap_or_else(SystemTime::now);
        let prices = Arc::new(parse_market_prices(&response.body_mut().read_to_string()?)?);
        *cached = Some((expires, prices.clone()));
        Ok(prices)
    }

    fn get(&self, path: &str) -> Result<Response<ureq::Body>> {
        for attempt in 0.. {
            // Read again after sleeping, as the wait can have grown.
            loop {
                let paused = self.paused_until.lock().unwrap().saturating_duration_since(Instant::now());
                if paused.is_zero() {
                    break;
                }
                thread::sleep(paused);
            }

            let mut response = self
                .agent
                .get(format!("{}{path}", self.base_url))
                .header("X-User-Agent", crate::USER_AGENT)
                .header("X-Compatibility-Date", COMPATIBILITY_DATE)
                .call()?;
            let status = response.status();
            if status.is_success() {
                return Ok(response);
            }

            if let Some(wait) = wait_for(&response) {
                let mut paused_until = self.paused_until.lock().unwrap();
                *paused_until = (*paused_until).max(Instant::now() + wait);
                if attempt < RETRIES {
                    continue;
                }
            }
            let body = response.body_mut().read_to_string().ok();
            let body: Option<Value> = body.and_then(|body| serde_json::from_str(&body).ok());
            let reason = body.as_ref().and_then(|body| body["error"].as_str()).unwrap_or("request failed");
            bail!("ESI {path}: {reason} (HTTP {})", status.as_u16());
        }
        unreachable!("the last attempt returns")
    }
}

/// How long ESI wants every request to wait, after a 420 (too many errors) or 429 (too many requests).
fn wait_for(response: &Response<ureq::Body>) -> Option<Duration> {
    let header = match response.status() {
        StatusCode::TOO_MANY_REQUESTS => "Retry-After",
        status if status.as_u16() == 420 => "X-Esi-Error-Limit-Reset",
        _ => return None,
    };
    let seconds = response.headers().get(header).and_then(|value| value.to_str().ok()?.parse().ok());
    Some(Duration::from_secs(seconds.filter(|&seconds| seconds > 0).unwrap_or(60)))
}

fn parse_killmail(id_and_hash: &str) -> Option<(u64, &str)> {
    let (id, hash) = id_and_hash.split_once('/')?;
    let digits = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    let hex = !hash.is_empty() && hash.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    (digits && hex).then(|| id.parse().ok()).flatten().map(|id| (id, hash))
}

fn parse_market_prices(json: &str) -> Result<HashMap<i32, f64>> {
    #[derive(Deserialize)]
    struct MarketPrice {
        type_id: i32,
        average_price: Option<f64>,
        adjusted_price: Option<f64>,
    }
    let listed: Vec<MarketPrice> = serde_json::from_str(json)?;
    let priced = listed.into_iter().filter_map(|market| {
        let known = |price: &f64| *price != 0.0;
        let price = market.average_price.filter(known).or(market.adjusted_price.filter(known))?;
        Some((market.type_id, price))
    });
    Ok(priced.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{Reply, Server};

    #[test]
    fn reads_the_id_and_hash_of_a_killmail() {
        assert_eq!(parse_killmail("123/abc"), Some((123, "abc")));
        for wrong in ["123", "123/", "/abc", "+1/abc", "123/ABC", "123/abc/", "123/../x"] {
            assert_eq!(parse_killmail(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn prefers_the_average_price() {
        let prices = parse_market_prices(
            r#"[{"type_id": 1, "average_price": 5, "adjusted_price": 6},
                {"type_id": 2, "average_price": 0, "adjusted_price": 6},
                {"type_id": 3, "adjusted_price": 7},
                {"type_id": 4}]"#,
        )
        .unwrap();
        assert_eq!(prices, HashMap::from([(1, 5.0), (2, 6.0), (3, 7.0)]));
    }

    #[test]
    fn asks_for_a_killmail_with_a_compatibility_date_and_user_agent() {
        let server = Server::new([Reply::ok(r#"{"killmail_id": 123}"#)]);
        let esi = Esi::at(server.url());
        assert_eq!(esi.killmail("123/abc").unwrap(), r#"{"killmail_id": 123}"#);
        let head = &server.requests()[0].head;
        assert!(head.starts_with("get /killmails/123/abc "));
        assert!(head.contains("x-compatibility-date: 2026-08-18"));
        assert!(head.contains("x-user-agent: desktop-client/"));
    }

    #[test]
    fn carries_the_reason_and_status_of_an_error() {
        let reply = Reply { body: r#"{"error": "Invalid killmail_id"}"#, ..Reply::status(422) };
        let server = Server::new([reply]);
        let error = Esi::at(server.url()).killmail("123/abc").unwrap_err();
        assert_eq!(error.to_string(), "ESI /killmails/123/abc: Invalid killmail_id (HTTP 422)");
    }

    #[test]
    fn waits_as_long_as_asked_and_gives_up() {
        let limited = Reply { headers: "Retry-After: 1\r\n", ..Reply::status(429) };
        let server = Server::new([limited, limited, limited]);
        let error = Esi::at(server.url()).killmail("123/abc").unwrap_err();
        assert!(error.to_string().ends_with("(HTTP 429)"));
        let requests = server.requests();
        assert_eq!(requests.len(), 3);
        assert!(requests[2].at - requests[0].at >= Duration::from_secs(2));
    }

    #[test]
    fn keeps_market_prices_until_they_expire() {
        let json = r#"[{"type_id": 1, "average_price": 5}]"#;
        let fresh = Reply { headers: "Expires: Fri, 01 Jan 2100 00:00:00 GMT\r\n", ..Reply::ok(json) };
        let server = Server::new([Reply::status(500), Reply::ok(json), fresh]);
        let esi = Esi::at(server.url());
        assert!(esi.market_prices().is_err());
        for _ in 0..3 {
            assert_eq!(esi.market_prices().unwrap()[&1], 5.0);
        }
        assert_eq!(server.requests().len(), 3);
    }
}
