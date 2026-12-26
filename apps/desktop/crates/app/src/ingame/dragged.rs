use fitting::Slot;
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, Modifiers, Pixels, Point, Render, Window, div, prelude::*,
};

use crate::{
    session::Session,
    ui::{type_icon, u},
};

/// What the pointer carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dragged {
    Hull(i32),
    Type(i32),
    /// What is in a slot of the open fit, with its type.
    Slot(Slot, i32),
    /// A type out of a bay.
    Stored(Slot, i32),
    /// A mutated item out of the cargo, by its place in the fit, with its type.
    Item(usize, i32),
}

/// Where it is let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onto {
    Hull,
    Slot(Slot),
}

impl Dragged {
    pub fn preview(self, onto: Option<Onto>, copy: bool, session: &mut Session, cx: &mut Context<Session>) {
        match (self, onto) {
            (Self::Type(type_id), Some(onto)) => session.try_type(type_id, onto.slot(), cx),
            (Self::Stored(bay, type_id), Some(onto)) if !copy => session.try_stored(bay, type_id, onto.slot(), cx),
            (Self::Stored(_, type_id), Some(onto)) => session.try_type(type_id, onto.slot(), cx),
            (Self::Item(at, type_id), Some(onto)) => session.try_item(at, type_id, onto.slot(), copy, cx),
            (Self::Slot(from, _), Some(Onto::Slot(to))) => {
                session.preview(|current| current.with_moved(from, to, copy), cx);
            }
            (Self::Slot(from, _), Some(Onto::Hull)) => session.preview(|current| current.without(from), cx),
            _ => session.clear_preview(cx),
        }
    }

    pub fn drop(self, onto: Onto, copy: bool, session: &mut Session, cx: &mut Context<Session>) {
        match (self, onto) {
            (Self::Hull(hull), _) => session.open(fitting::empty_fit(hull), cx),
            (Self::Type(type_id), onto) => session.fit_type(type_id, onto.slot(), cx),
            (Self::Stored(bay, type_id), onto) if !copy => session.fit_stored(bay, type_id, onto.slot(), cx),
            (Self::Stored(_, type_id), onto) => session.fit_type(type_id, onto.slot(), cx),
            (Self::Item(at, type_id), onto) => session.fit_item(at, type_id, onto.slot(), copy, cx),
            (Self::Slot(from, _), Onto::Slot(to)) => session.edit(|current| current.with_moved(from, to, copy), cx),
            (Self::Slot(from, _), Onto::Hull) => session.edit(|current| current.without(from), cx),
        }
    }

    fn type_id(self) -> i32 {
        match self {
            Self::Hull(type_id)
            | Self::Type(type_id)
            | Self::Slot(_, type_id)
            | Self::Stored(_, type_id)
            | Self::Item(_, type_id) => type_id,
        }
    }

    /// Follows the pointer.
    pub fn image(&self, offset: Point<Pixels>, _: &mut Window, cx: &mut App) -> Entity<Image> {
        let type_id = self.type_id();
        cx.new(|_| Image { type_id, offset })
    }
}

impl Onto {
    fn slot(self) -> Option<Slot> {
        match self {
            Self::Hull => None,
            Self::Slot(slot) => Some(slot),
        }
    }
}

/// Whether a module is copied rather than moved.
pub fn copies(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") { modifiers.alt } else { modifiers.control }
}

pub struct Image {
    type_id: i32,
    offset: Point<Pixels>,
}

impl Render for Image {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        const SIZE: f32 = 48.0;
        // With its middle at the pointer.
        div().pl(self.offset.x).pt(self.offset.y).child(
            div().relative().left(u(-SIZE / 2.0)).top(u(-SIZE / 2.0)).opacity(0.8).child(type_icon(self.type_id, SIZE)),
        )
    }
}
