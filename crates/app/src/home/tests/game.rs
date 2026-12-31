//! How someone opens a game from the shelf, comes back, and what a sync changes meanwhile.

use completoad_core::{
    library::{self, Achievement, Timestamp},
    steam::{Finished, Progress},
};

use super::{super::sync::Event, *};
use crate::detail::DetailView;

fn achievement(id: &str) -> Achievement {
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

/// Games to finish, in the order of their numbers.
fn games(count: u32) -> impl FnOnce(&mut Library) {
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

impl App {
    fn detail(&self) -> Option<Entity<DetailView>> {
        self.home.read_with(&self.cx, |home, _| match &home.screen {
            Screen::Game(detail) => Some(detail.clone()),
            _ => None,
        })
    }

    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked_with_frame();
    }

    /// The name that a screen reader says for what has the focus.
    fn focused(&mut self) -> Option<String> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let mut nodes = tree.nodes.iter();
            let (_, node) = nodes.find(|(id, _)| *id == tree.focus)?;
            node.label().map(str::to_owned)
        })
    }

    fn shelf_top(&self) -> (Vec<String>, gpui::Pixels) {
        self.home
            .read_with(&self.cx, |home, cx| home.shelf.read(cx).first_row())
    }

    fn scroll_to_the_end(&mut self) {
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
        "Shelf",
        "Sync",
        "Settings",
        "Game 1, 0 of 1",
        "Game 2, 0 of 2",
        "Game 3, 0 of 3",
        "Shelf",
    ];
    assert_eq!(around(&mut app, "tab", 7), shelf);
    let back: Vec<_> = shelf.into_iter().rev().skip(1).collect();
    assert_eq!(around(&mut app, "shift-tab", 6), back);

    app.click("cover-steam-2");
    let secret = |id| format!("Secret, reveal the description of Name {id}");
    let game = [secret(0), secret(1), "Shelf".to_owned(), "Sync".to_owned()];
    assert_eq!(around(&mut app, "tab", 4), game);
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
    let without_secrets = |library: &mut Library| {
        let game = &listed(2)[1];
        library
            .start_sync(Store::Steam, ACCOUNT, std::slice::from_ref(game))
            .unwrap();
        let unknown = Achievement {
            secret: None,
            ..achievement("a")
        };
        library
            .finish_game(Store::Steam, game, &[unknown], Timestamp(1_700_000_000))
            .unwrap();
    };

    // There is no key, so the button does nothing.
    let mut app = App::open(cx, None, without_secrets);
    app.click("cover-steam-2");
    app.click("detail-sync");
    assert_eq!(app.steam.calls(), Vec::<String>::new());

    let mut app = App::open(cx, Some(KEY), without_secrets);
    app.click("cover-steam-2");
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
    let in_memory = |app: &mut App| {
        app.cx.run_until_parked_with_frame();
        app.home
            .read_with(&app.cx, |home, cx| home.images.read(cx).in_memory())
    };
    let shelf = ["1/small.png", "2/small.png", "3/small.png"];
    assert_eq!(in_memory(&mut app), shelf);
    app.click("cover-steam-2");
    let mut with_game = [&shelf[..], &["2/icon.png", "2/large.png"]].concat();
    with_game.sort_unstable();
    assert_eq!(in_memory(&mut app), with_game);
    for back in ["back", "menu-shelf"] {
        app.click(back);
        assert_eq!(in_memory(&mut app), shelf, "{back}");
        app.click("cover-steam-2");
    }
    app.click("menu-settings");
    assert_eq!(in_memory(&mut app), shelf);
}
