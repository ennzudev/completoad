//! Checking the whole library from Settings, and how long ago everything was.

use completoad_core::library;
use gpui::{Bounds, Pixels, px};

use super::{
    alone::{LIST, OFFLINE, achievements_of, up_to_date},
    closed_menu::SWITCH,
    *,
};

const DAY: i64 = 24 * 60 * 60;

/// The same app in each language, and what it has to say there.
const LANGUAGES: [&str; 2] = ["en", "es"];

/// The sync that the library has did not reach these games.
fn halfway(library: &mut Library) {
    up_to_date(library);
    library
        .start_sync(Store::Steam, ACCOUNT, &listed(2))
        .unwrap();
}

impl App {
    fn in_settings(
        language: &str,
        cx: &mut TestAppContext,
        prepare: impl FnOnce(&mut Library),
    ) -> Self {
        let mut app = Self::open_in(language, cx, Some(KEY), prepare);
        app.click("menu-settings");
        app
    }

    /// Whether the button that checks the library works. Its name is the one for a screen reader.
    fn can_check(&mut self, name: &str) -> bool {
        let works = self.work(name);
        assert_eq!(works.len(), 1, "{name}");
        works[0]
    }

    /// What a screen reader says about the button of the menu: its name, and then the rest.
    fn beside_sync(&mut self) -> (String, Option<String>) {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let names = ["Sync", "Syncing", "Connect a store"];
            let mut buttons = nodes.filter(|node| {
                node.role() == Role::Button && node.label().is_some_and(|it| names.contains(&it))
            });
            let button = buttons.next().expect("the menu has it");
            let name = button.label().unwrap().to_owned();
            (name, button.description().map(str::to_owned))
        })
    }

    /// How far the bar of the check is, from 0 to 100.
    fn check_bar(&mut self) -> Option<f64> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let mut bars = nodes.filter(|node| node.role() == Role::ProgressIndicator);
            let bar = bars.next()?.numeric_value();
            assert!(bars.next().is_none(), "there is only one");
            bar
        })
    }

    pub(super) fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.cx.run_until_parked_with_frame();
        self.cx.debug_bounds(selector).expect("it is drawn")
    }
}

fn beside(name: &str, rest: &str) -> (String, Option<String>) {
    (name.to_owned(), Some(rest.to_owned()))
}

#[gpui::test]
fn it_says_when_the_last_check_was(cx: &mut TestAppContext) {
    let titles = [
        [
            "Check the whole library",
            "Looks for changes in all your games, even the ones you have not opened.",
            "Check",
        ],
        [
            "Revisar toda la biblioteca",
            "Busca cambios en todos tus juegos, también en los que no has abierto.",
            "Revisar",
        ],
    ];
    // It was on November 14, 2023, at 22:13 in UTC.
    let times = [
        (0, ["Last check: now", "Última revisión: ahora"]),
        (
            1,
            [
                "Last check: today, 10:13 PM",
                "Última revisión: hoy, 10:13 p.m.",
            ],
        ),
        (
            2 * 60,
            [
                "Last check: yesterday, 10:13 PM",
                "Última revisión: ayer, 10:13 p.m.",
            ],
        ),
        (
            26 * 60,
            [
                "Last check: Nov 14, 10:13 PM",
                "Última revisión: 14 nov, 10:13 p.m.",
            ],
        ),
    ];
    for (index, language) in LANGUAGES.into_iter().enumerate() {
        let mut app = App::in_settings(language, cx, up_to_date);
        let [title, detail, _] = titles[index];
        app.sees(&[title, detail]);
        assert!(app.can_check(title));
        assert_eq!(app.check_bar(), None);
        let mut before = 0;
        for (minutes, text) in times {
            // Nobody touches anything.
            app.computer_sleeps((minutes - before - 1).max(0) * 60);
            app.minutes_pass(i64::from(minutes > 0));
            app.sees(&[text[index]]);
            before = minutes;
        }
    }

    // It never ended. The button is there, and nothing says when.
    let mut app = App::in_settings("en", cx, |_| {});
    assert!(app.can_check("Check the whole library"));
    let shown = app.shown();
    assert!(!shown.iter().any(|text| text.contains("Last check")));
}

#[gpui::test]
fn a_check_says_how_far_it_is(cx: &mut TestAppContext) {
    let names = ["Checking the whole library", "Revisando toda la biblioteca"];
    let texts = [
        ["Checking 0 of 2 games", "Checking 1 of 2 games"],
        ["Revisando 0 de 2 juegos", "Revisando 1 de 2 juegos"],
    ];
    let ends = ["Last check: now", "Última revisión: ahora"];
    for (index, language) in LANGUAGES.into_iter().enumerate() {
        // A day has not passed, and the app does not sync on its own.
        let mut app = App::in_settings(language, cx, up_to_date);
        app.minutes_pass(5);
        app.meanwhile(LIST, move |app| {
            assert!(!app.can_check(names[index]));
            assert_eq!(app.check_bar(), Some(0.), "there is no list yet");
            let shown = app.shown();
            let number = |text: &String| text.contains("0 of") || text.contains("0 de");
            assert!(!shown.iter().any(number), "{shown:?}");
            app.meanwhile("GetGameAchievements 2", move |app| {
                app.sees(&[texts[index][1]]);
                app.does_not_see(&[texts[index][0], ends[index]]);
                assert_eq!(app.check_bar(), Some(50.));
                assert!(!app.can_check(names[index]));
            });
        });
        app.click("check");
        app.it_happened();
        let calls = app.steam.calls();
        assert_eq!(achievements_of(&calls), ["1", "2"], "it asks about all");
        app.sees(&[ends[index]]);
        assert_eq!(app.check_bar(), None);
        app.open_again();
        app.click("menu-settings");
        app.sees(&[ends[index]]);
    }
}

/// The one that ended is the one of what changed, so the date of the check stays.
#[gpui::test]
fn a_sync_is_not_a_check(cx: &mut TestAppContext) {
    let name = "Check the whole library";
    let waits = ["You can check when the sync ends."];
    let in_spanish = ["Podrás revisar cuando termine la sincronización."];
    for (language, name, waits, last) in [
        ("en", name, waits, "Last check: today, 10:13 PM"),
        (
            "es",
            "Revisar toda la biblioteca",
            in_spanish,
            "Última revisión: hoy, 10:13 p.m.",
        ),
    ] {
        let mut app = App::in_settings(language, cx, up_to_date);
        app.minutes_pass(5);
        app.steam.plays();
        app.meanwhile("GetGameAchievements 1", move |app| {
            app.sees(&waits);
            app.does_not_see(&[last]);
            assert!(!app.can_check(name));
            assert_eq!(app.check_bar(), None);
        });
        app.click("sync");
        app.it_happened();
        app.sees(&[last]);
        assert!(app.can_check(name));
    }
}

#[gpui::test]
fn a_check_that_stopped_halfway_continues(cx: &mut TestAppContext) {
    for (language, name, text, other) in [
        (
            "en",
            "Continue the check",
            "It stopped halfway. 2 of 2 games to go.",
            "It stopped halfway. 1 of 2 games to go.",
        ),
        (
            "es",
            "Continuar la revisión",
            "Se quedó a medias. Faltan 2 de 2 juegos.",
            "Se quedó a medias. Falta 1 de 2 juegos.",
        ),
    ] {
        let mut app = App::in_settings(language, cx, halfway);
        app.sees(&[text]);
        assert!(app.can_check(name));
        app.steam.fail("GetGameAchievements 2", Failure::Offline);
        app.click("check");
        app.sees(&[other]);
        assert_eq!(app.check_bar(), None);
        assert!(!app.steam.calls().contains(&LIST.to_owned()));

        app.steam.works("GetGameAchievements 2");
        app.click("check");
        let calls = app.steam.calls();
        assert_eq!(achievements_of(&calls), ["2"]);
        assert!(!calls.contains(&LIST.to_owned()), "it does not start over");
        app.does_not_see(&[text, other]);
        app.sees(&[["Last check: now", "Última revisión: ahora"][usize::from(language == "es")]]);
    }

    // One of what changed that stopped is not a check that stopped.
    let mut app = App::in_settings("en", cx, up_to_date);
    app.steam.plays();
    app.steam.fail("GetGameAchievements 2", Failure::Offline);
    app.click("sync");
    app.sees(&["1 of 2 games to go", "Last check: now"]);
    assert!(app.can_check("Check the whole library"));
}

#[gpui::test]
fn without_a_store_there_is_nothing_to_check(cx: &mut TestAppContext) {
    for (language, name, text) in [
        ("en", "Check the whole library", "Turn on a store to check."),
        (
            "es",
            "Revisar toda la biblioteca",
            "Enciende una tienda para poder revisar.",
        ),
    ] {
        let mut app = App::open_in(language, cx, None, |_| {});
        app.click("menu-settings");
        app.sees(&[text]);
        assert!(!app.can_check(name));

        let mut app = App::in_settings(language, cx, halfway);
        app.does_not_see(&[text]);
        app.click("use-steam");
        app.sees(&[text]);
        assert!(!app.can_check(name));
        cx.update(|cx| cx.delete_credentials(CREDENTIAL)).detach();
        cx.run_until_parked();
    }
}

/// The system may let the app read the key now, and then it does what the person asked for.
#[gpui::test]
fn a_check_can_wait_for_the_key(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some("not a key"), up_to_date);
    app.cx
        .update(|_, cx| cx.write_credentials(CREDENTIAL, ACCOUNT, KEY.as_bytes()))
        .detach();
    app.click("menu-settings");
    app.click("check");
    assert_eq!(achievements_of(&app.steam.calls()), ["1", "2"]);
}

/// Something fails before there is a new list, and the notice has a button to try again.
#[gpui::test]
fn trying_again_asks_about_the_same_games(cx: &mut TestAppContext) {
    let try_again = |app: &mut App| {
        app.steam.list();
        app.steam.calls();
        app.click("notice-button");
        assert_eq!(app.buttons()[1..5], ["Search", "Shelf", "Pinned", "Sync"]);
        achievements_of(&app.steam.calls()).len()
    };
    for (button, games) in [("check", 2), ("menu-sync", 0)] {
        for status in [500, 429] {
            let mut app = App::in_settings("en", cx, up_to_date);
            app.steam.answer(LIST, status, None, "");
            app.click(button);
            app.sees(&["Steam is not responding"]);
            assert_eq!(try_again(&mut app), games, "{button} {status}");
        }

        // With its list, nothing is left to ask about.
        for (has_list, games) in [(false, games), (true, 0)] {
            let mut app = App::in_settings("en", cx, up_to_date);
            app.home.update(&mut app.cx, |home, _| {
                home.syncing = Some(Syncing {
                    is_check: button == "check",
                    ..Syncing::default()
                });
            });
            app.stop_with(library::Error::AchievementsMissing.into(), has_list);
            app.sees(&["Could not save"]);
            assert_eq!(try_again(&mut app), games, "{button} {has_list}");
        }
    }
}

#[gpui::test]
fn a_check_that_failed_is_not_forgotten_while_the_others_fail(cx: &mut TestAppContext) {
    let down = "Steam is not responding";
    let fails = |app: &App| app.steam.answer(LIST, 500, None, "");
    let try_again = |app: &mut App| {
        app.sees(&[down]);
        app.steam.list();
        app.steam.calls();
        app.click("notice-button");
        app.does_not_see(&[down]);
        achievements_of(&app.steam.calls()).len()
    };
    let mut app = App::alone(cx);
    app.click("menu-settings");
    fails(&app);
    app.click("check");
    app.minutes_pass(30);
    app.sees(&[down]);
    app.steam.fail(LIST, Failure::Offline);
    app.minutes_pass(30);
    app.sees(&[OFFLINE]);
    assert!(!app.buttons().contains(&"Try again".to_owned()));
    fails(&app);
    app.minutes_pass(5);
    assert_eq!(try_again(&mut app), 2);

    // One that the person asks for later takes its place.
    fails(&app);
    app.click("check");
    app.click("menu-sync");
    assert_eq!(try_again(&mut app), 0);

    // And one that works leaves nothing to try again.
    fails(&app);
    app.click("check");
    app.steam.list();
    app.minutes_pass(30);
    app.does_not_see(&[down]);
    fails(&app);
    app.minutes_pass(30);
    assert_eq!(try_again(&mut app), 0);
}

/// Only the second game is left of the check, and Steam works again.
#[track_caller]
fn trying_again_ends_the_check(app: &mut App, case: &str) {
    app.steam.list();
    app.steam.calls();
    assert!(!app.shown().contains(&"Last check: now".to_owned()));
    app.click("notice-button");
    assert_eq!(achievements_of(&app.steam.calls()), ["2"], "{case}");
    app.sees(&["Last check: now"]);
}

/// The sync that had to continue it fails before there is a new list.
#[gpui::test]
fn trying_again_continues_a_check_that_is_halfway(cx: &mut TestAppContext) {
    type Fail = fn(&mut App);
    let down = "Steam is not responding";
    let ways: [(&str, &str, Fail); 4] = [
        ("nobody asked for it", down, |app| {
            app.steam.answer(LIST, 500, None, "");
            app.minutes_pass(30);
        }),
        ("500", down, |app| {
            app.steam.answer(LIST, 500, None, "");
            app.click("menu-sync");
        }),
        ("429", down, |app| {
            app.steam.answer(LIST, 429, None, "");
            app.click("menu-sync");
        }),
        ("not saved", "Could not save", |app| {
            app.home.update(&mut app.cx, |home, _| {
                home.syncing = Some(Syncing {
                    is_check: home.last_sync.next_is_a_check(CLOCK.get()),
                    ..Syncing::default()
                });
            });
            app.stop_with(library::Error::AchievementsMissing.into(), false);
        }),
    ];
    for (case, title, fail) in ways {
        let mut app = App::alone(cx);
        app.click("menu-settings");
        app.minutes_pass(5);
        app.steam.fail("GetGameAchievements 2", Failure::Offline);
        app.click("check");
        app.sees(&["It stopped halfway. 1 of 2 games to go."]);
        app.steam.works("GetGameAchievements 2");

        fail(&mut app);
        app.sees(&[title, "Try again"]);
        trying_again_ends_the_check(&mut app, case);
    }
}

/// Whoever continues it, it is still the one that asks about every game.
#[gpui::test]
fn a_check_that_another_sync_continues_says_how_far_it_is(cx: &mut TestAppContext) {
    for is_on_its_own in [false, true] {
        let mut app = App::alone(cx);
        app.click("menu-settings");
        app.minutes_pass(5);
        app.steam.fail("GetGameAchievements 2", Failure::Offline);
        app.click("check");
        app.sees(&["It stopped halfway. 1 of 2 games to go."]);
        app.steam.works("GetGameAchievements 2");

        app.steam.list();
        app.meanwhile("GetGameAchievements 2", move |app| {
            app.sees(&["Checking 1 of 2 games"]);
            let beside = Some("1 of 2".to_owned());
            assert_eq!(app.beside_sync(), ("Syncing".to_owned(), beside));
            app.press(SWITCH);
            app.point_at("menu-sync");
            // One that nobody asked for leaves what there was to tell.
            let name = if is_on_its_own {
                "1 of 2 games to go"
            } else {
                "Syncing, 1 of 2"
            };
            assert!(app.is_named(name), "{name}");
            app.press(SWITCH);
        });
        if is_on_its_own {
            // There was no connection, so it does not wait for long.
            app.minutes_pass(5);
        } else {
            app.click("menu-sync");
        }
        app.it_happened();
        app.sees(&["Last check: now"]);
    }
}

/// The check that the person asked for fails, and the one that the app does a day later is cut when
/// it already has its list.
#[gpui::test]
fn trying_again_continues_a_check_that_was_cut(cx: &mut TestAppContext) {
    let down = "Steam is not responding";
    let cut_by = |cx: &mut TestAppContext, button: &'static str| {
        let mut app = App::alone(cx);
        app.click("menu-settings");
        app.steam.answer(LIST, 500, None, "");
        app.click("check");
        app.sees(&[down, "Try again"]);
        app.steam.list();
        app.click("change-key");
        app.cx.simulate_input(OTHER_KEY);
        app.computer_sleeps(DAY);
        app.meanwhile("GetGameAchievements 2", move |app| app.click(button));
        app.steam
            .answer("GetPlayerSummaries", 403, None, "<html></html>");
        app.minutes_pass(1);
        app.it_happened();
        app
    };

    let mut app = cut_by(cx, "save-key");
    app.sees(&[
        "Steam rejected your key. Check it or create another one.",
        "It stopped halfway. 1 of 2 games to go.",
        down,
    ]);
    trying_again_ends_the_check(&mut app, "a new key");

    let mut app = cut_by(cx, "use-steam");
    app.steam.answer(LIST, 500, None, "");
    app.click("use-steam");
    app.sees(&["It stopped halfway. 1 of 2 games to go.", down]);
    trying_again_ends_the_check(&mut app, "Steam was off");
}

/// They are the ones of the design.
#[gpui::test]
fn the_bar_and_the_switch_have_their_size(cx: &mut TestAppContext) {
    let mut app = App::in_settings("en", cx, up_to_date);
    let switch = app.bounds("auto-sync").size;
    assert_eq!((switch.width, switch.height), (px(42.), px(24.)));
    app.meanwhile("GetGameAchievements 2", |app| {
        let bar = app.bounds("check-progress").size;
        assert_eq!((bar.width, bar.height), (px(340.), px(6.)));
    });
    app.click("check");
    app.it_happened();
}

#[gpui::test]
fn the_menu_says_how_long_ago_the_last_sync_was(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), up_to_date);
    let mut before = 0;
    for (minutes, text) in [
        (0, "now"),
        (1, "1 min ago"),
        (59, "59 min ago"),
        (60, "1 h ago"),
        (47 * 60, "47 h ago"),
        (48 * 60, "2 days ago"),
    ] {
        app.computer_sleeps((minutes - before - 1).max(0) * 60);
        app.minutes_pass(i64::from(minutes > 0));
        assert_eq!(app.beside_sync(), beside("Sync", text));
        before = minutes;
    }
    app.click("menu-settings");
    app.sees(&["Last sync: 2 days ago"]);
    app.computer_sleeps(-3 * DAY);
    app.minutes_pass(1);
    assert_eq!(app.beside_sync(), beside("Sync", "now"));
    app.sees(&["Last sync: now"]);

    // Nobody knows when it was, and without a store nobody has to.
    let mut app = App::open(cx, Some(KEY), |library| {
        library.save_game(Store::Steam, "1", "Lily Pads").unwrap();
    });
    assert_eq!(app.beside_sync(), ("Sync".to_owned(), None));
    let mut app = App::open(cx, Some(KEY), |library| {
        up_to_date(library);
        library.save_uses(Store::Steam, false).unwrap();
    });
    assert_eq!(app.beside_sync(), ("Connect a store".to_owned(), None));
}

/// It is only drawn again when what it says changes.
#[gpui::test]
fn a_minute_that_changes_nothing_draws_nothing(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), up_to_date);
    app.computer_sleeps(3 * DAY);
    app.minutes_pass(1);
    let drawn = Rc::new(Cell::new(0));
    app.cx.update(|_, cx| {
        let drawn = drawn.clone();
        let count = move |_, _: &mut gpui::App| drawn.set(drawn.get() + 1);
        cx.observe(&app.home, count).detach();
    });
    app.minutes_pass(30);
    assert_eq!(drawn.get(), 0);
    app.computer_sleeps(DAY);
    app.minutes_pass(1);
    assert_eq!(drawn.get(), 1);
}

#[gpui::test]
fn the_menu_says_how_far_a_check_is(cx: &mut TestAppContext) {
    const TITLE: &str = "Bringing in your games";
    // The first one has a notice, and it still has it if it has to continue.
    let mut app = App::open(cx, Some(KEY), |_| {});
    let first = |app: &mut App| {
        app.sees(&[TITLE, "1 of 2. You can close the app and continue later."]);
        assert_eq!(app.beside_sync(), ("Syncing".to_owned(), None));
    };
    app.meanwhile("GetGameAchievements 2", move |app| {
        first(app);
        app.steam.fail("GetPlayerAchievements 2", Failure::Offline);
    });
    app.click("menu-sync");
    app.it_happened();
    app.does_not_see(&[TITLE]);
    app.steam.works("GetPlayerAchievements 2");
    app.meanwhile("GetGameAchievements 2", first);
    app.click("menu-sync");
    app.it_happened();

    // The others do not. Only one that asks about every game says how far it is.
    app.steam.plays();
    app.meanwhile("GetGameAchievements 2", |app| {
        app.does_not_see(&[TITLE]);
        assert_eq!(app.beside_sync(), ("Syncing".to_owned(), None));
    });
    app.click("menu-sync");
    app.it_happened();
    app.computer_sleeps(DAY);
    app.meanwhile("GetGameAchievements 2", |app| {
        app.does_not_see(&[TITLE]);
        assert_eq!(app.beside_sync(), beside("Syncing", "1 of 2"));
    });
    app.click("menu-sync");
    app.it_happened();
    assert_eq!(app.beside_sync(), beside("Sync", "now"));
}

#[gpui::test]
fn the_screen_to_connect_says_that_it_updates_itself(cx: &mut TestAppContext) {
    for (language, text) in [
        (
            "en",
            "Completoad updates itself while it is open. You can turn this off in Settings.",
        ),
        (
            "es",
            "Completoad se actualiza sola mientras está abierta. Puedes apagarlo en Ajustes.",
        ),
    ] {
        let mut app = App::open_in(language, cx, None, |_| {});
        app.click("connect-steam");
        app.sees(&[text]);
    }
}
