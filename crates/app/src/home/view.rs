//! The window as a whole, and the parts that several screens use.

use std::ops::Range;

use completoad_core::i18n::TextId;
use gpui::{
    BoxShadow, Context, Div, ElementId, FontWeight, HighlightStyle, Rgba, Role, SharedString,
    Stateful, StyledText, Svg, Text, Window, div, prelude::*, px, relative, svg,
};

use super::{Action, FocusNext, FocusPrevious, Home, MoveShelf, SavedKey, Screen};
use crate::{
    brand,
    colors::Colors,
    text_field::Submit,
    title_bar::{self, title_bar},
};

/// How much a button stands out.
#[derive(Clone, Copy)]
pub enum Style {
    Main,
    Quiet,
    /// Only its text.
    Plain,
}

/// A steaming cup, which is our own drawing and not the logo of Steam.
const CUP: &[u8] = include_bytes!("../../assets/steam-cup.svg");

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(cx);
        let content = match &self.screen {
            Screen::Closed(closed) => self.closed(closed, cx),
            Screen::Connect(connect) => self.connect_screen(connect, cx),
            Screen::Shelf => {
                let shelf = self.shelf_screen(cx);
                self.beside_the_menu(shelf, cx)
            }
            Screen::Settings => {
                let settings = self.settings(cx);
                self.beside_the_menu(settings, cx)
            }
        };
        let is_shelf = matches!(self.screen, Screen::Shelf);
        div()
            .track_focus(&self.focus_handle)
            .when(is_shelf, |home| home.key_context("Shelf"))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrevious, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|home, _: &Submit, window, cx| home.submit(window, cx)))
            .on_action(cx.listener(|home, MoveShelf(to): &MoveShelf, _, cx| {
                home.shelf.update(cx, |shelf, cx| shelf.scroll(*to, cx));
            }))
            .size_full()
            .relative()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(brand::TEXT_FONT)
            .font_features(brand::even_digits())
            .text_size(px(15.))
            .line_height(relative(1.45))
            .child(content)
            .children(title_bar(&self.texts, window, cx))
    }
}

impl Home {
    fn beside_the_menu(&self, content: impl IntoElement, cx: &mut Context<Self>) -> Div {
        div().size_full().flex().child(self.menu(cx)).child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .pt(title_bar::HEIGHT)
                .child(content),
        )
    }

    fn shelf_screen(&self, cx: &mut Context<Self>) -> Div {
        if !self.shelf.read(cx).is_empty() {
            return div().size_full().child(self.shelf.clone());
        }
        let colors = Colors::of(cx);
        let empty = div().px(px(36.)).pt(px(4.));
        match self.key {
            SavedKey::Reading => empty,
            SavedKey::Missing => empty.child(self.how_to_start(cx)),
            SavedKey::Unreadable | SavedKey::Ready(_) => empty.child(
                div()
                    .text_size(px(16.))
                    .text_color(colors.muted)
                    .child(self.text(TextId::LibraryEmpty)),
            ),
        }
    }

    fn how_to_start(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let title = self
            .title(TextId::EmptyConnectTitle)
            .font_family(brand::TITLE_FONT)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(26.))
            .line_height(relative(1.2))
            .mb(px(8.));
        div()
            .py(px(22.))
            .flex()
            .items_center()
            .gap(px(44.))
            .child(brand::toad(colors.dark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(title)
                    .child(
                        div()
                            .max_w(px(421.))
                            .mb(px(18.))
                            .text_color(colors.muted)
                            .child(self.text(TextId::EmptyConnect)),
                    )
                    .child(self.button(Action::ConnectSteam, Style::Main, cx)),
            )
    }

    pub(super) fn button(
        &self,
        action: Action,
        style: Style,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let is_on = self.can_run(action);
        let (background, hover, color) = match style {
            Style::Main => (colors.brand, colors.brand_hover, colors.on_brand),
            Style::Quiet => (colors.panel, colors.line, colors.text),
            Style::Plain => (gpui::rgba(0), colors.line, colors.text),
        };
        let (id, label) = action.button();
        let label = self.texts.get(label);
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex_none()
            .min_h(px(36.))
            .flex()
            .items_center()
            .px(px(14.))
            .py(px(6.))
            .rounded(px(7.))
            .bg(background)
            .text_color(color)
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(relative(1.3))
            .child(label)
            .when(!is_on, |button| button.aria_disabled(true).opacity(0.55))
            .when(is_on, |button| {
                button
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(|button| button.bg(hover))
                    .focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
                    .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx)))
            })
    }

    pub(super) fn title(&self, text: TextId) -> Stateful<Div> {
        let text = self.texts.get(text);
        div()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(text.clone())
            .text_size(px(34.))
            .line_height(relative(1.1))
            .font_weight(FontWeight::BOLD)
            .child(text)
    }

    pub(super) fn text(&self, text: TextId) -> Text {
        accessible(self.texts.get(text))
    }

    /// A text that can have some words between `**`.
    pub(super) fn with_bold_words(&self, text: TextId, bold_color: Rgba) -> Stateful<Div> {
        let (text, bold) = with_bold(&self.texts.get(text));
        let style = HighlightStyle {
            color: Some(bold_color.into()),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        div()
            .id(SharedString::from(text.clone()))
            .role(Role::Label)
            .aria_label(text.clone())
            .child(
                StyledText::new(text).with_highlights(bold.into_iter().map(|word| (word, style))),
            )
    }
}

/// Goes around what has the focus of the keyboard, without moving anything.
pub fn ring(gap: Rgba, color: Rgba) -> Vec<BoxShadow> {
    let around =
        |color: Rgba, width| BoxShadow::new(px(0.), px(0.), color.into()).spread_radius(px(width));
    vec![around(color, 4.), around(gap, 2.)]
}

/// Takes the `**` out of a text, and says where the words between them are.
pub fn with_bold(text: &str) -> (String, Vec<Range<usize>>) {
    let mut plain = String::new();
    let mut bold = Vec::new();
    for (index, part) in text.split("**").enumerate() {
        let start = plain.len();
        plain.push_str(part);
        if index % 2 == 1 {
            bold.push(start..plain.len());
        }
    }
    (plain, bold)
}

/// A text that a screen reader can read. A text on its own needs an id for that.
pub fn accessible(text: impl Into<SharedString>) -> Text {
    let text = text.into();
    Text::new(ElementId::Name(text.clone()), text)
}

pub fn cup(size: f32, colors: &Colors) -> Svg {
    svg()
        .data(CUP)
        .flex_none()
        .size(px(size))
        .text_color(colors.steam)
}
