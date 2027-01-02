//! How someone finds a game or an achievement, and that nothing behind the search notices it.

use completoad_core::{
    covers::{Kind, Picture},
    library::{self, Achievement},
    shelf::Shelf,
    steam::{Finished, Progress},
};
use gpui::{Pixels, Point, ScrollDelta, ScrollEvent, point, px, size};

use super::{super::sync::Event, *};
use crate::covers::Shown;

const OPEN: &str = if cfg!(target_os = "macos") {
    "cmd-k"
} else {
    "ctrl-k"
};

const FIELD: &str = "Find a game or an achievement";
const NOTHING: &str = "Nothing with that name.";
const ERROR: &str = "Completoad could not read your library.";

fn pending(id: &str, name: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: name.to_owned(),
        description: Some(format!("How to {id}")),
        icon: None,
        secret: Some(false),
        rarity: None,
        progress: library::Progress::Pending,
    }
}

fn unlocked(id: &str, name: &str) -> Achievement {
    Achievement {
        progress: library::Progress::Unlocked { at: Some(NOW) },
        ..pending(id, name)
    }
}

fn save(library: &mut Library, games: &[(ListedGame, Vec<Achievement>)]) {
    let listed: Vec<_> = games.iter().map(|(game, _)| game.clone()).collect();
    library.start_sync(Store::Steam, ACCOUNT, &listed).unwrap();
    for (game, all) in games {
        library.finish_game(Store::Steam, game, all, NOW).unwrap();
    }
}

fn named(id: u32, name: &str) -> ListedGame {
    ListedGame {
        store_id: id.to_string(),
        name: name.to_owned(),
        ..listed(1).remove(0)
    }
}

/// Games to finish, in the order of their numbers, each with a secret and another one.
fn games(count: u32) -> impl Fn(&mut Library) {
    move |library| {
        let games = (1..=count).map(|id| {
            let secret = Achievement {
                secret: Some(true),
                ..pending("s", &format!("Hidden {id}"))
            };
            let all = vec![secret, pending("p", &format!("Leap {id}"))];
            (named(id, &format!("Game {id}")), all)
        });
        save(library, &games.collect::<Vec<_>>());
    }
}

/// A game with many achievements: from `m000` to `m538` that the person does not have, and from
/// `u000` to `u230` that they have.
fn long_game(library: &mut Library) {
    let missing = (0..539).map(|one| pending(&format!("m{one:03}"), &format!("Missing {one:03}")));
    let got = (0..231).map(|one| Achievement {
        progress: library::Progress::Unlocked {
            at: Some(Timestamp(NOW.0 - one * 60)),
        },
        ..unlocked(&format!("u{one:03}"), &format!("Got {one:03}"))
    });
    let long = (named(1, "Long Pond"), missing.chain(got).collect());
    save(
        library,
        &[
            long,
            (named(2, "Short Pond"), vec![pending("a", "Only one")]),
        ],
    );
}

/// Opens the app with these games, in the size in which its window opens.
fn open(cx: &mut TestAppContext, prepare: impl FnOnce(&mut Library)) -> App {
    let app = App::open(cx, Some(KEY), prepare);
    app.cx.simulate_resize(size(px(960.), px(640.)));
    app.cx.run_until_parked_with_frame();
    app
}

impl App {
    fn open_search(&mut self) {
        self.press(OPEN);
        assert_eq!(self.focused().as_deref(), Some(FIELD));
    }

    fn type_in(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked_with_frame();
    }

    /// Opens the search and writes in it.
    pub(super) fn look_for(&mut self, text: &str) {
        self.press(OPEN);
        self.type_in(text);
    }

    fn is_searching(&self) -> bool {
        self.home
            .read_with(&self.cx, |home, _| home.searching.is_some())
    }

    /// Whether the cursor of the text is in the field of the search.
    fn is_in_the_search(&mut self) -> bool {
        self.home.update_in(&mut self.cx, |home, window, cx| {
            let searching = home.searching.as_ref();
            searching.is_some_and(|one| one.search.focus_handle(cx).is_focused(window))
        })
    }

    pub(super) fn labels(
        &mut self,
        is_one: impl Fn(&gpui::accesskit::Node) -> bool,
    ) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let some = nodes.filter(|node| is_one(node));
            some.filter_map(|node| node.label().map(str::to_owned))
                .collect()
        })
    }

    /// The results that are drawn, as a screen reader says them.
    fn results(&mut self) -> Vec<String> {
        self.labels(|node| node.role() == Role::ListBoxOption)
    }

    /// The result that Enter opens.
    fn chosen(&mut self) -> Option<String> {
        let is_chosen = |node: &gpui::accesskit::Node| {
            node.role() == Role::ListBoxOption && node.is_selected() == Some(true)
        };
        let mut chosen = self.labels(is_chosen);
        assert!(chosen.len() < 2, "{chosen:?}");
        chosen.pop()
    }

    fn title_of_the_game(&mut self) -> Option<String> {
        let title = self.labels(|node| node.role() == Role::Heading && node.level() == Some(1));
        self.detail()?;
        title.into_iter().next()
    }

    #[track_caller]
    fn at(&mut self, selector: &'static str) -> gpui::Bounds<Pixels> {
        self.cx.run_until_parked_with_frame();
        let bounds = self.cx.debug_bounds(selector);
        bounds.unwrap_or_else(|| panic!("{selector:?} is not drawn"))
    }

    fn move_to(&mut self, position: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(position, None, Modifiers::default());
        self.cx.run_until_parked_with_frame();
    }

    fn click_at(&mut self, position: Point<Pixels>) {
        self.cx.simulate_click(position, Modifiers::default());
        self.cx.run_until_parked_with_frame();
    }

    fn wheel(&mut self, position: Point<Pixels>, delta: f32) {
        self.cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
            ..Default::default()
        });
        self.cx.run_until_parked_with_frame();
    }
}

/// Inside of the window, and outside of the search.
const OUTSIDE: Point<Pixels> = point(px(900.), px(600.));

#[gpui::test]
fn the_search_opens_from_every_screen_of_the_menu(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    for screen in ["shelf", "game", "settings"] {
        match screen {
            "game" => app.click("cover-steam-2"),
            "settings" => app.click("menu-settings"),
            _ => {}
        }
        for open in ["shortcut", "click"] {
            match open {
                "shortcut" => app.press(OPEN),
                _ => app.click("menu-search"),
            }
            assert!(app.is_in_the_search(), "{screen} {open}");
            assert_eq!(app.results(), [""; 0]);
            app.does_not_see(&[NOTHING]);

            // Again, it is the same one.
            app.type_in("game 3");
            app.press(OPEN);
            assert!(app.is_in_the_search());
            app.sees(&["game 3"]);
            assert_eq!(app.results(), ["Game 3, 0 of 2"]);

            app.press("escape");
            assert!(!app.is_searching());
            // It is always empty when it opens.
            app.press(OPEN);
            assert!(app.is_in_the_search());
            app.does_not_see(&["game 3"]);
            app.press("escape");
        }
    }
}

#[gpui::test]
fn there_is_no_search_without_games(cx: &mut TestAppContext) {
    let no_search = |app: &mut App| {
        app.press(OPEN);
        assert!(!app.is_searching());
        assert_eq!(app.cx.debug_bounds("menu-search"), None);
    };
    let mut app = App::new(cx);
    no_search(&mut app);
    app.click("menu-settings");
    no_search(&mut app);
    app.click("menu-shelf");
    app.click("connect-steam");
    no_search(&mut app);

    // The first games arrive.
    app.write(KEY, "a-frog");
    app.click("connect");
    assert_eq!(app.buttons()[1], "Search");
    app.press(OPEN);
    assert!(app.is_in_the_search());
    app.press("escape");

    // Not while Steam is being connected, even with games.
    let mut app = open(cx, games(3));
    app.home.update_in(&mut app.cx, |home, window, cx| {
        home.open_connect(None, window, cx);
    });
    app.sees(&[CONNECT]);
    no_search(&mut app);

    let mut app = closed(cx, Problem::Unavailable, None);
    no_search(&mut app);
}

#[gpui::test]
fn the_keyboard_chooses_a_result(cx: &mut TestAppContext) {
    let mut app = open(cx, games(40));
    app.look_for("p 1");
    // They go by their name, and there are more.
    assert_eq!(app.chosen().as_deref(), Some("Leap 1, How to p, Game 1"));
    app.press("escape");

    app.look_for("1");
    app.sees(&["Games 8 of 13"]);
    assert_eq!(app.chosen().as_deref(), Some("Game 1, 0 of 2"));
    let is_seen = |app: &mut App, selector: &'static str| {
        let (result, list) = (app.at(selector), app.at("search"));
        assert!(result.top() >= list.top() + px(59.), "{result:?} {list:?}");
        assert!(result.bottom() <= list.bottom(), "{result:?} {list:?}");
        result.top()
    };
    let first = is_seen(&mut app, "found-1");

    // The last one, which is an achievement.
    app.press("up");
    let last = app.chosen().unwrap();
    assert!(last.starts_with("Hidden 2"), "{last:?}");
    assert!(!app.is_drawn("found-1"));
    for _ in 0..11 {
        app.press("up");
    }
    app.sees(&["Achievements 12 of 26"]);
    for _ in 0..12 {
        app.press("down");
    }
    assert_eq!(app.chosen().as_deref(), Some("Game 1, 0 of 2"));
    // With its title.
    assert_eq!(is_seen(&mut app, "found-1"), first);
    app.sees(&["Games 8 of 13"]);

    // All the way down and up, each one is seen.
    let mut seen = vec![app.chosen().unwrap()];
    for _ in 0..19 {
        app.press("down");
        let chosen = app.chosen().expect("it is drawn");
        assert!(!seen.contains(&chosen), "{chosen}");
        seen.push(chosen);
    }
    assert_eq!(seen.last(), Some(&last));
    for expected in seen.iter().rev().skip(1) {
        app.press("up");
        assert_eq!(app.chosen().as_ref(), Some(expected));
    }

    // Another text begins again.
    for _ in 0..15 {
        app.press("down");
    }
    app.type_in("2");
    assert_eq!(app.chosen().as_deref(), Some("Game 12, 0 of 2"));
    app.press("down");
    app.press("backspace");
    assert_eq!(app.chosen().as_deref(), Some("Game 1, 0 of 2"));
    assert_eq!(is_seen(&mut app, "found-1"), first);

    // These ones move the cursor of the text.
    for key in ["home", "end", "left", "pagedown", "pageup"] {
        app.press(key);
        assert_eq!(app.chosen().as_deref(), Some("Game 1, 0 of 2"), "{key}");
    }
    app.type_in("3");
    app.sees(&["31"]);
}

impl App {
    pub(super) fn is_drawn(&mut self, selector: &'static str) -> bool {
        self.cx.run_until_parked_with_frame();
        self.cx.debug_bounds(selector).is_some()
    }
}

#[gpui::test]
fn the_cursor_chooses_a_result_when_it_moves(cx: &mut TestAppContext) {
    let mut app = open(cx, games(40));
    app.look_for("1");
    let third = app.at("found-11").center();
    app.move_to(third);
    assert_eq!(app.chosen().as_deref(), Some("Game 11, 0 of 2"));
    app.press("enter");
    assert_eq!(app.title_of_the_game().as_deref(), Some("Game 11"));
    app.press("escape");

    // The list moves under a cursor that is still.
    app.look_for("1");
    app.move_to(third);
    for _ in 0..12 {
        app.press("down");
    }
    let chosen = app.chosen();
    app.move_to(third);
    assert_eq!(app.chosen(), chosen);
    app.wheel(third, -60.);
    app.move_to(third);
    app.press("down");
    app.press("up");
    assert_eq!(app.chosen(), chosen);
    app.move_to(third + point(px(1.), px(0.)));
    assert_ne!(app.chosen(), chosen);

    // It was still before there was anything there.
    app.press("escape");
    app.move_to(third);
    app.look_for("1");
    app.move_to(third);
    assert_eq!(app.chosen().as_deref(), Some("Game 1, 0 of 2"));

    app.click("found-10");
    assert!(!app.is_searching());
    assert_eq!(app.title_of_the_game().as_deref(), Some("Game 10"));
}

#[gpui::test]
fn a_game_that_was_found_opens_as_from_the_shelf(cx: &mut TestAppContext) {
    let mut app = open(cx, games(60));
    app.scroll_to_the_end();
    let place = app.shelf_top();
    app.look_for("game 59");
    app.press("enter");
    assert!(!app.is_searching());
    assert_eq!(app.title_of_the_game().as_deref(), Some("Game 59"));
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.press("escape");
    assert_eq!(app.shelf_top(), place);
    assert_eq!(app.focused().as_deref(), Some("Game 59, 0 of 2"));

    // One that nobody sees in the shelf, from the game that is open.
    app.press("enter");
    app.look_for("game 2");
    app.press("enter");
    assert_eq!(app.title_of_the_game().as_deref(), Some("Game 2"));
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.press("escape");
    assert_eq!(app.shelf_top(), place);
    assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 2"));
}

/// The names of what is chosen or marked behind the search.
fn marked(app: &mut App) -> Vec<String> {
    let marked = app.labels(|node| {
        node.role() == Role::ListItem && node.is_selected() == Some(true)
            || node.toggled() == Some(gpui::Toggled::True)
    });
    let name = |label: String| label.split(',').next().unwrap().to_owned();
    let names = marked.into_iter().map(name);
    names
        .filter(|name| name.starts_with("Missing ") || name.starts_with("Got "))
        .filter(|name| name.len() < 12)
        .collect()
}

#[gpui::test]
fn an_achievement_that_was_found_opens_its_game_in_it(cx: &mut TestAppContext) {
    let mut app = open(cx, long_game);
    app.look_for("missing 538");
    assert_eq!(
        app.results(),
        ["Missing 538, How to m538, Long Pond"],
        "the game does not match"
    );
    app.press("enter");
    for _ in 0..5 {
        app.cx.run_until_parked_with_frame();
    }
    assert_eq!(app.title_of_the_game().as_deref(), Some("Long Pond"));
    let row = app.at("marked-m538");
    assert!(row.top() >= app.at("jump").bottom(), "{row:?}");
    assert!(row.bottom() <= px(640.), "{row:?}");
    assert_eq!(app.focused().as_deref(), Some("Shelf"));

    // The same game does not open again.
    let detail = app.detail();
    app.press("tab");
    let focused = app.focused();
    app.look_for("got 230");
    app.press("enter");
    for _ in 0..5 {
        app.cx.run_until_parked_with_frame();
    }
    assert_eq!(app.detail(), detail);
    assert_eq!(app.focused(), focused);
    assert!(!app.is_drawn("marked-m538"));
    let card = app.at("chosen");
    assert!(card.top() >= app.at("jump").bottom() && card.bottom() <= px(640.));
    let card = "Got 230, How to u230, ";
    assert!(app.shown().iter().any(|text| text.starts_with(card)));

    app.look_for("missing 300");
    app.press("enter");
    app.cx.run_until_parked_with_frame();
    let row = app.at("marked-m300");

    // The game itself only takes the mark out.
    app.look_for("long pond");
    app.press("enter");
    assert_eq!(app.detail(), detail);
    assert!(!app.is_drawn("marked-m300"));
    assert_eq!(app.at("icon-m300").left() - px(10.), row.left());
    assert_eq!(app.at("icon-m300").top() - px(10.), row.top());

    // From the shelf it has no mark.
    app.look_for("missing 300");
    app.press("enter");
    app.press("escape");
    app.click("cover-steam-1");
    assert!(!marked(&mut app).contains(&"Missing 300".to_owned()));
}

#[gpui::test]
fn an_achievement_that_is_gone_opens_the_game_as_always(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    app.look_for("leap 2");
    // It changes after the search read it.
    app.home.update(&mut app.cx, |home, _| {
        let library = home.library.as_mut().unwrap();
        let left = Achievement {
            secret: Some(true),
            ..pending("s", "Hidden 2")
        };
        library
            .finish_game(Store::Steam, &named(2, "Game 2"), &[left], NOW)
            .unwrap();
    });
    app.press("enter");
    assert_eq!(app.title_of_the_game().as_deref(), Some("Game 2"));
    app.sees(&["Missing 1", "0 of 1"]);
    assert!(!app.is_drawn("marked-s"));
    app.does_not_see(&["Completoad could not open your library"]);
}

#[gpui::test]
fn a_secret_is_still_one_when_it_is_found(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    let secret = "Secret, reveal the description of Hidden 2";
    app.look_for("hidden 2");
    assert_eq!(app.results(), ["Hidden 2, Secret, Game 2"]);
    app.press("enter");
    app.sees(&[secret]);
    app.does_not_see(&["How to s"]);

    app.click("secret-s");
    app.sees(&["How to s"]);
    app.look_for("hidden 2");
    assert_eq!(app.results(), ["Hidden 2, Secret, Game 2"]);
}

#[gpui::test]
fn closing_the_search_leaves_everything_as_it_was(cx: &mut TestAppContext) {
    let close = |app: &mut App, how: &str| {
        app.look_for("game 1");
        app.press("down");
        match how {
            "escape" => app.press("escape"),
            _ => app.click_at(OUTSIDE),
        }
        assert!(!app.is_searching(), "{how}");
    };
    for how in ["escape", "click"] {
        // A cover, seen and not seen.
        let mut app = open(cx, games(60));
        app.click("cover-steam-2");
        app.press("escape");
        for to in [None, Some(crate::rows::Move::End)] {
            if let Some(to) = to {
                app.home.update(&mut app.cx, |home, cx| {
                    home.shelf.update(cx, |shelf, cx| shelf.scroll(to, cx));
                });
            }
            app.cx.run_until_parked_with_frame();
            let place = app.shelf_top();
            close(&mut app, how);
            assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 2"), "{how}");
            assert_eq!(app.shelf_top(), place);
        }

        // A secret of a game, which stays open.
        app.press("enter");
        app.press("tab tab");
        let secret = app.focused();
        assert!(secret.as_deref().unwrap().starts_with("Secret, reveal"));
        close(&mut app, how);
        assert_eq!(app.focused(), secret);
        assert!(app.detail().is_some());
        app.press("escape");
        assert_eq!(app.detail(), None);

        // One of the achievements that the person has.
        let mut app = open(cx, long_game);
        app.click("cover-steam-1");
        app.press("shift-tab");
        app.press("tab");
        app.click("jump-unlocked");
        app.click("unlocked-u003");
        let focused = app.focused();
        let place = app.at("chosen");
        close(&mut app, how);
        assert_eq!(app.focused(), focused);
        assert_eq!(app.at("chosen"), place);
        app.press("right");
        assert!(marked(&mut app).contains(&"Got 004".to_owned()));

        // The field of the key, with something written.
        app.click("menu-settings");
        app.click("change-key");
        app.type_in(OTHER_KEY);
        let field = app.focused();
        close(&mut app, how);
        assert_eq!(app.focused(), field);
        app.type_in("x");
        let text = app.home.read_with(&app.cx, |home, cx| {
            home.new_key_field.read(cx).text().to_owned()
        });
        assert_eq!(text, format!("{OTHER_KEY}x"));
    }
}

#[gpui::test]
fn nothing_behind_the_search_moves(cx: &mut TestAppContext) {
    let mut app = open(cx, games(60));
    app.press("down");
    let place = app.shelf_top();
    app.look_for("game");
    let chosen = app.chosen();
    for key in ["tab", "shift-tab", "pagedown", "pageup"] {
        app.press(key);
        assert!(app.is_in_the_search(), "{key}");
        assert_eq!(app.chosen(), chosen);
        assert_eq!(app.shelf_top(), place, "{key}");
    }
    app.wheel(OUTSIDE, -200.);
    let title = app.at("search").origin + point(px(100.), px(70.));
    app.wheel(title, -200.);
    assert_eq!(app.shelf_top(), place);
    app.press("escape");
    assert_eq!(app.shelf_top(), place);

    // A click where there is a cover only closes it.
    app.press(OPEN);
    let cover = app.at("cover-steam-10");
    let free = point(cover.right() - px(5.), cover.bottom() - px(5.));
    assert!(!app.at("search").contains(&free));
    app.click_at(free);
    assert!(!app.is_searching());
    assert_eq!(app.detail(), None);

    // Nor one in the search, where there is nothing to open.
    app.look_for("nothing like this");
    app.sees(&[NOTHING]);
    for at in [point(px(480.), px(120.)), point(px(480.), px(180.))] {
        app.click_at(at);
        assert!(app.is_in_the_search());
    }
    app.press("enter");
    assert!(app.is_in_the_search());

    // The top of the window moves it.
    app.click_at(point(px(600.), px(20.)));
    assert!(app.is_in_the_search());

    // With a game, the keys that move among its achievements.
    let mut app = open(cx, long_game);
    app.click("cover-steam-1");
    app.look_for("pond");
    for key in ["down", "left", "right", "end", "home"] {
        app.press(key);
    }
    app.wheel(OUTSIDE, -500.);
    app.press("escape");
    assert!(app.detail().is_some());
    assert!(app.is_in_sight("icon-m000"));

    // With a key that is written and not saved.
    app.click("menu-settings");
    app.click("change-key");
    app.type_in(OTHER_KEY);
    app.look_for("no game");
    app.press("enter");
    assert!(app.steam.calls().is_empty());
    assert_eq!(app.saved_key().unwrap().1, KEY);
}

#[gpui::test]
fn what_steam_says_about_a_key_does_not_take_the_focus(cx: &mut TestAppContext) {
    for is_good in [true, false] {
        let mut app = open(cx, games(3));
        if !is_good {
            app.steam.answer("GetPlayerSummaries", 403, None, "");
            app.steam.answer("ResolveVanityURL", 403, None, "");
        }
        app.click("menu-settings");
        app.click("change-key");
        app.type_in(OTHER_KEY);
        // Without letting it answer.
        app.home.update_in(&mut app.cx, |home, window, cx| {
            home.change_key(window, cx);
            home.open_search(window, cx);
        });
        app.cx.run_until_parked_with_frame();
        assert!(!app.steam.calls().is_empty());
        assert!(app.is_in_the_search(), "{is_good}");
        app.type_in("game 2");
        assert_eq!(app.results(), ["Game 2, 0 of 2"]);

        app.press("escape");
        if is_good {
            assert_eq!(app.saved_key().unwrap().1, OTHER_KEY);
            let has_it = app.home.update_in(&mut app.cx, |home, window, _| {
                home.focus_handle.is_focused(window)
            });
            assert!(has_it);
        } else {
            assert_eq!(app.saved_key().unwrap().1, KEY);
            let has_it = app.home.update_in(&mut app.cx, |home, window, cx| {
                home.new_key_field.focus_handle(cx).is_focused(window)
            });
            assert!(has_it);
        }
    }
}

#[gpui::test]
fn the_search_works_while_a_sync_does(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    app.look_for("game");
    let mut library = app.start_sync();
    app.receive(Event::Listed(Shelf::read(&library).unwrap()));
    let new = named(4, "Game 4");
    library
        .finish_game(Store::Steam, &new, &[pending("p", "Leap 4")], NOW)
        .unwrap();
    let saved = library.game(Store::Steam, "4").unwrap().unwrap();
    app.receive(Event::Progress(Progress {
        done: 1,
        total: 4,
        finished: Some(Finished::Saved(saved)),
    }));
    assert!(app.is_in_the_search());
    // What arrives meanwhile is there the next time.
    app.type_in(" 4");
    app.sees(&[NOTHING]);
    app.press("escape");
    app.look_for("game 4");
    assert_eq!(app.results(), ["Game 4, 0 of 1"]);
    app.press("escape");
    app.home.update(&mut app.cx, |home, _| {
        home.library = Some(library);
        home.syncing = None;
    });

    // A whole one, which starts and ends meanwhile, without the game that is open.
    app.click("cover-steam-3");
    app.press(OPEN);
    app.home.update_in(&mut app.cx, |home, window, cx| {
        home.sync(Action::Sync, window, cx);
    });
    app.cx.run_until_parked_with_frame();
    assert!(!app.steam.calls().is_empty());
    assert!(app.is_in_the_search());
    app.type_in("lily");
    assert_eq!(app.results(), [""; 0]);
    app.press("escape");
    app.look_for("lily");
    assert_eq!(app.results(), ["Lily Pads, 2 of 2"]);
}

#[gpui::test]
fn the_shelf_is_behind_if_the_game_goes_away(cx: &mut TestAppContext) {
    let mut app = open(cx, |library| {
        games(3)(library);
        let mut all: Vec<_> = (1..=3).map(|id| named(id, &format!("Game {id}"))).collect();
        all.push(named(4, "Game 4"));
        library.start_sync(Store::Steam, ACCOUNT, &all).unwrap();
        library.leave_incomplete(Store::Steam, "4", NOW).unwrap();
    });
    app.click("cover-steam-4");
    app.look_for("game");
    let mut library = app.start_sync();
    let program = ListedGame {
        program: true,
        ..named(4, "Game 4")
    };
    library
        .finish_game(Store::Steam, &program, &[], NOW)
        .unwrap();
    app.receive(Event::Progress(Progress {
        done: 1,
        total: 4,
        finished: Some(Finished::LeftOut),
    }));
    assert_eq!(app.detail(), None);
    assert!(app.is_in_the_search());
    app.press("escape");
    assert!(app.is_in_sight("cover-steam-1"));
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some(CLOSE_MENU));
}

impl App {
    /// Something takes the place of the file of the library, or puts it back.
    fn break_library(&self, is_broken: bool) {
        let folder = self.folder.path();
        let (file, saved) = (folder.join("library.db"), folder.join("saved.db"));
        if is_broken {
            std::fs::copy(&file, &saved).unwrap();
            std::fs::write(&file, "Not a library.").unwrap();
        } else {
            std::fs::copy(&saved, &file).unwrap();
        }
    }
}

#[gpui::test]
fn a_library_that_cannot_be_read_can_be_tried_again(cx: &mut TestAppContext) {
    for how in ["enter", "click"] {
        let mut app = open(cx, games(3));
        // So that nothing has the file open.
        app.home.update(&mut app.cx, |home, _| home.library = None);
        app.break_library(true);
        app.press(OPEN);
        app.sees(&[ERROR, "Try again"]);
        assert!(app.is_in_the_search());
        app.type_in("game 2");
        app.sees(&[ERROR, "Try again", "game 2"]);
        assert_eq!(app.results(), [""; 0]);

        let again = |app: &mut App| match how {
            "enter" => app.press("enter"),
            _ => app.click("search-retry"),
        };
        again(&mut app);
        app.sees(&[ERROR, "Try again", "game 2"]);
        assert!(app.is_in_the_search(), "{how}");

        app.break_library(false);
        again(&mut app);
        app.does_not_see(&[ERROR, "Try again"]);
        assert_eq!(app.results(), ["Game 2, 0 of 2"]);
        assert!(app.is_in_the_search(), "{how}");
    }
}

#[gpui::test]
fn an_achievement_waits_until_its_game_can_be_read(cx: &mut TestAppContext) {
    for (written, name) in [
        ("missing 538", "Missing 538, How to m538"),
        ("got 230", "Got 230, How to u230"),
    ] {
        let mut app = open(cx, long_game);
        app.click("cover-steam-1");
        // So that nothing has the file open.
        app.home.update(&mut app.cx, |home, _| home.library = None);
        app.break_library(true);
        app.home
            .update(&mut app.cx, |home, cx| home.read_game_again(cx));
        app.sees(&[NOT_OPENED]);

        // The library is back, but the game has not been read again.
        app.break_library(false);
        app.look_for(written);
        app.press("enter");
        assert!(!app.is_searching());
        app.sees(&[NOT_OPENED]);
        app.click("read-again");
        for _ in 0..5 {
            app.cx.run_until_parked_with_frame();
        }
        app.does_not_see(&[NOT_OPENED]);
        let place = match written {
            "got 230" => "chosen",
            _ => "marked-m538",
        };
        let place = app.at(place);
        assert!(place.top() >= app.at("jump").bottom(), "{place:?}");
        assert!(place.bottom() <= px(640.), "{place:?}");
        assert!(app.shown().iter().any(|text| text.starts_with(name)));
    }
}

#[gpui::test]
fn while_it_reads_the_library_it_says_nothing(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    let write = |app: &mut App, text: &str| {
        app.home.update_in(&mut app.cx, |home, window, cx| {
            home.open_search(window, cx);
        });
        // Only the window does something: what reads the library has not run.
        app.cx.run_frame();
        app.cx.update(|window, cx| {
            for letter in text.chars() {
                let key = match letter {
                    ' ' => "space".to_owned(),
                    letter => letter.to_string(),
                };
                let key = gpui::Keystroke {
                    key,
                    ..Default::default()
                };
                window.dispatch_keystroke(key, cx);
            }
        });
        app.cx.run_frame();
        app.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let nodes = tree.nodes.iter();
            let said = nodes.flat_map(|(_, node)| [node.label(), node.value()]);
            said.flatten().map(str::to_owned).collect::<Vec<_>>()
        })
    };
    for (text, then) in [("leap 2", "Leap 2, How to p, Game 2"), ("zelda", NOTHING)] {
        let meanwhile = write(&mut app, text);
        assert!(meanwhile.iter().any(|one| one == text), "{meanwhile:?}");
        assert!(!meanwhile.iter().any(|one| one == then), "{meanwhile:?}");
        assert!(!meanwhile.iter().any(|one| one == NOTHING));
        app.sees(&[then]);
        app.press("escape");
    }
}

#[gpui::test]
fn each_state_says_what_it_is(cx: &mut TestAppContext) {
    let prepare = |library: &mut Library| {
        let many = (0..1_234).map(|one| pending(&one.to_string(), &format!("Frog {one:04}")));
        let all = [
            (named(1, "Big Pond"), many.collect()),
            (named(2, "Dry Pond"), vec![]),
            (named(3, "Old Pond"), vec![unlocked("a", "Old one")]),
        ];
        save(library, &all);
        let now = [
            named(1, "Big Pond"),
            named(2, "Dry Pond"),
            named(4, "New Pond"),
        ];
        library.start_sync(Store::Steam, ACCOUNT, &now).unwrap();
        library.leave_incomplete(Store::Steam, "4", NOW).unwrap();
    };
    let states = [
        (
            "en",
            FIELD,
            "Achievements 12 of 1,234",
            NOTHING,
            [
                "Games 4",
                "Big Pond, 0 of 1,234",
                "Dry Pond, No achievements",
                "New Pond, Achievements not brought in yet",
                "Old Pond, No longer in your Steam, 1 of 1",
            ],
        ),
        (
            "es",
            "Busca un juego o un logro",
            "Logros 12 de 1,234",
            "Nada con ese nombre.",
            [
                "Juegos 4",
                "Big Pond, 0 de 1,234",
                "Dry Pond, Sin logros",
                "New Pond, Logros sin traer",
                "Old Pond, Ya no está en tu Steam, 1 de 1",
            ],
        ),
    ];
    for (language, field, many, nothing, games) in states {
        let mut app = App::open_in(language, cx, Some(KEY), prepare);
        app.press(OPEN);
        app.sees(&[field]);
        app.type_in("pond");
        app.sees(&games);
        app.press("escape");
        app.look_for("frog");
        app.sees(&[many]);
        app.type_in("zelda");
        app.sees(&[nothing]);
    }
}

#[gpui::test]
fn a_screen_reader_knows_what_is_chosen(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    app.open_search();
    let roles = |app: &mut App, role| app.labels(|node| node.role() == role);
    assert_eq!(roles(&mut app, Role::Dialog), ["Search"]);
    assert_eq!(roles(&mut app, Role::EditableComboBox), [FIELD]);
    assert_eq!(roles(&mut app, Role::ListBox), [""; 0]);
    app.type_in("2");
    assert_eq!(roles(&mut app, Role::ListBox), ["Search"]);
    // The field has the keyboard, and the reader says the result.
    assert!(app.is_in_the_search());
    assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 2"));
    app.press("down");
    assert_eq!(app.focused().as_deref(), Some("Hidden 2, Secret, Game 2"));
    app.type_in("zelda");
    assert_eq!(app.focused().as_deref(), Some(FIELD));
}

#[gpui::test]
fn the_results_fit_in_their_space(cx: &mut TestAppContext) {
    let long = "A very long name that does not fit beside the name of its game ".repeat(3);
    let mut app = open(cx, |library| {
        let lines = Achievement {
            description: Some("First line\nSecond line".repeat(20)),
            ..pending("a", &long)
        };
        save(library, &[(named(1, &long), vec![lines])]);
    });
    app.press(OPEN);
    assert_eq!(app.at("search").size, size(px(580.), px(60.)));
    app.type_in("very");
    let panel = app.at("search");
    assert_eq!(panel.origin, point(px(190.), px(90.)));
    for (result, height) in [("found-1", 54.), ("found-1-a", 51.)] {
        let result = app.at(result);
        assert_eq!(result.size, size(px(562.), px(height)));
    }
    assert_eq!(panel.size.height, px(60. + 16. + 31. + 54. + 39. + 51.));
}

/// The heights are rounded to the points of the screen, so a list that fits can be a bit taller.
#[gpui::test]
fn results_that_fit_have_no_scrollbar(cx: &mut TestAppContext) {
    let mut app = open(cx, games(3));
    app.cx.simulate_scale_factor_change(1.25);
    for (text, result) in [("leap", "found-3-p"), ("game", "found-3")] {
        app.look_for(text);
        let found = app.at(result);
        // Where the scrollbar would be.
        app.click_at(point(found.right() - px(2.), found.center().y));
        assert!(!app.is_searching(), "{text}");
    }
}

#[gpui::test]
fn only_the_images_of_the_results_are_brought(cx: &mut TestAppContext) {
    let pond = ListedGame {
        cover: Some("pond.png".to_owned()),
        ..named(1, "Pond")
    };
    let many = (10..50).map(|one| Achievement {
        icon: Some(format!("{one}.png")),
        ..pending(&one.to_string(), &format!("Leap {one}"))
    });
    let many: Vec<_> = many.collect();
    let mut app = open(cx, |library| {
        save(library, &[(pond, many), (named(2, "Pond two"), vec![])]);
    });
    let downloaded = {
        let steam = app.steam.clone();
        move || std::mem::take(&mut *steam.images.lock().unwrap())
    };
    assert_eq!(downloaded(), ["pond.png"]);
    app.look_for("leap");
    let first: Vec<_> = (10..22).map(|one| format!("{one}.png")).collect();
    let mut found = downloaded();
    found.sort();
    assert_eq!(found, first);

    let is_in_memory = |app: &App, kind, path: &str| {
        let picture = Picture {
            kind,
            store: Store::Steam,
            store_id: "1".to_owned(),
            path: path.to_owned(),
        };
        app.home.read_with(&app.cx, |home, cx| {
            matches!(home.images.read(cx).get(&picture), Shown::Image(_))
        })
    };
    assert!(
        first
            .iter()
            .all(|path| is_in_memory(&app, Kind::Icon, path))
    );
    app.press("escape");
    assert!(
        !first
            .iter()
            .any(|path| is_in_memory(&app, Kind::Icon, path))
    );
    assert!(is_in_memory(&app, Kind::Cover, "pond.png"));
    assert_eq!(downloaded(), [""; 0]);
}
