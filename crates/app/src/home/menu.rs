//! The menu at the left of the window. It is dark in both themes.

use std::time::Duration;

use completoad_core::i18n::TextId;
use gpui::{
    Context, Div, FontWeight, Pixels, Rgba, Role, Stateful, TimedTransformation, Transformation,
    div, prelude::*, px, relative, rgb, rgba,
};

use super::{
    Action, Home, SavedKey, Screen,
    notice::Notice,
    view::{ring, says_how_far},
};
use crate::{
    brand::{self, Icon},
    colors::Colors,
    shelf::progress_bar,
};

pub const MENU_WIDTH: Pixels = px(252.);

/// How long the icon takes to turn once.
const TURN: Duration = Duration::from_secs(1);

/// The colors of the menu that do not depend on the theme.
pub struct Dark {
    pub text: Rgba,
    pub muted: Rgba,
    pub line: Rgba,
    notice: Rgba,
    pub hover: Rgba,
    error: Rgba,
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
enum Use {
    /// It looks like a field, and opens the search.
    Search,
    /// It opens the screen that is open.
    Current,
    Free,
    /// It has to wait for some work.
    Off,
}

impl Home {
    pub(super) fn menu(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let background = menu_background(&colors);
        let current = |is_it| if is_it { Use::Current } else { Use::Free };

        let search = self.can_search(cx).then(|| self.search_field(cx));
        let shelf = self.menu_button(
            Action::ShowShelf,
            TextId::MenuShelf,
            Icon::Shelf,
            current(matches!(self.screen, Screen::Shelf)),
            cx,
        );
        let missing = self.pinned.missing();
        let pinned = self
            .menu_button(
                Action::ShowPinned,
                TextId::MenuPinned,
                Icon::Pinned,
                current(matches!(self.screen, Screen::Pinned)),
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
            current(matches!(self.screen, Screen::Settings)),
            cx,
        );
        let notice = self.notice().map(|notice| self.menu_notice(notice, cx));
        div()
            .flex_none()
            .w(MENU_WIDTH)
            .h_full()
            .flex()
            .flex_col()
            .px(px(12.))
            .pt(px(16.))
            .pb(px(12.))
            .bg(background)
            .text_color(dark().text)
            .child(
                brand::logo(true)
                    .mx(px(8.))
                    .mb(px(20.))
                    // The buttons of the window are there.
                    .when(cfg!(target_os = "macos"), |logo| logo.mt(px(22.))),
            )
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
        let (shortcut, keys) = if cfg!(target_os = "macos") {
            (TextId::SearchShortcutMac, "Meta+K")
        } else {
            (TextId::SearchShortcut, "Control+K")
        };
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

    fn sync_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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
        let colors = Colors::of(cx);
        let color = match use_now {
            Use::Current => colors.on_brand,
            Use::Search => dark().muted,
            Use::Free | Use::Off => dark().text,
        };
        let is_syncing = self.syncing.is_some() && self.uses_steam.is_on;
        let turns = is_syncing && matches!(icon, Icon::Sync);
        let icon = brand::icon(icon, color).when(turns, |icon| {
            icon.with_timed_transformation(
                TimedTransformation::rotation(TURN, Transformation::default()).with_max_fps(30.),
            )
        });
        let around = ring(menu_background(&colors), dark().text);
        let label = self.texts.get(label);
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Button)
            .aria_label(label.clone())
            .flex()
            .items_center()
            .gap(px(11.))
            .flex_none()
            .h(px(38.))
            .px(px(10.))
            .rounded(px(7.))
            .text_color(color)
            .font_weight(FontWeight::MEDIUM)
            .child(icon)
            .child(label)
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
                Use::Free => button.hover(|button| button.bg(dark().hover)),
                Use::Off => button.aria_disabled(true),
            })
            .when(
                !matches!(use_now, Use::Off) || self.keeps_focus(),
                |button| {
                    button
                        .focusable()
                        .focus_visible(|button| button.shadow(around))
                },
            )
            .when(!matches!(use_now, Use::Off), |button| {
                button
                    .tab_stop(true)
                    .cursor_pointer()
                    .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx)))
            })
    }

    fn menu_notice(&self, notice: Notice, cx: &mut Context<Self>) -> Stateful<Div> {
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
            .when(is_on || self.keeps_focus(), |button| {
                button
                    .focusable()
                    .focus_visible(|button| button.shadow(ring(dark().notice, dark().text)))
            })
            .when(is_on, |button| {
                button
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(|button| button.opacity(0.9))
                    .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx)))
            })
    }
}

pub fn menu_background(colors: &Colors) -> Rgba {
    if colors.dark {
        colors.panel
    } else {
        colors.on_brand
    }
}
