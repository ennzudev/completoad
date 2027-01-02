//! What the screen of one game has. The games are made up.

use completoad_core::{
    detail::{Completed, Description, Detail},
    i18n::{Decimal, TextId, Texts},
    library::{
        Achievement, DateSource, Details, GameId, Library, ListedGame, Progress, Reviews, Store,
        Timestamp,
    },
    moment::{Moment, TimeZone},
    shelf::Note,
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

    /// Syncs one game as the store has it now.
    fn sync(&mut self, all: &[Achievement]) {
        self.start(&pond());
        self.library
            .finish_game(Store::Steam, &pond(), all, NOW)
            .expect("the game is saved");
    }

    fn start(&mut self, game: &ListedGame) {
        self.library
            .start_sync(Store::Steam, "me", std::slice::from_ref(game))
            .expect("the sync starts");
    }

    fn detail(&self) -> Detail {
        Detail::read(&self.library, Store::Steam, "10")
            .expect("the game can be read")
            .expect("the game is there")
    }

    fn id(&self) -> GameId {
        let game = self.library.game(Store::Steam, "10").unwrap();
        game.expect("the game is in the library").id
    }
}

fn pond() -> ListedGame {
    ListedGame {
        store_id: "10".to_owned(),
        name: "Pond".to_owned(),
        cover: Some("small.jpg".to_owned()),
        playtime_minutes: Some(150),
        program: false,
        details: Details {
            large_cover: Some("large.jpg".to_owned()),
            developers: Some("Studio".to_owned()),
            released_at: Some(EARLIER),
            reviews: Some(Reviews {
                positive: 90,
                count: 10,
            }),
        },
    }
}

fn pending(id: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: format!("Name of {id}"),
        description: Some(format!("How to get {id}")),
        icon: Some(format!("{id}.jpg")),
        secret: Some(false),
        rarity: Some(500),
        progress: Progress::Pending,
    }
}

fn unlocked(id: &str, at: Option<Timestamp>) -> Achievement {
    Achievement {
        progress: Progress::Unlocked { at },
        ..pending(id)
    }
}

/// As it was before the library knew which ones are secret.
fn from_before(achievement: Achievement) -> Achievement {
    Achievement {
        icon: None,
        secret: None,
        rarity: None,
        ..achievement
    }
}

#[test]
fn a_game_has_everything_that_the_store_says_about_it() {
    let mut folder = Folder::new();
    folder.sync(&[pending("a"), unlocked("b", Some(LAST))]);

    let detail = folder.detail();
    assert_eq!((detail.store, &*detail.store_id), (Store::Steam, "10"));
    assert_eq!(detail.name, "Pond");
    assert_eq!(detail.cover.as_deref(), Some("small.jpg"));
    assert_eq!(detail.playtime_minutes, Some(150));
    assert_eq!(detail.details, pond().details);
    assert_eq!(detail.progress(), Some((1, 2)));
    assert_eq!((detail.note, detail.completed), (None, None));
    assert_eq!(detail.missing[0].icon.as_deref(), Some("a.jpg"));
    assert_eq!(detail.missing[0].name, "Name of a");
    assert_eq!(detail.unlocked[0].icon.as_deref(), Some("b.jpg"));
    assert_eq!(detail.unlocked[0].name, "Name of b");

    let missing = Detail::read(&folder.library, Store::Steam, "20").unwrap();
    assert!(missing.is_none());
    let other_store = Detail::read(&folder.library, Store::Xbox, "10").unwrap();
    assert!(other_store.is_none());
}

#[test]
fn a_game_without_achievements_has_no_progress() {
    let mut folder = Folder::new();
    folder.sync(&[]);
    let detail = folder.detail();
    assert_eq!(detail.progress(), None);
    assert!(detail.missing.is_empty() && detail.unlocked.is_empty());
    assert_eq!((detail.note, detail.needs_sync), (None, false));
}

#[test]
fn the_missing_ones_go_from_the_most_common_to_the_rarest() {
    let mut folder = Folder::new();
    let with = |id, rarity| Achievement {
        rarity,
        ..pending(id)
    };
    folder.sync(&[
        with("rare", Some(50)),
        with("common", Some(604)),
        with("unknown", None),
        with("first of two", Some(17)),
        with("second of two", Some(17)),
        with("nobody", Some(0)),
        unlocked("not missing", None),
    ]);
    let missing: Vec<_> = folder
        .detail()
        .missing
        .into_iter()
        .map(|missing| (missing.store_id, missing.rarity))
        .collect();
    let expected = [
        ("common", Some(604)),
        ("rare", Some(50)),
        ("first of two", Some(17)),
        ("second of two", Some(17)),
        ("nobody", Some(0)),
        ("unknown", None),
    ];
    assert_eq!(
        missing,
        expected.map(|(id, rarity)| (id.to_owned(), rarity))
    );
}

#[test]
fn the_unlocked_ones_go_from_the_newest_to_the_oldest() {
    let mut folder = Folder::new();
    folder.sync(&[
        unlocked("no date", None),
        unlocked("oldest", Some(EARLIER)),
        unlocked("newest", Some(LAST)),
        unlocked("also oldest", Some(EARLIER)),
    ]);
    let unlocked: Vec<_> = folder
        .detail()
        .unlocked
        .into_iter()
        .map(|unlocked| (unlocked.store_id, unlocked.at))
        .collect();
    let expected = [
        ("newest", Some(LAST)),
        ("oldest", Some(EARLIER)),
        ("also oldest", Some(EARLIER)),
        ("no date", None),
    ];
    assert_eq!(unlocked, expected.map(|(id, at)| (id.to_owned(), at)));
}

#[test]
fn a_secret_is_only_said_to_whoever_asks() {
    let mut folder = Folder::new();
    let without_text = |achievement| Achievement {
        description: None,
        ..achievement
    };
    let secret = |achievement| Achievement {
        secret: Some(true),
        ..achievement
    };
    // They stay in this order because they are all as common.
    folder.sync(&[
        pending("normal"),
        without_text(pending("normal without text")),
        secret(pending("secret")),
        without_text(secret(pending("secret without text"))),
        secret(unlocked("unlocked", None)),
        from_before(unlocked("unlocked before", None)),
        without_text(unlocked("unlocked without text", None)),
    ]);
    let detail = folder.detail();
    let descriptions: Vec<_> = detail
        .missing
        .iter()
        .map(|missing| &missing.description)
        .collect();
    match descriptions[..] {
        [
            Description::Visible(text),
            Description::Nothing,
            Description::Secret(secret),
            Description::Secret(empty),
        ] => {
            assert_eq!(text, "How to get normal");
            assert_eq!(secret.reveal(), Some("How to get secret"));
            assert_eq!(empty.reveal(), None, "Steam does not give it");
        }
        _ => panic!("{descriptions:?}"),
    }
    assert!(
        !format!("{detail:?}").contains("How to get secret"),
        "it is not said by accident"
    );

    let unlocked: Vec<_> = detail
        .unlocked
        .iter()
        .map(|unlocked| unlocked.description.as_deref())
        .collect();
    assert_eq!(
        unlocked,
        [
            Some("How to get unlocked"),
            Some("How to get unlocked before"),
            None
        ],
        "whoever has it already knows it"
    );
}

#[test]
fn the_descriptions_from_before_wait_for_a_sync() {
    let mut folder = Folder::new();
    let before = [
        from_before(pending("a")),
        from_before(unlocked("b", Some(LAST))),
    ];
    folder.sync(&before);
    let detail = folder.detail();
    assert!(matches!(
        detail.missing[0].description,
        Description::Unknown
    ));
    assert!(!format!("{detail:?}").contains("How to get a"));
    assert!(detail.needs_sync);

    // Syncing brings nothing for a game that the store no longer lists.
    let other = ListedGame {
        store_id: "20".to_owned(),
        ..pond()
    };
    folder.start(&other);
    let detail = folder.detail();
    assert_eq!(detail.note, Some(Note::LeftLibrary));
    assert!(matches!(
        detail.missing[0].description,
        Description::Unknown
    ));
    assert!(!detail.needs_sync);

    folder.sync(&[pending("a"), unlocked("b", Some(LAST))]);
    let detail = folder.detail();
    assert!(matches!(
        detail.missing[0].description,
        Description::Visible(_)
    ));
    assert_eq!((detail.needs_sync, detail.note), (false, None));
}

#[test]
fn only_a_missing_one_can_need_a_sync() {
    let mut folder = Folder::new();
    folder.sync(&[pending("a"), from_before(unlocked("b", Some(LAST)))]);
    assert!(!folder.detail().needs_sync);
}

#[test]
fn a_completed_game_says_when_and_how_many_came_out_later() {
    let exact = |new| {
        Some(Completed {
            at: LAST,
            is_approximate: false,
            new,
        })
    };
    let mut folder = Folder::new();
    let complete = [unlocked("a", Some(EARLIER)), unlocked("b", Some(LAST))];
    folder.sync(&complete);
    assert_eq!(folder.detail().completed, exact(0));
    for new in [1, 4] {
        let later = (0..new).map(|index| pending(&format!("new {index}")));
        folder.sync(&complete.iter().cloned().chain(later).collect::<Vec<_>>());
        assert_eq!(folder.detail().completed, exact(new));
        assert_eq!(folder.detail().progress(), Some((2, 2 + new)));
    }

    let mut folder = Folder::new();
    folder.sync(&[unlocked("a", None)]);
    let approximate = Some(Completed {
        at: NOW,
        is_approximate: true,
        new: 0,
    });
    assert_eq!(folder.detail().completed, approximate);
    // What the person says is not approximate.
    let game = folder.id();
    folder.library.set_medal_date(game, LAST).unwrap();
    assert_eq!(folder.detail().completed, exact(0));
    let medal = folder.library.games().unwrap()[0].medal.unwrap();
    assert_eq!(medal.date_source, DateSource::Person);
}

#[test]
fn the_hours_are_only_said_if_there_are_some() {
    let mut folder = Folder::new();
    folder.sync(&[]);
    let hours = |minutes| {
        let detail = Detail {
            playtime_minutes: minutes,
            ..folder.detail()
        };
        detail.playtime()
    };
    assert_eq!(hours(None), None);
    assert_eq!(hours(Some(0)), None);
    for minutes in [1, 20, 59] {
        assert_eq!(
            hours(Some(minutes)),
            Some(TextId::DetailMinutes { minutes })
        );
    }
    for minutes in [60, 150] {
        let hours_played = Decimal::divide(minutes, 60);
        let expected = TextId::DetailHours {
            hours: hours_played,
        };
        assert_eq!(hours(Some(minutes)), Some(expected));
    }
}

#[test]
fn a_new_game_is_there_until_the_sync_saves_it_or_forgets_it() {
    let mut folder = Folder::new();
    let note = |folder: &Folder| {
        let detail = folder.detail();
        assert_eq!(detail.name, "Pond");
        assert_eq!(detail.cover.as_deref(), Some("small.jpg"));
        assert_eq!(detail.playtime_minutes, pond().playtime_minutes);
        assert_eq!(detail.details, pond().details);
        assert_eq!((detail.progress(), detail.completed), (None, None));
        assert!(!detail.needs_sync);
        detail.note
    };
    folder.start(&pond());
    assert_eq!(note(&folder), Some(Note::NotBroughtIn), "it waits");
    folder
        .library
        .leave_incomplete(Store::Steam, "10", NOW)
        .unwrap();
    assert_eq!(note(&folder), Some(Note::NotBroughtIn));
    folder.start(&pond());
    assert_eq!(note(&folder), Some(Note::NotBroughtIn), "it waits again");

    let read = |folder: &Folder| Detail::read(&folder.library, Store::Steam, "10").unwrap();
    let program = ListedGame {
        program: true,
        ..pond()
    };
    folder
        .library
        .finish_game(Store::Steam, &program, &[], NOW)
        .unwrap();
    assert!(read(&folder).is_none(), "it does not enter the library");

    folder.start(&pond());
    let other = ListedGame {
        store_id: "20".to_owned(),
        ..pond()
    };
    folder.start(&other);
    assert!(read(&folder).is_none(), "the store does not list it");

    // One that is in the library has nothing to say while it waits.
    folder.sync(&[pending("a")]);
    folder.start(&pond());
    assert_eq!(folder.detail().note, None);
    folder
        .library
        .leave_incomplete(Store::Steam, "10", NOW)
        .unwrap();
    assert_eq!(folder.detail().note, Some(Note::NotUpdated));
    assert_eq!(folder.detail().progress(), Some((0, 1)));
}

#[test]
fn the_page_of_the_store_is_said_with_stars_and_a_date() {
    let mut folder = Folder::new();
    folder.sync(&[]);
    let mut detail = folder.detail();
    // At this time it is still the day before in America.
    detail.details.released_at = Some(Timestamp(1_500_000_000));
    let text = detail.released().expect("it has a date");
    let english = Texts::for_tag("en");
    assert_eq!(english.get(text), "Jul 14, 2017", "as in the store");
    let text = detail.reviews().expect("it has reviews");
    assert_eq!(english.get(text), "4.5 ★ from 10");

    detail.details = Details::default();
    assert_eq!((detail.released(), detail.reviews()), (None, None));
}

#[test]
fn the_date_of_a_completed_game_is_the_one_of_the_place() {
    let mexico = TimeZone::get("America/Mexico_City").unwrap();
    let completed = |is_approximate, new| {
        let completed = Completed {
            at: LAST,
            is_approximate,
            new,
        };
        completed.text(&mexico)
    };
    let at = Moment::new(LAST, &mexico).unwrap();
    assert_eq!((at.day, at.hour, at.minute), (14, 16, 13));
    assert_eq!(completed(false, 0), Some(TextId::DetailCompleted { at }));
    assert_eq!(
        completed(true, 0),
        Some(TextId::DetailCompletedApprox { at })
    );
    assert_eq!(
        completed(false, 4),
        Some(TextId::DetailCompletedNew { at, count: 4 })
    );
    assert_eq!(
        completed(true, 1),
        Some(TextId::DetailCompletedApproxNew { at, count: 1 })
    );
}
