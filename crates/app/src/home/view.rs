//! The window as a whole, and the parts that several screens use.

use std::ops::Range;

use completoad_core::i18n::{TextId, Texts};
use gpui::{
    BoxShadow, Context, Div, ElementId, FontWeight, HighlightStyle, KeyContext, Rgba, Role,
    SharedString, Stateful, StyledText, Svg, Text, Window, div, prelude::*, px, relative, svg,
};

use super::{
    Action, ChooseBeside, CloseGame, CloseNotice, FocusNext, FocusPrevious, Home, OpenSearch,
    SavedKey, Screen, Scroll, SwitchMenu,
};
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
        self.show_images_of_menu(window, cx);
        self.look_at_the_strip(window, cx);
        let content = match &self.screen {
            Screen::Closed(closed) => self.closed(closed, cx),
            Screen::Connect(connect) => self.connect_screen(connect, cx),
            Screen::Shelf => {
                let shelf = self.shelf_screen(cx);
                self.beside_the_menu(shelf, window, cx)
            }
            Screen::Pinned => {
                // The color of its top goes up to the top of the window.
                let pinned = div().flex_1().min_w_0().h_full();
                let pinned = pinned.child(self.pinned_screen.clone());
                div()
                    .size_full()
                    .flex()
                    .child(self.menu(window, cx))
                    .child(pinned)
            }
            Screen::Settings => {
                let settings = self.settings(cx);
                self.beside_the_menu(settings, window, cx)
            }
            Screen::Game(detail) => {
                let detail = detail.clone();
                let (can_sync, keeps_focus) = (self.can_run(Action::Sync), self.keeps_focus());
                let is_pinned = self.is_pinned(&detail.read(cx).id());
                let goes_back_to = self.last_games.name();
                detail.update(cx, |detail, _| {
                    detail.allow_sync(can_sync, keeps_focus);
                    detail.set_pinned(is_pinned);
                    detail.goes_back_to(goes_back_to);
                });
                // Its cover goes up to the top of the window.
                let detail = div().flex_1().min_w_0().h_full().child(detail);
                div()
                    .size_full()
                    .flex()
                    .child(self.menu(window, cx))
                    .child(detail)
            }
        };
        let on_brand = matches!(self.screen, Screen::Pinned);
        let button = self.button_under_the_title_bar(cx);
        let keys = match self.screen {
            _ if self.searching.is_some() => None,
            Screen::Shelf => Some("Shelf"),
            Screen::Pinned => Some("Pinned"),
            Screen::Game(_) => Some("Game"),
            _ => None,
        };
        let mut context = KeyContext::default();
        if let Some(keys) = keys {
            context.add(keys);
        }
        if self.has_floating_notice() {
            context.add("Notice");
        }
        div()
            .track_focus(&self.focus_handle)
            .key_context(context)
            .on_action(cx.listener(|home, _: &FocusNext, window, cx| {
                home.move_focus(true, window, cx);
            }))
            .on_action(cx.listener(|home, _: &FocusPrevious, window, cx| {
                home.move_focus(false, window, cx);
            }))
            .on_action(cx.listener(|home, _: &Submit, window, cx| home.submit(window, cx)))
            .on_action(
                cx.listener(|home, Scroll(to): &Scroll, window, cx| match &home.screen {
                    Screen::Game(detail) => {
                        detail.update(cx, |detail, cx| detail.scroll(*to, window, cx));
                    }
                    Screen::Pinned => {
                        (home.pinned_screen).update(cx, |pinned, cx| pinned.scroll(*to, cx));
                    }
                    _ => home.shelf.update(cx, |shelf, cx| shelf.scroll(*to, cx)),
                }),
            )
            .on_action(
                cx.listener(|home, ChooseBeside(forward): &ChooseBeside, window, cx| {
                    if let Screen::Game(detail) = &home.screen {
                        detail.update(cx, |detail, cx| detail.choose_beside(*forward, window, cx));
                    }
                }),
            )
            .on_action(cx.listener(|home, _: &CloseGame, window, cx| home.close_game(window, cx)))
            .on_action(cx.listener(|home, _: &CloseNotice, window, cx| {
                home.leave_notice(window, cx);
            }))
            .on_action(cx.listener(|home, _: &OpenSearch, window, cx| home.open_search(window, cx)))
            .on_action(cx.listener(|home, _: &SwitchMenu, window, cx| home.switch_menu(window, cx)))
            .size_full()
            .relative()
            .bg(colors.background)
            .text_color(colors.text)
            .font_family(brand::TEXT_FONT)
            .font_features(brand::even_digits())
            .text_size(px(15.))
            .line_height(relative(1.45))
            .child(content)
            .children((self.searching.as_ref()).map(|searching| searching.search.clone()))
            .children(title_bar(&self.texts, on_brand, button, window, cx))
    }
}

impl Home {
    fn beside_the_menu(
        &self,
        content: impl IntoElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div().size_full().flex().child(self.menu(window, cx)).child(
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
        let toad = if colors.dark {
            brand::Toad::Dark
        } else {
            brand::Toad::Light
        };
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
            .child(brand::toad(toad, 190.))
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
        let (id, label) = action.button();
        self.button_that_says(id, label, action, style, cx)
    }

    pub(super) fn button_that_says(
        &self,
        id: &'static str,
        label: TextId,
        action: Action,
        style: Style,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_on = self.can_run(action);
        let label = self.texts.get(label);
        let colors = Colors::of(cx);
        button(id, label, style, is_on, &colors)
            .when(!is_on && self.keeps_focus(), |button| {
                keep_focus(button.focusable(), &colors)
            })
            .when(is_on, |button| {
                button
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
        with_bold_words(&self.texts.get(text), bold_color)
    }
}

fn with_bold_words(text: &str, bold_color: Rgba) -> Stateful<Div> {
    let (text, bold) = with_bold(text);
    let style = HighlightStyle {
        color: Some(bold_color.into()),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    div()
        .id(SharedString::from(text.clone()))
        .role(Role::Label)
        .aria_label(text.clone())
        .child(StyledText::new(text).with_highlights(bold.into_iter().map(|word| (word, style))))
}

/// Says that the library did not take what the person chose.
pub fn not_saved(id: &'static str, texts: &Texts, colors: &Colors) -> Stateful<Div> {
    let text = texts.get(TextId::ProblemLibraryNotSaved);
    div()
        .id(id)
        .role(Role::Alert)
        .text_size(px(14.))
        .text_color(colors.muted)
        .child(with_bold_words(&text, colors.error))
}

/// How a button looks, and what the keyboard and a screen reader know about it.
pub fn button(
    id: &'static str,
    label: String,
    style: Style,
    is_on: bool,
    colors: &Colors,
) -> Stateful<Div> {
    empty_button(id, label.clone(), style, is_on, colors).child(label)
}

/// The same, for whoever puts something else beside its text. `label` is what a screen reader says.
pub fn empty_button(
    id: &'static str,
    label: String,
    style: Style,
    is_on: bool,
    colors: &Colors,
) -> Stateful<Div> {
    let (background, hover, color) = match style {
        Style::Main => (colors.brand, colors.brand_hover, colors.on_brand),
        Style::Quiet => (colors.panel, colors.line, colors.text),
        Style::Plain => (gpui::rgba(0), colors.line, colors.text),
    };
    div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .role(Role::Button)
        .aria_label(label)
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
        .when(!is_on, |button| button.aria_disabled(true).opacity(0.55))
        .when(is_on, |button| {
            keep_focus(button.focusable(), colors)
                .tab_stop(true)
                .cursor_pointer()
                .hover(|button| button.bg(hover))
        })
}

/// Tells a screen reader how far a bar is, from 0 to 1.
pub fn says_how_far(bar: Div, id: &'static str, done: f32) -> Stateful<Div> {
    bar.id(id)
        .debug_selector(|| id.to_owned())
        .role(Role::ProgressIndicator)
        .aria_numeric_value(f64::from(done * 100.).round())
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(100.)
}

/// Shows that a button has the focus of the keyboard. One that stops working can still have it.
pub fn keep_focus(button: Stateful<Div>, colors: &Colors) -> Stateful<Div> {
    button.focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
}

/// Goes around what has the focus of the keyboard, without moving anything.
pub fn ring(gap: Rgba, color: Rgba) -> Vec<BoxShadow> {
    vec![around(color, 4.), around(gap, 2.)]
}

/// An outline that does not take any space.
pub fn around(color: Rgba, width: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(0.), color.into()).spread_radius(px(width))
}

/// How the title of a section looks. Each screen says what a screen reader knows about it.
pub fn section_title(title: String) -> Div {
    div()
        .font_family(brand::TITLE_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(21.))
        .line_height(relative(1.2))
        .child(title)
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
