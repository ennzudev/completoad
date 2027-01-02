//! The games that the person pinned, and what is missing in them. The games are made up.

use completoad_core::{
    detail::{Description, Detail, Missing},
    library::{
        Achievement, DateSource, Error, Library, ListedGame, Progress, Store, SyncState, Theme,
        Timestamp,
    },
    pinned::{Pinned, PinnedGame},
};
use rusqlite::Connection;
use tempfile::TempDir;

const LAST: Timestamp = Timestamp(1_700_000_000);
const NOW: Timestamp = Timestamp(1_800_000_000);

/// A folder for one library.
struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("a temporary folder can be created"))
    }

    fn open(&self) -> Library {
        Library::open(&self.0.path().join("library.db")).expect("the library opens")
    }

    /// The same file, without going through `Library`.
    fn sql(&self) -> Connection {
        Connection::open(self.0.path().join("library.db")).expect("the file opens")
    }
}

fn listed(store_id: &str) -> ListedGame {
    ListedGame {
        store_id: store_id.to_owned(),
        name: format!("Game {store_id}"),
        cover: Some(format!("{store_id}.jpg")),
        playtime_minutes: Some(90),
        program: false,
        details: Default::default(),
    }
}

fn pending(id: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: format!("Name of {id}"),
        description: Some(format!("How to get {id}")),
        icon: Some(format!("{id}.png")),
        secret: Some(false),
        rarity: Some(500),
        progress: Progress::Pending,
    }
}

fn unlocked(id: &str) -> Achievement {
    Achievement {
        progress: Progress::Unlocked { at: Some(LAST) },
        ..pending(id)
    }
}

/// Syncs games as the store has them now.
fn sync(library: &mut Library, games: &[(&str, &[Achievement])]) {
    let all: Vec<_> = games.iter().map(|(id, _)| listed(id)).collect();
    library.start_sync(Store::Steam, "me", &all).unwrap();
    for (game, (_, achievements)) in all.iter().zip(games) {
        finish(library, game, achievements).unwrap();
    }
}

fn finish(library: &mut Library, game: &ListedGame, all: &[Achievement]) -> Result<(), Error> {
    library.finish_game(Store::Steam, game, all, NOW)
}

fn pin(library: &mut Library, id: &str) {
    library.pin(Store::Steam, id).expect("it can be saved");
}

fn unpin(library: &mut Library, id: &str) {
    library.unpin(Store::Steam, id).expect("it can be saved");
}

fn read(library: &Library) -> Vec<PinnedGame> {
    Pinned::read(library).expect("they can be read").games
}

/// The id of each pinned game and how many achievements are missing in it.
fn pinned(library: &Library) -> Vec<(String, usize)> {
    let games = read(library).into_iter();
    games
        .map(|game| (game.store_id, game.missing.len()))
        .collect()
}

fn ids(library: &Library) -> Vec<String> {
    pinned(library).into_iter().map(|(id, _)| id).collect()
}

#[test]
fn the_games_are_in_the_order_in_which_they_were_pinned() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all: &[Achievement] = &[pending("a")];
    sync(&mut library, &["10", "20", "30"].map(|id| (id, all)));
    assert_eq!(ids(&library), [""; 0]);
    for id in ["30", "10", "20"] {
        pin(&mut library, id);
    }
    assert_eq!(ids(&library), ["30", "10", "20"]);

    // It goes to the end only if it was not there.
    pin(&mut library, "30");
    assert_eq!(ids(&library), ["30", "10", "20"]);
    unpin(&mut library, "10");
    assert_eq!(ids(&library), ["30", "20"]);
    pin(&mut library, "10");
    assert_eq!(ids(&library), ["30", "20", "10"]);
    unpin(&mut library, "10");
    unpin(&mut library, "10");
    pin(&mut library, "10");

    drop(library);
    assert_eq!(ids(&folder.open()), ["30", "20", "10"]);
}

#[test]
fn only_a_game_with_something_missing_can_be_pinned() {
    let folder = Folder::new();
    let mut library = folder.open();
    sync(
        &mut library,
        &[("10", &[unlocked("a")]), ("20", &[]), ("30", &[])],
    );
    library
        .start_sync(Store::Steam, "me", &["10", "20", "30", "40"].map(listed))
        .unwrap();
    library.leave_incomplete(Store::Steam, "40", NOW).unwrap();
    // The last one is not in the library, and nobody has the one before it.
    for id in ["10", "20", "40", "50"] {
        pin(&mut library, id);
        unpin(&mut library, id);
        pin(&mut library, id);
    }
    assert_eq!(ids(&library), [""; 0]);

    // One that was completed and has something new.
    sync(&mut library, &[("10", &[unlocked("a"), pending("b")])]);
    pin(&mut library, "10");
    assert_eq!(pinned(&library), [("10".to_owned(), 1)]);

    // The same id in another store is another game.
    let other = library.save_game(Store::Xbox, "10", "Pond").unwrap();
    library
        .save_achievements(other, &[pending("a")], NOW)
        .unwrap();
    library.unpin(Store::Xbox, "10").unwrap();
    assert_eq!(ids(&library), ["10"]);
    library.pin(Store::Xbox, "10").unwrap();
    let stores: Vec<_> = read(&library).iter().map(|game| game.store).collect();
    assert_eq!(stores, [Store::Steam, Store::Xbox]);
}

#[test]
fn a_game_is_no_longer_pinned_once_it_is_completed() {
    type Save = fn(&mut Library, &[Achievement]);
    let by_a_sync: Save = |library, all| finish(library, &listed("10"), all).unwrap();
    let on_its_own: Save = |library, all| {
        let game = library.game(Store::Steam, "10").unwrap().unwrap();
        library.save_achievements(game.id, all, NOW).unwrap();
    };
    for save in [by_a_sync, on_its_own] {
        let folder = Folder::new();
        let mut library = folder.open();
        let other: (&str, &[Achievement]) = ("20", &[pending("a")]);
        sync(
            &mut library,
            &[("10", &[pending("a"), pending("b")]), other],
        );
        pin(&mut library, "10");
        pin(&mut library, "20");

        save(&mut library, &[unlocked("a"), pending("b")]);
        assert_eq!(pinned(&library)[0], ("10".to_owned(), 1));
        save(&mut library, &[unlocked("a"), unlocked("b")]);
        assert_eq!(ids(&library), ["20"]);

        // A new one does not bring it back, but the person can.
        let all = [unlocked("a"), unlocked("b"), pending("c")];
        save(&mut library, &all);
        assert_eq!(ids(&library), ["20"]);
        pin(&mut library, "10");
        assert_eq!(ids(&library), ["20", "10"]);
        save(&mut library, &all);
        assert_eq!(ids(&library), ["20", "10"], "it already had a medal");
    }
}

#[test]
fn a_game_stays_pinned_unless_nothing_is_missing() {
    let folder = Folder::new();
    let mut library = folder.open();
    sync(&mut library, &[("10", &[unlocked("a"), pending("b")])]);
    pin(&mut library, "10");
    let as_it_was = [("10".to_owned(), 1)];

    let start = |library: &mut Library| {
        let games = [listed("10")];
        library.start_sync(Store::Steam, "me", &games).unwrap();
    };
    start(&mut library);
    let error = finish(&mut library, &listed("10"), &[]).unwrap_err();
    assert!(matches!(error, Error::AchievementsMissing), "{error}");
    assert_eq!(pinned(&library), as_it_was);
    library.leave_incomplete(Store::Steam, "10", NOW).unwrap();
    assert_eq!(pinned(&library), as_it_was);
    start(&mut library);
    while !library.leave_failed(Store::Steam, "10", NOW).unwrap() {
        assert_eq!(pinned(&library), as_it_was);
    }
    assert_eq!(pinned(&library), as_it_was);
    start(&mut library);

    // The store removes the only one that was missing.
    finish(&mut library, &listed("10"), &[unlocked("a")]).unwrap();
    assert_eq!(ids(&library), [""; 0]);
    pin(&mut library, "10");
    assert_eq!(ids(&library), [""; 0]);
}

#[test]
fn a_game_that_leaves_the_store_stays_pinned_and_says_it() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all: &[Achievement] = &[pending("a")];
    sync(&mut library, &[("10", all), ("20", all)]);
    pin(&mut library, "10");
    pin(&mut library, "20");
    let left = |library: &Library| -> Vec<bool> {
        let games = read(library).into_iter();
        games.map(|game| game.has_left).collect()
    };
    assert_eq!(left(&library), [false, false]);
    sync(&mut library, &[("20", all)]);
    assert_eq!(ids(&library), ["10", "20"]);
    assert_eq!(left(&library), [true, false]);
}

/// Everything that a screen can show about what is missing.
fn said(missing: &[Missing]) -> Vec<String> {
    let said = missing.iter().map(|one| {
        let description = match &one.description {
            Description::Secret(secret) => format!("secret {:?}", secret.reveal()),
            other => format!("{other:?}"),
        };
        let (id, name) = (&one.store_id, &one.name);
        format!("{id} {name} {:?} {:?} {description}", one.icon, one.rarity)
    });
    said.collect()
}

#[test]
fn what_is_missing_is_the_same_as_in_the_screen_of_the_game() {
    let folder = Folder::new();
    let mut library = folder.open();
    let rare = Achievement {
        rarity: Some(12),
        secret: Some(true),
        ..pending("rare")
    };
    let nobody_knows = Achievement {
        rarity: None,
        icon: None,
        ..pending("nobody knows")
    };
    let from_before = Achievement {
        secret: None,
        ..pending("from before")
    };
    let common = Achievement {
        rarity: Some(900),
        description: None,
        ..pending("common")
    };
    let empty_secret = Achievement {
        secret: Some(true),
        description: None,
        rarity: Some(12),
        ..pending("empty secret")
    };
    let all = [
        rare,
        nobody_knows,
        unlocked("mine"),
        from_before,
        common,
        empty_secret,
    ];
    let done = [unlocked("a")];
    sync(&mut library, &[("10", &done), ("20", &all)]);
    sync(
        &mut library,
        &[
            ("10", &[unlocked("a"), pending("b"), pending("c")]),
            ("20", &all),
        ],
    );
    pin(&mut library, "20");
    pin(&mut library, "10");

    let pinned = Pinned::read(&library).unwrap();
    assert_eq!(pinned.missing(), 7);
    let games = &pinned.games;
    let about: Vec<_> = games
        .iter()
        .map(|game| (&*game.store_id, &*game.name, game.cover.as_deref()))
        .collect();
    assert_eq!(
        about,
        [
            ("20", "Game 20", Some("20.jpg")),
            ("10", "Game 10", Some("10.jpg")),
        ]
    );
    let order: Vec<_> = games[0].missing.iter().map(|one| &*one.store_id).collect();
    assert_eq!(
        order,
        [
            "common",
            "from before",
            "rare",
            "empty secret",
            "nobody knows"
        ]
    );
    for game in games {
        let detail = Detail::read(&library, game.store, &game.store_id);
        let detail = detail.unwrap().unwrap();
        assert_eq!(said(&game.missing), said(&detail.missing));
    }
    let new: Vec<_> = games.iter().map(|game| game.is_new).collect();
    assert_eq!(new, [false, true], "only one of them was completed");
}

#[test]
fn a_game_can_be_pinned_while_another_window_syncs() {
    let folder = Folder::new();
    let mut library = folder.open();
    let all: &[Achievement] = &[pending("a"), pending("b")];
    sync(&mut library, &[("10", all), ("20", all)]);

    let mut syncing = folder.open();
    let games = ["10", "20"].map(listed);
    syncing.start_sync(Store::Steam, "me", &games).unwrap();
    pin(&mut library, "20");
    pin(&mut library, "10");
    finish(&mut syncing, &games[0], &[unlocked("a"), pending("b")]).unwrap();
    unpin(&mut library, "20");
    finish(&mut syncing, &games[1], all).unwrap();
    assert_eq!(pinned(&syncing), [("10".to_owned(), 1)]);
    assert_eq!(pinned(&library), [("10".to_owned(), 1)]);
    assert_eq!(library.sync_state(Store::Steam).unwrap().left, 0);
}

#[test]
fn the_menu_is_open_until_someone_closes_it() {
    let folder = Folder::new();
    let mut library = folder.open();
    assert!(library.menu_is_open().unwrap());
    library.save_menu_is_open(false).unwrap();
    drop(library);

    let mut library = folder.open();
    assert!(!library.menu_is_open().unwrap());
    assert!(library.syncs_on_its_own().unwrap(), "it is another setting");
    library.save_menu_is_open(true).unwrap();
    assert!(folder.open().menu_is_open().unwrap());
}

#[test]
fn a_library_of_the_fifth_version_keeps_everything() {
    let folder = Folder::new();
    let fifth = folder.sql();
    for migration in [
        include_str!("../migrations/0001_library.sql"),
        include_str!("../migrations/0002_steam.sql"),
        include_str!("../migrations/0003_shelf.sql"),
        include_str!("../migrations/0004_detail.sql"),
        include_str!("../migrations/0005_automatic_sync.sql"),
    ] {
        fifth.execute_batch(migration).unwrap();
    }
    fifth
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
             INSERT INTO accounts (store, store_id, listed, synced_at, checked_at, checking)
                 VALUES ('steam', 'me', 5, 1700000100, 1700000050, 1);
             INSERT INTO sync_queue
                 (id, store, store_id, name, playtime_minutes, program, incomplete, turn, failures,
                  hidden)
             VALUES
                 (3, 'steam', '30', 'River', 5, 0, 0, 1, 0, 0),
                 (4, 'steam', '10', 'Pond', 95, 0, 1, NULL, 0, 1),
                 (5, 'steam', '40', 'Marsh', 7, 0, 1, NULL, 0, 0);
             INSERT INTO left_out VALUES ('steam', '50', 12);
             INSERT INTO settings VALUES ('theme', 'light'), ('automatic sync', 'off');
             PRAGMA user_version = 5;",
        )
        .unwrap();
    // Everything that a table has, as text.
    let rows = |connection: &Connection, table: &str| -> Vec<Vec<String>> {
        let mut statement = connection
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
            .unwrap();
        let columns = statement.column_count();
        let rows = statement.query_map([], |row| {
            (0..columns)
                .map(|column| Ok(format!("{:?}", row.get_ref(column)?)))
                .collect()
        });
        rows.unwrap().collect::<Result<_, _>>().unwrap()
    };
    let tables = [
        "games",
        "achievements",
        "medals",
        "accounts",
        "sync_queue",
        "left_out",
        "settings",
    ];
    let before = tables.map(|table| rows(&fifth, table));
    drop(fifth);

    let mut library = folder.open();
    assert_eq!(tables.map(|table| rows(&folder.sql(), table)), before);
    assert_eq!(ids(&library), [""; 0]);
    assert!(library.menu_is_open().unwrap());

    // And it is read as before.
    let games = library.games().unwrap();
    let medal = games[0].medal.unwrap();
    assert_eq!(
        (medal.awarded_at, medal.date_source),
        (LAST, DateSource::Store)
    );
    assert_eq!((games[0].in_library, games[1].in_library), (true, false));
    assert_eq!(library.theme().unwrap(), Theme::Light);
    assert!(!library.syncs_on_its_own().unwrap());
    assert_eq!(
        library.sync_state(Store::Steam).unwrap(),
        SyncState {
            account: Some("me".to_owned()),
            total: 5,
            left: 1,
            incomplete: 2,
            hidden: 1,
            checking: true,
            synced_at: Some(Timestamp(1_700_000_100)),
            checked_at: Some(Timestamp(1_700_000_050)),
        }
    );

    pin(&mut library, "20");
    assert_eq!(pinned(&library), [("20".to_owned(), 1)]);
}
