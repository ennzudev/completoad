//! Every test uses a real file, in a folder that is deleted at the end.

use std::{
    fs,
    path::{Path, PathBuf},
};

use completoad_core::library::{
    Achievement, DateSource, Details, Error, Game, GameId, Library, ListedGame, Medal, Progress,
    Reviews, Store, SyncState, Theme, Timestamp,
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
        description: Some(format!("How to get {store_id}")),
        icon: None,
        secret: None,
        rarity: None,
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
                cover: None,
                playtime_minutes: None,
                in_library: true,
                medal: None,
                achievements: 2,
                unlocked: 1,
                details: Details::default(),
            },
            Game {
                id: second,
                store: Store::Steam,
                store_id: "20".to_owned(),
                name: "Swamp".to_owned(),
                cover: None,
                playtime_minutes: None,
                in_library: true,
                medal: medal_from(DateSource::Store, LAST),
                achievements: 2,
                unlocked: 2,
                details: Details::default(),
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
        &[pending("a"), unlocked_without_date("b"), pending("c")],
    );
    assert_eq!(library.achievements(game).unwrap(), known);
}

#[test]
fn a_pending_achievement_that_the_store_removes_no_longer_counts() {
    let medal_with = |first: Achievement, now: Timestamp| {
        let folder = Folder::new();
        let mut library = folder.open();
        let game = steam_game(&mut library);
        save(&mut library, game, &[first.clone(), pending("b")]);
        assert_eq!(medal(&library, game), None, "b is still pending");

        library
            .save_achievements(game, std::slice::from_ref(&first), now)
            .unwrap();
        assert_eq!(library.achievements(game).unwrap(), [first]);
        let saved = library.games().unwrap().remove(0);
        assert_eq!(saved.achievements, 1);
        saved.medal
    };

    assert_eq!(
        medal_with(unlocked("a", LAST), NOW),
        medal_from(DateSource::Store, LAST)
    );
    assert_eq!(
        medal_with(unlocked_without_date("a"), NOW),
        medal_from(DateSource::App, NOW)
    );
    assert_eq!(medal_with(pending("a"), NOW), None);
}

#[test]
fn an_unlocked_achievement_that_the_store_removes_still_counts() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    save(&mut library, game, &[unlocked("a", LAST), pending("b")]);

    save(&mut library, game, &[pending("b")]);
    assert_eq!(
        library.achievements(game).unwrap(),
        [unlocked("a", LAST), pending("b")]
    );
    let saved = library.games().unwrap().remove(0);
    assert_eq!((saved.achievements, saved.unlocked), (2, 1));

    save(&mut library, game, &[unlocked("b", EARLIER)]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));
}

#[test]
fn a_removed_achievement_that_comes_back_counts_again() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let all = [unlocked("a", LAST), pending("b")];
    save(&mut library, game, &all);
    save(&mut library, game, &all[..1]);
    assert_eq!(medal(&library, game), medal_from(DateSource::Store, LAST));

    save(&mut library, game, &all);
    assert_eq!(library.achievements(game).unwrap(), all);
    let saved = library.games().unwrap().remove(0);
    assert_eq!((saved.achievements, saved.unlocked), (2, 1));
    assert_eq!(saved.medal, medal_from(DateSource::Store, LAST));
}

#[test]
fn an_empty_list_does_not_replace_the_achievements_of_a_game() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let all = [unlocked("a", LAST), pending("b")];
    save(&mut library, game, &all);

    let saved = library.save_achievements(game, &[], NOW);
    assert!(
        matches!(saved, Err(Error::AchievementsMissing)),
        "{saved:?}"
    );
    assert_eq!(library.achievements(game).unwrap(), all);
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
    all[0].description = Some("Another text".to_owned());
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

#[test]
fn a_library_of_the_first_version_keeps_everything() {
    let folder = Folder::new();
    let first = folder.sql();
    first
        .execute_batch(include_str!("../migrations/0001_library.sql"))
        .unwrap();
    first
        .execute_batch(
            "INSERT INTO games VALUES (1, 'steam', '10', 'Pond'), (2, 'steam', '20', 'Swamp');
             INSERT INTO achievements VALUES
                 (1, 1, 'a', 'Name of a', 1, 1600000000),
                 (2, 1, 'b', 'Name of b', 1, 1700000000),
                 (3, 2, 'a', 'Name of a', 1, NULL),
                 (4, 2, 'b', 'Name of b', 0, NULL);
             INSERT INTO medals VALUES (1, 1700000000, 'store');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    drop(first);

    let library = folder.open();
    let games = library.games().unwrap();
    let saved: Vec<_> = games
        .iter()
        .map(|game| {
            let counts = (game.achievements, game.unlocked);
            (&*game.store_id, &*game.name, game.medal, counts)
        })
        .collect();
    assert_eq!(
        saved,
        [
            ("10", "Pond", medal_from(DateSource::Store, LAST), (2, 2)),
            ("20", "Swamp", None, (2, 1)),
        ]
    );
    for game in &games {
        assert_eq!((game.playtime_minutes, game.in_library), (None, true));
    }

    let without_description = |achievement| Achievement {
        description: None,
        ..achievement
    };
    assert_eq!(
        library.achievements(games[0].id).unwrap(),
        [unlocked("a", EARLIER), unlocked("b", LAST)].map(without_description)
    );
    assert_eq!(
        library.achievements(games[1].id).unwrap(),
        [unlocked_without_date("a"), pending("b")].map(without_description)
    );
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(None, 0, 0, 0)
    );
}

#[test]
fn a_library_of_the_second_version_keeps_everything() {
    let folder = Folder::new();
    let second = folder.sql();
    for migration in [
        include_str!("../migrations/0001_library.sql"),
        include_str!("../migrations/0002_steam.sql"),
    ] {
        second.execute_batch(migration).unwrap();
    }
    second
        .execute_batch(
            "INSERT INTO games (id, store, store_id, name, playtime_minutes, in_library) VALUES
                 (1, 'steam', '10', 'Pond', 90, 1),
                 (2, 'steam', '20', 'Swamp', NULL, 1),
                 (3, 'steam', '30', 'River', 15, 0);
             INSERT INTO achievements (id, game_id, store_id, name, unlocked, unlocked_at) VALUES
                 (1, 1, 'a', 'Name of a', 1, 1700000000),
                 (2, 2, 'a', 'Name of a', 0, NULL);
             INSERT INTO medals VALUES (1, 1700000000, 'store');
             INSERT INTO accounts VALUES ('steam', 'me');
             INSERT INTO sync_queue
                 (id, store, store_id, name, playtime_minutes, program, incomplete)
             VALUES
                 (1, 'steam', '20', 'Swamp', 5, 0, 0),
                 (2, 'steam', '40', 'Marsh', 90, 0, 0),
                 (3, 'steam', '50', 'Puddle', NULL, 1, 1);
             PRAGMA user_version = 2;",
        )
        .unwrap();
    drop(second);

    let library = folder.open();
    let game = |id: &str, name: &str, minutes, in_library, medal, counts: (u32, u32)| {
        let games = library.games().unwrap();
        let saved = games.into_iter().find(|game| game.store_id == id).unwrap();
        assert_eq!(
            saved,
            Game {
                id: saved.id,
                store: Store::Steam,
                store_id: id.to_owned(),
                name: name.to_owned(),
                cover: None,
                playtime_minutes: minutes,
                in_library,
                medal,
                achievements: counts.0,
                unlocked: counts.1,
                details: Details::default(),
            }
        );
    };
    assert_eq!(library.games().unwrap().len(), 3);
    let gold = medal_from(DateSource::Store, LAST);
    game("10", "Pond", Some(90), true, gold, (1, 1));
    game("20", "Swamp", None, true, None, (1, 0));
    game("30", "River", Some(15), false, None, (0, 0));

    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(Some("me"), 4, 2, 1),
        "two in the library, and two that have not entered it"
    );
    assert_eq!(
        library.next_to_sync(Store::Steam).unwrap(),
        Some(ListedGame {
            store_id: "20".to_owned(),
            name: "Swamp".to_owned(),
            cover: None,
            playtime_minutes: Some(5),
            program: false,
            details: Details::default(),
        })
    );
    assert_eq!(
        library.incomplete_games().unwrap(),
        [(
            Store::Steam,
            ListedGame {
                store_id: "50".to_owned(),
                name: "Puddle".to_owned(),
                cover: None,
                playtime_minutes: None,
                program: true,
                details: Details::default(),
            }
        )]
    );
    assert_eq!(library.theme().unwrap(), Theme::System);
}

#[test]
fn a_library_of_the_third_version_keeps_everything() {
    let folder = Folder::new();
    let third = folder.sql();
    for migration in [
        include_str!("../migrations/0001_library.sql"),
        include_str!("../migrations/0002_steam.sql"),
        include_str!("../migrations/0003_shelf.sql"),
    ] {
        third.execute_batch(migration).unwrap();
    }
    third
        .execute_batch(
            "INSERT INTO games
                 (id, store, store_id, name, playtime_minutes, in_library, cover)
             VALUES
                 (1, 'steam', '10', 'Pond', 90, 1, 'pond.jpg'),
                 (2, 'steam', '20', 'Swamp', NULL, 0, NULL);
             INSERT INTO achievements
                 (id, game_id, store_id, name, unlocked, unlocked_at, description, removed)
             VALUES
                 (1, 1, 'a', 'Name of a', 1, 1700000000, 'How to get a', 0),
                 (2, 2, 'a', 'Name of a', 0, NULL, 'How to get a', 0),
                 (3, 2, 'b', 'Name of b', 0, NULL, NULL, 1);
             INSERT INTO medals VALUES (1, 1700000000, 'store');
             INSERT INTO accounts VALUES ('steam', 'me', 2);
             INSERT INTO sync_queue
                 (id, store, store_id, name, playtime_minutes, program, incomplete, cover)
             VALUES (1, 'steam', '10', 'Pond', 95, 0, 0, 'pond.jpg');
             INSERT INTO settings VALUES ('theme', 'dark');
             PRAGMA user_version = 3;",
        )
        .unwrap();
    drop(third);

    let library = folder.open();
    let games = library.games().unwrap();
    assert_eq!(
        games,
        [
            Game {
                id: games[0].id,
                store: Store::Steam,
                store_id: "10".to_owned(),
                name: "Pond".to_owned(),
                cover: Some("pond.jpg".to_owned()),
                playtime_minutes: Some(90),
                in_library: true,
                medal: medal_from(DateSource::Store, LAST),
                achievements: 1,
                unlocked: 1,
                details: Details::default(),
            },
            Game {
                id: games[1].id,
                store: Store::Steam,
                store_id: "20".to_owned(),
                name: "Swamp".to_owned(),
                cover: None,
                playtime_minutes: None,
                in_library: false,
                medal: None,
                achievements: 1,
                unlocked: 0,
                details: Details::default(),
            },
        ]
    );
    let first = library.achievements(games[0].id).unwrap();
    assert_eq!(first, [unlocked("a", LAST)], "nothing new is known");
    let second = library.achievements(games[1].id).unwrap();
    assert_eq!(second, [pending("a")]);
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(Some("me"), 2, 1, 0)
    );
    let left = ListedGame {
        name: "Pond".to_owned(),
        playtime_minutes: Some(95),
        ..with_cover("10", "pond.jpg")
    };
    assert_eq!(library.next_to_sync(Store::Steam).unwrap(), Some(left));
    assert_eq!(library.theme().unwrap(), Theme::Dark);
}

/// Opens a library of the fourth version, with what some SQL leaves in the sync.
fn from_the_fourth_version(folder: &Folder, sync: &str) -> Library {
    let fourth = folder.sql();
    for migration in [
        include_str!("../migrations/0001_library.sql"),
        include_str!("../migrations/0002_steam.sql"),
        include_str!("../migrations/0003_shelf.sql"),
        include_str!("../migrations/0004_detail.sql"),
    ] {
        fourth.execute_batch(migration).unwrap();
    }
    fourth
        .execute_batch(
            "INSERT INTO games
                 (id, store, store_id, name, playtime_minutes, in_library, cover, developers)
             VALUES
                 (1, 'steam', '10', 'Pond', 90, 1, 'pond.jpg', 'Two Frogs'),
                 (2, 'steam', '20', 'Swamp', 15, 0, NULL, NULL);
             INSERT INTO achievements
                 (id, game_id, store_id, name, unlocked, unlocked_at, description, secret, rarity)
             VALUES
                 (1, 1, 'a', 'Name of a', 1, 1700000000, 'How to get a', 1, 604),
                 (2, 2, 'a', 'Name of a', 0, NULL, 'How to get a', NULL, NULL);
             INSERT INTO medals VALUES (1, 1700000000, 'store');
             INSERT INTO accounts VALUES ('steam', 'me', 4);
             INSERT INTO settings VALUES ('theme', 'light');",
        )
        .unwrap();
    fourth.execute_batch(sync).unwrap();
    fourth.execute_batch("PRAGMA user_version = 4;").unwrap();
    drop(fourth);
    folder.open()
}

#[test]
fn a_library_of_the_fourth_version_keeps_everything() {
    let folder = Folder::new();
    let library = from_the_fourth_version(
        &folder,
        "INSERT INTO sync_queue
             (id, store, store_id, name, playtime_minutes, program, incomplete, developers)
         VALUES
             (3, 'steam', '30', 'River', 5, 0, 0, 'One Newt'),
             (4, 'steam', '10', 'Pond', 95, 0, 1, NULL),
             (7, 'steam', '40', 'Marsh', NULL, 1, 0, NULL);",
    );
    let games = library.games().unwrap();
    let by = |developers: &str| Details {
        developers: Some(developers.to_owned()),
        ..Details::default()
    };
    assert_eq!(
        games,
        [
            Game {
                id: games[0].id,
                store: Store::Steam,
                store_id: "10".to_owned(),
                name: "Pond".to_owned(),
                cover: Some("pond.jpg".to_owned()),
                playtime_minutes: Some(90),
                in_library: true,
                medal: medal_from(DateSource::Store, LAST),
                achievements: 1,
                unlocked: 1,
                details: by("Two Frogs"),
            },
            Game {
                id: games[1].id,
                store: Store::Steam,
                store_id: "20".to_owned(),
                name: "Swamp".to_owned(),
                cover: None,
                playtime_minutes: Some(15),
                in_library: false,
                medal: None,
                achievements: 1,
                unlocked: 0,
                details: Details::default(),
            },
        ]
    );
    let known = Achievement {
        secret: Some(true),
        rarity: Some(604),
        ..unlocked("a", LAST)
    };
    assert_eq!(library.achievements(games[0].id).unwrap(), [known]);
    assert_eq!(library.achievements(games[1].id).unwrap(), [pending("a")]);
    assert_eq!(library.theme().unwrap(), Theme::Light);

    // What was left is of a sync of every game, and nobody knows when the last one ended.
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        SyncState {
            account: Some("me".to_owned()),
            total: 4,
            left: 2,
            incomplete: 1,
            hidden: 0,
            checking: true,
            synced_at: None,
            checked_at: None,
        }
    );
    let river = ListedGame {
        name: "River".to_owned(),
        playtime_minutes: Some(5),
        details: by("One Newt"),
        ..listed("30")
    };
    assert_eq!(library.next_to_sync(Store::Steam).unwrap(), Some(river));
    let pond = ListedGame {
        name: "Pond".to_owned(),
        playtime_minutes: Some(95),
        ..listed("10")
    };
    assert_eq!(
        library.incomplete_games().unwrap(),
        [(Store::Steam, pond)],
        "it has already been asked about"
    );
    assert!(library.syncs_on_its_own().unwrap());
    assert!(library.uses(Store::Steam).unwrap());
}

#[test]
fn a_library_of_the_fourth_version_without_games_left_is_not_halfway() {
    let folder = Folder::new();
    let library = from_the_fourth_version(
        &folder,
        "INSERT INTO sync_queue (id, store, store_id, name, playtime_minutes, program, incomplete)
         VALUES (1, 'steam', '10', 'Pond', 95, 0, 1);",
    );
    let state = library.sync_state(Store::Steam).unwrap();
    assert_eq!(
        (state.left, state.incomplete, state.checking),
        (0, 1, false)
    );
    assert_eq!((state.synced_at, state.checked_at), (None, None));
    assert!(state.next_is_a_check(NOW), "the first one goes through all");
}

fn listed(store_id: &str) -> ListedGame {
    ListedGame {
        store_id: store_id.to_owned(),
        name: format!("Game {store_id}"),
        cover: None,
        playtime_minutes: Some(90),
        program: false,
        details: Details::default(),
    }
}

fn with_cover(store_id: &str, cover: &str) -> ListedGame {
    ListedGame {
        cover: Some(cover.to_owned()),
        ..listed(store_id)
    }
}

fn program(store_id: &str) -> ListedGame {
    ListedGame {
        program: true,
        ..listed(store_id)
    }
}

/// How the sync of every game is before the first one ends.
fn state(account: Option<&str>, total: u32, left: u32, incomplete: u32) -> SyncState {
    SyncState {
        account: account.map(str::to_owned),
        total,
        left,
        incomplete,
        checking: account.is_some(),
        ..SyncState::default()
    }
}

/// How it is after all of them are asked about.
fn ended(total: u32, incomplete: u32, at: Timestamp) -> SyncState {
    SyncState {
        checking: false,
        synced_at: Some(at),
        checked_at: Some(at),
        ..state(Some("me"), total, 0, incomplete)
    }
}

fn start(library: &mut Library, all: &[ListedGame]) {
    library
        .start_sync(Store::Steam, "me", all)
        .expect("the sync starts");
}

fn finish(library: &mut Library, game: &ListedGame, all: &[Achievement]) {
    library
        .finish_game(Store::Steam, game, all, NOW)
        .expect("the game is saved");
}

/// The id of each game and whether the store still lists it.
fn in_library(library: &Library) -> Vec<(String, bool)> {
    library
        .games()
        .unwrap()
        .into_iter()
        .map(|game| (game.store_id, game.in_library))
        .collect()
}

#[test]
fn a_sync_remembers_the_games_it_has_left() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &[listed("10"), listed("20"), listed("30")]);
    assert_eq!(
        library.games().unwrap(),
        [],
        "nothing arrives until it is complete"
    );

    finish(&mut library, &listed("10"), &[unlocked("a", LAST)]);
    library.leave_incomplete(Store::Steam, "20", NOW).unwrap();
    drop(library);

    let library = folder.open();
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(Some("me"), 3, 1, 1)
    );
    assert_eq!(
        library.incomplete_games().unwrap(),
        [(Store::Steam, listed("20"))]
    );
    assert_eq!(
        library.next_to_sync(Store::Steam).unwrap(),
        Some(listed("30")),
        "the incomplete one waits for the next sync"
    );
    let games = library.games().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].name, "Game 10");
    assert_eq!(games[0].playtime_minutes, Some(90));
    assert_eq!(games[0].medal, medal_from(DateSource::Store, LAST));
}

#[test]
fn what_the_store_does_not_say_is_not_lost() {
    let folder = Folder::new();
    let mut library = folder.open();
    let silent = |store_id: &str| ListedGame {
        name: String::new(),
        playtime_minutes: None,
        ..listed(store_id)
    };
    let silent_achievement = || Achievement {
        name: String::new(),
        description: None,
        ..unlocked("a", LAST)
    };
    start(&mut library, &[listed("10")]);
    finish(&mut library, &listed("10"), &[unlocked("a", LAST)]);
    let games = library.games().unwrap();

    // It does not matter whether the game comes from the sync or not.
    start(&mut library, &[silent("10")]);
    let next = library.next_to_sync(Store::Steam).unwrap().unwrap();
    assert_eq!(next.name, "Game 10", "the sync can say which one it is");
    for game in [silent("10"), next] {
        finish(&mut library, &game, &[silent_achievement()]);
        assert_eq!(library.games().unwrap(), games);
        assert_eq!(
            library.achievements(games[0].id).unwrap(),
            [unlocked("a", LAST)]
        );
    }

    // Without another name, it is the id.
    start(&mut library, &[silent("10"), silent("20")]);
    let next = library.next_to_sync(Store::Steam).unwrap().unwrap();
    assert_eq!((&*next.name, next.playtime_minutes), ("20", None));
    finish(&mut library, &silent("20"), &[silent_achievement()]);
    let game = library.games().unwrap().remove(1);
    assert_eq!((&*game.name, game.playtime_minutes), ("20", None));
    let saved = library.achievements(game.id).unwrap().remove(0);
    assert_eq!((&*saved.name, saved.description), ("a", None));

    // What does arrive is saved, even if the rest does not.
    let only_hours = ListedGame {
        playtime_minutes: Some(0),
        ..silent("10")
    };
    finish(&mut library, &only_hours, &[silent_achievement()]);
    let game = library.games().unwrap().remove(0);
    assert_eq!((&*game.name, game.playtime_minutes), ("Game 10", Some(0)));
}

#[test]
fn a_new_sync_replaces_the_one_before() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &[listed("10"), listed("20")]);
    library.leave_incomplete(Store::Steam, "10", NOW).unwrap();

    start(&mut library, &[listed("20"), listed("10"), listed("30")]);
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(Some("me"), 3, 3, 1)
    );
    assert_eq!(
        library.incomplete_games().unwrap(),
        [(Store::Steam, listed("10"))],
        "it is still incomplete until it arrives"
    );
    assert_eq!(
        library.next_to_sync(Store::Steam).unwrap(),
        Some(listed("20"))
    );
}

#[test]
fn a_game_that_the_store_no_longer_lists_leaves_the_library_and_keeps_its_medal() {
    let folder = Folder::new();
    let mut library = folder.open();
    let xbox = library.save_game(Store::Xbox, "10", "Pond").unwrap();
    start(&mut library, &[listed("10"), listed("20")]);
    finish(&mut library, &listed("10"), &[unlocked("a", LAST)]);
    finish(&mut library, &listed("20"), &[]);
    let row = |id: &str, listed: bool| (id.to_owned(), listed);

    start(&mut library, &[listed("20")]);
    assert_eq!(
        in_library(&library),
        [row("10", true), row("10", false), row("20", true)],
        "the first one is from another store"
    );
    let gone = library.games().unwrap().remove(1);
    assert_ne!(gone.id, xbox);
    assert_eq!(gone.medal, medal_from(DateSource::Store, LAST));
    assert_eq!(
        library.achievements(gone.id).unwrap(),
        [unlocked("a", LAST)]
    );

    start(&mut library, &[listed("20"), listed("10")]);
    assert_eq!(
        in_library(&library),
        [row("10", true), row("10", true), row("20", true)]
    );
}

#[test]
fn a_sync_that_cannot_start_changes_nothing() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &[listed("10"), listed("20")]);
    finish(&mut library, &listed("10"), &[]);
    let games = library.games().unwrap();

    let other = library.start_sync(Store::Steam, "someone else", &[listed("30")]);
    assert!(matches!(other, Err(Error::OtherAccount)), "{other:?}");
    let empty = library.start_sync(Store::Steam, "me", &[]);
    assert!(matches!(empty, Err(Error::NoGames)), "{empty:?}");
    let repeated = library.start_sync(Store::Steam, "me", &[listed("30"), listed("30")]);
    assert!(matches!(repeated, Err(Error::Sqlite(_))), "{repeated:?}");

    assert_eq!(library.games().unwrap(), games);
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        state(Some("me"), 2, 1, 0)
    );
}

#[test]
fn a_program_only_enters_the_library_with_achievements() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &[program("10"), program("20")]);
    finish(&mut library, &program("10"), &[pending("a")]);
    finish(&mut library, &program("20"), &[]);
    assert_eq!(in_library(&library), [("10".to_owned(), true)]);
    assert_eq!(library.sync_state(Store::Steam).unwrap(), ended(2, 0, NOW));

    // The store used to say that this one was a game.
    start(&mut library, &[listed("20")]);
    finish(&mut library, &listed("20"), &[]);
    start(&mut library, &[program("20")]);
    finish(&mut library, &program("20"), &[]);
    assert_eq!(
        in_library(&library),
        [("10".to_owned(), false), ("20".to_owned(), true)]
    );
}

#[test]
fn a_game_that_cannot_be_saved_stays_in_the_sync() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &[listed("10")]);
    finish(&mut library, &listed("10"), &[pending("a")]);
    start(&mut library, &[listed("10")]);
    let games = library.games().unwrap();

    let changed = ListedGame {
        name: "Another name".to_owned(),
        playtime_minutes: Some(900),
        ..listed("10")
    };
    let saved = library.finish_game(Store::Steam, &changed, &[], NOW);
    assert!(
        matches!(saved, Err(Error::AchievementsMissing)),
        "{saved:?}"
    );
    assert_eq!(library.games().unwrap(), games);
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        SyncState {
            synced_at: Some(NOW),
            checked_at: Some(NOW),
            ..state(Some("me"), 1, 1, 0)
        }
    );
}

/// Each game with the path of its cover.
fn covers(library: &Library) -> Vec<(String, Option<String>)> {
    library
        .games()
        .unwrap()
        .into_iter()
        .map(|game| (game.store_id, game.cover))
        .collect()
}

#[test]
fn a_cover_is_not_forgotten_and_a_new_one_does_not_wait_for_its_game() {
    let folder = Folder::new();
    let mut library = folder.open();
    let row = |id: &str, cover: Option<&str>| (id.to_owned(), cover.map(str::to_owned));

    start(&mut library, &[with_cover("10", "old.jpg"), listed("20")]);
    let next = library.next_to_sync(Store::Steam).unwrap();
    assert_eq!(next, Some(with_cover("10", "old.jpg")));
    finish(&mut library, &with_cover("10", "old.jpg"), &[]);
    finish(&mut library, &listed("20"), &[]);
    let old = [row("10", Some("old.jpg")), row("20", None)];
    assert_eq!(covers(&library), old);

    // The store stops saying it.
    start(&mut library, &[listed("10"), listed("20")]);
    assert_eq!(covers(&library), old);
    finish(&mut library, &listed("10"), &[]);
    assert_eq!(covers(&library), old);

    start(
        &mut library,
        &[with_cover("10", "new.jpg"), with_cover("20", "other.png")],
    );
    let new = [row("10", Some("new.jpg")), row("20", Some("other.png"))];
    assert_eq!(covers(&library), new, "before any of them is finished");

    let xbox = library.save_game(Store::Xbox, "10", "Pond").unwrap();
    start(&mut library, &[with_cover("10", "newer.jpg")]);
    let other = library.games().unwrap().pop().unwrap();
    assert_eq!((other.id, other.cover), (xbox, None), "another store");
}

/// What the page of a game says, with a number that tells one from another.
fn details(number: u8) -> Details {
    Details {
        large_cover: Some(format!("large-{number}.jpg")),
        developers: Some(format!("Studio {number}")),
        released_at: Some(Timestamp(1_300_000_000 + i64::from(number))),
        reviews: Some(Reviews {
            positive: number,
            count: 1_000 + u32::from(number),
        }),
    }
}

fn with_details(store_id: &str, details: Details) -> ListedGame {
    ListedGame {
        details,
        ..listed(store_id)
    }
}

#[test]
fn the_page_of_a_game_is_not_forgotten_and_a_new_one_does_not_wait_for_its_game() {
    let folder = Folder::new();
    let mut library = folder.open();
    let read = |library: &Library| {
        let games = library.games().unwrap();
        games
            .into_iter()
            .map(|game| game.details)
            .collect::<Vec<_>>()
    };

    let first = [with_details("10", details(1)), listed("20")];
    start(&mut library, &first);
    assert_eq!(
        library.next_to_sync(Store::Steam).unwrap(),
        Some(with_details("10", details(1)))
    );
    for game in &first {
        finish(&mut library, game, &[]);
    }
    assert_eq!(read(&library), [details(1), Details::default()]);

    // The store stops saying it.
    start(&mut library, &[listed("10"), listed("20")]);
    assert_eq!(read(&library), [details(1), Details::default()]);
    finish(&mut library, &listed("10"), &[]);
    assert_eq!(read(&library), [details(1), Details::default()]);

    // What it does say is saved, even if the rest does not arrive.
    let only_studio = Details {
        developers: Some("Another studio".to_owned()),
        ..Details::default()
    };
    let listed = [
        with_details("10", only_studio),
        with_details("20", details(2)),
    ];
    start(&mut library, &listed);
    let changed = Details {
        developers: Some("Another studio".to_owned()),
        ..details(1)
    };
    assert_eq!(
        read(&library),
        [changed, details(2)],
        "before any of them is finished"
    );
}

#[test]
fn what_the_store_said_about_an_achievement_is_not_forgotten() {
    let folder = Folder::new();
    let mut library = folder.open();
    let game = steam_game(&mut library);
    let known = |icon: &str, secret, rarity| Achievement {
        icon: Some(icon.to_owned()),
        secret: Some(secret),
        rarity: Some(rarity),
        ..pending("a")
    };
    save(&mut library, game, &[known("a.jpg", true, 604)]);
    save(&mut library, game, &[pending("a")]);
    assert_eq!(
        library.achievements(game).unwrap(),
        [known("a.jpg", true, 604)]
    );

    save(&mut library, game, &[known("b.jpg", false, 0)]);
    assert_eq!(
        library.achievements(game).unwrap(),
        [known("b.jpg", false, 0)]
    );
}

#[test]
fn one_game_is_read_as_it_is_among_all() {
    let folder = Folder::new();
    let mut library = folder.open();
    library.save_game(Store::Xbox, "20", "Pond").unwrap();
    start(&mut library, &[with_cover("10", "a.jpg"), listed("20")]);
    finish(
        &mut library,
        &with_cover("10", "a.jpg"),
        &[unlocked("a", LAST), unlocked("b", EARLIER)],
    );
    finish(
        &mut library,
        &listed("20"),
        &[unlocked("a", LAST), pending("b")],
    );

    let all = library.games().unwrap();
    assert_eq!(all.len(), 3);
    for game in all {
        let one = library.game(game.store, &game.store_id).unwrap();
        assert_eq!(one, Some(game));
    }
    assert_eq!(library.game(Store::Steam, "30").unwrap(), None);
}

#[test]
fn the_theme_is_the_one_of_the_system_until_there_is_another() {
    let folder = Folder::new();
    let mut library = folder.open();
    assert_eq!(library.theme().unwrap(), Theme::System);

    for theme in [Theme::Light, Theme::Dark, Theme::System, Theme::Dark] {
        library.save_theme(theme).unwrap();
        assert_eq!(library.theme().unwrap(), theme);
    }
    drop(library);
    assert_eq!(folder.open().theme().unwrap(), Theme::Dark);

    // A newer version could have more themes.
    folder
        .sql()
        .execute("UPDATE settings SET value = 'sepia'", [])
        .unwrap();
    assert_eq!(folder.open().theme().unwrap(), Theme::System);
}

#[test]
fn the_theme_is_saved_while_another_window_syncs() {
    let folder = Folder::new();
    let mut syncing = folder.open();
    start(&mut syncing, &[listed("10"), listed("20")]);
    finish(&mut syncing, &listed("10"), &[]);

    // Something is halfway through saving a game.
    let sql = folder.sql();
    sql.execute_batch("BEGIN IMMEDIATE; UPDATE games SET name = 'Pond';")
        .unwrap();
    let file = folder.file();
    let saving = std::thread::spawn(move || Library::open(&file)?.save_theme(Theme::Dark));
    std::thread::sleep(std::time::Duration::from_millis(100));
    sql.execute_batch("COMMIT").unwrap();
    saving.join().unwrap().expect("it waits for its turn");

    finish(&mut syncing, &listed("20"), &[]);
    assert_eq!(syncing.theme().unwrap(), Theme::Dark);
    assert_eq!(syncing.games().unwrap().len(), 2);
}

/// Some seconds after a moment.
fn after(at: Timestamp, seconds: i64) -> Timestamp {
    Timestamp(at.0 + seconds)
}

fn played(store_id: &str, minutes: u32) -> ListedGame {
    ListedGame {
        playtime_minutes: Some(minutes),
        ..listed(store_id)
    }
}

/// Starts the sync of what changed.
fn update(library: &mut Library, all: &[ListedGame], now: Timestamp) {
    library
        .start_update(Store::Steam, "me", all, now)
        .expect("the sync starts");
}

/// The games that the sync asks about, in order. Each one arrives as soon as it does.
fn bring_all(library: &mut Library, now: Timestamp) -> Vec<String> {
    let mut asked = Vec::new();
    while let Some(game) = library.next_to_sync(Store::Steam).unwrap() {
        library
            .finish_game(Store::Steam, &game, &[], now)
            .expect("the game is saved");
        asked.push(game.store_id);
    }
    asked
}

#[test]
fn every_game_is_asked_about_once_a_day() {
    const DAY: i64 = 24 * 60 * 60;
    let all = [listed("10"), listed("20")];
    let cases = [
        (Some(DAY - 60), false),
        (Some(DAY), true),
        (None, true),
        (Some(-1), true),
        (Some(0), false),
    ];
    for (ago, expected) in cases {
        let folder = Folder::new();
        let mut library = folder.open();
        if let Some(ago) = ago {
            start(&mut library, &all);
            bring_all(&mut library, after(NOW, -ago));
        }
        let state = library.sync_state(Store::Steam).unwrap();
        assert_eq!(state.next_is_a_check(NOW), expected, "{ago:?}");

        update(&mut library, &all, NOW);
        let state = library.sync_state(Store::Steam).unwrap();
        assert_eq!(state.checking, expected, "{ago:?}");
        let asked = bring_all(&mut library, NOW);
        assert_eq!(asked.len(), if expected { 2 } else { 0 }, "{ago:?}");
    }
}

#[test]
fn each_kind_of_sync_remembers_when_it_ended() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all = [listed("10"), listed("20")];
    start(&mut library, &all);
    finish(&mut library, &all[0], &[]);
    let halfway = library.sync_state(Store::Steam).unwrap();
    assert_eq!(halfway, state(Some("me"), 2, 1, 0), "it has not ended");

    // The incomplete ones do not stop it from ending.
    library
        .leave_incomplete(Store::Steam, "20", after(NOW, 60))
        .unwrap();
    let whole = ended(2, 1, after(NOW, 60));
    assert_eq!(library.sync_state(Store::Steam).unwrap(), whole);

    update(
        &mut library,
        &[played("10", 95), listed("20")],
        after(NOW, 90),
    );
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        SyncState {
            left: 2,
            ..whole.clone()
        },
        "a sync that is halfway changes nothing"
    );
    bring_all(&mut library, after(NOW, 120));
    drop(library);
    assert_eq!(
        folder.open().sync_state(Store::Steam).unwrap(),
        SyncState {
            incomplete: 0,
            synced_at: Some(after(NOW, 120)),
            ..whole
        }
    );
}

#[test]
fn a_sync_without_anything_new_ends_at_once() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all = [listed("10"), listed("20")];
    start(&mut library, &all);
    bring_all(&mut library, NOW);
    update(&mut library, &all, after(NOW, 1_800));
    let state = library.sync_state(Store::Steam).unwrap();
    assert_eq!((state.left, state.checking), (0, false));
    assert_eq!(state.synced_at, Some(after(NOW, 1_800)));
    assert_eq!(state.checked_at, Some(NOW));

    // The only one that was left is no longer on the store.
    start(&mut library, &all);
    finish(&mut library, &all[0], &[]);
    update(&mut library, &all[..1], after(NOW, 3_600));
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        ended(1, 0, after(NOW, 3_600))
    );
}

#[test]
fn an_update_keeps_what_was_left_and_asks_about_it_in_order() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all = ["10", "20", "30", "40", "50", "60"].map(listed);
    start(&mut library, &all);
    bring_all(&mut library, NOW);

    // A sync that stops with one incomplete, one that failed and two that are left.
    start(&mut library, &all);
    finish(&mut library, &all[0], &[]);
    library.leave_incomplete(Store::Steam, "20", NOW).unwrap();
    assert!(!library.leave_failed(Store::Steam, "30", NOW).unwrap());
    finish(&mut library, &all[3], &[]);

    let mut listed = all.clone();
    listed[0].playtime_minutes = Some(95);
    update(&mut library, &listed, NOW);
    let state = library.sync_state(Store::Steam).unwrap();
    assert!(state.checking, "it is still the same one");
    assert_eq!((state.total, state.left, state.incomplete), (6, 5, 1));
    assert_eq!(
        bring_all(&mut library, NOW),
        ["10", "50", "60", "30", "20"],
        "what changed, what was left, what failed and what was incomplete"
    );

    // Without anything left, only the one that the store does not list goes.
    start(&mut library, &all);
    update(&mut library, &all[1..], NOW);
    assert_eq!(bring_all(&mut library, NOW), ["20", "30", "40", "50", "60"]);
}

#[test]
fn an_incomplete_game_is_still_incomplete_while_it_is_asked_about_again() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all = [listed("10"), listed("20")];
    start(&mut library, &all);
    finish(&mut library, &all[0], &[pending("a")]);
    library.leave_incomplete(Store::Steam, "20", NOW).unwrap();
    let incomplete = |library: &Library| {
        let games = library.incomplete_games().unwrap();
        games
            .into_iter()
            .map(|(_, game)| game.store_id)
            .collect::<Vec<_>>()
    };

    for _ in 0..2 {
        update(&mut library, &all, NOW);
        assert_eq!(incomplete(&library), ["20"]);
        assert_eq!(library.sync_state(Store::Steam).unwrap().left, 1);
        library.leave_incomplete(Store::Steam, "20", NOW).unwrap();
        assert_eq!(incomplete(&library), ["20"]);
        assert_eq!(library.sync_state(Store::Steam).unwrap().left, 0);
    }
    update(&mut library, &all, NOW);
    finish(&mut library, &all[1], &[pending("a")]);
    assert_eq!(incomplete(&library), [""; 0]);
}

#[test]
fn a_hidden_incomplete_game_stays_hidden_until_it_arrives() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all = ["10", "20", "30"].map(listed);
    let counts = |library: &Library| {
        let state = library.sync_state(Store::Steam).unwrap();
        (state.incomplete, state.hidden)
    };
    start(&mut library, &all);
    finish(&mut library, &all[2], &[]);
    for id in ["10", "20"] {
        library.leave_incomplete(Store::Steam, id, NOW).unwrap();
    }
    assert_eq!(counts(&library), (2, 0));

    // Another window has the library.
    let both = ["10", "20"].map(str::to_owned);
    folder.open().hide_incomplete(Store::Steam, &both).unwrap();
    assert_eq!(counts(&library), (2, 2));
    drop(library);
    let mut library = folder.open();
    assert_eq!(counts(&library), (2, 2));

    // The same two again, and then only one of them.
    update(&mut library, &all, NOW);
    assert_eq!(counts(&library), (2, 2), "also while it asks about them");
    for id in ["10", "20"] {
        library.leave_incomplete(Store::Steam, id, NOW).unwrap();
    }
    assert_eq!(counts(&library), (2, 2));
    update(&mut library, &all, NOW);
    library.leave_incomplete(Store::Steam, "10", NOW).unwrap();
    finish(&mut library, &all[1], &[]);
    assert_eq!(counts(&library), (1, 1));

    // One more, and one that arrived before.
    let listed = [listed("10"), played("20", 95), played("30", 95)];
    update(&mut library, &listed, NOW);
    for id in ["10", "20", "30"] {
        library.leave_incomplete(Store::Steam, id, NOW).unwrap();
    }
    assert_eq!(counts(&library), (3, 1));
}

#[test]
fn only_the_incomplete_games_that_the_person_saw_are_hidden() {
    let folder = Folder::new();
    let mut library = folder.open();
    start(&mut library, &["10", "20", "30"].map(listed));
    for id in ["10", "20"] {
        library.leave_incomplete(Store::Steam, id, NOW).unwrap();
    }
    // The second one was not there yet. The third one has not been asked about, and the library
    // does not know the last one.
    let seen = ["10", "30", "40"].map(str::to_owned);
    library.hide_incomplete(Store::Steam, &seen).unwrap();
    let state = library.sync_state(Store::Steam).unwrap();
    assert_eq!((state.incomplete, state.hidden), (2, 1));

    library.leave_incomplete(Store::Steam, "30", NOW).unwrap();
    let state = library.sync_state(Store::Steam).unwrap();
    assert_eq!((state.incomplete, state.hidden), (3, 1));
}

#[test]
fn the_switches_are_on_until_someone_turns_them_off() {
    let folder = Folder::new();
    // The library has no account yet.
    let mut library = folder.open();
    assert!(library.syncs_on_its_own().unwrap());
    assert!(library.uses(Store::Steam).unwrap());

    library.save_uses(Store::Steam, false).unwrap();
    assert!(!library.uses(Store::Steam).unwrap());
    assert!(library.uses(Store::Xbox).unwrap(), "each store has its own");
    assert!(library.syncs_on_its_own().unwrap());

    // Another window syncs, and it does not wait for it.
    start(&mut library, &[listed("10")]);
    folder.open().save_syncs_on_its_own(false).unwrap();
    assert!(!library.syncs_on_its_own().unwrap());
    library.save_uses(Store::Steam, true).unwrap();
    drop(library);

    let library = folder.open();
    assert!(!library.syncs_on_its_own().unwrap());
    assert!(library.uses(Store::Steam).unwrap());
    drop(library);

    // A newer version could say something else.
    folder
        .sql()
        .execute("UPDATE settings SET value = 'sometimes'", [])
        .unwrap();
    let library = folder.open();
    assert!(library.syncs_on_its_own().unwrap());
    assert!(library.uses(Store::Steam).unwrap());
}

#[test]
fn a_program_without_achievements_is_only_new_once() {
    let folder = Folder::new();
    let mut library = folder.open();
    let program = |minutes| ListedGame {
        playtime_minutes: minutes,
        ..program("10")
    };
    let asked = |library: &mut Library, minutes| {
        update(library, &[program(minutes)], NOW);
        !bring_all(library, NOW).is_empty()
    };
    assert!(asked(&mut library, Some(5)));
    assert!(!asked(&mut library, Some(5)));
    assert!(!asked(&mut library, None), "the store does not say");
    assert!(asked(&mut library, Some(8)));
    assert!(!asked(&mut library, Some(8)));
    assert_eq!(library.games().unwrap(), []);

    // It gets achievements, and now it is one more game.
    update(&mut library, &[program(Some(9))], NOW);
    finish(&mut library, &program(Some(9)), &[pending("a")]);
    assert!(!asked(&mut library, Some(9)));
    update(&mut library, &[program(Some(8))], NOW);
    assert!(library.next_to_sync(Store::Steam).unwrap().is_some());
}

#[test]
fn among_the_games_that_failed_as_many_times_the_one_that_was_played_goes_first() {
    let folder = Folder::new();
    let mut library = folder.open();
    let mut all = ["10", "20", "30"].map(listed);
    let fail_twice = |library: &mut Library, all: &[ListedGame]| {
        start(library, all);
        while let Some(game) = library.next_to_sync(Store::Steam).unwrap() {
            library
                .leave_failed(Store::Steam, &game.store_id, NOW)
                .unwrap();
        }
    };
    start(&mut library, &all);
    bring_all(&mut library, NOW);
    fail_twice(&mut library, &all);
    all[2].playtime_minutes = Some(95);
    update(&mut library, &all, NOW);
    for _ in 0..2 {
        library.leave_failed(Store::Steam, "30", NOW).unwrap();
    }
    assert!(
        library
            .end_without_the_incomplete(Store::Steam, NOW)
            .unwrap()
    );

    update(&mut library, &all, NOW);
    assert_eq!(bring_all(&mut library, NOW), ["30", "10", "20"]);
}
