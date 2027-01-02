//! Where the app keeps its data, and what happens when it opens it.

use std::{
    error::Error,
    ffi::OsString,
    fs,
    path::{self, Path, PathBuf},
    sync::Arc,
};

use completoad_core::{
    covers::Covers,
    detail::Detail,
    library::{self, Library, Store, SyncState, Theme},
    pinned::Pinned,
    search::Search,
    shelf::Shelf,
};

/// The folder in the data folder of the system. A build under development has its own, because it
/// can leave the library in a version that the released app does not open.
const DATA_FOLDER: &str = if cfg!(debug_assertions) {
    "Completoad Dev"
} else {
    "Completoad"
};

const LIBRARY_FILE: &str = "library.db";

/// Why the library did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A newer version of the app has already used it.
    TooNew,
    Unavailable,
}

/// What the window needs to work.
pub struct Opened {
    pub library: Library,
    pub contents: Contents,
    pub pinned: Pinned,
    pub theme: Theme,
    pub syncs_on_its_own: bool,
    pub uses_steam: bool,
    pub menu_is_open: bool,
    pub covers: Arc<Covers>,
}

/// What the window shows of the library.
pub struct Contents {
    pub shelf: Shelf,
    pub last_sync: SyncState,
    /// The ids of the games that `last_sync` counts as incomplete.
    pub incomplete: Vec<String>,
}

impl Contents {
    pub fn read(library: &Library) -> Result<Self, library::Error> {
        let incomplete = library.incomplete_games()?.into_iter();
        let of_steam = incomplete.filter(|(store, _)| *store == Store::Steam);
        Ok(Self {
            shelf: Shelf::read(library)?,
            last_sync: library.sync_state(Store::Steam)?,
            incomplete: of_steam.map(|(_, game)| game.store_id).collect(),
        })
    }
}

/// `COMPLETOAD_DATA_DIR` replaces the folder where the app keeps its data.
pub fn data_folder(chosen: Option<OsString>, system: Option<PathBuf>) -> Option<PathBuf> {
    chosen
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .or_else(|| system.map(|folder| folder.join(DATA_FOLDER)))
}

/// The name of the Steam key in the password store of the system. Each data folder has its own, so
/// a test or a build under development never uses the key of the released app.
pub fn credential(folder: Option<&Path>) -> String {
    let folder = folder.map(|folder| path::absolute(folder).unwrap_or_else(|_| folder.to_owned()));
    format!(
        "completoad:steam:{}",
        folder.unwrap_or_default().to_string_lossy()
    )
}

/// Opens the library of a folder, which is `None` if the system does not say where it is.
pub fn open_library(folder: Option<&Path>) -> Result<Opened, Problem> {
    open(folder).map_err(|error| {
        eprintln!("Could not open the library: {error}");
        match error.downcast_ref() {
            Some(library::Error::TooNew) => Problem::TooNew,
            _ => Problem::Unavailable,
        }
    })
}

fn open(folder: Option<&Path>) -> Result<Opened, Box<dyn Error>> {
    let folder = folder.ok_or("the system does not say where to keep the data of an app")?;
    fs::create_dir_all(folder)?;
    let library = Library::open(&folder.join(LIBRARY_FILE))?;
    let contents = Contents::read(&library)?;
    Ok(Opened {
        pinned: Pinned::read(&library)?,
        theme: library.theme()?,
        syncs_on_its_own: library.syncs_on_its_own()?,
        uses_steam: library.uses(Store::Steam)?,
        menu_is_open: library.menu_is_open()?,
        library,
        contents,
        covers: Arc::new(Covers::open(folder)),
    })
}

/// The library could not be read. Why is already in the log.
pub struct Unreadable;

/// Reads a game through another connection, for the same reason as in [`save`]. There is none
/// if the library does not have it and no sync has it left.
pub fn read_detail(
    folder: Option<&Path>,
    store: Store,
    store_id: &str,
) -> Result<Option<Detail>, Unreadable> {
    let read = || -> Result<Option<Detail>, Box<dyn Error>> {
        let folder = folder.ok_or("there is no folder")?;
        let library = Library::open(&folder.join(LIBRARY_FILE))?;
        Ok(Detail::read(&library, store, store_id)?)
    };
    read().map_err(|error| {
        eprintln!("Could not read a game: {error}");
        Unreadable
    })
}

/// Reads every game and achievement, also through another connection.
pub fn read_search(folder: Option<&Path>) -> Result<Search, Unreadable> {
    let read = || -> Result<Search, Box<dyn Error>> {
        let folder = folder.ok_or("there is no folder")?;
        let library = Library::open(&folder.join(LIBRARY_FILE))?;
        Ok(Search::read(&library)?)
    };
    read().map_err(|error| {
        eprintln!("Could not read the library: {error}");
        Unreadable
    })
}

/// Reads the pinned games, also through another connection.
pub fn read_pinned(folder: &Path) -> Result<Pinned, Unreadable> {
    let read = || Pinned::read(&Library::open(&folder.join(LIBRARY_FILE))?);
    read().map_err(|error| {
        eprintln!("Could not read the pinned games: {error}");
        Unreadable
    })
}

/// Saves something through another connection, because the library can be with a sync, which would
/// take a long time to give it back.
pub fn save(
    folder: &Path,
    save: impl FnOnce(&mut Library) -> Result<(), library::Error>,
) -> Result<(), library::Error> {
    save(&mut Library::open(&folder.join(LIBRARY_FILE))?)
}

#[cfg(test)]
mod tests {
    use completoad_core::{
        covers::{Download, Downloaded, Picture},
        i18n::{TextId, Texts},
        library::Timestamp,
        steam::{Failure, Request, Response, Transport},
    };
    use gpui::TestAppContext;

    use super::*;
    use crate::home;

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

    impl Download for NoSteam {
        fn download(&self, picture: &Picture, _: Option<Timestamp>) -> Downloaded {
            panic!("nobody expected {picture:?}");
        }
    }

    #[gpui::test]
    fn a_library_that_opens_has_no_games_yet(cx: &mut TestAppContext) {
        let data = tempfile::tempdir().unwrap();
        // The app creates the folder.
        let folder = data.path().join("one").join("two");
        let library = open_library(Some(&folder));
        assert_eq!(library.as_ref().err(), None);
        assert!(folder.join(LIBRARY_FILE).is_file());

        let (_home, mut cx) = home::tests::open(cx, library, Some(folder), Arc::new(NoSteam));
        let shown = home::tests::shown(&mut cx);
        let title = Texts::for_tag("en").get(TextId::EmptyConnectTitle);
        assert!(shown.contains(&title), "{shown:?}");
    }

    fn problem(folder: Option<&Path>) -> Option<Problem> {
        open_library(folder).err()
    }

    #[test]
    fn a_library_from_a_newer_version_asks_to_update_the_app() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), USER_VERSION, 1_000);

        let problem = problem(Some(data.path()));
        assert_eq!(problem, Some(Problem::TooNew));
    }

    #[test]
    fn a_database_of_another_program_does_not_open() {
        let data = tempfile::tempdir().unwrap();
        library_with(data.path(), APPLICATION_ID, 1);

        let problem = problem(Some(data.path()));
        assert_eq!(problem, Some(Problem::Unavailable));
    }

    // Where SQLite keeps each number in the file: https://sqlite.org/fileformat.html
    const USER_VERSION: usize = 60;
    const APPLICATION_ID: usize = 68;

    /// Creates a library in a folder and changes one of the numbers above.
    fn library_with(folder: &Path, position: usize, value: u32) {
        assert_eq!(problem(Some(folder)), None);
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
            problem(Some(data.path())),
            Some(Problem::Unavailable),
            "the file is not a library"
        );
        assert_eq!(
            problem(Some(&data.path().join(LIBRARY_FILE))),
            Some(Problem::Unavailable),
            "the folder is a file"
        );
        assert_eq!(
            problem(None),
            Some(Problem::Unavailable),
            "there is no folder"
        );
    }
}
