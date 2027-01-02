//! What is found by its name. The games are made up.

use std::{path::PathBuf, thread};

use completoad_core::{
    library::{Achievement, Details, Library, ListedGame, Progress, Store, Timestamp},
    search::{Found, Search, Text},
    shelf::Note,
};
use tempfile::TempDir;

const NOW: Timestamp = Timestamp(1_800_000_000);

struct Folder {
    library: Library,
    file: PathBuf,
    _folder: TempDir,
}

impl Folder {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let file = folder.path().join("library.db");
        Self {
            library: Library::open(&file).expect("the library opens"),
            file,
            _folder: folder,
        }
    }

    /// A library with these games, and what each one has.
    fn with(games: &[(&str, &[Achievement])]) -> Self {
        let mut folder = Self::new();
        let listed: Vec<_> = games.iter().map(|(name, _)| game(name)).collect();
        folder.sync(&listed);
        for (name, all) in games {
            folder.bring(name, all);
        }
        folder
    }

    fn sync(&mut self, games: &[ListedGame]) {
        self.library
            .start_sync(Store::Steam, "me", games)
            .expect("the sync starts");
    }

    fn bring(&mut self, name: &str, all: &[Achievement]) {
        self.library
            .finish_game(Store::Steam, &game(name), all, NOW)
            .expect("the game is saved");
    }

    fn leave_incomplete(&mut self, name: &str) {
        self.library
            .leave_incomplete(Store::Steam, &game(name).store_id, NOW)
            .unwrap();
    }

    fn read(&self) -> Search {
        Search::read(&self.library).expect("the library can be read")
    }

    fn find(&self, written: &str) -> Found {
        self.read().find(written)
    }

    /// The names of the games that are found.
    fn games(&self, written: &str) -> Vec<String> {
        let games = self.find(written).games.shown;
        games.iter().map(|game| game.name.clone()).collect()
    }

    /// The game and the id of the achievements that are found.
    fn achievements(&self, written: &str) -> Vec<(String, String)> {
        let achievements = self.find(written).achievements.shown.into_iter();
        achievements
            .map(|one| (one.game.name.clone(), one.store_id))
            .collect()
    }

    /// What is said about the only achievement that is found.
    fn text(&self, written: &str) -> Text {
        let mut found = self.find(written).achievements;
        assert_eq!((found.shown.len(), found.total), (1, 1));
        found.shown.remove(0).text
    }
}

fn game(name: &str) -> ListedGame {
    ListedGame {
        store_id: format!("id of {name}"),
        name: name.to_owned(),
        cover: Some(format!("{name}.jpg")),
        playtime_minutes: Some(10),
        program: false,
        details: Details::default(),
    }
}

fn pending(id: &str, name: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: name.to_owned(),
        description: Some(format!("How to get {id}")),
        icon: Some(format!("{id}.jpg")),
        secret: Some(false),
        rarity: None,
        progress: Progress::Pending,
    }
}

fn unlocked(id: &str, name: &str) -> Achievement {
    Achievement {
        progress: Progress::Unlocked { at: None },
        ..pending(id, name)
    }
}

#[test]
fn accents_and_capital_letters_do_not_matter() {
    let folder = Folder::with(&[
        ("Pokémon", &[]),
        ("Ñandú", &[]),
        ("か", &[]),
        ("İstanbul", &[]),
    ]);
    for written in ["pokemon", "POKÉMON", " pokémon ", "Poke\u{301}mon", "kém"] {
        assert_eq!(folder.games(written), ["Pokémon"], "{written:?}");
    }
    assert_eq!(folder.games("nandu"), ["Ñandú"]);
    assert_eq!(folder.games("istanbul"), ["İstanbul"]);
    // They are two letters and not one with an accent.
    assert_eq!(folder.games("が"), [""; 0]);
    assert_eq!(folder.games("か"), ["か"]);
}

#[test]
fn only_the_names_are_searched() {
    let folder = Folder::with(&[("Pond", &[pending("a", "First jump")])]);
    assert_eq!(folder.achievements("jump").len(), 1);
    assert_eq!(folder.find("how to get"), Found::default());
    assert_eq!(folder.find("id of"), Found::default());
}

#[test]
fn the_ones_that_start_with_it_go_first() {
    let names = ["Golf It!", "A golf story", "Álamo golf", "Golf Gang"];
    let folder = Folder::with(&names.map(|name| (name, &[][..])));
    let sorted = ["Golf Gang", "Golf It!", "A golf story", "Álamo golf"];
    assert_eq!(folder.games("golf"), sorted);
}

#[test]
fn achievements_with_the_same_name_go_by_their_game() {
    let folder = Folder::with(&[
        ("Pond", &[pending("z", "Winner"), unlocked("a", "Winner")]),
        ("élan", &[pending("m", "winner"), pending("b", "A winner")]),
    ]);
    let found = folder.achievements("winner");
    let found: Vec<_> = found.iter().map(|(game, id)| (&**game, &**id)).collect();
    // In the same game, they go in the order of the store.
    let sorted = [("élan", "m"), ("Pond", "z"), ("Pond", "a"), ("élan", "b")];
    assert_eq!(found, sorted);
}

#[test]
fn it_says_how_many_there_are_and_shows_some() {
    let many = |count: usize| -> Vec<_> {
        let ids = (0..count).map(|index| format!("{index:03}"));
        ids.map(|id| pending(&id, &format!("Frog {id}"))).collect()
    };
    let counts = |games: usize, achievements: usize| {
        let names: Vec<_> = (0..games).map(|index| format!("Frog {index}")).collect();
        let all = many(achievements);
        let mut games: Vec<(&str, &[Achievement])> = Vec::new();
        games.extend(names.iter().map(|name| (&**name, &[][..])));
        games[0].1 = &all;
        let found = Folder::with(&games).find("frog");
        let (games, achievements) = (found.games, found.achievements);
        assert_eq!(games.shown[0].name, "Frog 0");
        assert_eq!(achievements.shown[0].name, "Frog 000");
        (
            (games.shown.len(), games.total),
            (achievements.shown.len(), achievements.total),
        )
    };
    assert_eq!(counts(9, 340), ((8, 9), (12, 340)));
    assert_eq!(counts(8, 12), ((8, 8), (12, 12)));
}

#[test]
fn without_text_nothing_is_found() {
    let folder = Folder::with(&[("A game", &[pending("a", "An achievement")])]);
    // The last one is an accent on its own.
    for written in ["", " ", "\t \u{3000}", "\u{301}"] {
        assert_eq!(folder.find(written), Found::default(), "{written:?}");
    }
}

#[test]
fn a_secret_that_is_missing_is_never_read() {
    let with = |one: Achievement, secret, description: Option<&str>| Achievement {
        secret,
        description: description.map(str::to_owned),
        ..one
    };
    let folder = Folder::with(&[(
        "Pond",
        &[
            with(pending("1", "Hidden"), Some(true), Some("Kiss the frog")),
            with(pending("2", "Silent"), Some(true), None),
            with(unlocked("3", "Told"), Some(true), Some("Feed the frog")),
            with(pending("4", "Unknown"), None, Some("Wash the frog")),
            with(pending("5", "Plain"), Some(false), Some("Meet the frog")),
            with(pending("6", "Bare"), Some(false), None),
            with(unlocked("7", "Done"), Some(false), None),
        ],
    )]);
    assert_eq!(folder.text("hidden"), Text::Secret);
    assert_eq!(folder.text("silent"), Text::Secret);
    assert_eq!(folder.text("told"), Text::Visible("Feed the frog".into()));
    // Nobody knows yet whether it is a secret.
    assert_eq!(folder.text("unknown"), Text::Nothing);
    assert_eq!(folder.text("plain"), Text::Visible("Meet the frog".into()));
    assert_eq!(folder.text("bare"), Text::Nothing);
    assert_eq!(folder.text("done"), Text::Nothing);

    let read = format!("{:?}", folder.read());
    assert!(read.contains("Meet the frog"));
    assert!(!read.contains("Kiss") && !read.contains("Wash"), "{read}");
}

#[test]
fn an_achievement_that_the_store_removed_is_only_found_if_the_person_has_it() {
    let mut folder = Folder::with(&[(
        "Pond",
        &[
            pending("a", "Frog a"),
            unlocked("b", "Frog b"),
            pending("c", "Frog c"),
        ],
    )]);
    folder.sync(&[game("Pond")]);
    folder.bring("Pond", &[pending("c", "Frog c")]);

    let found = folder.find("frog").achievements.shown;
    let found: Vec<_> = found.iter().map(|one| (&*one.name, one.unlocked)).collect();
    assert_eq!(found, [("Frog b", true), ("Frog c", false)]);
}

#[test]
fn every_game_of_the_shelf_is_found_once() {
    let one = [unlocked("a", "One"), pending("b", "Two")];
    let mut folder = Folder::with(&[
        ("Game that left", &one),
        ("Game without achievements", &[]),
        ("Game that did not change", &one),
        ("Game that waits", &one),
    ]);
    folder.sync(&[
        game("Game without achievements"),
        game("Game that did not change"),
        game("Game that waits"),
        game("Game that is new"),
        game("Game that is new and waits"),
    ]);
    folder.leave_incomplete("Game that did not change");
    folder.leave_incomplete("Game that is new");

    let found = folder.find("game");
    let games = found.games.shown.iter();
    let games: Vec<_> = games
        .map(|game| (&*game.name, game.progress, game.note))
        .collect();
    assert_eq!(
        games,
        [
            (
                "Game that did not change",
                Some((1, 2)),
                Some(Note::NotUpdated)
            ),
            ("Game that is new", None, Some(Note::NotBroughtIn)),
            ("Game that left", Some((1, 2)), Some(Note::LeftLibrary)),
            // The sync has not reached it, so nothing is wrong with it. The new one that waits like
            // this is not in the shelf either.
            ("Game that waits", Some((1, 2)), None),
            ("Game without achievements", None, None),
        ]
    );
    assert_eq!(found.games.total, 5);
    assert_eq!(
        found.games.shown[1].cover.as_deref(),
        Some("Game that is new.jpg")
    );

    // An achievement says which game it is from.
    let achievements = folder.find("two").achievements.shown;
    let left = achievements
        .iter()
        .find(|one| one.game.name == "Game that left");
    assert_eq!(left.unwrap().game.note, Some(Note::LeftLibrary));
    assert_eq!(left.unwrap().icon.as_deref(), Some("b.jpg"));
}

#[test]
fn a_game_that_a_sync_saves_meanwhile_is_always_found_once() {
    let names: Vec<_> = (0..60).map(|index| format!("Game {index:02}")).collect();
    let mut folder = Folder::new();
    folder.sync(&names.iter().map(|name| game(name)).collect::<Vec<_>>());
    for name in &names {
        folder.leave_incomplete(name);
    }

    let mut other = Library::open(&folder.file).unwrap();
    let to_save = names.clone();
    let saving = thread::spawn(move || {
        for name in to_save {
            other
                .finish_game(Store::Steam, &game(&name), &[pending("a", &name)], NOW)
                .expect("the game is saved");
        }
    });
    let mut is_last = false;
    while !is_last {
        is_last = saving.is_finished();
        // Each one is new in the library, so it was only among the incomplete ones before.
        let found = folder.find("game");
        assert_eq!(found.games.total, 60);
    }
    saving.join().unwrap();
    let found = folder.find("game");
    assert_eq!((found.games.total, found.achievements.total), (60, 60));
    assert_eq!(found.games.shown[0].note, None);
}
