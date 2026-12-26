use std::sync::Arc;

use gpui::{AnyView, App, AppContext as _, Entity, Window};

use crate::{
    clients::Clients,
    data::Loading,
    ingame::{self, Ingame},
    prices::Prices,
    session::Session,
    ui::Overlays,
};

/// What every layout is given, and shares with the others.
#[derive(Clone)]
pub struct Shared {
    pub session: Entity<Session>,
    pub loading: Entity<Loading>,
    pub overlays: Entity<Overlays>,
    pub prices: Entity<Prices>,
    pub clients: Arc<dyn Clients>,
}

/// How the window is laid out. What must survive a switch to another layout belongs in the `Session`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Like EVE's own fitting window.
    #[default]
    Ingame,
}

impl Layout {
    /// The smallest its window can be.
    pub fn min_size(self) -> (f32, f32) {
        match self {
            Self::Ingame => ingame::MIN_SIZE,
        }
    }

    pub fn build(self, shared: Shared, window: &mut Window, cx: &mut App) -> AnyView {
        match self {
            Self::Ingame => cx.new(|cx| Ingame::new(shared, window, cx)).into(),
        }
    }
}
