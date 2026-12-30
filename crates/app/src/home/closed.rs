//! What takes the whole window when the library does not open, with a way out.

use completoad_core::i18n::TextId;
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, relative};

use super::{
    Action, Home, Screen,
    view::{Style, accessible},
};
use crate::{
    brand,
    colors::Colors,
    data::{self, Problem},
};

/// Where the newest version of the app is.
pub const NEW_VERSION: &str = "https://github.com/ennzudev/completoad/releases/latest";

pub struct Closed {
    pub problem: Problem,
    /// It is trying to open the library again.
    pub opening: bool,
}

impl Home {
    pub(super) fn open_again(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Screen::Closed(closed) = &mut self.screen else {
            return;
        };
        if closed.opening {
            return;
        }
        closed.opening = true;
        cx.notify();
        let folder = self.folder.clone();
        let library = cx.background_spawn(async move { data::open_library(folder.as_deref()) });
        self.work = cx.spawn_in(window, async move |home, cx| {
            let library = library.await;
            let _ = home.update_in(cx, |home, window, cx| home.opened(library, window, cx));
        });
    }

    pub(super) fn open_folder(&self, cx: &Context<Self>) {
        if let Some(folder) = &self.folder {
            cx.open_with_system(folder);
        }
    }

    pub(super) fn closed(&self, closed: &Closed, colors: &Colors, cx: &mut Context<Self>) -> Div {
        let (title, detail) = match closed.problem {
            Problem::TooNew => (TextId::LibraryTooNew, TextId::LibraryTooNewDetail),
            Problem::Unavailable => (TextId::LibraryUnavailable, TextId::LibraryUnavailableDetail),
        };
        let folder = match closed.problem {
            Problem::TooNew => None,
            Problem::Unavailable => self.folder.as_ref(),
        };
        let path = folder.map(|folder| {
            div()
                .self_start()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(6.))
                .bg(colors.panel)
                .font_family(brand::PATH_FONT)
                .text_size(px(14.))
                .line_height(relative(1.4))
                .child(accessible(folder.display().to_string()))
        });
        let buttons = div().mt(px(10.)).flex().flex_wrap().gap(px(8.));
        let buttons = match closed.problem {
            Problem::TooNew => buttons
                .child(self.button(Action::Download, Style::Main, colors, cx))
                .child(self.button(Action::Quit, Style::Quiet, colors, cx)),
            Problem::Unavailable => {
                let open_again = if closed.opening {
                    Style::Off
                } else {
                    Style::Main
                };
                buttons
                    .child(self.button(Action::OpenAgain, open_again, colors, cx))
                    .children(
                        folder.map(|_| self.button(Action::OpenFolder, Style::Quiet, colors, cx)),
                    )
            }
        };
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(14.))
            .px(px(72.))
            .pt(px(36.))
            .pb(px(60.))
            .child(
                brand::logo(colors.dark)
                    .absolute()
                    .left(px(24.))
                    .top(px(16.)),
            )
            .child(
                self.title(title)
                    .font_family(brand::TITLE_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(38.))
                    .line_height(relative(1.12))
                    // Two lines of a similar length.
                    .max_w(px(395.)),
            )
            .child(
                self.with_bold_words(detail, colors.text)
                    .max_w(px(538.))
                    .text_size(px(16.))
                    .text_color(colors.muted),
            )
            .children(path)
            .child(buttons)
    }
}
