//! Which section each game goes in. The games are made up.

use completoad_core::{
    library::{Achievement, Details, GameId, Library, ListedGame, Progress, Store, Timestamp},
    shelf::{Note, SectionKind, Shelf, ShelfGame},
    steam::Finished,
};
use tempfile::TempDir;

const EARLIER: Timestamp = Timestamp(1_600_000_000);
const LAST: Timestamp = Timestamp(1_700_000_000);
const NOW: Timestamp = Timestamp(1_800_000_000);

struct Folder {
    library: Library,
    _folder: TempDir,
}

impl Folder {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let library = Library::open(&folder.path().join("library.db")).expect("the library opens");
        Self {
            library,
            _folder: folder,
        }
    }

    fn sync(&mut self, games: &[ListedGame]) {
        self.library
            .start_sync(Store::Steam, "me", games)
            .expect("the sync starts");
    }

    /// Brings a game with some achievements unlocked on a date, out of how many.
    fn bring(&mut self, game: &ListedGame, unlocked: u32, total: u32, at: Timestamp) -> GameId {
        let all: Vec<_> = (0..total)
            .map(|index| Achievement {
                store_id: index.to_string(),
                name: String::new(),
                description: None,
                icon: None,
                secret: None,
                rarity: None,
                progress: match index < unlocked {
                    true => Progress::Unlocked { at: Some(at) },
                    false => Progress::Pending,
                },
            })
            .collect();
        self.library
            .finish_game(Store::Steam, game, &all, NOW)
            .expect("the game is saved");
        let saved = self.library.game(Store::Steam, &game.store_id).unwrap();
        saved.expect("the game is in the library").id
    }

    fn leave_incomplete(&mut self, game: &ListedGame) {
        self.library
            .leave_incomplete(Store::Steam, &game.store_id, NOW)
            .unwrap();
    }

    fn shelf(&self) -> Shelf {
        Shelf::read(&self.library).expect("the library can be read")
    }

    /// The names of the games of each section.
    fn sections(&self) -> Vec<(SectionKind, Vec<String>)> {
        names(&self.shelf())
    }

    fn only(&self, name: &str) -> ShelfGame {
        let sections = self.shelf().sections();
        let mut found = sections
            .into_iter()
            .flat_map(|section| section.games)
            .filter(|game| game.name == name);
        let game = found.next().unwrap_or_else(|| panic!("there is no {name}"));
        assert_eq!(found.next(), None, "{name} is only once");
        game
    }
}

fn names(shelf: &Shelf) -> Vec<(SectionKind, Vec<String>)> {
    let sections = shelf.sections().into_iter();
    sections
        .map(|section| {
            let names = section.games.into_iter().map(|game| game.name).collect();
            (section.kind, names)
        })
        .collect()
}

fn listed(name: &str, minutes: Option<u32>) -> ListedGame {
    ListedGame {
        store_id: format!("id of {name}"),
        name: name.to_owned(),
        cover: Some(format!("{name}.jpg")),
        playtime_minutes: minutes,
        program: false,
        details: Details::default(),
    }
}

fn section(kind: SectionKind, names: &[&str]) -> (SectionKind, Vec<String>) {
    (kind, names.iter().map(|&name| name.to_owned()).collect())
}

#[test]
fn each_game_is_once_in_its_section() {
    let mut folder = Folder::new();
    let started = listed("Started", None);
    let done = listed("Done", Some(10));
    let grown = listed("Grown", Some(10));
    let played = listed("Played", Some(1));
    let untouched = listed("Untouched", Some(0));
    let silent = listed("Silent", None);
    let plain = listed("Plain", Some(500));
    let all = [
        &started, &done, &grown, &played, &untouched, &silent, &plain,
    ]
    .map(Clone::clone);
    folder.sync(&all);
    folder.bring(&started, 1, 2, LAST);
    folder.bring(&done, 2, 2, LAST);
    let medal = folder.bring(&grown, 3, 3, LAST);
    folder.bring(&grown, 3, 7, LAST);
    folder.bring(&played, 0, 5, LAST);
    folder.bring(&untouched, 0, 5, LAST);
    folder.bring(&silent, 0, 5, LAST);
    folder.bring(&plain, 0, 0, LAST);

    let games = folder.library.games().unwrap();
    let grown = games.iter().find(|game| game.id == medal).unwrap();
    assert!(grown.medal.is_some(), "it keeps the medal");
    assert_eq!(
        folder.sections(),
        [
            section(SectionKind::ToFinish, &["Started", "Grown", "Played"]),
            section(SectionKind::Completed, &["Done"]),
            section(SectionKind::NotStarted, &["Silent", "Untouched"]),
            section(SectionKind::NoAchievements, &["Plain"]),
        ]
    );
    let shown = folder.only("Grown");
    assert_eq!(shown.progress, Some((3, 7)));
    assert_eq!(shown.note, None);
    assert_eq!(shown.cover.as_deref(), Some("Grown.jpg"));
    assert_eq!(folder.only("Untouched").progress, Some((0, 5)));
    assert_eq!(folder.only("Plain").progress, None);
}

#[test]
fn an_empty_section_is_left_out() {
    let mut folder = Folder::new();
    assert_eq!(folder.sections(), []);
    assert!(folder.shelf().is_empty());

    let plain = listed("Plain", None);
    folder.sync(std::slice::from_ref(&plain));
    assert!(folder.shelf().is_empty(), "it has not arrived yet");
    folder.bring(&plain, 0, 0, LAST);
    assert_eq!(
        folder.sections(),
        [section(SectionKind::NoAchievements, &["Plain"])]
    );
    assert!(!folder.shelf().is_empty());
}

#[test]
fn the_ones_that_need_the_least_go_first() {
    let mut folder = Folder::new();
    let games = [
        ("Three of 25", 22, 25),
        ("Three of 34", 31, 34),
        ("One of 10", 9, 10),
        ("zebra", 5, 9),
        ("Apple", 5, 9),
        ("Bee", 5, 9),
    ]
    .map(|(name, unlocked, total)| (listed(name, None), unlocked, total));
    folder.sync(&games.each_ref().map(|(game, ..)| game.clone()));
    for (game, unlocked, total) in &games {
        folder.bring(game, *unlocked, *total, LAST);
    }
    assert_eq!(
        folder.sections(),
        [section(
            SectionKind::ToFinish,
            &[
                "One of 10",
                "Three of 34",
                "Three of 25",
                "Apple",
                "Bee",
                "zebra",
            ]
        )]
    );
}

#[test]
fn the_latest_medal_goes_first() {
    let mut folder = Folder::new();
    let games = ["Old", "New", "Without", "Another"].map(|name| listed(name, None));
    folder.sync(&games);
    let [old, new, without, another] = &games;
    folder.bring(old, 1, 1, EARLIER);
    folder.bring(new, 1, 1, LAST);
    // The store removed the achievement that was missing, and only the next sync will give a medal.
    folder.bring(without, 1, 2, LAST);
    folder.bring(another, 1, 1, EARLIER);
    let mut shelf = folder.shelf();
    let mut game = folder
        .library
        .game(Store::Steam, &without.store_id)
        .unwrap()
        .unwrap();
    game.achievements = 1;
    shelf.update(Finished::Saved(game));
    assert_eq!(
        names(&shelf),
        [section(
            SectionKind::Completed,
            &["New", "Another", "Old", "Without"]
        )]
    );
}

#[test]
fn an_incomplete_game_stays_where_it_was() {
    let mut folder = Folder::new();
    let saved = listed("Saved", None);
    let done = listed("Done", None);
    let other = listed("Other", None);
    folder.sync(&[saved.clone(), done.clone(), other.clone()]);
    folder.bring(&saved, 1, 3, LAST);
    folder.bring(&done, 2, 2, LAST);
    folder.bring(&other, 1, 9, LAST);
    let before = folder.sections();
    assert_eq!(folder.only("Saved").note, None);

    let played = listed("A new one", Some(5));
    let untouched = listed("Another new one", None);
    let program = ListedGame {
        program: true,
        ..listed("A program", Some(0))
    };
    let new = [&played, &untouched, &program].map(Clone::clone);
    folder.sync(&[&[saved.clone(), done.clone(), other][..], &new].concat());
    folder.bring(&listed("Other", None), 0, 9, LAST);
    for game in [&saved, &done] {
        folder.leave_incomplete(game);
    }
    assert_eq!(folder.sections(), before, "the new ones are still left");
    for game in &new {
        folder.leave_incomplete(game);
    }

    let stale = folder.only("Saved");
    assert_eq!(stale.progress, Some((1, 3)));
    assert_eq!(stale.note, Some(Note::NotUpdated));
    assert_eq!(folder.only("Done").note, Some(Note::NotUpdated));
    assert_eq!(folder.only("Other").note, None);
    let new = folder.only("A new one");
    assert_eq!((new.progress, new.note), (None, Some(Note::NotBroughtIn)));
    assert_eq!(new.cover.as_deref(), Some("A new one.jpg"));

    assert_eq!(
        folder.sections(),
        [
            section(SectionKind::ToFinish, &["Saved", "Other", "A new one"]),
            section(SectionKind::Completed, &["Done"]),
            section(SectionKind::NotStarted, &["A program", "Another new one"]),
        ],
        "the new ones go at the end"
    );
}

#[test]
fn a_game_that_the_store_no_longer_lists_says_so() {
    let mut folder = Folder::new();
    let [gone, still] = ["Gone", "Still"].map(|name| listed(name, None));
    folder.sync(&[gone.clone(), still.clone()]);
    folder.bring(&gone, 1, 2, LAST);
    folder.bring(&still, 1, 2, LAST);

    folder.sync(&[still]);
    let shown = folder.only("Gone");
    assert_eq!(shown.progress, Some((1, 2)));
    assert_eq!(shown.note, Some(Note::LeftLibrary));
    assert_eq!(folder.only("Still").note, None);
    assert_eq!(
        folder.sections(),
        [section(SectionKind::ToFinish, &["Gone", "Still"])]
    );
}

#[test]
fn a_game_that_arrives_leaves_the_shelf_as_if_it_was_read_again() {
    let mut folder = Folder::new();
    let games = ["One", "Two", "Three", "Four"].map(|name| listed(name, Some(3)));
    let [one, two, three, four] = &games;
    folder.sync(&games);
    folder.bring(one, 1, 4, LAST);
    folder.leave_incomplete(two);

    folder.sync(&games);
    let mut shelf = folder.shelf();
    let mut arrives = |folder: &Folder, finished| {
        shelf.update(finished);
        assert_eq!(names(&shelf), folder.sections());
        assert_eq!(shelf.sections(), folder.shelf().sections());
    };
    let saved = |folder: &Folder, game: &ListedGame| {
        let game = folder.library.game(Store::Steam, &game.store_id).unwrap();
        Finished::Saved(game.unwrap())
    };

    folder.bring(one, 4, 4, LAST);
    arrives(&folder, saved(&folder, one));
    folder.bring(two, 0, 1, LAST);
    arrives(&folder, saved(&folder, two));
    folder.leave_incomplete(three);
    arrives(&folder, Finished::Incomplete(three.clone()));
    arrives(&folder, Finished::LeftOut);

    // One that is already in the library.
    folder.sync(&games);
    shelf = folder.shelf();
    folder.leave_incomplete(one);
    shelf.update(Finished::Incomplete(one.clone()));
    folder.bring(four, 0, 0, LAST);
    shelf.update(saved(&folder, four));
    assert_eq!(shelf.sections(), folder.shelf().sections());
}

#[test]
fn a_game_that_is_incomplete_again_is_only_once() {
    let mut folder = Folder::new();
    let [old, new] = ["Old", "New"].map(|name| listed(name, Some(3)));
    let games = [old.clone(), new.clone()];
    folder.sync(&games);
    folder.bring(&old, 1, 4, LAST);
    folder.sync(&games);
    folder.leave_incomplete(&old);
    folder.leave_incomplete(&new);

    folder.sync(&games);
    let mut shelf = folder.shelf();
    let before = shelf.sections();
    assert_eq!(folder.only("Old").note, Some(Note::NotUpdated));
    assert_eq!(folder.only("New").note, Some(Note::NotBroughtIn));
    for game in [old, new] {
        folder.leave_incomplete(&game);
        shelf.update(Finished::Incomplete(game));
        assert_eq!(shelf.sections(), before);
        assert_eq!(shelf.sections(), folder.shelf().sections());
    }
}
