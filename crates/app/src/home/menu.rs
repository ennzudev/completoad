//! The menu at the left of the window, open or closed. It is dark in both themes.

use std::time::Duration;

use completoad_core::i18n::TextId;
use gpui::{
    App, Bounds, Context, Div, FontWeight, Global, Pixels, Rgba, Role, Stateful,
    TimedTransformation, Transformation, Window, div, point, prelude::*, px, relative, rgb, rgba,
    size,
};

use super::{
    Action, Home, SavedKey, Screen,
    notice::Notice,
    strip,
    view::{ring, says_how_far},
};
use crate::{
    brand::{self, Icon},
    colors::Colors,
    shelf::progress_bar,
    title_bar,
};

/// How wide the menu is when it is open.
const WIDTH: Pixels = px(252.);
/// The space around what it has.
const SIDE: Pixels = px(12.);
pub(super) const TOP: Pixels = if cfg!(target_os = "macos") {
    // The buttons of the window are there.
    px(38.)
} else {
    px(16.)
};
/// The button that closes it.
const CLOSE: Pixels = px(36.);

/// Whether the person closed the menu.
struct IsClosed(bool);

impl Global for IsClosed {}

pub fn is_open(cx: &App) -> bool {
    cx.try_global().is_none_or(|IsClosed(is_closed)| !is_closed)
}

pub(super) fn set_open(is_open: bool, cx: &mut App) {
    cx.set_global(IsClosed(!is_open));
    cx.refresh_windows();
}

/// How wide the menu is now. What goes beside it has the rest of the window.
pub fn menu_width(cx: &App) -> Pixels {
    if is_open(cx) { WIDTH } else { strip::WIDTH }
}

/// How long the icon takes to turn once.
const TURN: Duration = Duration::from_secs(1);

/// The colors of the menu that do not depend on the theme.
pub struct Dark {
    pub text: Rgba,
    pub muted: Rgba,
    pub line: Rgba,
    pub notice: Rgba,
    pub hover: Rgba,
    pub error: Rgba,
}

pub fn dark() -> Dark {
    Dark {
        text: rgb(0xf1fbdc),
        muted: rgb(0xa9c4ad),
        line: rgb(0x2f5241),
        notice: rgb(0x0c2115),
        hover: rgba(0xffffff14),
        error: rgb(0xff9db3),
    }
}

/// What a button of the menu does now.
#[derive(Clone, Copy)]
pub(super) enum Use {
    /// It looks like a field, and opens the search.
    Search,
    /// The same as a free one, which stands out less.
    Quiet,
    /// It opens the screen that is open.
    Current,
    Free,
    /// It has to wait for some work.
    Off,
}

impl Home {
    pub(super) fn menu(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let menu = if is_open(cx) {
            self.open_menu(window, cx)
        } else {
            self.strip(window, cx)
        };
        menu.track_focus(&self.strip.menu)
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .pt(TOP)
            .pb(px(12.))
            .bg(menu_background(&Colors::of(cx)))
            .text_color(dark().text)
    }

    /// Opens the menu if it is closed, or closes it. What had the focus there may not be there
    /// anymore.
    pub(super) fn switch_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching.is_some() || !self.has_menu() {
            return;
        }
        if self.strip.menu.contains_focused(window, cx) {
            window.focus(&self.strip.handle("menu-switch"), cx);
        }
        self.close_notice(window, cx);
        let is_open = !is_open(cx);
        set_open(is_open, cx);
        cx.notify();
        self.save(
            move |library| library.save_menu_is_open(is_open),
            |_, _| {},
            cx,
        );
    }

    /// Where the button that closes the menu is, if the title bar would be on top of it.
    pub(super) fn button_under_the_title_bar(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let is_under = self.has_menu() && is_open(cx) && TOP < title_bar::HEIGHT;
        let corner = point(WIDTH - SIDE - CLOSE, TOP);
        is_under.then(|| Bounds::new(corner, size(CLOSE, CLOSE)))
    }

    /// The button that closes the menu, or the one that opens it.
    pub(super) fn switch_button(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (shortcut, keys) = if cfg!(target_os = "macos") {
            (TextId::MenuShortcutMac, "Meta+B")
        } else {
            (TextId::MenuShortcut, "Control+B")
        };
        let shortcut = self.texts.get(shortcut);
        let is_open = is_open(cx);
        let (label, size) = if is_open {
            (TextId::MenuClose { shortcut }, CLOSE)
        } else {
            (TextId::MenuOpen { shortcut }, strip::BUTTON)
        };
        let label = self.texts.get(label);
        let (id, icon) = ("menu-switch", Icon::Menu);
        let button = self.bare_button(id, label.clone(), icon, Use::Quiet, Self::switch_menu, cx);
        self.with_name(button, id, label, size, window, cx)
            .aria_keyshortcuts(keys)
            .aria_expanded(is_open)
    }

    /// Which screen is open.
    pub(super) fn use_of(&self, is_current: bool) -> Use {
        if is_current { Use::Current } else { Use::Free }
    }

    fn open_menu(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);

        let search = self.can_search(cx).then(|| self.search_field(cx));
        let shelf = self.menu_button(
            Action::ShowShelf,
            TextId::MenuShelf,
            Icon::Shelf,
            self.use_of(matches!(self.screen, Screen::Shelf)),
            cx,
        );
        let missing = self.pinned.missing();
        let pinned = self
            .menu_button(
                Action::ShowPinned,
                TextId::MenuPinned,
                Icon::Pinned,
                self.use_of(matches!(self.screen, Screen::Pinned)),
                cx,
            )
            .when(missing > 0, |button| {
                let count = missing;
                let color = if matches!(self.screen, Screen::Pinned) {
                    colors.on_brand
                } else {
                    dark().muted
                };
                button
                    .aria_label(self.texts.get(TextId::MenuPinnedLeft { count }))
                    .child(
                        div()
                            .ml_auto()
                            .text_size(px(13.))
                            .text_color(color)
                            .font_weight(FontWeight::NORMAL)
                            .child(self.texts.number(count)),
                    )
            });
        let settings = self.menu_button(
            Action::ShowSettings,
            TextId::MenuSettings,
            Icon::Settings,
            self.use_of(matches!(self.screen, Screen::Settings)),
            cx,
        );
        let notice = self.notice().map(|notice| self.menu_notice(notice, cx));
        let logo = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(8.))
            .mb(px(16.))
            .child(brand::logo(true))
            .child(self.switch_button(window, cx));
        div()
            .w(WIDTH)
            .px(SIDE)
            .child(logo)
            .children(search)
            .child(shelf)
            .child(pinned)
            .child(self.pinned_in_menu(cx))
            .children(notice.map(|notice| notice.flex_none()))
            .child(
                div()
                    .flex_none()
                    .mt(px(8.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(dark().line)
                    .child(self.sync_button(cx))
                    .child(settings),
            )
    }

    fn search_field(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (shortcut, keys) = SEARCH_KEYS;
        let label = TextId::SearchField;
        self.menu_button(Action::Search, label, Icon::Search, Use::Search, cx)
            .aria_keyshortcuts(keys)
            .mb(px(12.))
            .font_weight(FontWeight::NORMAL)
            .cursor_text()
            .child(
                div()
                    .ml_auto()
                    .text_size(px(13.))
                    .child(self.texts.get(shortcut)),
            )
    }

    /// What the button to sync says and does, and whether it does it now.
    pub(super) fn use_of_sync(&self) -> (TextId, Action, Use) {
        let (label, action) = match self.key {
            _ if !self.uses_steam.is_on => (TextId::MenuConnectStore, Action::ShowSettings),
            _ if self.syncing.is_some() => (TextId::MenuSyncing, Action::Sync),
            SavedKey::Missing => (TextId::MenuConnectStore, Action::ShowSettings),
            _ => (TextId::ButtonSync, Action::Sync),
        };
        let use_now = if self.can_run(action) {
            Use::Free
        } else {
            Use::Off
        };
        (label, action, use_now)
    }

    fn sync_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (label, action, use_now) = self.use_of_sync();
        let id = "menu-sync";
        let button = self.menu_button_with_id(id, action, label, Icon::Sync, use_now, cx);
        let Some(beside) = self.beside_sync() else {
            return button;
        };
        let beside = self.texts.get(beside);
        button
            // It changes every minute, so it is not part of the name.
            .aria_description(beside.clone())
            .child(
                div()
                    // A very large library needs two lines.
                    .min_w_0()
                    .ml_auto()
                    .text_size(px(13.))
                    .line_height(relative(1.3))
                    .text_color(dark().muted)
                    .font_weight(FontWeight::NORMAL)
                    .child(beside),
            )
    }

    /// When the last sync was, or how far the one that asks about every game is. The notice already
    /// says how far the first one is.
    fn beside_sync(&self) -> Option<TextId> {
        if !self.uses_steam.is_on || matches!(self.key, SavedKey::Missing) {
            return None;
        }
        let Some(syncing) = &self.syncing else {
            return self.last_synced().map(|ago| TextId::TimeAgo { ago });
        };
        let (done, total) = syncing.progress?;
        let says_it = syncing.is_check && self.last_sync.checked_at.is_some();
        says_it.then_some(TextId::MenuCheckProgress { done, total })
    }

    fn menu_button(
        &self,
        action: Action,
        label: TextId,
        icon: Icon,
        use_now: Use,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, _) = action.button();
        self.menu_button_with_id(id, action, label, icon, use_now, cx)
    }

    fn menu_button_with_id(
        &self,
        id: &'static str,
        action: Action,
        label: TextId,
        icon: Icon,
        use_now: Use,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = self.texts.get(label);
        let run = move |home: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            home.run(action, window, cx);
        };
        self.bare_button(id, label.clone(), icon, use_now, run, cx)
            .gap(px(11.))
            .h(px(38.))
            .px(px(10.))
            .child(label)
    }

    /// A button of the menu that only has its icon.
    pub(super) fn bare_button(
        &self,
        id: &'static str,
        label: String,
        icon: Icon,
        use_now: Use,
        run: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let color = match use_now {
            Use::Current => colors.on_brand,
            Use::Search | Use::Quiet => dark().muted,
            Use::Free | Use::Off => dark().text,
        };
        let is_syncing = self.syncing.is_some() && self.uses_steam.is_on;
        let turns = is_syncing && matches!(icon, Icon::Sync);
        let icon = brand::icon(icon, color).when(turns, |icon| {
            icon.with_timed_transformation(
                TimedTransformation::rotation(TURN, Transformation::default()).with_max_fps(30.),
            )
        });
        let icon = icon.when(matches!(use_now, Use::Quiet), |icon| {
            icon.group_hover(id, |icon| icon.text_color(dark().text))
        });
        let around = ring(menu_background(&colors), dark().text);
        let is_on = !matches!(use_now, Use::Off);
        div()
            .id(id)
            .group(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .items_center()
            .flex_none()
            .rounded(px(7.))
            .text_color(color)
            .font_weight(FontWeight::MEDIUM)
            .child(icon)
            .map(|button| match use_now {
                Use::Search => button
                    .bg(dark().notice)
                    .border_1()
                    .border_color(dark().line)
                    .hover(|button| button.border_color(dark().muted)),
                Use::Current => button
                    .aria_selected(true)
                    .bg(colors.brand)
                    .font_weight(FontWeight::SEMIBOLD),
                Use::Free | Use::Quiet => button.hover(|button| button.bg(dark().hover)),
                Use::Off => button.aria_disabled(true),
            })
            // An icon of the closed menu is always there, so there is no reason to lose it.
            .when(is_on || self.keeps_focus() || !is_open(cx), |button| {
                button
                    .track_focus(&self.strip.handle(id).tab_stop(is_on))
                    .focus_visible(|button| button.shadow(around))
            })
            .when(is_on, |button| {
                button
                    .cursor_pointer()
                    .on_click(cx.listener(move |home, _, window, cx| run(home, window, cx)))
            })
    }

    pub(super) fn menu_notice(&self, notice: Notice, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let icon_color = if notice.is_error {
            dark().error
        } else {
            dark().text
        };
        let title = div()
            .flex()
            .gap(px(8.))
            .font_weight(FontWeight::SEMIBOLD)
            .line_height(relative(1.3))
            .child(brand::icon(notice.icon, icon_color))
            .child(div().flex_1().min_w_0().child(self.text(notice.title)));
        let detail = notice.detail.map(|detail| {
            div()
                .mt(px(2.))
                .text_size(px(14.))
                .line_height(relative(1.35))
                .text_color(dark().muted)
                .child(self.text(detail))
        });
        let bar = notice.done.map(|done| {
            let bar = progress_bar(done, px(4.), dark().line, colors.brand);
            says_how_far(bar.mt(px(10.)), "progress", done)
        });
        let buttons = notice.button.map(|(label, action)| {
            let main = self
                .notice_button("notice-button", label, action, cx)
                .flex_1()
                .bg(dark().text)
                .text_color(colors.on_brand)
                .font_weight(FontWeight::SEMIBOLD);
            let hide = notice.can_hide.then(|| {
                self.notice_button("notice-hide", TextId::ButtonHide, Action::Hide, cx)
                    .text_color(dark().muted)
                    .font_weight(FontWeight::MEDIUM)
            });
            div()
                .flex()
                .gap(px(6.))
                .mt(px(10.))
                .child(main)
                .children(hide)
        });
        div()
            .id("notice")
            .role(if notice.is_error {
                Role::Alert
            } else {
                Role::Status
            })
            .mt(px(10.))
            .p(px(12.))
            .rounded(px(9.))
            .bg(dark().notice)
            .child(title)
            .children(detail)
            .children(bar)
            .children(buttons)
    }

    fn notice_button(
        &self,
        id: &'static str,
        label: TextId,
        action: Action,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let label = self.texts.get(label);
        let is_on = self.can_run(action);
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .rounded(px(7.))
            .child(label)
            .when(!is_on, |button| button.aria_disabled(true).opacity(0.55))
            // The one that opens beside the closed menu gives it the focus, whatever it does now.
            .when(is_on || self.keeps_focus() || !is_open(cx), |button| {
                button
                    .track_focus(&self.strip.handle(id).tab_stop(is_on))
                    .focus_visible(|button| button.shadow(ring(dark().notice, dark().text)))
            })
            .when(is_on, |button| {
                button
                    .cursor_pointer()
                    .hover(|button| button.opacity(0.9))
                    .on_click(cx.listener(move |home, _, window, cx| {
                        home.close_notice(window, cx);
                        home.run(action, window, cx);
                    }))
            })
    }
}

/// The shortcut of the search, as it is written and as a screen reader knows it.
pub(super) const SEARCH_KEYS: (TextId, &str) = if cfg!(target_os = "macos") {
    (TextId::SearchShortcutMac, "Meta+K")
} else {
    (TextId::SearchShortcut, "Control+K")
};

pub fn menu_background(colors: &Colors) -> Rgba {
    if colors.dark {
        colors.panel
    } else {
        colors.on_brand
    }
}
