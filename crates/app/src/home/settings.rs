//! What the person can change.

use std::mem;

use completoad_core::{i18n::TextId, library::Theme};
use gpui::{
    Context, Div, FontWeight, Role, Stateful, Task, Toggled, div, prelude::*, px, relative,
};

use super::{
    Action, Home, SavedKey,
    key::KeyForm,
    notice::{Stopped, Trouble},
    view::{Style, cup, ring},
};
use crate::{brand, colors::Colors, data};

/// Where a person says who can see their games.
pub const PRIVACY_PAGE: &str = "https://steamcommunity.com/my/edit/settings";

impl Home {
    pub(super) fn settings(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let content = div()
            .max_w(px(680.))
            .flex()
            .flex_col()
            .gap(px(34.))
            .child(self.appearance(cx))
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
        div()
            .id(title.clone())
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title.clone())
            .font_family(brand::TITLE_FONT)
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(21.))
            .line_height(relative(1.2))
            .child(title)
    }

    /// Changes the colors now, and saves them even if a sync has the library.
    pub(super) fn choose_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        Colors::use_theme(theme, cx);
        cx.notify();
        let Some(folder) = self.folder.clone() else {
            return;
        };
        // In order, so the last one that the person chose is the one that stays.
        let before = mem::replace(&mut self.saving_theme, Task::ready(()));
        self.saving_theme = cx.spawn(async move |home, cx| {
            before.await;
            let save = async move { data::save_theme(&folder, theme) };
            let result = cx.background_executor().spawn(save).await;
            let _ = home.update(cx, |home, cx| {
                if let Err(error) = &result {
                    eprintln!("Could not save the theme: {error}");
                }
                home.theme_not_saved = result.is_err();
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
        let problem = self.theme_not_saved.then(|| {
            let text = self.with_bold_words(TextId::ProblemLibraryNotSaved, colors.error);
            div()
                .id("theme-problem")
                .role(Role::Alert)
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(text)
        });
        div()
            .child(self.section_title(TextId::SettingsAppearance))
            .child(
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
                                    .child(self.text(TextId::SettingsTheme)),
                            )
                            .children(problem),
                    )
                    .child(themes),
            )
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
        let needs_public_profile = matches!(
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
                    .max_w(px(465.))
                    .text_size(px(14.))
                    .text_color(colors.muted),
            );
        let row = div()
            .flex()
            .items_center()
            .gap(px(18.))
            .child(cup(26., &colors))
            .child(about);
        let button = |action, cx: &mut _| self.button(action, Style::Quiet, cx);
        match self.key {
            SavedKey::Missing => row.child(button(Action::OpenConnect, cx)),
            _ => row
                .child(button(Action::ChangeKey, cx))
                .child(button(Action::Sync, cx)),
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
            .max_w(px(465.))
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
