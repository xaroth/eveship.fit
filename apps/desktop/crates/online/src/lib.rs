//! What the app asks of other services: ESI and zKillboard. Calls block, so make them off the UI thread.

mod esi;
mod price;
#[cfg(test)]
mod server;
mod zkillboard;

use std::time::Duration;

pub use esi::{Esi, MarketPrices};
pub use price::{Change, FitPrice, PriceItem, fit_price};
pub use zkillboard::ZKillboard;

const USER_AGENT: &str = concat!("desktop-client/", env!("CARGO_PKG_VERSION"));

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent(USER_AGENT)
        .http_status_as_error(false)
        .build()
        .into()
}
