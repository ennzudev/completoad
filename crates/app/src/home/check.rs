//! The part of Settings that checks the whole library, and says when that was and how it goes.

use completoad_core::{i18n::TextId, library::SyncState, moment::When};
use gpui::{Context, Div, div, prelude::*, px};

use super::{
    Action, Home, SavedKey,
    view::{Style, says_how_far},
};
use crate::{colors::Colors, shelf::progress_bar};

/// What can be said about it now.
enum Check {
    /// There is no store to ask.
    Off,
    /// How many games are done, and how many there are. `None` until Steam gives the list.
    Working(Option<(u32, u32)>),
    /// A sync that does not ask about every game goes first.
    Waiting,
    Halfway {
        left: u32,
        total: u32,
    },
    /// `None` if it never ended.
    Ready(Option<When>),
}

impl Home {
    pub(super) fn check(&self, cx: &mut Context<Self>) -> Div {
        let check = self.how_the_check_is();
        let (text, label, name, action) = match check {
            Check::Off => (
                Some(TextId::SettingsFullCheckOff),
                TextId::ButtonCheck,
                TextId::SettingsFullCheck,
                Action::Check,
            ),
            Check::Working(progress) => (
                progress.map(|(done, total)| TextId::SettingsFullCheckProgress { done, total }),
                TextId::ButtonChecking,
                TextId::SettingsFullCheckRunning,
                Action::Check,
            ),
            Check::Waiting => (
                Some(TextId::SettingsFullCheckWait),
                TextId::ButtonCheck,
                TextId::SettingsFullCheck,
                Action::Check,
            ),
            Check::Halfway { left, total } => (
                Some(TextId::SettingsFullCheckLeft { left, total }),
                TextId::ButtonContinue,
                TextId::SettingsFullCheckContinue,
                Action::Continue,
            ),
            Check::Ready(when) => (
                when.map(|when| TextId::SettingsFullCheckLast { when }),
                TextId::ButtonCheck,
                TextId::SettingsFullCheck,
                Action::Check,
            ),
        };
        let colors = Colors::of(cx);
        let bar = match check {
            Check::Working(progress) => {
                let done = progress.map_or(0., |(done, total)| done as f32 / total.max(1) as f32);
                let bar = progress_bar(done, px(6.), colors.line, colors.progress);
                let bar = bar.mt(px(10.)).max_w(px(340.));
                Some(says_how_far(bar, "check-progress", done))
            }
            _ => None,
        };
        let text = text.map(|text| {
            div()
                .mt(px(4.))
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(self.text(text))
        });
        let (id, _) = Action::Check.button();
        let button = self
            .button_that_says(id, label, action, Style::Quiet, cx)
            .aria_label(self.texts.get(name));
        self.row(
            TextId::SettingsFullCheck,
            Some(TextId::SettingsFullCheckDetail),
            [div().children(text).children(bar)],
            button,
            cx,
        )
    }

    fn how_the_check_is(&self) -> Check {
        if !self.uses_steam.is_on || matches!(self.key, SavedKey::Missing) {
            return Check::Off;
        }
        let SyncState {
            checking,
            left,
            total,
            ..
        } = self.last_sync;
        match &self.syncing {
            Some(syncing) if syncing.is_check => Check::Working(syncing.progress),
            Some(_) => Check::Waiting,
            None if checking && left > 0 => Check::Halfway { left, total },
            None => Check::Ready(self.last_check()),
        }
    }
}
