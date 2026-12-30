//! The desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod colors;
mod home;
mod text_field;

use std::{error::Error, ffi::OsString, fs, path, path::PathBuf, sync::Arc, thread};

use completoad_core::{
    i18n::{TextId, Texts},
    library::{self, Library},
    steam::Http,
};
use gpui::{App, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

use home::{Connection, Home, Overview};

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
    cx.bind_keys(home::key_bindings());
    cx.bind_keys(text_field::key_bindings());

    let texts = Texts::for_tag(&language_tag(
        std::env::var("COMPLETOAD_LANG").ok(),
        sys_locale::get_locale(),
    ));
    let folder = data_folder(
        std::env::var_os("COMPLETOAD_DATA_DIR"),
        dirs::data_local_dir(),
    );
    let connection = Connection {
        transport: Arc::new(Http::new()),
        sleep: thread::sleep,
        credential: credential(folder.as_deref()),
    };
    let window_size = size(px(960.), px(640.));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, window_size, cx)),
        window_min_size: Some(window_size),
        titlebar: Some(TitlebarOptions {
            title: Some(texts.get(TextId::AppName).into()),
            ..Default::default()
        }),
        ..Default::default()
    };

    let library = cx.background_spawn(async move { open_library(folder).map_err(|e| reason(&*e)) });
    cx.spawn(async move |cx| {
        let library = library.await;
        let window = cx
            .update(|cx| {
                cx.open_window(options, move |window, cx| {
                    cx.new(|cx| Home::new(texts, library, connection, window, cx))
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

/// The name of the Steam key in the password store of the system. Each data folder has its own, so
/// a test or a build under development never uses the key of the released app.
fn credential(folder: Option<&path::Path>) -> String {
    let folder = folder.map(|folder| path::absolute(folder).unwrap_or_else(|_| folder.to_owned()));
    format!(
        "completoad:steam:{}",
        folder.unwrap_or_default().to_string_lossy()
    )
}

fn open_library(folder: Option<PathBuf>) -> Result<(Library, Overview), Box<dyn Error>> {
    let folder = folder.ok_or("the system does not say where to keep the data of an app")?;
    fs::create_dir_all(&folder)?;
    let library = Library::open(&folder.join(LIBRARY_FILE))?;
    let overview = Overview::read(&library)?;
    Ok((library, overview))
}

/// What the window says when the library does not open.
fn reason(error: &(dyn Error + 'static)) -> TextId {
    eprintln!("Could not open the library: {error}");
    match error.downcast_ref() {
        Some(library::Error::TooNew) => TextId::LibraryTooNew,
        _ => TextId::LibraryUnavailable,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use completoad_core::steam::{Failure, Request, Response, Transport};
    use gpui::TestAppContext;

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
    fn each_data_folder_has_its_own_key() {
        let of = |folder: &str| credential(Some(Path::new(folder)));
        assert_ne!(of("one"), of("two"));
        assert_eq!(of("one"), of("./one"));
        assert!(Path::new(of("one").trim_start_matches("completoad:steam:")).is_absolute());
    }

    /// No test uses the network, and this one does not even connect.
    struct NoSteam;

    impl Transport for NoSteam {
        fn send(&self, request: &Request<'_>) -> Result<Response, Failure> {
            panic!("nobody expected {}", request.path);
        }
    }

    #[gpui::test]
    fn a_library_that_opens_has_no_games_yet(cx: &mut TestAppContext) {
        let data = tempfile::tempdir().unwrap();
        // The app creates the folder.
        let folder = data.path().join("one").join("two");
        let library = open_library(Some(folder.clone())).map_err(|error| error.to_string());
        assert!(library.is_ok(), "{:?}", library.err());
        assert!(folder.join(LIBRARY_FILE).is_file());

        let library = library.map_err(|_| TextId::LibraryUnavailable);
        let (_home, mut cx) = home::tests::open(cx, library, Arc::new(NoSteam));
        let shown = home::tests::shown(&mut cx);
        let title = Texts::for_tag("en").get(TextId::ConnectTitle);
        assert!(shown.contains(&title), "{shown:?}");
    }

    /// What the window says if the library does not open.
    fn problem(folder: Option<PathBuf>) -> Option<TextId> {
        open_library(folder).err().map(|error| reason(&*error))
    }

    #[test]
    fn a_library_from_a_newer_version_asks_to_update_the_app() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), USER_VERSION, 1_000);

        let problem = problem(Some(data.path().to_owned()));
        assert_eq!(problem, Some(TextId::LibraryTooNew));
    }

    #[test]
    fn a_database_of_another_program_does_not_open() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), APPLICATION_ID, 1);

        let problem = problem(Some(data.path().to_owned()));
        assert_eq!(problem, Some(TextId::LibraryUnavailable));
    }

    // Where SQLite keeps each number in the file: https://sqlite.org/fileformat.html
    const USER_VERSION: usize = 60;
    const APPLICATION_ID: usize = 68;

    /// Creates a library in a folder and changes one of the numbers above.
    fn library_with(folder: &Path, position: usize, value: u32) {
        assert_eq!(problem(Some(folder.to_owned())), None);
        let file = folder.join(LIBRARY_FILE);
        let mut bytes = fs::read(&file).unwrap();
        bytes[position..position + 4].copy_from_slice(&value.to_be_bytes());
        fs::write(&file, bytes).unwrap();
    }

    #[test]
    fn any_other_problem_says_that_the_library_did_not_open() {
        let data = tempfile::tempdir().unwrap();
        fs::write(data.path().join(LIBRARY_FILE), "Not a library.").unwrap();
        assert_eq!(
            problem(Some(data.path().to_owned())),
            Some(TextId::LibraryUnavailable),
            "the file is not a library"
        );
        assert_eq!(
            problem(Some(data.path().join(LIBRARY_FILE))),
            Some(TextId::LibraryUnavailable),
            "the folder is a file"
        );
        assert_eq!(
            problem(None),
            Some(TextId::LibraryUnavailable),
            "there is no folder"
        );
    }
}
