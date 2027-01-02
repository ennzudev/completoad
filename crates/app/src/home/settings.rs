//! What the person can change.

use std::{mem, path::Path};

use completoad_core::{
    i18n::TextId,
    library::{self, Library, Store, Theme},
};
use gpui::{
    Context, Div, FontWeight, Pixels, Role, Stateful, Task, Toggled, Window, div, prelude::*, px,
};

use super::{
    Action, Home, SavedKey,
    key::KeyForm,
    notice::{Stopped, Trouble},
    view::{self, Style, cup, ring, section_title},
};
use crate::{colors::Colors, data};

/// Where a person says who can see their games.
pub const PRIVACY_PAGE: &str = "https://steamcommunity.com/my/edit/settings";

/// A text that explains something does not go through the whole row.
const DETAIL_WIDTH: Pixels = px(465.);

/// Something that the person can turn on and off.
#[derive(Clone, Copy)]
pub struct Switch {
    pub is_on: bool,
    /// Whether it is only for now, because the library did not take it.
    pub not_saved: bool,
}

impl Switch {
    pub fn new(is_on: bool) -> Self {
        Self {
            is_on,
            not_saved: false,
        }
    }
}

impl Home {
    pub(super) fn settings(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let content = div()
            .max_w(px(680.))
            .flex()
            .flex_col()
            .gap(px(42.))
            .child(self.appearance(cx))
            .child(self.automatic(cx))
            .child(self.stores(cx));
        div()
            .id("settings")
            .size_full()
            .overflow_y_scroll()
            .px(px(36.))
            .pt(px(4.))
            .pb(px(48.))
            .child(content)
    }

    fn section_title(&self, title: TextId) -> Stateful<Div> {
        let title = self.texts.get(title);
        section_title(title.clone())
            .id(title.clone())
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title)
    }

    /// Changes the colors now.
    pub(super) fn choose_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        Colors::use_theme(theme, cx);
        cx.notify();
        self.save(
            move |library| library.save_theme(theme),
            |home, not_saved| home.theme_not_saved = not_saved,
            cx,
        );
    }

    /// Turning it off does not end the sync that is working.
    pub(super) fn sync_alone(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.syncs_on_its_own.is_on = is_on;
        cx.notify();
        self.save(
            move |library| library.save_syncs_on_its_own(is_on),
            |home, not_saved| home.syncs_on_its_own.not_saved = not_saved,
            cx,
        );
        self.sync_if_it_is_time(window, cx);
    }

    /// While it is off, nothing asks Steam for anything, unless the person checks a new key.
    pub(super) fn use_steam(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.uses_steam.is_on = is_on;
        self.images
            .update(cx, |images, cx| images.use_server(is_on, cx));
        cx.notify();
        self.save(
            move |library| library.save_uses(Store::Steam, is_on),
            |home, not_saved| home.uses_steam.not_saved = not_saved,
            cx,
        );
        if !is_on {
            self.cut_sync();
        }
        self.syncs_next = is_on;
        if self.library.is_some() {
            self.go_on(window, cx);
        }
    }

    /// Stops saying that the games of the notice are incomplete, until there is another one. If they
    /// could not be hidden before, it tries again with the same ones.
    pub(super) fn hide_incomplete(&mut self, cx: &mut Context<Self>) {
        let games = self.not_hidden.take();
        let games = games.unwrap_or_else(|| self.incomplete.clone());
        self.hidden.extend(games.iter().cloned());
        self.leave_hidden();
        cx.notify();
        let to_hide = games.clone();
        self.save(
            move |library| library.hide_incomplete(Store::Steam, &to_hide),
            |home, not_saved| {
                if not_saved {
                    home.hidden.retain(|game| !games.contains(game));
                    home.not_hidden = Some(games);
                } else {
                    home.not_hidden = None;
                }
            },
            cx,
        );
    }

    /// The notice does not come back until there is a game that the person has not hidden.
    pub(super) fn leave_hidden(&mut self) {
        if self
            .incomplete
            .iter()
            .all(|game| self.hidden.contains(game))
        {
            self.last_sync.hidden = self.last_sync.incomplete;
        }
    }

    /// Saves something even if a sync has the library, and then says whether it could not.
    pub(super) fn save(
        &mut self,
        save: impl FnOnce(&mut Library) -> Result<(), library::Error> + Send + 'static,
        then: impl FnOnce(&mut Self, bool) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.in_library(
            |folder| data::save(folder, save),
            |home, result, _| {
                if let Err(error) = &result {
                    eprintln!("Could not save what the person chose: {error}");
                }
                then(home, result.is_err());
            },
            cx,
        );
    }

    /// Uses the library through another connection, one thing after the other. So the last one that
    /// the person chose is the one that stays, and who reads finds everything that they chose.
    pub(super) fn in_library<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&Path) -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let before = mem::replace(&mut self.saving, Task::ready(()));
        self.saving = cx.spawn(async move |home, cx| {
            before.await;
            let work = async move { work(&folder) };
            let result = cx.background_executor().spawn(work).await;
            let _ = home.update(cx, |home, cx| {
                then(home, result, cx);
                cx.notify();
            });
        });
    }

    fn appearance(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let label = self.texts.get(TextId::SettingsTheme);
        let themes = [Theme::Light, Theme::Dark, Theme::System];
        let themes = div()
            .id("themes")
            .role(Role::RadioGroup)
            .aria_label(label)
            .flex_none()
            .flex()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(9.))
            .bg(colors.panel)
            .children(themes.map(|theme| self.theme_button(theme, cx)));
        div()
            .child(self.section_title(TextId::SettingsAppearance))
            .child(self.row(
                TextId::SettingsTheme,
                None,
                self.not_saved("theme-problem", self.theme_not_saved, cx),
                themes,
                cx,
            ))
    }

    fn automatic(&self, cx: &mut Context<Self>) -> Div {
        let label = self.texts.get(TextId::SettingsAutoSync);
        let switch = self.switch(self.syncs_on_its_own, Action::SwitchAutoSync, label, cx);
        div()
            .child(self.section_title(TextId::SettingsSync))
            .child(self.row(
                TextId::SettingsAutoSync,
                Some(TextId::SettingsAutoSyncDetail),
                self.not_saved("auto-sync-problem", self.syncs_on_its_own.not_saved, cx),
                switch,
                cx,
            ))
            .child(self.check(cx))
    }

    /// Something that the person can change: what it is at the left, and how at the right.
    pub(super) fn row(
        &self,
        title: TextId,
        detail: Option<TextId>,
        below: impl IntoIterator<Item = impl IntoElement>,
        control: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let colors = Colors::of(cx);
        let detail = detail.map(|detail| {
            div()
                .max_w(DETAIL_WIDTH)
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(self.text(detail))
        });
        div()
            .py(px(16.))
            .border_b_1()
            .border_color(colors.line)
            .flex()
            .items_center()
            .gap(px(18.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.text(title)),
                    )
                    .children(detail)
                    .children(below),
            )
            .child(control)
    }

    /// Says that what the person chose is only for now, if it is.
    fn not_saved(
        &self,
        id: &'static str,
        not_saved: bool,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        not_saved.then(|| view::not_saved(id, &self.texts, &Colors::of(cx)))
    }

    fn switch(
        &self,
        switch: Switch,
        action: Action,
        label: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let (id, _) = action.button();
        let knob = div()
            .size(px(18.))
            .rounded(px(9.))
            .bg(colors.background)
            .when(switch.is_on, |knob| knob.ml(px(18.)));
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::Switch)
            .aria_label(label)
            .aria_toggled(if switch.is_on {
                Toggled::True
            } else {
                Toggled::False
            })
            .focusable()
            .tab_stop(true)
            .flex_none()
            .w(px(42.))
            .h(px(24.))
            .p(px(3.))
            .rounded(px(12.))
            .bg(if switch.is_on {
                colors.progress
            } else {
                colors.muted
            })
            .cursor_pointer()
            .focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
            .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx)))
            .child(knob)
    }

    fn theme_button(&self, theme: Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let action = Action::ChooseTheme(theme);
        let (id, label) = action.button();
        let label = self.texts.get(label);
        let is_chosen = theme == self.theme;
        div()
            .id(id)
            .debug_selector(|| id.to_owned())
            .role(Role::RadioButton)
            .aria_label(label.clone())
            .aria_toggled(if is_chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .focusable()
            .tab_stop(true)
            .px(px(11.))
            .py(px(5.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|button| {
                if is_chosen {
                    button
                        .bg(colors.background)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    button
                        .text_color(colors.muted)
                        .font_weight(FontWeight::MEDIUM)
                        .hover(|button| button.text_color(colors.text))
                }
            })
            .focus_visible(|button| button.shadow(ring(colors.panel, colors.text)))
            .on_click(cx.listener(move |home, _, window, cx| home.run(action, window, cx)))
            .child(label)
    }

    fn stores(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let needs_public_profile = self.uses_steam.is_on
            && matches!(
                self.stopped,
                Some(Stopped {
                    trouble: Trouble::ProfilePrivate,
                    ..
                })
            );
        let how_to_be_public = needs_public_profile.then(|| self.how_to_be_public(cx));
        let key_form = self.key_form.as_ref().map(|form| self.key_form(form, cx));
        div()
            .child(self.section_title(TextId::SettingsStores))
            .child(
                div()
                    .py(px(16.))
                    .border_b_1()
                    .border_color(colors.line)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(self.steam(cx))
                    .children(how_to_be_public)
                    .children(key_form),
            )
    }

    fn steam(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let about = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.text(TextId::StoreSteam)),
            )
            .child(
                self.with_bold_words(self.about_steam(), colors.error)
                    .max_w(DETAIL_WIDTH)
                    .text_size(px(14.))
                    .text_color(colors.muted),
            )
            .children(self.not_saved("use-steam-problem", self.uses_steam.not_saved, cx));
        let row = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(cup(26., &colors))
            .child(about);
        let button = |action, cx: &mut _| self.button(action, Style::Quiet, cx);
        match self.key {
            SavedKey::Missing => row.child(button(Action::OpenConnect, cx)),
            _ => {
                let store = self.texts.get(TextId::StoreSteam);
                let sync = if self.uses_steam.is_on {
                    let store = store.clone();
                    button(Action::Sync, cx)
                        .aria_label(self.texts.get(TextId::StoreSync { store }))
                        .into_any_element()
                } else {
                    // The space stays.
                    div().into_any_element()
                };
                let label = self.texts.get(TextId::StoreUse { store });
                row.child(button(Action::ChangeKey, cx))
                    .child(sync)
                    .child(self.switch(self.uses_steam, Action::SwitchSteam, label, cx))
            }
        }
    }

    /// The box that goes under what Settings says about Steam.
    fn box_below() -> Div {
        div().ml(px(44.)).p(px(16.)).rounded(px(9.))
    }

    fn key_form(&self, form: &KeyForm, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let below = div()
            .id("key-problem")
            .mt(px(6.))
            .min_h(px(21.))
            .max_w(DETAIL_WIDTH)
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM);
        let below = if form.checking {
            below
                .role(Role::Status)
                .text_color(colors.muted)
                .child(self.text(TextId::ConnectChecking))
        } else {
            below.role(Role::Alert).text_color(colors.error).children(
                form.problem
                    .clone()
                    .map(|problem| self.with_bold_words(problem, colors.error)),
            )
        };
        Self::box_below()
            .bg(colors.panel)
            .child(
                div()
                    .mb(px(6.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.text(TextId::SettingsNewKey)),
            )
            .child(self.new_key_field.clone())
            .child(below)
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(self.button(Action::SaveKey, Style::Main, cx))
                    .child(self.button(Action::CloseKeyForm, Style::Plain, cx))
                    .child(self.button(Action::GetKey, Style::Plain, cx)),
            )
    }

    fn how_to_be_public(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        Self::box_below()
            .bg(colors.panel)
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(colors.muted)
                    .child(self.text(TextId::SettingsPrivateNext)),
            )
            .child(self.button(Action::OpenPrivacy, Style::Main, cx))
    }
}
