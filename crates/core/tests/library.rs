//! Every test uses a real file, in a folder that is deleted at the end.

use std::{
    fs,
    path::{Path, PathBuf},
};

use completoad_core::library::{
    Achievement, DateSource, Error, Game, GameId, Library, Medal, Progress, Store, Timestamp,
};
use rusqlite::Connection;
use tempfile::TempDir;

const EARLIER: Timestamp = Timestamp(1_600_000_000);
const LAST: Timestamp = Timestamp(1_700_000_000);
const NOW: Timestamp = Timestamp(1_800_000_000);
const LATER: Timestamp = Timestamp(1_900_000_000);

/// A folder for one library.
struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("a temporary folder can be created"))
    }

    fn file(&self) -> PathBuf {
        self.0.path().join("library.db")
    }

    fn open(&self) -> Library {
        Library::open(&self.file()).expect("the library opens")
    }

    /// The same file, without going through `Library`.
    fn sql(&self) -> Connection {
        Connection::open(self.file()).expect("the file opens")
    }
}

fn achievement(store_id: &str, progress: Progress) -> Achievement {
    Achievement {
        store_id: store_id.to_owned(),
        name: format!("Name of {store_id}"),
        progress,
    }
}

fn pending(store_id: &str) -> Achievement {
    achievement(store_id, Progress::Pending)
}

fn unlocked(store_id: &str, at: Timestamp) -> Achievement {
    achievement(store_id, Progress::Unlocked { at: Some(at) })
}

fn unlocked_without_date(store_id: &str) -> Achievement {
    achievement(store_id, Progress::Unlocked { at: None })
}

fn steam_game(library: &mut Library) -> GameId {
    library
        .save_game(Store::Steam, "10", "Pond")
        .expect("the game is saved")
}

fn save(library: &mut Library, game: GameId, all: &[Achievement]) {
    library
        .save_achievements(game, all, NOW)
        .expect("the achievements are saved");
}

fn medal(library: &Library, game: GameId) -> Option<Medal> {
    library
        .games()
        .expect("the games can be read")
        .into_iter()
        .find(|saved| saved.id == game)
        .expect("the game is saved")
        .medal
}

fn medal_from(date_source: DateSource, awarded_at: Timestamp) -> Option<Medal> {
    Some(Medal {
        awarded_at,
        date_source,
    })
}

#[test]
fn everything_is_the_same_after_closing_and_opening() {
    let folder = Folder::new();
    let halfway = [unlocked("a", EARLIER), pending("b")];
    let complete = [unlocked("a", LAST), unlocked("b", EARLIER)];

    let mut library = folder.open();
    let first = library.save_game(Store::Steam, "10", "Pond").unwrap();
    let second = library.save_game(Store::Steam, "20", "Swamp").unwrap();
    save(&mut library, first, &halfway);
    save(&mut library, second, &complete);
    drop(library);

    let library = folder.open();
    assert_eq!(
        library.games().unwrap(),
        [
            Game {
                id: first,
                store: Store::Steam,
                store_id: "10".to_owned(),
                name: "Pond".to_owned(),
                medal: None,
                achievements: 2,
                unlocked: 1,
            },
            Game {
                id: second,
                store: Store::Steam,
                store_id: "20".to_owned(),
                name: "Swamp".to_owned(),
                medal: medal_from(DateSource::Store, LAST),
                achievements: 2,
                unlocked: 2,
            },
        ]
    );
    assert_eq!(library.achievements(first).unwrap(), halfway);
    assert_eq!(library.achievements(second).unwrap(), complete);
}

#[test]
fn new_achievements_do_not_change_a_medal() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let mut all = vec![
        unlocked("a", EARLIER),
        unlocked("b", LAST),
        unlocked("c", EARLIER),
    ];
    save(&mut library, game, &all);
    assert_eq!(
        medal(&library, game),
        medal_from(DateSource::Store, LAST),
        "the date is the one of the last achievement"
    );

    all.extend([pending("d"), pending("e")]);
    save(&mut library, game, &all);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
    let saved = library.games().unwrap().remove(0);
    assert_eq!((saved.achievements, saved.unlocked), (5, 3));

    all.truncate(3);
    all.extend([unlocked("d", LATER), unlocked("e", LATER)]);
    save(&mut library, game, &all);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
}

#[test]
fn a_date_that_the_store_corrects_does_not_change_a_medal() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked("a", LAST)]);

    save(&mut library, game, &[unlocked("a", EARLIER)]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
}

#[test]
fn a_game_without_achievements_is_only_completed_by_the_person() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[]);
    assert_eq!(medal(&library, game), None);

    library.mark_completed(game, LAST).unwrap();
    assert_eq!(medal(&library, game), medal_from(DateSource::Person, LAST));

    let again = library.mark_completed(game, NOW);
    assert!(matches!(again, Err(Error::HasMedal)), "{again:?}");
    assert_eq!(medal(&library, game), medal_from(DateSource::Person, LAST));
}

#[test]
fn a_game_with_achievements_cannot_be_marked_as_completed() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[pending("a")]);

    let marked = library.mark_completed(game, LAST);
    assert!(matches!(marked, Err(Error::HasAchievements)), "{marked:?}");
    assert_eq!(medal(&library, game), None);
}

#[test]
fn dates_are_saved_as_whole_seconds() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked("a", LAST)]);
    drop(library);

    let saved: (String, i64) = folder
        .sql()
        .query_one(
            "SELECT typeof(unlocked_at), unlocked_at FROM achievements",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(saved, ("integer".to_owned(), 1_700_000_000));
}

#[test]
fn a_library_from_a_newer_version_is_left_alone() {
    let folder = Folder::new();
    steam_game(&mut folder.open());
    folder
        .sql()
        .pragma_update(None, "user_version", 1_000)
        .unwrap();

    assert_left_alone(&folder.file(), |error| matches!(error, Error::TooNew));
}

#[test]
fn a_file_that_is_not_a_library_is_left_alone() {
    let folder = Folder::new();
    for text in ["Not a library.", &"Not a library.\n".repeat(1_000)] {
        fs::write(folder.file(), text).unwrap();
        assert_left_alone(&folder.file(), |error| matches!(error, Error::Sqlite(_)));
    }
}

#[test]
fn a_database_of_another_program_is_left_alone() {
    // The version of another program says nothing about ours.
    for version in [0, 1, 1_000, -1] {
        let folder = Folder::new();
        let other = folder.sql();
        other
            .execute_batch("CREATE TABLE notes (text TEXT); INSERT INTO notes VALUES ('a note');")
            .unwrap();
        other.pragma_update(None, "user_version", version).unwrap();
        drop(other);

        assert_left_alone(&folder.file(), |error| matches!(error, Error::NotALibrary));
    }
}

#[test]
fn a_database_of_another_program_is_left_alone_even_without_tables() {
    for number in ["application_id", "user_version"] {
        let folder = Folder::new();
        folder.sql().pragma_update(None, number, 1).unwrap();

        assert_left_alone(&folder.file(), |error| matches!(error, Error::NotALibrary));
    }
}

#[test]
fn an_empty_file_becomes_a_library() {
    let no_bytes = Folder::new();
    fs::write(no_bytes.file(), "").unwrap();
    let no_tables = Folder::new();
    no_tables
        .sql()
        .execute_batch("CREATE TABLE notes (text TEXT); DROP TABLE notes;")
        .unwrap();
    assert!(fs::metadata(no_tables.file()).unwrap().len() > 0);

    for folder in [no_bytes, no_tables] {
        let game = steam_game(&mut folder.open());
        let games = folder.open().games().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, game);
    }
}

fn assert_left_alone(file: &Path, expected: impl Fn(&Error) -> bool) {
    let before = fs::read(file).unwrap();
    let error = Library::open(file).expect_err("the library does not open");
    assert!(expected(&error), "{error:?}");
    assert!(fs::read(file).unwrap() == before, "the file changed");
}

#[test]
fn a_medal_without_every_date_is_approximate_until_the_person_sets_it() {
    for chosen in [NOW, EARLIER] {
        let folder = Folder::new();
        let mut library = folder.open();
        let game = steam_game(&mut library);
        save(
            &mut library,
            game,
            &[unlocked("a", LAST), unlocked_without_date("b")],
        );
        assert_eq!(medal(&library, game), medal_from(DateSource::App, NOW));

        library.set_medal_date(game, chosen).unwrap();
        assert_eq!(
            medal(&library, game),
            medal_from(DateSource::Person, chosen)
        );
    }
}

#[test]
fn the_date_from_the_store_cannot_be_changed() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked("a", LAST)]);

    let changed = library.set_medal_date(game, NOW);
    assert!(matches!(changed, Err(Error::DateFromStore)), "{changed:?}");
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
}

#[test]
fn a_game_without_a_medal_has_no_date_to_change() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);

    let changed = library.set_medal_date(game, NOW);
    assert!(matches!(changed, Err(Error::NoMedal)), "{changed:?}");
    assert_eq!(medal(&library, game), None);
}

#[test]
fn an_approximate_medal_takes_the_date_of_the_store_when_it_arrives() {
    let without_dates = [unlocked("a", EARLIER), unlocked_without_date("b")];
    let with_dates = [unlocked("a", EARLIER), unlocked("b", LAST)];
    let and_a_new_one = |new| [with_dates[0].clone(), with_dates[1].clone(), new];

    for all in [
        &with_dates[..],
        &and_a_new_one(unlocked("c", LATER)),
        &and_a_new_one(pending("c")),
    ] {
        let folder = Folder::new();
        let mut library = folder.open();
        let game = steam_game(&mut library);
        save(&mut library, game, &without_dates);
        assert_eq!(medal(&library, game), medal_from(DateSource::App, NOW));

        save(&mut library, game, all);
        assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
    }
}

#[test]
fn an_approximate_medal_can_have_the_same_date_in_the_store() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked_without_date("a")]);

    save(&mut library, game, &[unlocked("a", NOW)]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, NOW));
}

#[test]
fn an_approximate_medal_stays_while_a_date_is_missing_or_none_fits() {
    let still_missing = [
        unlocked("a", EARLIER),
        unlocked("b", LAST),
        unlocked_without_date("c"),
    ];
    let all_later = [
        unlocked("a", LATER),
        unlocked("b", LATER),
        unlocked("c", LATER),
    ];

    for all in [still_missing, all_later] {
        let folder = Folder::new();
        let mut library = folder.open();
        let game = steam_game(&mut library);
        save(
            &mut library,
            game,
            &["a", "b", "c"].map(unlocked_without_date),
        );

        library.save_achievements(game, &all, LATER).unwrap();
        assert_eq!(medal(&library, game), medal_from(DateSource::App, NOW));
    }
}

#[test]
fn the_store_does_not_change_a_date_set_by_the_person() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked_without_date("a")]);
    library.set_medal_date(game, NOW).unwrap();

    save(&mut library, game, &[unlocked("a", LAST)]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Person, NOW));
}

#[test]
fn saving_an_achievement_never_loses_what_was_known() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let known = [unlocked("a", LAST), unlocked("b", LAST), pending("c")];
    save(&mut library, game, &known);

    save(
        &mut library,
        game,
        &[pending("a"), unlocked_without_date("b")],
    );
    assert_eq!(library.achievements(game).unwrap(), known);
}

#[test]
fn the_medal_counts_what_is_saved_and_not_only_what_arrives() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked("a", LAST), pending("b")]);

    save(&mut library, game, &[unlocked("a", LAST)]);
    assert_eq!(medal(&library, game), None, "b is still pending");

    save(&mut library, game, &[unlocked("b", EARLIER)]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
}

#[test]
fn saving_again_updates_the_names_and_nothing_else() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let mut all = [unlocked("a", LAST)];
    save(&mut library, game, &all);
    let mut expected = library.games().unwrap();

    assert_eq!(steam_game(&mut library), game);
    save(&mut library, game, &all);
    assert_eq!(library.games().unwrap(), expected);
    assert_eq!(library.achievements(game).unwrap(), all);

    let renamed = library.save_game(Store::Steam, "10", "Lagoon").unwrap();
    assert_eq!(renamed, game);
    all[0].name = "Another name".to_owned();
    save(&mut library, game, &all);
    expected[0].name = "Lagoon".to_owned();
    assert_eq!(library.games().unwrap(), expected);
    assert_eq!(library.achievements(game).unwrap(), all);
}

#[test]
fn each_store_has_its_own_games() {
    let folder = Folder::new();
    let mut library = folder.open();
    let steam = library.save_game(Store::Steam, "10", "Pond").unwrap();
    let xbox = library.save_game(Store::Xbox, "10", "Pond").unwrap();

    assert_ne!(steam, xbox);
    let stores: Vec<_> = library
        .games()
        .unwrap()
        .into_iter()
        .map(|game| (game.id, game.store))
        .collect();
    assert_eq!(stores, [(steam, Store::Steam), (xbox, Store::Xbox)]);
}

#[test]
fn an_unknown_store_is_an_error() {
    let folder = Folder::new();
    let mut library = folder.open();
    steam_game(&mut library);
    folder
        .sql()
        .execute("UPDATE games SET store = 'somewhere'", [])
        .unwrap();

    let error = library.games().expect_err("the store is not known");
    assert!(error.to_string().contains("somewhere"), "{error}");
}

#[test]
fn an_unknown_date_source_is_an_error_and_nothing_is_saved() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let all = [unlocked("a", LAST)];
    save(&mut library, game, &all);
    folder
        .sql()
        .execute("UPDATE medals SET date_source = 'someone'", [])
        .unwrap();

    let error = library.games().expect_err("the source is not known");
    assert!(error.to_string().contains("someone"), "{error}");
    library
        .set_medal_date(game, NOW)
        .expect_err("the source is not known");

    library
        .save_achievements(game, &[pending("b")], NOW)
        .expect_err("the source is not known");
    assert_eq!(library.achievements(game).unwrap(), all);
}

#[test]
fn achievements_need_a_game_that_exists() {
    let other = Folder::new();
    let unknown = steam_game(&mut other.open());

    let folder = Folder::new();
    let mut library = folder.open();
    library
        .save_achievements(unknown, &[pending("a")], NOW)
        .expect_err("the game is not in this library");
    assert_eq!(library.achievements(unknown).unwrap(), []);
}

#[test]
fn deleting_a_game_does_not_take_its_medal_with_it() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    library.mark_completed(game, LAST).unwrap();

    folder
        .sql()
        .execute("DELETE FROM games", [])
        .expect_err("the game has a medal");
    assert_eq!(medal(&library, game), medal_from(DateSource::Person, LAST));
}
