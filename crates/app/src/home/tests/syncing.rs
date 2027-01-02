//! What a sync does, and what the shelf and the notice show while it works.

use std::{cell::RefCell, time::Duration};

use completoad_core::steam::Progress;

use super::{super::sync::Event, *};

impl App {
    /// The window as it is while the first sync works. The work itself does not exist.
    pub fn start_syncing(&mut self, done: u32, total: u32) {
        self.home.update(&mut self.cx, |home, cx| {
            home.library = None;
            home.last_sync.checked_at = None;
            home.stopped = None;
            home.syncing = Some(Syncing::default());
            let progress = Progress {
                done,
                total,
                finished: None,
            };
            home.receive(Event::Progress(progress), cx);
        });
    }

    pub fn pause(&mut self, seconds: u64) {
        self.home.update(&mut self.cx, |home, cx| {
            home.receive(Event::Pause(Duration::from_secs(seconds)), cx);
        });
    }
}

#[gpui::test]
fn while_it_works_it_says_how_far_it_is(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.start_syncing(1_128, 8_204);
    app.sees(&[
        "Bringing in your games",
        "1,128 of 8,204. You can close the app and continue later.",
        "Syncing",
    ]);
    // The games are there, and nothing can start twice.
    app.sees(&BOTH_GAMES);
    app.does_not_see(&["Sync", "Cancel"]);
    app.click("menu-sync");
    // Close the menu, Search, Shelf, Pinned, Settings.
    app.cx.simulate_keystrokes("tab tab tab tab tab enter");
    app.sees(&["Stores", "Bringing in your games"]);
    for button in ["sync", "change-key"] {
        app.click(button);
    }
    app.does_not_see(&["New Steam key"]);
    assert!(app.steam.calls().is_empty());
}

#[gpui::test]
fn before_the_list_it_does_not_say_how_many_there_are(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.home.update(&mut app.cx, |home, cx| {
        home.last_sync.checked_at = None;
        home.syncing = Some(Syncing::default());
        cx.notify();
    });
    app.sees(&["Bringing in your games", "Syncing"]);
    let shown = app.shown();
    assert!(
        !shown.iter().any(|text| text.contains("0 of 0")),
        "{shown:#?}"
    );

    // Steam can ask for a pause before it gives the list.
    app.pause(30);
    app.sees(&[
        "Bringing in your games",
        "Steam asked for a pause. It continues by itself in 0:30.",
    ]);
}

#[gpui::test]
fn a_pause_counts_down_by_itself(cx: &mut TestAppContext) {
    let pause = |time: &str| format!("Steam asked for a pause. It continues by itself in {time}.");
    let mut app = App::connected(cx);
    app.start_syncing(11, 17);
    app.pause(70);
    app.sees(&["6 of 17 games to go", &pause("1:10")]);
    app.cx.advance_clock(Duration::from_secs(1));
    app.sees(&[&pause("1:09")]);
    for _ in 0..68 {
        app.cx.advance_clock(Duration::from_secs(1));
    }
    app.sees(&[&pause("0:01")]);
    app.cx.advance_clock(Duration::from_secs(1));
    app.does_not_see(&["6 of 17 games to go", &pause("0:01"), &pause("0:00")]);
    app.sees(&["Bringing in your games"]);
}

/// The first sync, step by step.
#[gpui::test]
fn each_game_is_seen_as_soon_as_it_is_saved(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |_| {});
    let steps = Rc::new(RefCell::new(Vec::<(String, Vec<String>)>::new()));
    app.cx.update(|_, cx| {
        let steps = steps.clone();
        cx.observe(&app.home, move |home, cx| {
            let home = home.read(cx);
            let detail = home.notice().and_then(|notice| notice.detail);
            let detail = detail.map_or(String::new(), |text| home.texts.get(text));
            let step = (detail, home.shelf.read(cx).games());
            let mut steps = steps.borrow_mut();
            if steps.last() != Some(&step) {
                steps.push(step);
            }
        })
        .detach();
    });
    app.click("menu-sync");

    let importing = |done: u32| format!("{done} of 2. You can close the app and continue later.");
    let games = |games: &[&str]| {
        games
            .iter()
            .map(|game| (*game).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        *steps.borrow(),
        [
            (String::new(), vec![]),
            (importing(0), vec![]),
            (importing(1), games(&["Lily Pads"])),
            (importing(2), games(&["Pond Racer", "Lily Pads"])),
            (String::new(), games(&["Pond Racer", "Lily Pads"])),
        ]
    );
    app.sees(&BOTH_GAMES);
}

#[gpui::test]
fn it_opens_with_what_it_already_has(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        for id in 0..1_002 {
            let name = format!("Game {id:04}");
            library.save_game(Store::Steam, &name, &name).unwrap();
        }
    });
    app.sees(&["No achievements 1,002", "Game 0000"]);
    app.does_not_see(&["There are no games here yet.", "Error"]);
    assert_eq!(
        app.buttons(),
        [CLOSE_MENU, "Search", "Shelf", "Pinned", "Sync", "Settings"]
    );
    assert!(app.steam.calls().is_empty(), "it does not start on its own");
}

#[gpui::test]
fn without_games_it_says_so(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |_| {});
    app.sees(&["There are no games here yet."]);
    app.does_not_see(&[START]);
    assert_eq!(
        app.buttons(),
        [CLOSE_MENU, "Shelf", "Pinned", "Sync", "Settings"]
    );
}

#[gpui::test]
fn it_continues_with_the_games_that_are_left(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
    });
    app.sees(&["2 of 2 games to go", "They were left from last time."]);
    assert_eq!(
        app.buttons(),
        [
            CLOSE_MENU, "Shelf", "Pinned", "Continue", "Sync", "Settings"
        ]
    );
    assert!(app.steam.calls().is_empty(), "it does not start on its own");

    app.click("notice-button");
    app.sees(&["Game 2, 1 of 2", "Game 1, 2 of 2"]);
    assert_eq!(
        app.buttons(),
        [CLOSE_MENU, "Search", "Shelf", "Pinned", "Sync", "Settings"]
    );
    let calls = app.steam.calls();
    assert!(!calls.contains(&"GetOwnedGames".to_owned()), "{calls:?}");
}

/// The first game arrives and Steam stops with the ones after it.
#[gpui::test]
fn an_error_halfway_leaves_the_rest_for_later(cx: &mut TestAppContext) {
    let call = |id: u32| format!("GetGameAchievements {id}");
    let broken = 2..=7;
    let mut app = App::connected(cx);
    let left = "6 of 7 games to go";
    let games = [
        (1, "Lily Pads", 60),
        (2, "Pond Racer", 5),
        (3, "Reeds", 1),
        (4, "Newt", 1),
        (5, "Heron", 1),
        (6, "Dragonfly", 1),
        (7, "Mud", 1),
    ];
    app.steam.owns(&games);

    // One that does not say how many are left starts again from the menu.
    for id in broken.clone() {
        let player = format!("GetPlayerAchievements {id}");
        app.steam.answer(&player, 403, None, "{}");
    }
    app.steam.plays();
    app.click("menu-sync");
    app.sees(&["Your profile is private"]);
    app.sees(&BOTH_GAMES);

    type Break = fn(&FakeSteam, &str);
    // The last one is what it asks for before it stops again. Without an answer, it asks twice for
    // each game, and it stops after three games.
    let errors: [(&str, Break, &[u32]); 4] = [
        (
            "The connection to Steam was lost.",
            |steam, call| steam.fail(call, Failure::Offline),
            &[2],
        ),
        (
            "Steam is not responding properly.",
            |steam, call| steam.answer(call, 500, None, ""),
            &[5, 5, 6, 6, 7, 7],
        ),
        (
            "Steam is not responding properly.",
            |steam, call| steam.fail(call, Failure::NoAnswer),
            &[5, 5, 6, 6, 7, 7],
        ),
        (
            "Steam asked to wait. Continue in a few minutes.",
            |steam, call| steam.answer(call, 200, Some(84), ""),
            &[],
        ),
    ];
    for (detail, break_steam, asked) in errors {
        for id in broken.clone() {
            break_steam(&app.steam, &call(id));
        }
        app.steam.plays();
        app.click("menu-sync");
        app.sees(&[left, detail]);
        app.sees(&BOTH_GAMES);
        assert_eq!(
            app.buttons(),
            [
                CLOSE_MENU, "Search", "Shelf", "Pinned", "Continue", "Sync", "Settings"
            ]
        );

        app.steam.calls();
        app.click("notice-button");
        app.sees(&[left, detail]);
        let calls = app.steam.calls();
        if asked.is_empty() {
            assert!(calls.iter().all(|asked| *asked == call(2)), "{calls:?}");
        } else {
            let asked: Vec<_> = asked.iter().map(|id| call(*id)).collect();
            assert_eq!(calls, asked, "it continues where it was");
        }
    }

    app.steam.calls();
    for id in broken.clone() {
        app.steam.answer(&call(id), 200, Some(42), "");
    }
    app.click("notice-button");
    let all: Vec<_> = broken.map(call).collect();
    assert_eq!(app.steam.calls(), all, "it continues where it was");
    app.does_not_see(&[left]);
}

/// An earlier import has the first game left, and Steam fails before it gives the new list, which
/// also has the second one.
#[gpui::test]
fn an_error_before_the_new_list_does_not_offer_the_old_one(cx: &mut TestAppContext) {
    let offline = "No internet";
    let down = "Steam is not responding";
    type Break = fn(&FakeSteam, &str);
    let errors: [(&str, Break); 4] = [
        (offline, |steam, call| steam.fail(call, Failure::Offline)),
        (down, |steam, call| steam.answer(call, 500, None, "")),
        (down, |steam, call| steam.fail(call, Failure::NoAnswer)),
        (down, |steam, call| steam.answer(call, 429, None, "")),
    ];
    // The second one says which ones are programs.
    for call in ["GetOwnedGames", "GetItems"] {
        for (title, break_steam) in errors {
            let mut app = App::open(cx, Some(KEY), |library| {
                library
                    .start_sync(Store::Steam, ACCOUNT, &listed(1))
                    .unwrap();
            });
            app.sees(&["1 of 1 game to go", "Continue"]);

            let works = app.steam.answers.lock().unwrap()[call].clone();
            break_steam(&app.steam, call);
            let retry = if title == offline {
                // It has no button of its own: it is the one of the menu.
                "menu-sync"
            } else {
                "notice-button"
            };
            for button in ["menu-sync", retry] {
                app.click(button);
                app.sees(&[title, "What you saved is still here."]);
                app.does_not_see(&["Continue"]);
                let shown = app.shown();
                assert!(
                    !shown.iter().any(|text| text.contains("to go")),
                    "{call}: {shown:#?}"
                );
                assert_eq!(
                    app.steam.calls()[0],
                    "GetOwnedGames",
                    "it asks for the list"
                );
            }

            let mut answers = app.steam.answers.lock().unwrap();
            answers.insert(call.to_owned(), works);
            drop(answers);
            app.click(retry);
            assert_eq!(
                app.steam.calls()[0],
                "GetOwnedGames",
                "it asks for the list"
            );
            app.sees(&BOTH_GAMES);
            assert_eq!(
                app.buttons(),
                [CLOSE_MENU, "Search", "Shelf", "Pinned", "Sync", "Settings"]
            );
        }
    }
}

/// The person can look at the shelf, go somewhere else and come back while the games arrive.
#[gpui::test]
fn the_shelf_stays_where_the_person_left_it(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        for id in 0..300 {
            let name = format!("Game {id:03}");
            library.save_game(Store::Steam, &name, &name).unwrap();
        }
    });
    let first_row = |app: &App| {
        app.home
            .read_with(&app.cx, |home, cx| home.shelf.read(cx).first_row())
    };
    let start = first_row(&app);
    app.cx.simulate_keystrokes("pagedown pagedown down");
    app.cx.run_until_parked_with_frame();
    let (seen, hidden) = first_row(&app);
    assert_ne!((&seen, hidden), (&start.0, start.1));

    app.click("menu-settings");
    // The two games of the fake Steam go before all of them.
    app.click("menu-sync");
    app.sees(&["Stores", "Last sync: now"]);
    app.click("menu-shelf");
    let (now, still_hidden) = first_row(&app);
    assert!(now.contains(&seen[0]), "{seen:?} {now:?}");
    assert_eq!(still_hidden, hidden);

    app.cx.simulate_keystrokes("home");
    app.cx.run_until_parked_with_frame();
    assert_eq!(first_row(&app), start);
    app.sees(&BOTH_GAMES);
}
