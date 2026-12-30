//! The desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use completoad_core::i18n::{TextId, Texts};
use gpui::{
    App, Context, Rgba, TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions,
    div, prelude::*, px, rgb, size,
};

fn main() {
    gpui_platform::application().run(open_home);
}

fn open_home(cx: &mut App) {
    let texts = Texts::for_tag(&language_tag(
        std::env::var("COMPLETOAD_LANG").ok(),
        sys_locale::get_locale(),
    ));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(960.), px(640.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(texts.get(TextId::AppName).into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| Home::new(texts, window, cx))
    });

    // Without a window there is nothing to close, so the process would never end.
    cx.spawn(async move |_| {
        if let Err(error) = window.await {
            eprintln!("Could not open the window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
    cx.activate(true);
}

/// `COMPLETOAD_LANG` replaces the language of the system, to preview a translation.
fn language_tag(preview: Option<String>, system: Option<String>) -> String {
    preview
        .filter(|tag| !tag.is_empty())
        .or(system)
        .unwrap_or_default()
}

struct Home {
    texts: Texts,
}

impl Home {
    fn new(texts: Texts, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self { texts }
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::for_appearance(window.appearance());

        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(colors.background)
            .text_color(colors.text)
            .child(div().text_3xl().child(self.texts.get(TextId::AppName)))
            .child(self.texts.get(TextId::LibraryEmpty))
    }
}

struct Colors {
    background: Rgba,
    text: Rgba,
}

impl Colors {
    fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self {
                background: rgb(0xfbfef2),
                text: rgb(0x12301f),
            },
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self {
                background: rgb(0x0c2115),
                text: rgb(0xf1fbdc),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_preview_language_counts_as_not_set() {
        let tag = |preview: Option<&str>| {
            language_tag(preview.map(str::to_owned), Some("es-MX".to_owned()))
        };
        assert_eq!(tag(Some("fr")), "fr");
        assert_eq!(tag(None), "es-MX");
        assert_eq!(tag(Some("")), "es-MX");
    }
}
