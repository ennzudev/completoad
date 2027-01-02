//! How someone opens a game from the shelf, comes back, and what a sync changes meanwhile.

use completoad_core::{
    library::{self, Achievement},
    shelf::Shelf,
    steam::{Finished, Progress},
};

use super::{super::sync::Event, *};
use crate::detail::DetailView;

pub(super) fn achievement(id: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: format!("Name {id}"),
        description: Some(format!("How to {id}")),
        icon: None,
        secret: Some(true),
        rarity: None,
        progress: library::Progress::Pending,
    }
}

pub(super) fn unlocked(id: &str) -> Achievement {
    Achievement {
        progress: library::Progress::Unlocked { at: None },
        ..achievement(id)
    }
}

/// Games to finish, in the order of their numbers.
pub(super) fn games(count: u32) -> impl FnOnce(&mut Library) {
    move |library| {
        let games = listed(count);
        library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        for (index, game) in games.iter().enumerate() {
            let all: Vec<_> = (0..=index)
                .map(|one| achievement(&one.to_string()))
                .collect();
            library
                .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
                .unwrap();
        }
    }
}

/// Only the second game.
fn only(all: Vec<Achievement>) -> impl FnOnce(&mut Library) {
    move |library| {
        let game = &listed(2)[1];
        library
            .start_sync(Store::Steam, ACCOUNT, std::slice::from_ref(game))
            .unwrap();
        library
            .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
            .unwrap();
    }
}

/// Three games, and a new one whose achievements arrived incomplete.
fn with_a_new_game(library: &mut Library) {
    games(3)(library);
    let games = with_playtime(4);
    library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
    for (game, count) in games.iter().zip(1..=3) {
        let all: Vec<_> = (0..count)
            .map(|one| achievement(&one.to_string()))
            .collect();
        library
            .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
            .unwrap();
    }
    library.leave_incomplete(Store::Steam, "4", NOW).unwrap();
}

fn with_playtime(count: u32) -> Vec<ListedGame> {
    let mut games = listed(count);
    for game in &mut games {
        game.playtime_minutes = Some(150);
    }
    games
}

const NOT_BROUGHT_IN: &str = "Achievements not brought in yet";

impl App {
    /// A sync takes the library, as when it starts.
    pub(super) fn start_sync(&mut self) -> Library {
        self.home.update(&mut self.cx, |home, _| {
            home.syncing = Some(Syncing::default());
            home.library.take().unwrap()
        })
    }

    pub(super) fn receive(&mut self, event: Event) {
        self.home
            .update(&mut self.cx, |home, cx| home.receive(event, cx));
        self.cx.run_until_parked_with_frame();
    }

    fn finished(&mut self, finished: Finished) {
        self.receive(Event::Progress(Progress {
            done: 1,
            total: 4,
            finished: Some(finished),
        }));
    }

    /// A sync ends with the second game.
    fn saved(&mut self, library: &mut Library, all: &[Achievement]) {
        library
            .finish_game(Store::Steam, &listed(2)[1], all, Timestamp(1_700_000_000))
            .unwrap();
        let saved = library.game(Store::Steam, "2").unwrap().unwrap();
        self.finished(Finished::Saved(saved));
    }

    /// Whether each button that says something works.
    pub(super) fn work(&mut self, label: &str) -> Vec<bool> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let buttons = nodes.filter(|node| node.role() == Role::Button);
            let buttons = buttons.filter(|node| node.label() == Some(label));
            buttons.map(|node| !node.is_disabled()).collect()
        })
    }

    pub(super) fn detail(&self) -> Option<Entity<DetailView>> {
        self.home.read_with(&self.cx, |home, _| match &home.screen {
            Screen::Game(detail) => Some(detail.clone()),
            _ => None,
        })
    }

    pub(super) fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked_with_frame();
    }

    /// The addresses of the images that are in memory.
    pub(super) fn images(&mut self) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        (self.home).read_with(&self.cx, |home, cx| home.images.read(cx).in_memory())
    }

    /// The name that a screen reader says for what has the focus.
    pub(super) fn focused(&mut self) -> Option<String> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let mut nodes = tree.nodes.iter();
            let (_, node) = nodes.find(|(id, _)| *id == tree.focus)?;
            node.label().map(str::to_owned)
        })
    }

    /// Whether something is drawn where a person sees it.
    pub(super) fn is_in_sight(&mut self, selector: &'static str) -> bool {
        self.cx.run_until_parked_with_frame();
        let window = self.cx.update(|window, _| window.viewport_size().height);
        let bounds = self.cx.debug_bounds(selector);
        bounds.is_some_and(|bounds| bounds.bottom() > gpui::px(0.) && bounds.top() < window)
    }

    pub(super) fn shelf_top(&self) -> (Vec<String>, gpui::Pixels) {
        self.home
            .read_with(&self.cx, |home, cx| home.shelf.read(cx).first_row())
    }

    pub(super) fn scroll_to_the_end(&mut self) {
        self.press("end");
    }
}

#[gpui::test]
fn a_game_opens_and_the_way_back_has_the_focus(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    app.click("cover-steam-2");
    app.sees(&["Game 2", "0 of 2", "Missing 2, from most to least common"]);
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.does_not_see(&["Not started 3"]);

    app.press("escape");
    for key in ["enter", "space"] {
        assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 2"));
        app.press(key);
        app.sees(&["Missing 2, from most to least common"]);
        assert_eq!(app.focused().as_deref(), Some("Shelf"));
        // The button that has the focus goes back.
        app.press("enter");
        app.sees(&["Not started 3"]);
    }
}

#[gpui::test]
fn the_shelf_is_where_it_was_when_the_person_comes_back(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(60));
    app.scroll_to_the_end();
    let place = app.shelf_top();
    assert_ne!(place.1, gpui::px(0.));
    for back in ["escape", "back", "menu-shelf"] {
        app.click("cover-steam-59");
        assert!(app.detail().is_some());
        match back {
            "escape" => app.press("escape"),
            button => app.click(button),
        }
        assert_eq!(app.detail(), None);
        assert_eq!(app.shelf_top(), place, "{back}");
        let expected = if back == "menu-shelf" {
            "Shelf"
        } else {
            "Game 59, 0 of 59"
        };
        assert_eq!(app.focused().as_deref(), Some(expected), "{back}");
    }

    // A game arrives while the person looks at another one.
    app.click("cover-steam-59");
    let held = place.0;
    app.home.update(&mut app.cx, |home, cx| {
        let library = home.library.as_mut().unwrap();
        let new = ListedGame {
            store_id: "new".to_owned(),
            name: "A new one".to_owned(),
            ..listed(1).remove(0)
        };
        library
            .finish_game(
                Store::Steam,
                &new,
                &[achievement("0")],
                Timestamp(1_700_000_000),
            )
            .unwrap();
        let contents = Contents::read(home.library.as_ref().unwrap()).unwrap();
        home.has(contents, cx);
    });
    app.press("escape");
    let (now, _) = app.shelf_top();
    assert!(now.contains(&held[0]), "{held:?} {now:?}");
    assert_eq!(app.focused().as_deref(), Some("Game 59, 0 of 59"));
}

#[gpui::test]
fn the_keyboard_goes_from_the_menu_to_the_game_and_back(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    let around = |app: &mut App, key: &str, count: usize| -> Vec<String> {
        let mut said = Vec::new();
        for _ in 0..count {
            app.press(key);
            said.push(app.focused().unwrap_or_default());
        }
        said
    };
    let shelf = [
        CLOSE_MENU,
        "Search",
        "Shelf",
        "Pinned",
        "Sync",
        "Settings",
        "Game 1, 0 of 1",
        "Game 2, 0 of 2",
        "Game 3, 0 of 3",
        CLOSE_MENU,
    ];
    assert_eq!(around(&mut app, "tab", 10), shelf);
    let back: Vec<_> = shelf.into_iter().rev().skip(1).collect();
    assert_eq!(around(&mut app, "shift-tab", 9), back);

    app.click("cover-steam-2");
    let secret = |id| format!("Secret, reveal the description of Name {id}");
    let menu = [CLOSE_MENU, "Search", "Shelf", "Pinned", "Sync"].map(str::to_owned);
    let game = [&["Pin".to_owned(), secret(0), secret(1)][..], &menu].concat();
    assert_eq!(around(&mut app, "tab", 8), game);
}

#[gpui::test]
fn the_menu_does_not_say_that_the_shelf_is_open(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    let current = |app: &mut App| {
        app.cx.run_until_parked_with_frame();
        app.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let current = nodes.filter(|node| node.is_selected() == Some(true));
            current
                .filter_map(|node| node.label().map(str::to_owned))
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(current(&mut app), ["Shelf"]);
    app.click("cover-steam-2");
    assert_eq!(current(&mut app), Vec::<String>::new());
}

#[gpui::test]
fn what_was_revealed_stays_that_way(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    app.click("cover-steam-2");
    app.click("secret-1");
    app.sees(&["How to 1"]);
    app.does_not_see(&["How to 0"]);

    // The same achievement of another game is another secret.
    app.press("escape");
    app.click("cover-steam-3");
    app.does_not_see(&["How to 0", "How to 1", "How to 2"]);
    app.press("escape");
    app.click("cover-steam-2");
    app.sees(&["How to 1"]);
    app.does_not_see(&["How to 0"]);
}

#[gpui::test]
fn a_sync_can_start_from_a_game(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..achievement("a")
    };
    // There is no key, so the button does not work.
    let mut app = App::open(cx, None, only(vec![unknown.clone()]));
    app.click("cover-steam-2");
    assert_eq!(app.work("Sync"), [false]);
    app.click("detail-sync");
    assert_eq!(app.steam.calls(), Vec::<String>::new());
    app.press("tab");
    assert_ne!(app.focused().as_deref(), Some("Sync"));

    let mut app = App::open(cx, Some(KEY), only(vec![unknown]));
    app.click("cover-steam-2");
    // The one of the menu and the one of the game.
    assert_eq!(app.work("Sync"), [true, true]);
    app.sees(&["Game 2", "0 of 1"]);
    app.click("detail-sync");
    assert!(!app.steam.calls().is_empty());
    // It is still open, with what the sync brought.
    app.sees(&["Pond Racer", "1 of 2"]);
    app.does_not_see(&[
        "Sync to see the descriptions. Until then, we do not know which ones are secret.",
    ]);
}

#[gpui::test]
fn a_game_changes_when_the_sync_ends_with_it(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    app.click("cover-steam-2");
    app.sees(&["0 of 2"]);
    // The sync has the library.
    let mut library = app
        .home
        .update(&mut app.cx, |home, _| home.library.take())
        .unwrap();
    app.home.update(&mut app.cx, |home, _| {
        home.syncing = Some(Syncing::default());
    });
    let mut finish = |app: &mut App, id: &str, count: u32| {
        let game = ListedGame {
            store_id: id.to_owned(),
            name: format!("Game {id}"),
            ..listed(1).remove(0)
        };
        let all: Vec<_> = (0..count)
            .map(|one| achievement(&one.to_string()))
            .collect();
        library
            .finish_game(Store::Steam, &game, &all, Timestamp(1_700_000_000))
            .unwrap();
        let saved = library.game(Store::Steam, id).unwrap().unwrap();
        app.home.update(&mut app.cx, |home, cx| {
            let progress = Progress {
                done: 1,
                total: 3,
                finished: Some(Finished::Saved(saved)),
            };
            home.receive(Event::Progress(progress), cx);
        });
    };
    finish(&mut app, "3", 7);
    app.sees(&["Game 2", "0 of 2"]);
    finish(&mut app, "2", 5);
    app.sees(&["Game 2", "0 of 5", "Missing 5, from most to least common"]);

    // It opens at once even if a sync has the library.
    app.press("escape");
    app.click("cover-steam-3");
    app.sees(&["Game 3", "0 of 7", "Missing 7, from most to least common"]);
}

#[gpui::test]
fn a_game_that_arrives_incomplete_says_so(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    app.click("cover-steam-2");
    let mut library = app.start_sync();
    library
        .start_sync(Store::Steam, ACCOUNT, &listed(3))
        .unwrap();
    library.leave_incomplete(Store::Steam, "2", NOW).unwrap();
    let not_updated = "It was not updated in the last sync. You see what was saved last.";
    app.does_not_see(&[not_updated]);
    app.finished(Finished::Incomplete(listed(2).remove(1)));
    app.sees(&["Game 2", "0 of 2", not_updated]);
}

#[gpui::test]
fn a_new_game_waits_for_its_turn_in_the_sync(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_a_new_game);
    app.click("cover-steam-4");
    let waiting = ["Game 4", "2.5 h played", NOT_BROUGHT_IN, "Try again"];
    app.sees(&waiting);
    // The notice of the menu has one too.
    assert_eq!(app.work("Try again"), [true, true]);

    let mut library = app.start_sync();
    library
        .start_sync(Store::Steam, ACCOUNT, &with_playtime(4))
        .unwrap();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    app.sees(&waiting);
    app.does_not_see(&[NOT_OPENED]);
    assert_eq!(app.work("Try again"), [false]);

    let all = [achievement("0")];
    let game = &with_playtime(4)[3];
    library
        .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
        .unwrap();
    let saved = library.game(Store::Steam, "4").unwrap().unwrap();
    app.finished(Finished::Saved(saved));
    app.sees(&["Game 4", "0 of 1", "Missing 1"]);
}

#[gpui::test]
fn a_new_game_is_still_there_if_the_sync_stops_before_it(cx: &mut TestAppContext) {
    let with_a_new_one = |library: &mut Library| {
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
        library.leave_incomplete(Store::Steam, "2", NOW).unwrap();
    };
    let mut app = App::open(cx, Some(KEY), with_a_new_one);
    app.steam.fail("GetGameAchievements", Failure::Offline);
    app.click("cover-steam-2");
    app.click("detail-sync");
    assert!(!app.steam.calls().is_empty());
    app.sees(&["Pond Racer", "5 min played", NOT_BROUGHT_IN, "Try again"]);
    app.does_not_see(&[NOT_OPENED]);
    assert_eq!(app.work("Try again"), [true]);
}

#[gpui::test]
fn a_game_that_is_nowhere_goes_back_to_the_shelf(cx: &mut TestAppContext) {
    // It was a program without achievements, which does not enter the library.
    let mut app = App::open(cx, Some(KEY), with_a_new_game);
    app.click("cover-steam-4");
    let mut library = app.start_sync();
    let program = ListedGame {
        program: true,
        ..with_playtime(4).remove(3)
    };
    library
        .finish_game(Store::Steam, &program, &[], Timestamp(1_700_000_000))
        .unwrap();
    app.finished(Finished::LeftOut);
    assert_eq!(app.detail(), None);
    app.does_not_see(&[NOT_OPENED, NOT_BROUGHT_IN]);
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some(CLOSE_MENU));

    // Steam does not list it anymore.
    let mut app = App::open(cx, Some(KEY), |library| {
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(3))
            .unwrap();
        library.leave_incomplete(Store::Steam, "3", NOW).unwrap();
    });
    app.click("cover-steam-3");
    app.sees(&["Game 3", NOT_BROUGHT_IN]);
    app.click("detail-sync");
    assert_eq!(app.detail(), None);
    app.sees(&BOTH_GAMES);

    // What has the focus in the menu keeps it.
    let mut app = App::open(cx, Some(KEY), with_a_new_game);
    app.click("cover-steam-4");
    app.press("shift-tab");
    let in_menu = app.focused();
    assert_eq!(in_menu.as_deref(), Some("Settings"));
    let mut library = app.start_sync();
    library
        .start_sync(Store::Steam, ACCOUNT, &listed(3))
        .unwrap();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    assert_eq!(app.detail(), None);
    assert_eq!(app.focused(), in_menu);
}

/// What had the focus went away, and the keyboard goes on from the button that goes back. Something
/// is missing in the game, so the next one is the button to pin it.
#[track_caller]
fn goes_on_from_back(app: &mut App, next: &str) {
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some(next));
    app.press("escape");
    assert_eq!(app.detail(), None, "Escape goes back");
}

#[gpui::test]
fn the_focus_goes_to_the_way_back_when_a_game_can_be_read_again(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), games(3));
    let broken = app.folder.path().join("broken");
    std::fs::create_dir_all(broken.join("library.db")).unwrap();
    app.home
        .update(&mut app.cx, |home, _| home.folder = Some(broken.clone()));
    app.click("cover-steam-2");
    app.press("tab");
    app.press("enter");
    app.sees(&[NOT_OPENED]);
    assert_eq!(app.focused().as_deref(), Some("Try again"));

    std::fs::remove_dir(broken.join("library.db")).unwrap();
    games(3)(&mut Library::open(&broken.join("library.db")).unwrap());
    app.press("enter");
    app.sees(&["0 of 2"]);
    app.does_not_see(&[NOT_OPENED]);
    goes_on_from_back(&mut app, "Secret, reveal the description of Name 0");
}

#[gpui::test]
fn the_focus_goes_to_the_way_back_when_a_secret_is_not_there_anymore(cx: &mut TestAppContext) {
    let not_a_secret = Achievement {
        secret: Some(false),
        ..achievement("0")
    };
    for changed in [unlocked("0"), not_a_secret] {
        let mut app = App::open(cx, Some(KEY), games(3));
        app.click("cover-steam-2");
        app.press("tab tab");
        let secret = "Secret, reveal the description of Name 0";
        assert_eq!(app.focused().as_deref(), Some(secret));
        let mut library = app.start_sync();
        app.saved(&mut library, &[changed, achievement("1")]);
        goes_on_from_back(&mut app, "Secret, reveal the description of Name 1");
    }
}

#[gpui::test]
fn the_focus_goes_to_the_way_back_when_its_button_stops_working(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..achievement("0")
    };
    // The person uses it.
    let mut app = App::open(cx, Some(KEY), only(vec![unknown.clone()]));
    app.click("cover-steam-2");
    app.press("tab tab");
    assert_eq!(app.focused().as_deref(), Some("Sync"));
    app.press("enter");
    app.sees(&["Pond Racer", "1 of 2"]);
    goes_on_from_back(&mut app, "Secret, reveal the description of B");

    // Another sync starts.
    let mut app = App::open(cx, Some(KEY), only(vec![unknown]));
    app.click("cover-steam-2");
    app.press("tab tab");
    assert_eq!(app.focused().as_deref(), Some("Sync"));
    let library = app.start_sync();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    assert_eq!(app.work("Sync"), [false]);
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.press("escape");
    assert_eq!(app.detail(), None);
}

#[gpui::test]
fn the_focus_goes_to_the_way_back_when_the_bar_to_jump_goes_away(cx: &mut TestAppContext) {
    let missing = |from: u32| (from..32).map(|one| achievement(&one.to_string()));
    let before = [unlocked("0")].into_iter().chain(missing(1)).collect();
    let mut app = App::open(cx, Some(KEY), only(before));
    app.click("cover-steam-2");
    app.press("end");
    app.press("tab tab");
    assert_eq!(app.focused().as_deref(), Some("Missing 31"));
    let mut library = app.start_sync();
    let after: Vec<_> = ["0", "1"]
        .map(unlocked)
        .into_iter()
        .chain(missing(2))
        .collect();
    app.saved(&mut library, &after);
    goes_on_from_back(&mut app, "Secret, reveal the description of Name 2");
}

#[gpui::test]
fn what_has_the_focus_keeps_it_when_nobody_sees_it(cx: &mut TestAppContext) {
    let resize = |app: &mut App, width, height| {
        app.cx
            .simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        app.cx.run_until_parked_with_frame();
    };
    // Two of these have the same columns.
    let sizes = [(900., 600.), (910., 600.), (1_500., 700.), (1_000., 640.)];

    let mut app = App::open(cx, Some(KEY), games(60));
    app.click("cover-steam-2");
    app.press("escape");
    app.home.update(&mut app.cx, |home, cx| {
        let end = crate::rows::Move::End;
        home.shelf.update(cx, |shelf, cx| shelf.scroll(end, cx));
    });
    for (width, height) in sizes {
        resize(&mut app, width, height);
        assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 2"));
    }
    let mut library = app.start_sync();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    app.saved(&mut library, &[achievement("0"), unlocked("1")]);
    assert_eq!(app.focused().as_deref(), Some("Game 2, 1 of 2"));

    let mut app = App::open(cx, Some(KEY), games(60));
    app.press("end");
    app.click("cover-steam-59");
    app.press("tab tab");
    let secret = "Secret, reveal the description of Name 0";
    assert_eq!(app.focused().as_deref(), Some(secret));
    app.press("end");
    for (width, height) in sizes {
        resize(&mut app, width, height);
        assert_eq!(app.focused().as_deref(), Some(secret));
    }
    let detail = app.detail().unwrap();
    detail.update(&mut app.cx, |detail, cx| detail.read(cx));
    assert_eq!(app.focused().as_deref(), Some(secret));
}

#[gpui::test]
fn the_focus_is_not_lost_in_the_shelf(cx: &mut TestAppContext) {
    let goes_on = |app: &mut App| {
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some(CLOSE_MENU));
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some("Search"));
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some("Shelf"));
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some("Pinned"));
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some("Try again"));
    };
    // The game is not in the shelf when the person comes back.
    let mut app = App::open(cx, Some(KEY), with_a_new_game);
    app.click("cover-steam-4");
    let mut library = app.start_sync();
    library
        .start_sync(Store::Steam, ACCOUNT, &with_playtime(4))
        .unwrap();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    app.home.update(&mut app.cx, |home, _| {
        home.library = Some(library);
        home.syncing = None;
    });
    app.press("escape");
    assert_eq!(app.detail(), None);
    goes_on(&mut app);

    // It leaves the shelf while it has the focus.
    let mut app = App::open(cx, Some(KEY), with_a_new_game);
    app.click("cover-steam-4");
    app.press("escape");
    let new = format!("Game 4, {NOT_BROUGHT_IN}");
    assert_eq!(app.focused().as_deref(), Some(&*new));
    let mut library = app.start_sync();
    library
        .start_sync(Store::Steam, ACCOUNT, &with_playtime(4))
        .unwrap();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    app.home.update(&mut app.cx, |home, _| {
        home.library = Some(library);
        home.syncing = None;
    });
    goes_on(&mut app);
}

/// Someone opens a new game, and a sync brings it with these achievements before they go back.
fn a_new_game_comes_back(cx: &mut TestAppContext, achievements: &[Achievement]) -> App {
    // The new one was played, so it is the only game to finish and goes at the top.
    let all = || {
        let mut games = listed(61);
        games[60].playtime_minutes = Some(150);
        games
    };
    let mut app = App::open(cx, Some(KEY), |library| {
        let games = all();
        library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        for game in &games[..60] {
            library
                .finish_game(
                    Store::Steam,
                    game,
                    &[achievement("0")],
                    Timestamp(1_700_000_000),
                )
                .unwrap();
        }
        library.leave_incomplete(Store::Steam, "61", NOW).unwrap();
    });
    app.click("cover-steam-61");
    app.press("escape");
    let new = format!("Game 61, {NOT_BROUGHT_IN}");
    assert_eq!(app.focused().as_deref(), Some(&*new));
    app.press("enter");
    app.sees(&[NOT_BROUGHT_IN]);

    // It is not in the shelf while it waits for its turn.
    let mut library = app.start_sync();
    library.start_sync(Store::Steam, ACCOUNT, &all()).unwrap();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));

    library
        .finish_game(
            Store::Steam,
            &all()[60],
            achievements,
            Timestamp(1_700_000_000),
        )
        .unwrap();
    let saved = library.game(Store::Steam, "61").unwrap().unwrap();
    app.finished(Finished::Saved(saved));
    app.press("escape");
    assert_eq!(app.detail(), None);
    app
}

#[gpui::test]
fn a_new_game_has_the_focus_when_it_comes_back_to_another_place(cx: &mut TestAppContext) {
    // It has no achievements, so now it is the last one and nobody sees it.
    let mut app = a_new_game_comes_back(cx, &[]);
    assert_eq!(app.focused().as_deref(), Some("Game 61"));
    assert!(!app.is_in_sight("cover-steam-61"));
    // The keyboard goes on from there. The names are in order, so this is the one before it.
    app.press("shift-tab");
    assert_eq!(app.focused().as_deref(), Some("Game 9, 0 of 1"));
}

#[gpui::test]
fn a_new_game_keeps_the_focus_when_it_comes_back_and_the_shelf_moves(cx: &mut TestAppContext) {
    // It goes back to the top, where it is seen.
    let mut app = a_new_game_comes_back(cx, &[achievement("0")]);
    assert_eq!(app.focused().as_deref(), Some("Game 61, 0 of 1"));
    assert!(app.is_in_sight("cover-steam-61"));
    app.press("end");
    assert!(!app.is_in_sight("cover-steam-61"));
    assert_eq!(app.focused().as_deref(), Some("Game 61, 0 of 1"));
}

#[gpui::test]
fn a_secret_that_comes_back_can_have_the_focus(cx: &mut TestAppContext) {
    let all: Vec<_> = (0..60).map(|one| achievement(&one.to_string())).collect();
    let mut app = App::open(cx, Some(KEY), only(all.clone()));
    app.click("cover-steam-2");
    app.press("tab tab");
    let secret = "Secret, reveal the description of Name 0";
    assert_eq!(app.focused().as_deref(), Some(secret));
    // The store takes it out of the game, and then puts it back.
    let mut library = app.start_sync();
    app.saved(&mut library, &all[1..]);
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.saved(&mut library, &all);
    app.press("tab tab");
    assert_eq!(app.focused().as_deref(), Some(secret));
    app.press("end");
    assert!(!app.is_in_sight("secret-0"));
    assert_eq!(app.focused().as_deref(), Some(secret));
}

#[gpui::test]
fn the_shelf_keeps_its_images_and_the_game_lets_go_of_its_own(cx: &mut TestAppContext) {
    let with_covers = |library: &mut Library| {
        let games: Vec<_> = (1..=3)
            .map(|id| ListedGame {
                store_id: id.to_string(),
                name: format!("Game {id}"),
                cover: Some(format!("{id}/small.png")),
                details: Details {
                    large_cover: Some(format!("{id}/large.png")),
                    ..Details::default()
                },
                ..listed(1).remove(0)
            })
            .collect();
        library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        for game in &games {
            let one = Achievement {
                icon: Some(format!("{}/icon.png", game.store_id)),
                ..achievement("a")
            };
            library
                .finish_game(Store::Steam, game, &[one], Timestamp(1_700_000_000))
                .unwrap();
        }
    };
    let mut app = App::open(cx, Some(KEY), with_covers);
    let shelf = ["1/small.png", "2/small.png", "3/small.png"];
    assert_eq!(app.images(), shelf);
    app.click("cover-steam-2");
    let mut with_game = [&shelf[..], &["2/icon.png", "2/large.png"]].concat();
    with_game.sort_unstable();
    assert_eq!(app.images(), with_game);
    for back in ["back", "menu-shelf"] {
        app.click(back);
        assert_eq!(app.images(), shelf, "{back}");
        app.click("cover-steam-2");
    }
    app.click("menu-settings");
    assert_eq!(app.images(), shelf);
}
