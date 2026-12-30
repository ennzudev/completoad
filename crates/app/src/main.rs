//! The desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{error::Error, ffi::OsString, fs, path::PathBuf};

use completoad_core::{
    i18n::{TextId, Texts},
    library::{self, Library},
};
use gpui::{
    App, Context, Rgba, TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions,
    div, prelude::*, px, rgb, size,
};

/// The folder in the data folder of the system. A build under development has its own, because it
/// can leave the library in a version that the released app does not open.
const DATA_FOLDER: &str = if cfg!(debug_assertions) {
    "Completoad Dev"
} else {
    "Completoad"
};

const LIBRARY_FILE: &str = "library.db";

fn main() {
    gpui_platform::application().run(open_home);
}

fn open_home(cx: &mut App) {
    let texts = Texts::for_tag(&language_tag(
        std::env::var("COMPLETOAD_LANG").ok(),
        sys_locale::get_locale(),
    ));
    let library = library_text(open_library(data_folder(
        std::env::var_os("COMPLETOAD_DATA_DIR"),
        dirs::data_local_dir(),
    )));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(960.), px(640.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(texts.get(TextId::AppName).into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let window = cx.open_window(options, move |window, cx| {
        cx.new(|cx| Home::new(texts, library, window, cx))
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

/// `COMPLETOAD_DATA_DIR` replaces the folder where the app keeps its data.
fn data_folder(chosen: Option<OsString>, system: Option<PathBuf>) -> Option<PathBuf> {
    chosen
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .or_else(|| system.map(|folder| folder.join(DATA_FOLDER)))
}

fn open_library(folder: Option<PathBuf>) -> Result<Library, Box<dyn Error>> {
    let folder = folder.ok_or("the system does not say where to keep the data of an app")?;
    fs::create_dir_all(&folder)?;
    Ok(Library::open(&folder.join(LIBRARY_FILE))?)
}

/// What the window says about the library.
fn library_text(opened: Result<Library, Box<dyn Error>>) -> TextId {
    let Err(error) = opened else {
        return TextId::LibraryEmpty;
    };
    eprintln!("Could not open the library: {error}");
    match error.downcast_ref() {
        Some(library::Error::TooNew) => TextId::LibraryTooNew,
        _ => TextId::LibraryUnavailable,
    }
}

struct Home {
    texts: Texts,
    library: TextId,
}

impl Home {
    fn new(texts: Texts, library: TextId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self { texts, library }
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
            .child(self.texts.get(self.library))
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
    use std::path::Path;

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

    #[test]
    fn an_empty_data_folder_counts_as_not_set() {
        let folder = |chosen: Option<&str>| {
            data_folder(chosen.map(OsString::from), Some(PathBuf::from("system")))
        };
        let default = Some(PathBuf::from("system").join(DATA_FOLDER));
        assert_eq!(folder(Some("chosen")), Some(PathBuf::from("chosen")));
        assert_eq!(folder(None), default);
        assert_eq!(folder(Some("")), default);
    }

    #[test]
    fn a_library_that_opens_has_no_games_yet() {
        let data = tempfile::tempdir().unwrap();
        // The app creates the folder.
        let folder = data.path().join("one").join("two");
        let opened = open_library(Some(folder.clone()));
        assert!(opened.is_ok(), "{opened:?}");
        assert_eq!(library_text(opened), TextId::LibraryEmpty);
        assert!(folder.join(LIBRARY_FILE).is_file());
    }

    #[test]
    fn a_library_from_a_newer_version_asks_to_update_the_app() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), USER_VERSION, 1_000);

        let opened = open_library(Some(data.path().to_owned()));
        assert_eq!(library_text(opened), TextId::LibraryTooNew);
    }

    #[test]
    fn a_database_of_another_program_does_not_open() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), APPLICATION_ID, 1);

        let opened = open_library(Some(data.path().to_owned()));
        assert_eq!(library_text(opened), TextId::LibraryUnavailable);
    }

    // Where SQLite keeps each number in the file: https://sqlite.org/fileformat.html
    const USER_VERSION: usize = 60;
    const APPLICATION_ID: usize = 68;

    /// Creates a library in a folder and changes one of the numbers above.
    fn library_with(folder: &Path, position: usize, value: u32) {
        open_library(Some(folder.to_owned())).unwrap();
        let file = folder.join(LIBRARY_FILE);
        let mut bytes = fs::read(&file).unwrap();
        bytes[position..position + 4].copy_from_slice(&value.to_be_bytes());
        fs::write(&file, bytes).unwrap();
    }

    #[test]
    fn any_other_problem_says_that_the_library_did_not_open() {
        let data = tempfile::tempdir().unwrap();
        let text = |folder: Option<PathBuf>| library_text(open_library(folder));

        fs::write(data.path().join(LIBRARY_FILE), "Not a library.").unwrap();
        assert_eq!(
            text(Some(data.path().to_owned())),
            TextId::LibraryUnavailable,
            "the file is not a library"
        );
        assert_eq!(
            text(Some(data.path().join(LIBRARY_FILE))),
            TextId::LibraryUnavailable,
            "the folder is a file"
        );
        assert_eq!(text(None), TextId::LibraryUnavailable, "there is no folder");
    }
}
