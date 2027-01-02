//! The menu while it is closed: a strip with its icons, what each one is called, and the notice that
//! opens beside it.

use std::{collections::HashMap, mem};

use completoad_core::i18n::TextId;
use gpui::{
    App, BoxShadow, Context, Deferred, Div, FocusHandle, FontWeight, Pixels, Stateful, Window,
    deferred, div, prelude::*, px, relative, rgba,
};

use super::{
    Action, Home, Screen,
    menu::{self, SEARCH_KEYS, Use, dark, menu_background},
    notice::Notice,
};
use crate::{
    brand::{self, Icon},
    colors::Colors,
};

/// The buttons that the system draws on top of it on macOS need more space.
pub const WIDTH: Pixels = if cfg!(target_os = "macos") {
    px(80.)
} else {
    px(60.)
};
/// How large each icon is, with the space around it.
pub const BUTTON: Pixels = px(40.);

const SYNC: &str = "menu-sync";
/// What can have the focus in a notice.
const IN_NOTICE: [&str; 2] = ["notice-button", "notice-hide"];

/// What the window remembers about the menu while it is closed, and what gives the focus to its
/// buttons, which are the same ones when it is open.
pub struct Strip {
    /// Everything in the menu is inside.
    pub menu: FocusHandle,
    handles: HashMap<&'static str, FocusHandle>,
    shows_notice: bool,
    /// Whether the last press was on the icon that closes the notice.
    pressed_icon: bool,
    /// The button under the cursor.
    under_cursor: Option<&'static str>,
}

impl Strip {
    pub fn new(cx: &App) -> Self {
        let buttons = [
            "menu-switch",
            "menu-search",
            "menu-shelf",
            "menu-pinned",
            SYNC,
            "menu-settings",
        ];
        let all = buttons.into_iter().chain(IN_NOTICE);
        Self {
            menu: cx.focus_handle(),
            handles: all.map(|id| (id, cx.focus_handle())).collect(),
            shows_notice: false,
            pressed_icon: false,
            under_cursor: None,
        }
    }

    pub fn handle(&self, id: &'static str) -> FocusHandle {
        self.handles[id].clone()
    }
}

impl Home {
    pub(super) fn strip(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let news = self.news();
        let is_pending = news.as_ref().map(|notice| notice.is_error);
        let notice = news.filter(|_| self.strip.shows_notice);

        let search = self.can_search(cx).then(|| {
            let (shortcut, keys) = SEARCH_KEYS;
            let shortcut = self.texts.get(shortcut);
            let name = self.texts.get(TextId::MenuSearch { shortcut });
            self.icon(Action::Search, name, Icon::Search, Use::Free, window, cx)
                .aria_keyshortcuts(keys)
        });
        let count = self.pinned.missing();
        let pinned = match count {
            0 => TextId::MenuPinned,
            _ => TextId::MenuPinnedLeft { count },
        };
        let [shelf, pinned, settings] = [
            (
                Action::ShowShelf,
                TextId::MenuShelf,
                Icon::Shelf,
                matches!(self.screen, Screen::Shelf),
            ),
            (
                Action::ShowPinned,
                pinned,
                Icon::Pinned,
                matches!(self.screen, Screen::Pinned),
            ),
            (
                Action::ShowSettings,
                TextId::MenuSettings,
                Icon::Settings,
                matches!(self.screen, Screen::Settings),
            ),
        ]
        .map(|(action, name, icon, is_current)| {
            let name = self.texts.get(name);
            self.icon(action, name, icon, self.use_of(is_current), window, cx)
        });
        let last = div()
            .w(BUTTON)
            .pt(px(8.))
            .border_t_1()
            .border_color(dark().line)
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.sync_icon(is_pending, window, cx))
            .child(settings);
        div()
            .w(WIDTH)
            .items_center()
            .gap(px(2.))
            .child(brand::toad(brand::Toad::Dark, 32.).mb(px(12.)))
            .child(self.switch_button(window, cx))
            .children(search)
            .child(shelf)
            .child(pinned)
            .child(div().flex_1())
            .child(last)
            .children(notice.map(|notice| self.floating_notice(notice, cx)))
    }

    fn icon(
        &self,
        action: Action,
        name: String,
        icon: Icon,
        use_now: Use,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (id, _) = action.button();
        let run = move |home: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            home.run(action, window, cx);
        };
        let button = self.bare_button(id, name.clone(), icon, use_now, run, cx);
        self.with_name(button, id, name, BUTTON, window, cx)
    }

    /// The one to sync. If there is something to tell, `is_error` says whether it is a problem, and
    /// then the button opens the notice.
    fn sync_icon(
        &self,
        is_error: Option<bool>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = self.name_of_sync();
        let Some(is_error) = is_error else {
            let (label, action, use_now) = self.use_of_sync();
            let label = self.texts.get(label);
            let run = move |home: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                home.run(action, window, cx);
            };
            let button = self.bare_button(SYNC, label.clone(), Icon::Sync, use_now, run, cx);
            return self
                .with_name(button, SYNC, name.clone(), BUTTON, window, cx)
                // It changes every minute, so it is not part of what a screen reader calls it.
                .when(name != label, |button| button.aria_description(name));
        };
        let run = Self::switch_notice;
        let button = self.bare_button(SYNC, name.clone(), Icon::Sync, Use::Free, run, cx);
        let (selector, color) = if is_error {
            ("menu-dot-error", dark().error)
        } else {
            ("menu-dot", Colors::of(cx).brand)
        };
        let dot = div()
            .debug_selector(|| selector.to_owned())
            .absolute()
            .top(px(5.))
            .right(px(5.))
            .size(px(12.))
            .rounded_full()
            .border_2()
            .border_color(menu_background(&Colors::of(cx)))
            .bg(color);
        self.with_name(button, SYNC, name, BUTTON, window, cx)
            .aria_expanded(self.strip.shows_notice)
            .capture_any_mouse_down(cx.listener(|home, _, _, _| {
                home.strip.pressed_icon = home.strip.shows_notice;
            }))
            .child(dot)
    }

    /// What the icon to sync says: what there is to tell, how far the sync is or when the last one
    /// was.
    fn name_of_sync(&self) -> String {
        if let Some(notice) = self.news() {
            return self.texts.get(notice.title);
        }
        let (label, action, _) = self.use_of_sync();
        let name = match &self.syncing {
            _ if action != Action::Sync => label,
            Some(syncing) => {
                let goes_through_all = syncing.is_check || self.last_sync.checked_at.is_none();
                match syncing.progress.filter(|_| goes_through_all) {
                    Some((done, total)) => TextId::MenuSyncingCount { done, total },
                    None => label,
                }
            }
            None => match self.last_synced() {
                Some(ago) => TextId::MenuSyncLast { ago },
                None => label,
            },
        };
        self.texts.get(name)
    }

    /// Makes a button of the menu a square that only says its name when someone looks at it.
    pub(super) fn with_name(
        &self,
        button: Stateful<Div>,
        id: &'static str,
        name: String,
        size: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let has_focus =
            self.strip.handle(id).is_focused(window) && window.last_input_was_keyboard();
        let is_named = has_focus || self.strip.under_cursor == Some(id);
        button
            .size(size)
            .justify_center()
            .on_hover(cx.listener(move |home, is_over: &bool, _, cx| {
                if *is_over {
                    home.strip.under_cursor = Some(id);
                } else if home.strip.under_cursor == Some(id) {
                    home.strip.under_cursor = None;
                }
                cx.notify();
            }))
            .when(is_named && !self.strip.shows_notice, |button| {
                button.child(name_beside(name, size))
            })
    }

    /// The same notice as in the open menu. It always has a button, because the icon that it takes
    /// the place of has one thing to do.
    fn floating_notice(&self, notice: Notice, cx: &mut Context<Self>) -> Deferred {
        let sync = (TextId::ButtonSync, Action::Sync);
        let notice = Notice {
            button: notice.button.or(Some(sync)),
            ..notice
        };
        let notice = self
            .menu_notice(notice, cx)
            .debug_selector(|| "floating-notice".to_owned())
            .absolute()
            .left(WIDTH + px(10.))
            .bottom(px(12.))
            .w(px(248.))
            .mt_0()
            .border_1()
            .border_color(dark().line)
            .shadow(vec![
                BoxShadow::new(px(0.), px(10.), rgba(0x00000066).into()).blur_radius(px(32.)),
            ])
            .occlude()
            .on_mouse_down_out(cx.listener(|home, _, _, cx| {
                // The icon closes it when the press ends. Without this it would open it again.
                if !mem::take(&mut home.strip.pressed_icon) {
                    home.strip.shows_notice = false;
                    cx.notify();
                }
            }));
        deferred(notice)
    }

    pub(super) fn has_floating_notice(&self) -> bool {
        self.strip.shows_notice
    }

    fn switch_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.shows_notice {
            return self.leave_notice(window, cx);
        }
        self.strip.shows_notice = true;
        self.strip.pressed_icon = false;
        window.focus(&self.strip.handle(IN_NOTICE[0]), cx);
        cx.notify();
    }

    /// Closes it because the person is done with it, and goes back to the icon.
    pub(super) fn leave_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_notice(window, cx);
        window.focus(&self.strip.handle(SYNC), cx);
    }

    /// Closes it, and only moves the focus if it was there.
    pub(super) fn close_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !mem::take(&mut self.strip.shows_notice) {
            return;
        }
        if IN_NOTICE
            .iter()
            .any(|id| self.strip.handles[id].is_focused(window))
        {
            window.focus(&self.strip.handle(SYNC), cx);
        }
        cx.notify();
    }

    /// Before the window is drawn: the notice may have nothing to tell anymore.
    pub(super) fn look_at_the_strip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.shows_notice && self.news().is_none() {
            self.close_notice(window, cx);
        }
    }

    /// Whether the focus is in the icon to sync of the closed menu, which is there whatever it does.
    pub(super) fn strip_keeps_focus(&self, window: &Window, cx: &App) -> bool {
        self.has_menu() && !menu::is_open(cx) && self.strip.handles[SYNC].is_focused(window)
    }
}

/// What a button says, at its right and on top of the screen.
fn name_beside(name: String, button: Pixels) -> Deferred {
    let selector = format!("name {name}");
    let name = div()
        .debug_selector(|| selector)
        .flex_none()
        .px(px(10.))
        .py(px(6.))
        .rounded(px(7.))
        .border_1()
        .border_color(dark().line)
        .bg(dark().notice)
        .shadow(vec![
            BoxShadow::new(px(0.), px(4.), rgba(0x00000044).into()).blur_radius(px(14.)),
        ])
        .text_color(dark().text)
        .text_size(px(14.))
        .line_height(relative(1.3))
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(name);
    let place = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(button + px(14.))
        .flex()
        .items_center();
    deferred(place.child(name))
}
