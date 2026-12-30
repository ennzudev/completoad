//! What the person can change.

use completoad_core::i18n::TextId;
use gpui::{Context, Div, FontWeight, Role, Stateful, div, prelude::*, px, relative};

use super::{
    Action, Home, SavedKey,
    key::KeyForm,
    notice::{Stopped, Trouble},
    view::{Style, cup},
};
use crate::{brand, colors::Colors};

/// Where a person says who can see their games.
pub const PRIVACY_PAGE: &str = "https://steamcommunity.com/my/edit/settings";

impl Home {
    pub(super) fn settings(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let content = div()
            .max_w(px(680.))
            .flex()
            .flex_col()
            .gap(px(34.))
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

    fn stores(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let needs_public_profile = matches!(
            self.stopped,
            Some(Stopped {
                trouble: Trouble::ProfilePrivate,
                ..
            })
        );
        let below = match &self.key_form {
            Some(form) => Some(self.key_form(form, cx)),
            None if needs_public_profile => Some(self.how_to_be_public(cx)),
            None => None,
        };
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
                    .children(below),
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
                    .max_w(px(437.))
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
