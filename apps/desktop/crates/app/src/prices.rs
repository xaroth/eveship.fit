//! What the open fit costs, and the prices still to get for it.

use std::sync::Arc;
use std::time::Duration;

use gpui::{AppContext as _, Context, Entity, Task};
use online::{FitPrice, MarketPrices, fit_price};

use crate::{clients::Clients, session::Session};

const RETRY_TIME: Duration = Duration::from_secs(60);

pub struct Prices {
    session: Entity<Session>,
    clients: Arc<dyn Clients>,
    market: Option<MarketPrices>,
    asking_market: Option<Task<()>>,
    /// The types zKillboard was last asked for.
    asked: Vec<i32>,
    asking: Option<Task<()>>,
    fit: Option<FitPrice>,
}

impl Prices {
    pub fn new(session: Entity<Session>, clients: Arc<dyn Clients>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |this, _, cx| this.refresh(cx)).detach();
        Self { session, clients, market: None, asking_market: None, asked: Vec::new(), asking: None, fit: None }
    }

    /// Of the shown fit; nothing without one, or until ESI's prices are in.
    pub fn fit(&self) -> Option<&FitPrice> {
        self.fit.as_ref()
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let fit = session.simulation().zip(session.shown()).and_then(|(current, shown)| {
            let game = current.game();
            Some(fit_price(
                shown.fit(),
                current.fit(),
                |module, charge| game.charges_per_load(module, charge),
                self.market.as_deref()?,
                |type_id| self.clients.known_price(type_id),
            ))
        });
        let has_fit = session.simulation().is_some();
        if has_fit && self.market.is_none() && self.asking_market.is_none() {
            self.ask_market(cx);
        }
        if let Some(fit) = &fit
            && fit.unpriced != self.asked
        {
            self.ask(fit.unpriced.clone(), cx);
        }
        if fit != self.fit {
            self.fit = fit;
            cx.notify();
        }
    }

    /// After a failure it waits, as the session changes with every hover.
    fn ask_market(&mut self, cx: &mut Context<Self>) {
        let clients = self.clients.clone();
        let asked = cx.background_spawn(async move { clients.market_prices() });
        self.asking_market = Some(cx.spawn(async move |this, cx| {
            let market = asked.await;
            if let Err(error) = &market {
                eprintln!("Cannot get the market prices: {error:#}");
                cx.background_executor().timer(RETRY_TIME).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.asking_market = None;
                this.market = market.ok();
                this.refresh(cx);
            });
        }));
    }

    fn ask(&mut self, types: Vec<i32>, cx: &mut Context<Self>) {
        self.asked.clone_from(&types);
        let clients = self.clients.clone();
        self.asking = Some(cx.spawn(async move |this, cx| {
            for type_id in types {
                let clients = clients.clone();
                if let Err(error) = cx.background_spawn(async move { clients.price(type_id) }).await {
                    eprintln!("Cannot get a price: {error:#}");
                }
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        }));
    }
}
