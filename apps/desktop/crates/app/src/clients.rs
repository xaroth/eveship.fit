//! The services the app asks over the internet, behind a trait so that tests stay offline.

use anyhow::Result;
use gpui::App;
use online::{Esi, MarketPrices, ZKillboard};

/// The calls block, so make them off the UI thread; all but `known_price`.
pub trait Clients: Send + Sync {
    /// As JSON, by the `<id>/<hash>` of a killmail link.
    fn killmail(&self, id_and_hash: &str) -> Result<String>;
    fn market_prices(&self) -> Result<MarketPrices>;
    /// Of zKillboard.
    fn price(&self, type_id: i32) -> Result<Option<f64>>;
    /// What `price` gave before.
    fn known_price(&self, type_id: i32) -> Option<Option<f64>>;

    /// Shows a page in the browser; a seam so that tests open none.
    fn browse(&self, url: &str, cx: &App) {
        cx.open_url(url);
    }
}

#[derive(Default)]
pub struct Internet {
    esi: Esi,
    zkillboard: ZKillboard,
}

impl Clients for Internet {
    fn killmail(&self, id_and_hash: &str) -> Result<String> {
        self.esi.killmail(id_and_hash)
    }

    fn market_prices(&self) -> Result<MarketPrices> {
        self.esi.market_prices()
    }

    fn price(&self, type_id: i32) -> Result<Option<f64>> {
        self.zkillboard.price(type_id)
    }

    fn known_price(&self, type_id: i32) -> Option<Option<f64>> {
        self.zkillboard.cached(type_id)
    }
}
