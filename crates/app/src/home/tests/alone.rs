//! What the app does without anyone asking, and that it does not touch what the person is doing.

use completoad_core::{
    library::{self, Achievement},
    steam,
};

use super::*;

const LIST: &str = "GetOwnedGames";
const LEFT: &str = "1 of 2 games to go";
const REOPENED: &str = "They were left from last time.";
const OFFLINE: &str = "No internet";
const INCOMPLETE: &str = "1 incomplete game";
const OPEN_SEARCH: &str = if cfg!(target_os = "macos") {
    "cmd-k"
} else {
    "ctrl-k"
};

fn on_its_own(library: &mut Library) {
    library.save_syncs_on_its_own(true).unwrap();
}

/// The two games of the fake Steam, as they are there. Nobody knows which achievements of the
/// second one are secret, and each one has a cover that has not arrived.
fn up_to_date(library: &mut Library) {
    let mut games = listed(2);
    for (game, (name, minutes)) in games.iter_mut().zip([("Lily Pads", 60), ("Pond Racer", 5)]) {
        game.name = name.to_owned();
        game.cover = Some(format!("{}/cover.png", game.store_id));
        game.playtime_minutes = Some(minutes);
    }
    let achievement = |id: &str, progress| Achievement {
        store_id: id.to_owned(),
        name: id.to_uppercase(),
        description: None,
        icon: None,
        secret: None,
        rarity: None,
        progress,
    };
    let unlocked = library::Progress::Unlocked { at: Some(NOW) };
    let pending = library::Progress::Pending;
    library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
    for (game, second) in games.iter().zip([unlocked, pending]) {
        let all = [achievement("a", unlocked), achievement("b", second)];
        library.finish_game(Store::Steam, game, &all, NOW).unwrap();
    }
}

impl App {
    /// With both games, and a sync on its own that has just ended.
    fn alone(cx: &mut TestAppContext) -> Self {
        let app = Self::open(cx, Some(KEY), |library| {
            up_to_date(library);
            on_its_own(library);
        });
        assert_eq!(app.steam.calls(), [LIST, "GetItems"]);
        app
    }

    /// How many syncs there have been since the last time that a test asked.
    fn syncs(&self) -> usize {
        let calls = self.steam.calls();
        calls.iter().filter(|call| *call == LIST).count()
    }

    /// Moves the focus with the keyboard until it is where it has to be.
    fn focus_on(&mut self, label: &str) {
        for _ in 0..40 {
            if self.focused().as_deref() == Some(label) {
                return;
            }
            self.press("tab");
        }
        panic!("the keyboard does not reach {label:?}");
    }

    fn is_free(&self) -> bool {
        let is_free = |home: &Home, _: &gpui::App| home.library.is_some() && home.syncing.is_none();
        self.home.read_with(&self.cx, is_free)
    }
}

fn achievements_of(calls: &[String]) -> Vec<&str> {
    let of = |call: &'_ String| call.starts_with("GetGameAchievements");
    let calls = calls.iter().filter(|call| of(call));
    calls.map(|call| call.rsplit(' ').next().unwrap()).collect()
}

#[gpui::test]
fn it_syncs_when_it_opens_and_every_half_an_hour(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), on_its_own);
    app.sees(&BOTH_GAMES);
    assert_eq!(app.syncs(), 1);

    app.minutes_pass(29);
    assert_eq!(app.syncs(), 0);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);

    // One that the person asks for counts as any other.
    app.minutes_pass(20);
    app.click("menu-sync");
    assert_eq!(app.syncs(), 1);
    app.minutes_pass(29);
    assert_eq!(app.syncs(), 0);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);

    // The computer was asleep.
    app.computer_sleeps(3 * 60 * 60);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);
    // Someone corrects the clock, which was ahead.
    app.computer_sleeps(-5 * 60 * 60);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);
}

#[gpui::test]
fn it_does_not_sync_on_its_own_if_the_person_does_not_want_it(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    app.click("menu-settings");
    app.click("auto-sync");
    app.minutes_pass(31);
    assert_eq!(app.syncs(), 0);
    app.open_again();
    app.minutes_pass(31);
    assert_eq!(app.syncs(), 0);
    app.click("menu-sync");
    assert_eq!(app.syncs(), 1);

    // It is not time yet.
    app.click("menu-settings");
    app.click("auto-sync");
    assert_eq!(app.syncs(), 0);
    app.click("auto-sync");
    app.minutes_pass(40);
    assert_eq!(app.syncs(), 0);
    app.click("auto-sync");
    assert_eq!(app.syncs(), 1, "it is time");
    assert_eq!(app.focused().as_deref(), Some("Sync automatically"));
    app.minutes_pass(30);
    assert_eq!(app.syncs(), 1);
}

/// What the library says counts when this window has not synced.
#[gpui::test]
fn turning_it_on_looks_at_when_the_last_sync_was(cx: &mut TestAppContext) {
    for (minutes, syncs) in [(10, 0), (40, 1)] {
        let mut app = App::open(cx, Some(KEY), up_to_date);
        app.computer_sleeps(minutes * 60);
        app.click("menu-settings");
        app.click("auto-sync");
        assert_eq!(app.syncs(), syncs, "{minutes}");
    }
}

#[gpui::test]
fn once_a_day_it_asks_about_every_game(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    app.computer_sleeps(23 * 60 * 60);
    app.minutes_pass(1);
    assert!(achievements_of(&app.steam.calls()).is_empty());
    app.computer_sleeps(60 * 60);
    app.minutes_pass(1);
    assert_eq!(achievements_of(&app.steam.calls()), ["1", "2"]);

    // The same when the person asks for it, even if the app does not do it on its own.
    let mut app = App::open(cx, Some(KEY), up_to_date);
    app.click("menu-sync");
    assert!(achievements_of(&app.steam.calls()).is_empty());
    app.computer_sleeps(24 * 60 * 60);
    app.click("menu-sync");
    assert_eq!(achievements_of(&app.steam.calls()), ["1", "2"]);
}

#[gpui::test]
fn without_internet_it_tries_again_soon(cx: &mut TestAppContext) {
    let detail = "What you saved is still here. It updates when the connection is back.";
    let mut app = App::alone(cx);
    app.steam.fail(LIST, Failure::Offline);
    app.minutes_pass(30);
    app.sees(&[OFFLINE, detail]);
    assert_eq!(app.syncs(), 1);
    app.minutes_pass(4);
    assert_eq!(app.syncs(), 0);

    // The notice stays while it tries, so it does not blink.
    app.meanwhile(LIST, move |app| app.sees(&[OFFLINE, detail, "Syncing"]));
    app.minutes_pass(1);
    app.it_happened();
    app.sees(&[OFFLINE, detail]);
    assert_eq!(app.syncs(), 1);

    app.steam.list();
    app.minutes_pass(5);
    assert_eq!(app.syncs(), 1);
    app.does_not_see(&[OFFLINE]);
    app.minutes_pass(29);
    assert_eq!(app.syncs(), 0, "there is a connection again");

    // If it does not sync on its own, it does not say so.
    let mut app = App::open(cx, Some(KEY), up_to_date);
    app.steam.fail(LIST, Failure::Offline);
    app.click("menu-sync");
    app.sees(&[OFFLINE, "What you saved is still here."]);
    app.syncs();
    app.minutes_pass(31);
    assert_eq!(app.syncs(), 0);
}

/// Before the first list, there is nothing to show but what stopped the one before.
#[gpui::test]
fn without_internet_the_first_sync_does_not_blink_either(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |_| {});
    app.steam.fail(LIST, Failure::Offline);
    app.click("menu-settings");
    app.click("auto-sync");
    app.sees(&[OFFLINE]);
    app.meanwhile(LIST, |app| app.sees(&[OFFLINE]));
    app.minutes_pass(5);
    app.it_happened();

    app.steam.list();
    app.meanwhile("GetPlayerAchievements 2", |app| {
        app.does_not_see(&[OFFLINE]);
        app.sees(&["1 of 2. You can close the app and continue later."]);
    });
    app.minutes_pass(5);
    app.it_happened();
    app.does_not_see(&[OFFLINE, "Bringing in your games"]);
}

#[gpui::test]
fn it_waits_for_the_library_and_for_the_key(cx: &mut TestAppContext) {
    // There is no key.
    let mut app = App::open(cx, None, on_its_own);
    app.minutes_pass(31);
    assert_eq!(app.steam.calls(), Vec::<String>::new());

    // Some work has the library.
    let mut app = App::alone(cx);
    let library = (app.home).update(&mut app.cx, |home, _| home.library.take());
    app.minutes_pass(31);
    assert_eq!(app.syncs(), 0);
    (app.home).update(&mut app.cx, |home, _| home.library = library);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);

    // The system has not said whether there is a key.
    let key = app.home.update(&mut app.cx, |home, _| {
        std::mem::replace(&mut home.key, SavedKey::Reading)
    });
    app.minutes_pass(31);
    assert_eq!(app.syncs(), 0);
    app.home.update(&mut app.cx, |home, _| home.key = key);
    app.minutes_pass(1);
    assert_eq!(app.syncs(), 1);

    // It could not be read, and asking again could open a window of the system.
    let unreadable = "Your key could not be read";
    let mut app = App::open(cx, Some("not a key"), |library| {
        up_to_date(library);
        on_its_own(library);
    });
    app.cx
        .update(|_, cx| cx.write_credentials(CREDENTIAL, ACCOUNT, KEY.as_bytes()))
        .detach();
    app.minutes_pass(31);
    app.sees(&[unreadable]);
    assert_eq!(app.syncs(), 0);
    app.click("menu-sync");
    app.does_not_see(&[unreadable]);
    assert_eq!(app.syncs(), 1);
}

#[gpui::test]
fn what_was_left_arrives_when_it_opens_without_a_word(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        up_to_date(library);
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
    });
    app.sees(&["2 of 2 games to go", REOPENED]);

    let titles = Rc::new(RefCell::new(Vec::new()));
    app.cx.update(|_, cx| {
        let titles = titles.clone();
        cx.observe(&app.home, move |home, cx| {
            let notice = home.read(cx).notice();
            titles
                .borrow_mut()
                .extend(notice.map(|notice| notice.title));
        })
        .detach();
    });
    // It opens, now with the switch on.
    app.home.update_in(&mut app.cx, |home, window, cx| {
        let mut library = home.library.take().unwrap();
        on_its_own(&mut library);
        drop(library);
        home.key = SavedKey::Reading;
        let opened = data::open_library(Some(app.folder.path()));
        home.opened(opened, window, cx);
    });
    app.sees(&BOTH_GAMES);
    assert_eq!(*titles.borrow(), []);
    assert_eq!(achievements_of(&app.steam.calls()), ["1", "2"]);
}

/// Where the focus can be, how to get there and what it says while the app syncs.
type Place = (&'static str, fn(&mut App), &'static str);

const PLACES: [Place; 8] = [
    ("Pond Racer, 1 of 2", |_| {}, "Pond Racer, 1 of 2"),
    ("Sync", |_| {}, "Syncing"),
    ("Change key", |app| app.click("menu-settings"), "Change key"),
    (
        "Sync automatically",
        |app| app.click("menu-settings"),
        "Sync automatically",
    ),
    ("Use Steam", |app| app.click("menu-settings"), "Use Steam"),
    // The one of the store, which goes before the one of the menu.
    ("Sync", |app| app.click("menu-settings"), "Sync"),
    // The one of the game, which goes before the one of the menu.
    ("Sync", |app| app.click("cover-steam-2"), "Sync"),
    (
        "New Steam key",
        |app| {
            app.click("menu-settings");
            app.click("change-key");
            app.cx.simulate_input("abc");
        },
        "New Steam key",
    ),
];

#[gpui::test]
fn the_focus_stays_where_it_is(cx: &mut TestAppContext) {
    for (label, go, meanwhile) in PLACES {
        let mut app = App::alone(cx);
        go(&mut app);
        app.focus_on(label);
        app.meanwhile("GetItems", move |app| {
            assert_eq!(app.focused().as_deref(), Some(meanwhile), "{label}");
        });
        app.minutes_pass(30);
        app.it_happened();
        assert_eq!(app.focused().as_deref(), Some(label));
        if label == "New Steam key" {
            assert_eq!(app.new_key(), "abc");
            app.cx.simulate_input("def");
            assert_eq!(app.new_key(), "abcdef", "the cursor did not move");
        }
    }
}

#[gpui::test]
fn the_search_goes_back_to_where_the_person_was(cx: &mut TestAppContext) {
    for (label, go, _) in PLACES {
        let mut app = App::alone(cx);
        go(&mut app);
        app.focus_on(label);
        app.press(OPEN_SEARCH);
        app.cx.simulate_input("po");
        app.meanwhile("GetItems", |app| {
            app.cx.simulate_input("nd");
            app.sees(&["pond"]);
        });
        app.minutes_pass(30);
        app.it_happened();
        app.sees(&["pond"]);
        app.press("escape");
        assert_eq!(app.focused().as_deref(), Some(label));
    }
}

/// It closes in the middle of the sync, when the button does not work.
#[gpui::test]
fn the_search_goes_back_to_a_button_that_does_not_work_now(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    app.focus_on("Sync");
    app.press(OPEN_SEARCH);
    app.meanwhile("GetItems", |app| {
        app.press("escape");
        assert_eq!(app.focused().as_deref(), Some("Syncing"));
        app.press("enter");
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some("Settings"));
    });
    app.minutes_pass(30);
    app.it_happened();
    assert_eq!(app.syncs(), 1);
    assert_eq!(app.focused().as_deref(), Some("Settings"));
}

#[gpui::test]
fn the_focus_is_not_lost_with_a_notice_that_goes_away(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    let works = app.steam.answers.lock().unwrap()["GetPlayerAchievements 2"].clone();
    app.steam.answer("GetPlayerAchievements 2", 200, None, "");
    app.steam.plays();
    app.minutes_pass(30);
    app.sees(&[INCOMPLETE]);
    app.focus_on("Try again");
    app.meanwhile("GetItems", |app| {
        app.sees(&[INCOMPLETE]);
        assert_eq!(app.focused().as_deref(), Some("Try again"));
    });
    let mut answers = app.steam.answers.lock().unwrap();
    answers.insert("GetPlayerAchievements 2".to_owned(), works.clone());
    drop(answers);
    app.minutes_pass(30);
    app.it_happened();
    app.does_not_see(&[INCOMPLETE]);
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Search"));
}

#[gpui::test]
fn nothing_moves_while_it_works(cx: &mut TestAppContext) {
    let not_brought_in = "Achievements not brought in yet";
    let mut app = App::open(cx, Some(KEY), |library| {
        up_to_date(library);
        let mut games = listed(80);
        games[0].playtime_minutes = Some(60);
        games[1].playtime_minutes = Some(5);
        for game in &mut games[2..] {
            game.name = format!("Game {:02}", game.store_id.parse::<u32>().unwrap());
            game.playtime_minutes = Some(1);
        }
        library
            .start_update(Store::Steam, ACCOUNT, &games, NOW)
            .unwrap();
        while let Some(game) = library.next_to_sync(Store::Steam).unwrap() {
            library
                .leave_incomplete(Store::Steam, &game.store_id, NOW)
                .unwrap();
        }
    });
    let names: Vec<_> = (3..=80).map(|id| (id, format!("Game {id:02}"))).collect();
    let mut games = vec![(1, "Lily Pads", 60), (2, "Pond Racer", 5)];
    games.extend(names.iter().map(|(id, name)| (*id, name.as_str(), 1)));
    app.steam.owns(&games);
    let answers = app.steam.answers.lock().unwrap().clone();
    for id in 3..=80 {
        let player = format!("GetPlayerAchievements {id}");
        let answer = answers["GetPlayerAchievements 2"].clone();
        app.steam.answers.lock().unwrap().insert(player, answer);
    }

    let games = |app: &App| {
        let games = |home: &Home, cx: &gpui::App| home.shelf.read(cx).games();
        let mut games = app.home.read_with(&app.cx, games);
        games.sort();
        games
    };
    app.click("menu-settings");
    app.click("auto-sync");
    app.click("menu-shelf");
    app.scroll_to_the_end();
    let (all, top) = (games(&app), app.shelf_top());
    assert_eq!(all.len(), 80);
    app.meanwhile("GetGameAchievements 3", move |app| {
        assert_eq!(games(app), all, "no game comes or goes");
        assert_eq!(app.shelf_top(), top);
        app.click("cover-steam-80");
        app.sees(&["Game 80", not_brought_in]);
        // It is still open when the sync goes on, and when it arrives.
        app.meanwhile("GetGameAchievements 80", move |app| {
            app.sees(&["Game 80", not_brought_in]);
            assert_eq!(games(app), all);
        });
    });
    app.minutes_pass(31);
    app.it_happened();
    app.sees(&["Game 80", "1 of 2"]);
    app.does_not_see(&[not_brought_in]);
}

/// How the person gives the key, and the first call of the one that checks it.
type Give = (fn(&mut App), &'static str);

#[gpui::test]
fn a_new_key_does_not_wait_for_the_sync(cx: &mut TestAppContext) {
    let ways: [Give; 3] = [
        (
            |app| {
                app.click("menu-settings");
                app.click("change-key");
                app.cx.simulate_input(OTHER_KEY);
                app.press("enter");
            },
            "GetPlayerSummaries",
        ),
        (
            |app| {
                app.click("menu-settings");
                app.click("change-key");
                app.cx.simulate_input(OTHER_KEY);
                app.click("save-key");
            },
            "GetPlayerSummaries",
        ),
        (
            |app| {
                app.click("notice-button");
                app.write(OTHER_KEY, "another-frog");
                app.click("connect");
            },
            "ResolveVanityURL",
        ),
    ];
    for (give, check) in ways {
        let mut app = App::alone(cx);
        app.stop_with(steam::Error::ProfileNotFound, false);
        app.steam.plays();
        app.meanwhile("GetGameAchievements 1", move |app| {
            give(app);
            app.sees(&["Checking your key…"]);
            app.does_not_see(&[LEFT, REOPENED]);
            app.steam.calls();
        });
        app.minutes_pass(30);
        app.it_happened();
        let saved = Some((ACCOUNT.to_owned(), OTHER_KEY.to_owned()));
        assert_eq!(app.saved_key(), saved);
        let calls = app.steam.calls();
        assert_eq!(calls[..2], [check, LIST], "{calls:?}");
        assert_eq!(achievements_of(&calls), ["1", "2"], "what was left");
        assert!(app.is_free());
    }
}

#[gpui::test]
fn a_new_key_that_steam_rejects_leaves_the_rest_for_later(cx: &mut TestAppContext) {
    let rejected = "Steam rejected your key. Check it or create another one.";
    let mut app = App::alone(cx);
    app.steam
        .answer("GetPlayerSummaries", 403, None, "<html></html>");
    app.steam.plays();
    app.click("menu-settings");
    app.click("use-steam");
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.meanwhile("GetGameAchievements 2", |app| {
        app.click("save-key");
        app.steam.calls();
    });
    app.click("use-steam");
    app.it_happened();
    app.sees(&[rejected]);
    app.does_not_see(&[LEFT, REOPENED]);
    assert_eq!(app.steam.calls(), ["GetPlayerSummaries"]);
    assert!(app.is_free());

    // It does not wait for half an hour, because the one before did not end.
    app.minutes_pass(1);
    assert_eq!(achievements_of(&app.steam.calls()), ["2"]);
    app.sees(&[rejected]);
    assert_eq!(app.new_key(), OTHER_KEY);
}

/// The person turns Steam off and on again before the call that was on its way ends.
#[gpui::test]
fn turning_steam_on_is_not_forgotten_while_a_key_waits(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    app.steam
        .answer("GetPlayerSummaries", 403, None, "<html></html>");
    app.steam.plays();
    app.click("menu-settings");
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.meanwhile("GetGameAchievements 2", |app| {
        for button in ["save-key", "use-steam", "use-steam"] {
            app.click(button);
        }
        app.steam.calls();
    });
    app.minutes_pass(30);
    app.it_happened();
    let calls = app.steam.calls();
    assert_eq!(calls[..2], ["GetPlayerSummaries", LIST]);
    assert_eq!(achievements_of(&calls), ["2"]);
}

/// What Steam said about the other key is not true for this one.
#[gpui::test]
fn a_new_key_takes_away_the_error_even_if_it_does_not_sync(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), up_to_date);
    let rejected = steam::Error::KeyRejected {
        call: LIST,
        status: 403,
    };
    app.stop_with(rejected, false);
    app.click("menu-settings");
    app.click("use-steam");
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.press("enter");
    assert_eq!(app.steam.calls(), ["GetPlayerSummaries"]);
    app.meanwhile(LIST, |app| {
        app.does_not_see(&["Steam rejected your key"]);
    });
    app.click("use-steam");
    app.it_happened();
    app.does_not_see(&["Steam rejected your key"]);
}

/// One that the person asked for is not cut, so they have to wait.
#[gpui::test]
fn a_new_key_waits_for_a_sync_that_the_person_asked_for(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), up_to_date);
    app.steam.plays();
    app.click("menu-settings");
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.meanwhile("GetGameAchievements 1", |app| {
        app.click("save-key");
        app.home
            .update_in(&mut app.cx, |home, window, cx| home.change_key(window, cx));
        app.does_not_see(&["Checking your key…"]);
    });
    app.click("sync");
    app.it_happened();
    let calls = app.steam.calls();
    assert_eq!(achievements_of(&calls), ["1", "2"]);
    assert!(!calls.contains(&"GetPlayerSummaries".to_owned()));
    assert_eq!(app.new_key(), OTHER_KEY);
}

const CONNECT_A_STORE: &str = "Connect a store";

#[gpui::test]
fn turning_steam_off_ends_the_sync(cx: &mut TestAppContext) {
    type Begin = fn(&mut App);
    let begin: [(&str, Begin); 2] = [
        ("on its own", |app| app.minutes_pass(30)),
        ("asked for", |app| app.click("menu-sync")),
    ];
    for (who, begin) in begin {
        // In the middle of a call, and while it waits for two minutes.
        for call in ["GetGameAchievements 1", "a pause"] {
            let mut app = App::alone(cx);
            let works = app.steam.answers.lock().unwrap()["GetGameAchievements"].clone();
            if call == "a pause" {
                app.steam.answer("GetGameAchievements", 429, None, "");
            }
            app.steam.plays();
            app.click("menu-settings");
            app.meanwhile(call, |app| {
                app.click("use-steam");
                app.sees(&["Off. Its games are not updated.", CONNECT_A_STORE]);
                app.steam.calls();
            });
            begin(&mut app);
            app.it_happened();
            assert_eq!(app.steam.calls(), Vec::<String>::new(), "{who}, {call}");
            app.does_not_see(&[OFFLINE, LEFT, REOPENED, "2 of 2 games to go"]);
            assert!(app.is_free(), "{who}, {call}");

            // What was left arrives when it is on again.
            let mut answers = app.steam.answers.lock().unwrap();
            answers.insert("GetGameAchievements".to_owned(), works);
            drop(answers);
            app.click("use-steam");
            assert_eq!(app.focused().as_deref(), Some("Use Steam"));
            let calls = app.steam.calls();
            assert_eq!(calls[0], LIST);
            assert_eq!(achievements_of(&calls), ["1", "2"], "{who}, {call}");
            app.does_not_see(&[CONNECT_A_STORE]);
        }
    }
}

/// The person changes their mind before the call that was on its way ends.
#[gpui::test]
fn turning_steam_off_and_on_again_starts_over(cx: &mut TestAppContext) {
    let mut app = App::alone(cx);
    app.steam.plays();
    app.click("menu-settings");
    app.meanwhile("GetGameAchievements 1", |app| {
        for _ in 0..4 {
            app.click("use-steam");
        }
        app.steam.calls();
    });
    app.minutes_pass(30);
    app.it_happened();
    let calls = app.steam.calls();
    assert_eq!(calls[0], LIST);
    assert_eq!(app.steam.calls(), Vec::<String>::new());
    assert!(app.is_free());

    app.steam.plays();
    app.meanwhile("GetGameAchievements 1", |app| {
        for _ in 0..3 {
            app.click("use-steam");
        }
        app.steam.calls();
    });
    app.minutes_pass(30);
    app.it_happened();
    assert_eq!(app.steam.calls(), Vec::<String>::new(), "it is off");
    assert!(app.is_free());
}

#[gpui::test]
fn while_steam_is_off_nothing_asks_it_for_anything(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        up_to_date(library);
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
        library.save_uses(Store::Steam, false).unwrap();
        on_its_own(library);
    });
    let nothing = |app: &App, what: &str| {
        assert_eq!(app.steam.calls(), Vec::<String>::new(), "{what}");
        let images = std::mem::take(&mut *app.steam.images.lock().unwrap());
        assert_eq!(images, Vec::<String>::new(), "{what}");
    };
    app.sees(&BOTH_GAMES);
    nothing(&app, "it opens");
    app.does_not_see(&["2 of 2 games to go", "Sync"]);
    app.minutes_pass(31);
    nothing(&app, "the clock");

    app.click("cover-steam-2");
    assert_eq!(app.work("Sync"), [false]);
    app.click("detail-sync");
    for action in [Action::Sync, Action::Continue] {
        app.home.update_in(&mut app.cx, |home, window, cx| {
            assert!(!home.can_run(action));
            home.run(action, window, cx);
        });
        app.cx.run_until_parked_with_frame();
    }
    nothing(&app, "the buttons");
    app.click("menu-sync");
    app.sees(&["Stores", "Off. Its games are not updated."]);
    assert_eq!(app.work("Sync"), Vec::<bool>::new());

    // Only a new key, which the person checks at that moment.
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.press("enter");
    assert_eq!(app.steam.calls(), ["GetPlayerSummaries"]);
    let saved = Some((ACCOUNT.to_owned(), OTHER_KEY.to_owned()));
    assert_eq!(app.saved_key(), saved);
    app.sees(&["Off. Its games are not updated."]);
    nothing(&app, "the new key");

    app.click("use-steam");
    assert_eq!(achievements_of(&app.steam.calls()), ["1", "2"]);
    app.click("menu-shelf");
    let mut images = std::mem::take(&mut *app.steam.images.lock().unwrap());
    images.sort();
    assert_eq!(images, ["1/cover.png", "2/cover.png"]);
}

#[gpui::test]
fn only_one_sync_works_at_a_time(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        up_to_date(library);
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
    });
    app.click("menu-settings");
    app.meanwhile("GetGameAchievements 2", |app| {
        for button in ["menu-sync", "sync"] {
            app.click(button);
        }
        for action in [Action::Sync, Action::Continue] {
            app.home.update_in(&mut app.cx, |home, window, cx| {
                assert!(!home.can_run(action));
                home.run(action, window, cx);
            });
        }
        app.minutes_pass(31);
    });
    app.click("notice-button");
    app.it_happened();
    let calls = app.steam.calls();
    assert_eq!(achievements_of(&calls), ["1", "2"]);
    assert!(!calls.contains(&LIST.to_owned()));
}

#[gpui::test]
fn a_switch_that_is_not_saved_says_so(cx: &mut TestAppContext) {
    let not_saved =
        "Completoad could not save to your library. Check that there is space on the disk.";
    for switch in ["auto-sync", "use-steam"] {
        let mut app = App::open(cx, Some(KEY), up_to_date);
        let nowhere = Some(PathBuf::from("a folder that is not there"));
        let folder = (app.home).update(&mut app.cx, |home, _| {
            std::mem::replace(&mut home.folder, nowhere)
        });
        app.click("menu-settings");
        app.click(switch);
        app.sees(&[not_saved]);
        app.home.update(&mut app.cx, |home, _| home.folder = folder);
        app.click(switch);
        app.does_not_see(&[not_saved]);
    }
}

/// They are saved even if a sync has the library, and even before there is an account.
#[gpui::test]
fn the_switches_stay_as_the_person_left_them(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |_| {});
    app.click("menu-settings");
    let on = |app: &mut App| {
        app.cx.run_until_parked_with_frame();
        app.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let switches = nodes.filter(|node| node.role() == Role::Switch);
            let is_on = |node: &gpui::accesskit::Node| node.toggled().unwrap();
            switches
                .map(|node| is_on(node) == gpui::Toggled::True)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(on(&mut app), [false, true]);
    // Both with the keyboard.
    app.focus_on("Sync automatically");
    app.press("space");
    app.syncs();
    app.focus_on("Use Steam");
    app.press("enter");
    assert_eq!(on(&mut app), [true, false]);
    app.open_again();
    app.click("menu-settings");
    assert_eq!(on(&mut app), [true, false]);
    assert!(app.steam.calls().is_empty());
}
