//! The screen with what is missing in the pinned games, and how someone goes back to it. The games
//! are made up.

use completoad_core::library::Achievement;
use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, px, size};

use super::{
    alone::{LIST, OFFLINE},
    closed_menu::SWITCH,
    game::{achievement, unlocked},
    pinned::{finish, with_pinned},
    *,
};

/// One that is missing and is not a secret.
pub(super) fn pending(id: &str) -> Achievement {
    Achievement {
        secret: Some(false),
        rarity: Some(125),
        ..achievement(id)
    }
}

/// One that is missing for each number, in that order.
pub(super) fn all_pending(count: u32) -> Vec<Achievement> {
    (0..count).map(|id| pending(&format!("{id:03}"))).collect()
}

/// Every game with these achievements, all of them pinned in order.
fn with(games: Vec<Vec<Achievement>>) -> impl FnOnce(&mut Library) {
    move |library| {
        let listed = listed(games.len() as u32);
        library.start_sync(Store::Steam, ACCOUNT, &listed).unwrap();
        for (game, all) in listed.iter().zip(games) {
            library
                .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
                .unwrap();
            library.pin(Store::Steam, &game.store_id).unwrap();
        }
    }
}

fn open(cx: &mut TestAppContext, games: Vec<Vec<Achievement>>) -> App {
    let mut app = App::open(cx, Some(KEY), with(games));
    app.click("menu-pinned");
    app
}

impl App {
    /// What the screen says at the top.
    fn title(&mut self) -> String {
        let mut shown = self.shown().into_iter();
        shown
            .find(|text| text.ends_with("pinned games") || text.contains(" to finish "))
            .expect("the screen of the pinned games is open")
    }

    /// The buttons after the ones of the menu.
    fn buttons_of_screen(&mut self) -> Vec<String> {
        let buttons = self.buttons();
        let settings = buttons.iter().position(|button| button == "Settings");
        buttons[settings.unwrap() + 1..].to_vec()
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.cx.run_until_parked_with_frame();
    }

    pub(super) fn scroll_pinned_to(&mut self, to: crate::rows::Move) {
        self.home.update(&mut self.cx, |home, cx| {
            (home.pinned_screen).update(cx, |pinned, cx| pinned.scroll(to, cx));
        });
        self.cx.run_until_parked_with_frame();
    }

    /// Where something is, if it is drawn.
    fn top_of(&mut self, selector: &'static str) -> Option<f32> {
        self.cx.run_until_parked_with_frame();
        let bounds = self.cx.debug_bounds(selector);
        bounds.map(|bounds| f32::from(bounds.top()))
    }

    /// It presses a button and lets go of it at once, before the window is drawn again.
    fn press_with_a_screen_reader(&mut self, button: &'static str) {
        let position = self.bounds(button).center();
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        self.cx.update(|window, cx| {
            let down = MouseDownEvent {
                button,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            let up = MouseUpEvent {
                button,
                position,
                modifiers,
                click_count: 1,
            };
            window.dispatch_event(PlatformInput::MouseDown(down), cx);
            window.dispatch_event(PlatformInput::MouseUp(up), cx);
        });
        self.cx.run_until_parked_with_frame();
    }

    /// All of the row with the focus is between the start and the end of the list.
    #[track_caller]
    fn sees_what_has_the_focus(&mut self) {
        self.cx.run_until_parked_with_frame();
        let (row, list) = (self.home)
            .read_with(&self.cx, |home, cx| {
                home.pinned_screen.read(cx).focused_row()
            })
            .expect("something of the screen has the focus");
        assert!(row.top() >= list.top() - px(0.5), "{row:?} in {list:?}");
        assert!(
            row.bottom() <= list.bottom() + px(0.5),
            "{row:?} in {list:?}"
        );
    }

    /// What is missing, as the library says it.
    fn add_up(&mut self) -> u32 {
        let pinned = Pinned::read(&self.other_library()).unwrap();
        let counts = pinned.games.iter().map(|game| game.missing.len() as u32);
        counts.sum()
    }

    /// The number of the menu, the one of the screen and what the menu says about each game are the
    /// same one.
    #[track_caller]
    fn all_say(&mut self, missing: u32, title: &str) {
        assert_eq!(self.add_up(), missing);
        assert_eq!(self.title(), format!("{missing} {title}"));
        let menu = match missing {
            0 => "Pinned".to_owned(),
            1 => "Pinned, 1 achievement to go".to_owned(),
            _ => format!("Pinned, {missing} achievements to go"),
        };
        let menu_says = self.buttons().into_iter().find(|b| b.starts_with("Pinned"));
        assert_eq!(menu_says, Some(menu));
        let games = self.pinned_in_menu().into_iter().map(|label| {
            let (_, count) = label.split_once(", ").unwrap();
            let (count, _) = count.split_once(' ').unwrap();
            count.parse::<u32>().unwrap()
        });
        assert_eq!(games.sum::<u32>(), missing);
    }
}

#[gpui::test]
fn every_number_is_the_same_one(cx: &mut TestAppContext) {
    let mut app = open(cx, vec![all_pending(3), all_pending(8), all_pending(1)]);
    app.all_say(12, "achievements to finish 3 games");
    app.sees(&["Game 1 3 to go", "Game 2 8 to go", "Game 3 1 to go"]);

    // A sync is in the middle, and someone pins meanwhile.
    let mut library = app.start_sync();
    let all: Vec<_> = (0..3).map(|id| pending(&format!("{id:03}"))).collect();
    let all = [vec![unlocked("got")], all].concat();
    finish(&mut app, &mut library, 2, &all);
    app.all_say(7, "achievements to finish 3 games");
    app.click("menu-game-2");
    app.click("pin");
    app.press("escape");
    app.all_say(4, "achievements to finish 2 games");
    app.click("menu-game-1");
    app.click("pin");
    app.press("escape");
    app.all_say(1, "achievement to finish 1 game");
    finish(&mut app, &mut library, 3, &[unlocked("000")]);
    app.all_say(0, "pinned games");
}

/// The letters of the tests are not the ones of the app: all of them are as wide. This is about the
/// header, which has to measure the same places where things are drawn.
#[gpui::test]
fn the_toad_that_is_drawn_does_not_touch_the_title(cx: &mut TestAppContext) {
    let (mut whole, mut smaller, mut none) = (0, 0, 0);
    for games in [vec![3], vec![26], vec![318], vec![400, 400, 328]] {
        let missing: u32 = games.iter().sum();
        let mut app = open(cx, games.into_iter().map(all_pending).collect());
        for menu_is_open in [true, false] {
            for width in [960., 1_000., 1_180., 1_240., 1_253., 1_600.] {
                app.resize(width, 640.);
                let (number, title) = (app.bounds("pinned-number"), app.bounds("pinned-title"));
                let toad = app.cx.debug_bounds("pinned-toad");
                let case = format!(
                    "{missing}, {width}, open menu: {menu_is_open}: {number:?} {title:?} {toad:?}"
                );
                assert!(number.right() < title.left(), "{case}");
                assert!(title.right() < px(width), "{case}");
                let Some(toad) = toad else {
                    none += 1;
                    continue;
                };
                assert!(title.right() < toad.left(), "{case}");
                if [px(150.), px(180.), px(236.)].contains(&toad.size.width) {
                    whole += 1;
                } else {
                    smaller += 1;
                }
            }
            app.press(SWITCH);
        }
    }
    assert!(
        whole > 0 && smaller > 0 && none > 0,
        "{whole} {smaller} {none}"
    );
}

#[gpui::test]
fn only_a_few_achievements_of_each_game_are_seen_at_first(cx: &mut TestAppContext) {
    let games = [19, 7, 6, 1].map(all_pending).to_vec();
    let mut app = open(cx, games);
    app.resize(1_600., 1_800.);
    let more = |app: &mut App| {
        let buttons = app.buttons_of_screen().into_iter();
        let shows = buttons.filter(|button| button.starts_with("Show"));
        shows.collect::<Vec<_>>()
    };
    let tiles = |app: &mut App| {
        let buttons = app.buttons_of_screen().into_iter();
        buttons.filter(|button| button.starts_with("Name")).count()
    };
    assert_eq!(more(&mut app), ["Show all 19", "Show all 7"]);
    assert_eq!(tiles(&mut app), 6 + 6 + 6 + 1);

    app.click("pinned-more-1");
    assert_eq!(more(&mut app), ["Show less", "Show all 7"]);
    assert_eq!(tiles(&mut app), 19 + 6 + 6 + 1);
    app.click("pinned-more-2");
    assert_eq!(more(&mut app), ["Show less", "Show less"]);
    app.click("pinned-more-1");
    assert_eq!(more(&mut app), ["Show all 19", "Show less"]);
    assert_eq!(tiles(&mut app), 6 + 7 + 6 + 1);
}

/// In a wide window they take less space than the cover, which is at their left.
#[gpui::test]
fn the_button_that_shows_all_goes_right_after_the_achievements(cx: &mut TestAppContext) {
    let mut app = open(cx, [19, 6].map(all_pending).to_vec());
    for (width, is_beside_the_cover) in [(1_920., true), (960., false)] {
        app.resize(width, 1_000.);
        let last = app.bounds("pinned-1-005");
        let button = app.bounds("pinned-more-1");
        assert!(
            button.top() - last.bottom() < px(12.),
            "{width}: {button:?}"
        );
        let cover = app.bounds("pinned-1");
        assert_eq!(
            button.top() < cover.bottom(),
            is_beside_the_cover,
            "{width}"
        );
        // The space after it is the same one that the other game has.
        assert!(app.bounds("pinned-2").top() > cover.bottom(), "{width}");
    }
}

#[gpui::test]
fn the_button_that_shows_all_keeps_the_focus_and_is_seen(cx: &mut TestAppContext) {
    let mut app = open(cx, vec![all_pending(2), all_pending(300), all_pending(2)]);
    app.resize(960., 640.);
    while app.focused().as_deref() != Some("Show all 300") {
        app.press("tab");
    }
    for (button, rows) in [("Show less", 150), ("Show all 300", 3), ("Show less", 150)] {
        app.press("enter");
        assert_eq!(app.focused().as_deref(), Some(button));
        app.sees_what_has_the_focus();
        let count = app
            .home
            .read_with(&app.cx, |home, cx| home.pinned_screen.read(cx).rows_of(1));
        // The first two rows go beside the cover, and the button has its own.
        assert_eq!(count, rows - 2 + 2, "{button}");
    }
}

/// The list does not know how tall a row is until it is drawn, and some names take many lines.
#[gpui::test]
fn what_has_the_focus_is_seen_among_very_long_names(cx: &mut TestAppContext) {
    let long = |count: u32| -> Vec<_> {
        let all = all_pending(count).into_iter().zip(0..);
        let all = all.map(|(one, index)| Achievement {
            name: "wwwwwwwwww ".repeat(1 + index % 9),
            ..one
        });
        all.collect()
    };
    let mut app = open(cx, vec![long(6), long(120), long(6)]);
    app.resize(960., 640.);
    while app.focused().as_deref() != Some("Show all 120") {
        app.press("tab");
        if !app.focused().unwrap().starts_with("Open Game 1") {
            // The first ones are in the menu.
            continue;
        }
        app.sees_what_has_the_focus();
    }
    for _ in 0..3 {
        app.press("enter");
        app.sees_what_has_the_focus();
    }
}

const DESCRIPTION: &str = "pinned-description";

#[gpui::test]
fn only_one_description_is_open(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..pending("unknown")
    };
    let nothing = Achievement {
        description: None,
        ..pending("nothing")
    };
    let games = vec![vec![pending("a"), pending("b"), nothing], vec![unknown]];
    let mut app = open(cx, games);
    app.does_not_see(&["How to a", "How to b"]);
    app.click("pinned-1-a");
    app.sees(&["How to a"]);
    app.click("pinned-1-b");
    app.sees(&["How to b"]);
    app.does_not_see(&["How to a"]);
    app.click("pinned-1-nothing");
    app.sees(&["Steam does not give the description."]);
    app.does_not_see(&["How to b"]);
    app.click("pinned-2-unknown");
    app.sees(&["Sync to see the descriptions. Until then, we do not know which ones are secret."]);
    app.does_not_see(&["Steam does not give the description.", "How to unknown"]);
    app.click("pinned-2-unknown");
    assert_eq!(app.top_of(DESCRIPTION), None);
}

#[gpui::test]
fn a_secret_is_the_same_one_here_and_in_its_game(cx: &mut TestAppContext) {
    let reveal = |id: &str| format!("Secret, reveal the description of Name {id}");
    let games = vec![vec![achievement("a"), achievement("b")], vec![pending("c")]];
    let mut app = open(cx, games);
    let (a, b) = (reveal("a"), reveal("b"));
    assert_eq!(
        app.buttons_of_screen(),
        [
            "Open Game 1",
            &a,
            &b,
            "Open Game 2",
            "Name c, 12.5% of players have it"
        ]
    );
    app.does_not_see(&["How to a", "How to b"]);
    app.click("pinned-2-c");
    app.click("pinned-secret-a");
    app.sees(&["How to a", &b]);
    app.does_not_see(&["How to b", "How to c", &a]);
    assert_eq!(app.focused().as_deref(), Some("How to a"));
    app.press("tab");
    assert_eq!(app.focused(), Some(b.clone()));
    app.press("shift-tab");
    assert_eq!(app.focused().as_deref(), Some("Name a"));
    app.press("enter");
    app.does_not_see(&["How to a"]);

    // The same in the game, and the other way around.
    app.click("pinned-1");
    app.sees(&["How to a", &b]);
    app.click("secret-b");
    app.press("escape");
    app.does_not_see(&[&a, &b, "How to a", "How to b"]);
    app.click("pinned-1-b");
    app.sees(&["How to b"]);
}

#[gpui::test]
fn a_game_goes_back_to_where_it_was_opened(cx: &mut TestAppContext) {
    let games: Vec<_> = (1..=12).map(|_| all_pending(4)).collect();
    let mut app = open(cx, games);
    app.resize(960., 640.);
    app.scroll_pinned_to(crate::rows::Move::PageDown);
    app.scroll_pinned_to(crate::rows::Move::PageDown);
    let place = app.top_of("pinned-5").unwrap();
    for how in ["button", "escape", "menu"] {
        app.click("pinned-5");
        app.sees(&["Game 5", "0 of 4", "Unpin"]);
        assert_eq!(app.buttons_of_screen()[0], "Pinned", "{how}");
        match how {
            "button" => app.click("back"),
            "escape" => app.press("escape"),
            _ => app.click("menu-pinned"),
        }
        assert_eq!(app.title(), "48 achievements to finish 12 games", "{how}");
        assert_eq!(app.top_of("pinned-5"), Some(place), "{how}");
        if how != "menu" {
            assert_eq!(app.focused().as_deref(), Some("Open Game 5"), "{how}");
        }
    }

    // From the search in Settings, the last one is still this one.
    app.click("menu-settings");
    app.look_for("Game 7");
    app.press("enter");
    assert_eq!(app.buttons_of_screen()[0], "Pinned");
    app.press("escape");
    assert_eq!(app.title(), "48 achievements to finish 12 games");
    assert_eq!(app.focused().as_deref(), Some("Open Game 7"));

    // The same after the shelf, and from the list of the menu.
    app.click("menu-shelf");
    app.click("menu-settings");
    app.click("menu-game-2");
    assert_eq!(app.buttons_of_screen()[0], "Shelf");
    app.press("escape");
    assert_eq!(app.focused().as_deref(), Some("Game 2, 0 of 4"));

    // One that is not pinned anymore is not here, and nothing has the focus.
    app.click("menu-pinned");
    app.scroll_pinned_to(crate::rows::Move::Start);
    app.click("pinned-1");
    app.click("pin");
    app.click("back");
    assert_eq!(app.title(), "44 achievements to finish 11 games");
    assert_eq!(app.focused(), None);
    app.does_not_see(&["Open Game 1"]);
}

/// A game that is not in the library anymore cannot stay open.
#[gpui::test]
fn a_game_that_is_gone_leaves_the_person_in_the_last_screen(cx: &mut TestAppContext) {
    let mut app = open(cx, vec![all_pending(1), all_pending(2)]);
    app.click("pinned-1");
    let detail = app.detail().unwrap();
    detail.update(&mut app.cx, |_, cx| cx.emit(crate::detail::Asked::Leave));
    assert_eq!(app.title(), "3 achievements to finish 2 games");
}

#[gpui::test]
fn a_sync_does_not_move_what_the_person_sees(cx: &mut TestAppContext) {
    let games: Vec<_> = (1..=12).map(|_| all_pending(4)).collect();
    let mut app = open(cx, games);
    app.resize(960., 640.);
    let mut library = app.start_sync();
    for _ in 0..2 {
        app.scroll_pinned_to(crate::rows::Move::PageDown);
    }
    let place = app.top_of("pinned-5").unwrap();
    assert!(app.is_in_sight("pinned-5"));

    // One that is above, which nobody sees, is completed. Another one changes.
    finish(&mut app, &mut library, 1, &[unlocked("000")]);
    assert_eq!(app.title(), "44 achievements to finish 11 games");
    assert_eq!(app.top_of("pinned-5"), Some(place));
    let some = [unlocked("000"), pending("001"), pending("002")];
    finish(&mut app, &mut library, 2, &some);
    assert_eq!(app.title(), "42 achievements to finish 11 games");
    assert_eq!(app.top_of("pinned-5"), Some(place));

    // The one with the focus is completed, and the next one takes its place.
    app.click("pinned-5-001");
    app.sees(&["How to 001"]);
    assert_eq!(
        app.focused().as_deref(),
        Some("Name 001, 12.5% of players have it")
    );
    finish(&mut app, &mut library, 5, &[unlocked("000")]);
    assert_eq!(app.title(), "38 achievements to finish 10 games");
    assert_eq!(app.focused().as_deref(), Some("Open Game 6"));
    assert!(app.is_in_sight("pinned-6"));
    app.does_not_see(&["How to 001"]);

    // Only the achievement with the focus.
    app.click("pinned-6-002");
    let some = ["000", "001", "003"].map(pending);
    finish(&mut app, &mut library, 6, &some);
    let next = "Name 003, 12.5% of players have it";
    assert_eq!(app.focused().as_deref(), Some(next));
}

#[gpui::test]
fn when_the_last_game_is_completed_the_keyboard_still_works(cx: &mut TestAppContext) {
    let mut app = open(cx, vec![all_pending(1)]);
    app.click("pinned-1-000");
    let mut library = app.start_sync();
    finish(&mut app, &mut library, 1, &[unlocked("000")]);
    assert_eq!(app.title(), "0 pinned games");
    assert_eq!(app.focused().as_deref(), Some("Go to the Shelf"));
}

/// The screen remembers what had the focus when it was last drawn, and by now it is somewhere else.
#[gpui::test]
fn the_focus_does_not_go_to_another_game_when_nobody_was_in_the_screen(cx: &mut TestAppContext) {
    for is_unpinned in [true, false] {
        for menu_is_open in [true, false] {
            let case = format!("unpinned: {is_unpinned}, open menu: {menu_is_open}");
            let mut app = open(cx, vec![all_pending(1), all_pending(2)]);
            app.steam.fail(LIST, Failure::Offline);
            if is_unpinned {
                app.click("pinned-1");
                app.click("pin");
                app.click("back");
            } else {
                app.click("pinned-1-000");
                app.press_with_a_screen_reader("menu-shelf");
                let mut library = app.start_sync();
                finish(&mut app, &mut library, 1, &[unlocked("000")]);
                app.home.update(&mut app.cx, |home, _| {
                    home.syncing = None;
                    home.library = Some(library);
                });
                app.click("menu-pinned");
            }
            assert_eq!(app.title(), "2 achievements to finish 1 game", "{case}");

            if !menu_is_open {
                // The icon keeps the focus while the sync works.
                app.press(SWITCH);
                app.click("menu-sync");
                app.press(SWITCH);
            }
            app.click("menu-sync");
            app.sees(&[OFFLINE]);
            assert_eq!(app.focused(), None, "{case}");
            app.press("enter");
            assert_eq!(app.title(), "2 achievements to finish 1 game", "{case}");
        }
    }
}

#[gpui::test]
fn a_game_that_left_before_does_not_say_what_goes_next(cx: &mut TestAppContext) {
    let mut app = open(cx, (1..=4).map(all_pending).collect());
    app.click("pinned-1");
    app.click("pin");
    app.click("back");
    app.click("pinned-3-000");
    let mut library = app.start_sync();
    finish(&mut app, &mut library, 3, &[unlocked("000")]);
    assert_eq!(app.title(), "6 achievements to finish 2 games");
    assert_eq!(app.focused().as_deref(), Some("Open Game 4"));
}

/// A sync can end with several games before the window is drawn again.
#[gpui::test]
fn what_takes_the_place_of_a_game_is_still_there(cx: &mut TestAppContext) {
    let unpin = |home: &mut Home, library: &mut Library, game, cx: &mut Context<Home>| {
        library.unpin(Store::Steam, game).unwrap();
        home.set_pinned(Pinned::read(library).unwrap(), cx);
    };
    let mut app = open(cx, (1..=4).map(all_pending).collect());
    let mut library = app.other_library();
    app.click("pinned-1-000");
    app.home.update(&mut app.cx, |home, cx| {
        unpin(home, &mut library, "1", cx);
        unpin(home, &mut library, "2", cx);
    });
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.focused().as_deref(), Some("Open Game 3"));

    // Whoever had it was not in the game anymore.
    app.home.update_in(&mut app.cx, |home, window, cx| {
        unpin(home, &mut library, "3", cx);
        window.focus(&home.focus_handle, cx);
        home.recover_focus(window, cx);
    });
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.title(), "4 achievements to finish 1 game");
    assert_eq!(app.focused(), None);
}

#[gpui::test]
fn without_pinned_games_it_says_how_to_start(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[]));
    app.click("menu-pinned");
    app.sees(&[
        "0 pinned games",
        "Choose what you want to complete",
        "Open a game from the Shelf and pin it. Here you will see only the achievements that you \
         are missing in those games.",
    ]);
    assert_eq!(app.buttons_of_screen(), ["Go to the Shelf"]);
    // After Sync and Settings.
    app.press("tab tab tab");
    assert_eq!(app.focused().as_deref(), Some("Go to the Shelf"));
    app.press("enter");
    app.sees(&["Not started 3"]);

    let mut app = App::open_in("es", cx, Some(KEY), with_pinned(3, &[]));
    app.click("menu-pinned");
    app.sees(&[
        "0 juegos fijados",
        "Elige qué quieres completar",
        "Abre un juego del Estante y fíjalo. Aquí verás solo los logros que te faltan de esos \
         juegos.",
        "Ir al Estante",
    ]);
}

#[gpui::test]
fn it_says_how_each_game_is(cx: &mut TestAppContext) {
    let set = |library: &mut Library| {
        let games = vec![vec![pending("a")], vec![pending("a"), pending("b")]];
        with(games)(library);
        // The second one was completed, and then two came out. The first one is not in Steam.
        let game = &listed(2)[1];
        let done = [unlocked("z")];
        let at = Timestamp(1_700_000_000);
        library
            .start_sync(Store::Steam, ACCOUNT, std::slice::from_ref(game))
            .unwrap();
        library.finish_game(Store::Steam, game, &done, at).unwrap();
        let more = [unlocked("z"), pending("a"), pending("b")];
        library
            .start_sync(Store::Steam, ACCOUNT, std::slice::from_ref(game))
            .unwrap();
        library.finish_game(Store::Steam, game, &more, at).unwrap();
        library.pin(Store::Steam, "2").unwrap();
    };
    for (language, texts) in [
        (
            "en",
            [
                "3 achievements to finish 2 games",
                "No longer in your Steam",
                "Game 2 2 to go, new",
            ],
        ),
        (
            "es",
            [
                "3 logros para cerrar 2 juegos",
                "Ya no está en tu Steam",
                "Game 2 Faltan 2, nuevos",
            ],
        ),
    ] {
        let mut app = App::open_in(language, cx, Some(KEY), set);
        app.click("menu-pinned");
        app.sees(&texts);
    }
}

/// Nobody knows which achievements of these games are secret.
#[gpui::test]
fn it_only_asks_for_a_sync_that_brings_the_descriptions(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..pending("a")
    };
    let mut app = App::open(cx, Some(KEY), |library| {
        with(vec![vec![unknown.clone()], vec![unknown]])(library);
        // The first one is not in Steam.
        let games = &listed(2)[1..];
        library.start_sync(Store::Steam, ACCOUNT, games).unwrap();
    });
    app.click("menu-pinned");
    let sync = "Sync to see the descriptions. Until then, we do not know which ones are secret.";
    let nothing = "Steam does not give the description.";
    app.click("pinned-2-a");
    app.sees(&[sync]);
    app.click("pinned-1-a");
    app.sees(&["No longer in your Steam", nothing]);
    app.does_not_see(&[sync]);
}

#[gpui::test]
fn everything_in_the_screen_works_with_the_keyboard(cx: &mut TestAppContext) {
    let mut games: Vec<_> = (1..=15).map(|_| all_pending(2)).collect();
    games[1] = vec![achievement("x"), achievement("y")];
    games[2] = all_pending(9);
    let mut app = open(cx, games);
    app.resize(960., 640.);

    // From the menu, through everything, and back to the menu.
    let mut expected = Vec::new();
    for game in 1..=15 {
        expected.push(format!("Open Game {game}"));
        let names = match game {
            2 => ["x", "y"]
                .map(|id| format!("Secret, reveal the description of Name {id}"))
                .to_vec(),
            _ => (0..if game == 3 { 6 } else { 2 })
                .map(|id| format!("Name {id:03}, 12.5% of players have it"))
                .collect(),
        };
        expected.extend(names);
        if game == 3 {
            expected.push("Show all 9".to_owned());
        }
    }
    while app.focused().as_deref() != Some("Settings") {
        app.press("tab");
    }
    for next in &expected {
        app.press("tab");
        assert_eq!(app.focused().as_ref(), Some(next));
        app.sees_what_has_the_focus();
    }
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some(CLOSE_MENU));
    for before in expected.iter().rev() {
        app.press("shift-tab");
        assert_eq!(app.focused().as_ref(), Some(before));
        app.sees_what_has_the_focus();
    }
    app.press("shift-tab");
    assert_eq!(app.focused().as_deref(), Some("Settings"));

    // Enter and Space.
    app.press("tab tab");
    app.press("enter");
    app.sees(&["How to 000"]);
    app.press("space");
    app.does_not_see(&["How to 000"]);
    app.press("shift-tab enter");
    assert!(app.detail().is_some());
    app.press("escape");

    // The keys that move the list. What has the focus keeps it.
    for key in ["down", "pagedown", "end"] {
        let before = app.top_of("pinned-1");
        app.press(key);
        assert_ne!(app.top_of("pinned-1"), before, "{key}");
        assert_eq!(app.focused().as_deref(), Some("Open Game 1"), "{key}");
    }
    assert!(app.is_in_sight("pinned-15"));
    for key in ["up", "pageup", "home"] {
        app.press(key);
    }
    assert!(app.is_in_sight("pinned-1"));
    assert_eq!(app.focused().as_deref(), Some("Open Game 1"));
}

#[gpui::test]
fn the_search_does_not_suggest_the_pinned_games(cx: &mut TestAppContext) {
    let mut app = open(cx, vec![all_pending(1), all_pending(2)]);
    let before = app.shown();
    app.press(OPEN_SEARCH);
    let now = app.shown().into_iter();
    let found: Vec<_> = now
        .filter(|text| !text.is_empty() && !before.contains(text))
        .collect();
    assert_eq!(found, ["Find a game or an achievement"]);
}
