//! The dialogs, which are closed by whoever opens them.

use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, Context, Div, Entity, FontWeight, Hsla, IntoElement, Render, SharedString, Subscription,
    Window, div, prelude::*, relative, rgb,
};
use gpui_base::input::{IndentInline, Input, InputEditorStyle, InputEvent, InputState, OutdentInline};

use super::{
    Overlays, action,
    overlays::{Run, close},
    u,
};
use crate::{
    root::{FocusNext, FocusPrevious},
    theme,
};

/// The colours of a text field.
pub fn editor_style() -> InputEditorStyle {
    let colour = |colour: u32| Hsla::from(rgb(colour));
    InputEditorStyle {
        foreground: colour(theme::TEXT),
        muted_foreground: colour(theme::MUTED),
        background: colour(theme::INPUT),
        border: colour(theme::INPUT_BORDER),
        selection: theme::alpha(theme::BUTTON_ACTIVE_EDGE, 0.4).into(),
        caret: colour(theme::TEXT),
        ..Default::default()
    }
}

pub fn frame(title: impl Into<SharedString>, content: Div) -> impl IntoElement {
    div()
        .border_1()
        .border_color(rgb(theme::BORDER))
        .rounded(u(4.0))
        .overflow_hidden()
        .bg(rgb(theme::SURFACE))
        .child(
            div()
                .px(u(10.0))
                .py(u(6.0))
                .bg(rgb(theme::SURFACE_RAISED))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
        .child(content.flex().flex_col().gap(u(8.0)).p(u(10.0)))
}

pub fn buttons(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div().flex().justify_end().gap(u(8.0)).children(buttons)
}

/// Asks before doing something that cannot be undone, or only tells something.
pub struct Confirm {
    pub overlays: Entity<Overlays>,
    pub title: SharedString,
    pub text: SharedString,
    /// The text of the button, and what it does.
    pub action: Option<(SharedString, Run)>,
}

impl Render for Confirm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let overlays = self.overlays.clone();
        let label = if self.action.is_some() { "Cancel" } else { "Close" };
        let cancel = action("cancel", label, true).on_click(move |_, window, cx| close(&overlays, window, cx));
        let confirm = self.action.clone().map(|(label, run)| {
            let overlays = self.overlays.clone();
            action("confirm", label, true)
                .on_click(move |_, window, cx| {
                    close(&overlays, window, cx);
                    run(window, cx);
                })
                .into_any_element()
        });
        let text = div().max_w(u(360.0)).line_height(relative(1.4)).child(self.text.clone());
        frame(
            self.title.clone(),
            div().child(text).child(buttons([cancel.into_any_element()].into_iter().chain(confirm))),
        )
    }
}

type Submit = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// Asks for a name.
pub struct Name {
    overlays: Entity<Overlays>,
    title: SharedString,
    label: SharedString,
    input: Entity<InputState>,
    submit: Submit,
    _changes: Subscription,
}

impl Name {
    pub fn new(
        overlays: Entity<Overlays>,
        (title, label): (&'static str, &'static str),
        submit: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx);
            input.set_editor_style(editor_style());
            input
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let changes = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.submit(window, cx),
            _ => cx.notify(),
        });
        let (title, label) = (title.into(), label.into());
        Self { overlays, title, label, input, submit: Rc::new(submit), _changes: changes }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value().trim().to_owned();
        if !name.is_empty() {
            // It can open another dialog, which must come after this one is closed.
            let (overlays, submit) = (self.overlays.clone(), self.submit.clone());
            window.defer(cx, move |window, cx| {
                close(&overlays, window, cx);
                submit(name.into(), window, cx);
            });
        }
    }
}

impl Render for Name {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overlays = self.overlays.clone();
        let named = !self.input.read(cx).value().trim().is_empty();
        let cancel = action("cancel", "Cancel", true).on_click(move |_, window, cx| close(&overlays, window, cx));
        let save = action("save", "Save", named).on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
        frame(
            self.title.clone(),
            div()
                .w(u(320.0))
                .child(self.label.clone())
                .child(field(Input::new(&self.input)))
                .child(buttons([cancel.into_any_element(), save.into_any_element()])),
        )
    }
}

fn walk(action: Box<dyn Action>, window: &mut Window, cx: &mut App) {
    cx.stop_propagation();
    window.dispatch_action(action, cx);
}

pub fn field(input: impl IntoElement) -> Div {
    div()
        .px(u(8.0))
        .py(u(6.0))
        .border_1()
        .border_color(rgb(theme::BORDER))
        .bg(rgb(theme::INPUT))
        // Not a relative one, with which a text area draws its first line too high.
        .line_height(u(18.0))
        // A text area would indent, where on the website Tab moves on.
        .capture_action(|_: &IndentInline, window, cx| walk(Box::new(FocusNext), window, cx))
        .capture_action(|_: &OutdentInline, window, cx| walk(Box::new(FocusPrevious), window, cx))
        .child(input)
}
