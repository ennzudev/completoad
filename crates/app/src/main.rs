//! The desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod brand;
mod colors;
mod covers;
mod data;
mod detail;
mod home;
mod pinned;
mod rows;
mod scrollbar;
mod search;
mod shelf;
mod text_field;
mod title_bar;

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use completoad_core::{
    i18n::{TextId, Texts},
    library::Timestamp,
    moment::TimeZone,
    steam::Http,
};
use gpui::{
    App, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, point, prelude::*, px,
    size,
};

use colors::Colors;
use home::{Connection, Cut, Home};

fn main() {
    gpui_platform::application().run(open_home);
}

fn open_home(cx: &mut App) {
    cx.bind_keys(home::key_bindings());
    cx.bind_keys(search::key_bindings());
    cx.bind_keys(text_field::key_bindings());
    brand::add_fonts(cx);

    let texts = Texts::for_tag(&language_tag(
        std::env::var("COMPLETOAD_LANG").ok(),
        sys_locale::get_locale(),
    ));
    let folder = data::data_folder(
        std::env::var_os("COMPLETOAD_DATA_DIR"),
        dirs::data_local_dir(),
    );
    let http = Arc::new(Http::new());
    let connection = Connection {
        transport: http.clone(),
        covers: http,
        sleep: Cut::sleep,
        now,
        zone: TimeZone::system,
        credential: data::credential(folder.as_deref()),
    };
    let window_size = size(px(960.), px(640.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
        window_min_size: Some(window_size),
        titlebar: Some(TitlebarOptions {
            title: Some(texts.get(TextId::AppName).into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };

    let library = cx.background_spawn({
        let folder = folder.clone();
        async move { data::open_library(folder.as_deref()) }
    });
    cx.spawn(async move |cx| {
        let library = library.await;
        let window = cx
            .update(|cx| {
                if let Ok(opened) = &library {
                    // Before there is a window, so that it does not change in front of the person.
                    Colors::use_theme(opened.theme, cx);
                }
                cx.open_window(options, move |window, cx| {
                    cx.new(|cx| Home::new(texts, library, folder, connection, window, cx))
                })
            })
            .await;
        // Without a window there is nothing to close, so the process would never end.
        if let Err(error) = window {
            eprintln!("Could not open the window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
    cx.activate(true);
}

fn now() -> Timestamp {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Timestamp(now.map_or(0, |now| now.as_secs().cast_signed()))
}

/// `COMPLETOAD_LANG` replaces the language of the system, to preview a translation.
fn language_tag(preview: Option<String>, system: Option<String>) -> String {
    preview
        .filter(|tag| !tag.is_empty())
        .or(system)
        .unwrap_or_default()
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
