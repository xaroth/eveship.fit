use std::collections::HashMap;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::Value;

const BASE_URL: &str = "https://zkillboard.com/api";
const SPACING: Duration = Duration::from_secs(1);

/// A zKillboard client, which asks for one price at a time.
pub struct ZKillboard {
    agent: ureq::Agent,
    base_url: String,
    spacing: Duration,
    prices: Mutex<HashMap<i32, Option<f64>>>,
    /// Held during a request; when the next one may start.
    next: Mutex<Instant>,
}

impl Default for ZKillboard {
    fn default() -> Self {
        Self::at(BASE_URL.into(), SPACING)
    }
}

impl ZKillboard {
    fn at(base_url: String, spacing: Duration) -> Self {
        Self { agent: crate::agent(), base_url, spacing, prices: Mutex::default(), next: Mutex::new(Instant::now()) }
    }

    /// The price of a type, if it was asked for before; the inner `None` is one zKillboard has no price for.
    pub fn cached(&self, type_id: i32) -> Option<Option<f64>> {
        self.prices.lock().unwrap().get(&type_id).copied()
    }

    /// zKillboard's current price of a type in ISK; nothing when it has none. Waits for its turn.
    pub fn price(&self, type_id: i32) -> Result<Option<f64>> {
        if let Some(price) = self.cached(type_id) {
            return Ok(price);
        }
        let mut next = self.next.lock().unwrap();
        // Another thread can have asked while this one waited.
        if let Some(price) = self.cached(type_id) {
            return Ok(price);
        }
        thread::sleep(next.saturating_duration_since(Instant::now()));
        let price = self.fetch(type_id);
        *next = Instant::now() + self.spacing;
        let price = price?;
        self.prices.lock().unwrap().insert(type_id, price);
        Ok(price)
    }

    fn fetch(&self, type_id: i32) -> Result<Option<f64>> {
        let path = format!("/prices/{type_id}/");
        let mut response = self.agent.get(format!("{}{path}", self.base_url)).call()?;
        let status = response.status();
        ensure!(status.is_success(), "zKillboard {path}: HTTP {}", status.as_u16());
        parse_price(&response.body_mut().read_to_string()?)
    }
}

fn parse_price(json: &str) -> Result<Option<f64>> {
    #[derive(Deserialize)]
    struct Prices {
        #[serde(rename = "currentPrice", default)]
        current: Value,
    }
    let price = match serde_json::from_str::<Prices>(json)?.current {
        Value::String(text) => text.parse().ok(),
        number => number.as_f64(),
    };
    Ok(price.filter(|&price| price > 0.01))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{Reply, Server};

    #[test]
    fn reads_the_current_price() {
        let price = |json| parse_price(json).unwrap();
        let known = r#"{"2026-09-01": 144800000, "currentPrice": "136063333.33", "typeID": 41511}"#;
        assert_eq!(price(known), Some(136_063_333.33));
        assert_eq!(price(r#"{"currentPrice": 1000}"#), Some(1000.0));
        assert_eq!(price(r#"{"currentPrice": 0.01}"#), None);
        assert_eq!(price("{}"), None);
    }

    #[test]
    fn asks_once_for_a_type() {
        let server = Server::new([Reply::ok(r#"{"currentPrice": 1000}"#)]);
        let zkillboard = ZKillboard::at(server.url(), Duration::ZERO);
        assert_eq!(zkillboard.cached(123), None);
        thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| assert_eq!(zkillboard.price(123).unwrap(), Some(1000.0)));
            }
        });
        assert_eq!(zkillboard.cached(123), Some(Some(1000.0)));
        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].head.starts_with("get /prices/123/ "));
        assert!(requests[0].head.contains("user-agent: desktop-client/"));
    }

    #[test]
    fn spaces_requests_and_asks_again_after_a_failure() {
        let server = Server::new([Reply::status(500), Reply::ok(r#"{"currentPrice": 1000}"#)]);
        let spacing = Duration::from_millis(100);
        let zkillboard = ZKillboard::at(server.url(), spacing);
        assert_eq!(zkillboard.price(1).unwrap_err().to_string(), "zKillboard /prices/1/: HTTP 500");
        assert_eq!(zkillboard.price(1).unwrap(), Some(1000.0));
        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].at - requests[0].at >= spacing);
    }
}
