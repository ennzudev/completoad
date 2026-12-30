//! What each situation shows. Steam is a fake one, and the password store is the one that GPUI has
//! for tests, in memory. Every key, account and game is made up.

use std::{collections::HashMap, sync::Mutex};

use completoad_core::{
    library::ListedGame,
    steam::{Failure, Request, Response},
};
use futures::FutureExt;
use gpui::{ClipboardItem, ClipboardKind, Modifiers, TestAppContext, VisualTestContext};
use tempfile::TempDir;

use super::*;
use crate::data;

const KEY: &str = "0123456789ABCDEF0123456789abcdef";
const OTHER_KEY: &str = "FEDCBA9876543210FEDCBA9876543210";
const ACCOUNT: &str = "70000000000000001";
const OTHER_ACCOUNT: &str = "70000000000000002";
const CREDENTIAL: &str = "a name for the tests";

/// Answers each call with what a test decides, and remembers which ones there were.
#[derive(Default)]
struct FakeSteam {
    answers: Mutex<HashMap<String, Result<Response, Failure>>>,
    calls: Mutex<Vec<String>>,
}

impl Transport for FakeSteam {
    fn send(&self, request: &Request<'_>) -> Result<Response, Failure> {
        let call = request.path.split('/').nth(1).unwrap().to_owned();
        let game = request.parameters.iter().find(|(name, _)| *name == "appid");
        let with_game = game.map(|(_, game)| format!("{call} {game}"));
        let name = with_game.clone().unwrap_or_else(|| call.clone());
        self.calls.lock().unwrap().push(name.clone());

        let answers = self.answers.lock().unwrap();
        let answer = answers.get(&name).or_else(|| answers.get(&call));
        answer
            .unwrap_or_else(|| panic!("nobody expected {name}"))
            .clone()
    }
}

impl FakeSteam {
    /// Has two games: 1 with its two achievements unlocked and 2 with one of them.
    fn with_two_games() -> Self {
        let steam = Self::default();
        let account = format!(r#"{{"response":{{"success":1,"steamid":"{ACCOUNT}"}}}}"#);
        steam.answer("ResolveVanityURL", 200, None, &account);
        steam.answer(
            "GetPlayerSummaries",
            200,
            None,
            r#"{"response":{"players":[{}]}}"#,
        );
        steam.answer(
            "GetOwnedGames",
            200,
            None,
            r#"{"response":{"game_count":2,"games":[
                {"appid":1,"name":"Lily Pads","playtime_forever":60},
                {"appid":2,"name":"Pond Racer","playtime_forever":5}]}}"#,
        );
        steam.answer("GetItems", 200, None, r#"{"response":{"store_items":[]}}"#);
        steam.answer(
            "GetGameAchievements",
            200,
            Some(1),
            r#"{"response":{"achievements":[
                {"internal_name":"a","localized_name":"A","localized_desc":""},
                {"internal_name":"b","localized_name":"B","localized_desc":""}]}}"#,
        );
        let unlocks = |b: u8| {
            format!(
                r#"{{"playerstats":{{"success":true,"achievements":[
                    {{"apiname":"a","achieved":1,"unlocktime":1700000000}},
                    {{"apiname":"b","achieved":{b},"unlocktime":0}}]}}}}"#
            )
        };
        steam.answer("GetPlayerAchievements 1", 200, None, &unlocks(1));
        steam.answer("GetPlayerAchievements 2", 200, None, &unlocks(0));
        steam
    }

    fn answer(&self, call: &str, status: u16, result: Option<u32>, body: &str) {
        let response = Response {
            status,
            result,
            retry_after: None,
            body: body.into(),
        };
        let mut answers = self.answers.lock().unwrap();
        answers.insert(call.to_owned(), Ok(response));
    }

    fn fail(&self, call: &str, failure: Failure) {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(call.to_owned(), Err(failure));
    }

    /// The calls since the last time that a test asked.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }
}

/// The window, as someone who uses the app finds it.
struct App {
    home: Entity<Home>,
    cx: VisualTestContext,
    steam: Arc<FakeSteam>,
    _folder: TempDir,
}

impl App {
    /// `prepare` leaves the library as it was when the app was closed.
    fn open(
        cx: &mut TestAppContext,
        key: Option<&str>,
        prepare: impl FnOnce(&mut Library),
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut library = Library::open(&folder.path().join("library.db")).unwrap();
        prepare(&mut library);
        let overview = Overview::read(&library).unwrap();

        if let Some(key) = key {
            cx.update(|cx| cx.write_credentials(CREDENTIAL, ACCOUNT, key.as_bytes()))
                .detach();
        }
        let steam = Arc::new(FakeSteam::with_two_games());
        let path = folder.path().to_owned();
        let (home, cx) = open(cx, Ok((library, overview)), Some(path), steam.clone());
        Self {
            home,
            cx,
            steam,
            _folder: folder,
        }
    }

    /// Without a key and without games, as the first time.
    fn new(cx: &mut TestAppContext) -> Self {
        Self::open(cx, None, |_| {})
    }

    /// With both games already in the library.
    fn connected(cx: &mut TestAppContext) -> Self {
        let mut app = Self::new(cx);
        app.write(KEY, "a-frog");
        app.click("connect");
        assert_eq!(app.steam.calls().len(), 7);
        app
    }

    fn shown(&mut self) -> Vec<String> {
        shown(&mut self.cx)
    }

    #[track_caller]
    fn sees(&mut self, texts: &[&str]) {
        let shown = self.shown();
        for text in texts {
            assert!(
                shown.iter().any(|t| t == text),
                "{text:?} not in {shown:#?}"
            );
        }
    }

    #[track_caller]
    fn does_not_see(&mut self, texts: &[&str]) {
        let shown = self.shown();
        for text in texts {
            assert!(!shown.iter().any(|t| t == text), "{text:?} in {shown:#?}");
        }
    }

    #[track_caller]
    fn click(&mut self, button: &'static str) {
        self.cx.run_until_parked_with_frame();
        let bounds = self.cx.debug_bounds(button);
        let bounds = bounds.unwrap_or_else(|| panic!("there is no button {button:?}"));
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        self.cx.run_until_parked_with_frame();
    }

    fn write(&mut self, key: &str, profile: &str) {
        self.home.update(&mut self.cx, |home, cx| {
            home.key_field
                .update(cx, |field, cx| field.set_text(key, cx));
            home.profile_field
                .update(cx, |field, cx| field.set_text(profile, cx));
        });
    }

    fn fields(&self) -> (String, String) {
        self.home.read_with(&self.cx, |home, cx| {
            let text = |field: &Entity<TextField>| field.read(cx).text().to_owned();
            (text(&home.key_field), text(&home.profile_field))
        })
    }

    fn saved_key(&mut self) -> Option<(String, String)> {
        let saved = self
            .cx
            .update(|_, cx| cx.read_credentials(CREDENTIAL))
            .now_or_never()
            .expect("the password store of the tests answers at once");
        saved
            .unwrap()
            .map(|(account, key)| (account, String::from_utf8(key).unwrap()))
    }
}

/// Opens the window with a library or with what it says when there is none.
pub fn open(
    cx: &mut TestAppContext,
    library: Result<(Library, Overview), LibraryProblem>,
    folder: Option<PathBuf>,
    transport: Arc<dyn Transport>,
) -> (Entity<Home>, VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings());
        cx.bind_keys(text_field::key_bindings());
    });
    let connection = Connection {
        transport,
        sleep: |_| {},
        credential: CREDENTIAL.to_owned(),
    };
    let (home, cx) = cx.add_window_view(|window, cx| {
        Home::new(
            Texts::for_tag("en"),
            library,
            folder,
            connection,
            window,
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked_with_frame();
    (home, cx)
}

/// Everything that the window tells a screen reader.
pub fn shown(cx: &mut VisualTestContext) -> Vec<String> {
    cx.run_until_parked_with_frame();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().expect("there was a frame");
        let texts = tree.nodes.iter().flat_map(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .map(str::to_owned)
        });
        texts.collect()
    })
}

fn listed(count: u32) -> Vec<ListedGame> {
    let games = 1..=count;
    games
        .map(|id| ListedGame {
            store_id: id.to_string(),
            name: format!("Game {id}"),
            cover: None,
            playtime_minutes: None,
            program: false,
        })
        .collect()
}

const CONNECT: &str = "Connect and bring in my games";
const READY: &str = "Your Steam is in Completoad";
const TWO_LEFT: &str = "2 games to go. The rest are already saved.";

const NOT_OPENED: &str = "Completoad could not open your library";

/// Opens the window with a library that does not open.
fn closed(cx: &mut TestAppContext, problem: LibraryProblem, folder: Option<PathBuf>) -> App {
    let steam = Arc::new(FakeSteam::with_two_games());
    let (home, cx) = open(cx, Err(problem), folder, steam.clone());
    App {
        home,
        cx,
        steam,
        _folder: tempfile::tempdir().unwrap(),
    }
}

#[gpui::test]
fn a_library_that_does_not_open_can_be_tried_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("library.db");
    std::fs::write(&file, "Not a library.").unwrap();
    let path = folder.path().display().to_string();

    let problem = data::open_library(Some(folder.path())).err().unwrap();
    let mut app = closed(cx, problem, Some(folder.path().to_owned()));
    let detail = "The file may be damaged, open in another program or not allowed to be read. \
                  We deleted nothing: it is still in this folder.";
    app.sees(&[NOT_OPENED, detail, &path, "Try again", "Open the folder"]);

    app.click("open-folder");
    let opened = app.cx.platform().opened_path();
    assert_eq!(opened.as_deref(), Some(folder.path()));

    app.click("open-again");
    app.sees(&[NOT_OPENED, "Try again"]);
    assert_eq!(std::fs::read(&file).unwrap(), b"Not a library.");

    std::fs::remove_file(&file).unwrap();
    drop(Library::open(&file).unwrap());
    app.click("open-again");
    app.does_not_see(&[NOT_OPENED, "Try again"]);
    app.sees(&["Connect your Steam"]);
}

#[gpui::test]
fn a_library_from_a_newer_version_offers_to_download_it(cx: &mut TestAppContext) {
    let folder = PathBuf::from("data");
    let mut app = closed(cx, LibraryProblem::TooNew, Some(folder));
    app.sees(&[
        "Your library is from a newer version",
        "You used it with a newer Completoad than this one. Your data is fine, you only need to \
         update the app to open it.",
        "Download the new version",
        "Close",
    ]);
    app.does_not_see(&[NOT_OPENED, "data", "Try again", "Open the folder"]);

    app.click("download");
    let opened = app.cx.platform().opened_url();
    assert_eq!(
        opened.as_deref(),
        Some("https://github.com/ennzudev/completoad/releases/latest")
    );
}

#[gpui::test]
fn without_a_folder_there_is_none_to_open(cx: &mut TestAppContext) {
    let mut app = closed(cx, LibraryProblem::Unavailable, None);
    app.sees(&[NOT_OPENED, "Try again"]);
    app.does_not_see(&["Open the folder"]);
    app.click("open-again");
    app.sees(&[NOT_OPENED, "Try again"]);
}

#[gpui::test]
fn without_a_key_it_asks_for_one(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.sees(&[
        "Connect your Steam",
        "In Domain Name, type localhost, accept the terms and choose Register. \
         Steam may ask you to confirm on your phone.",
        "Paste your key",
        "Paste the link to your profile",
        "It starts with steamcommunity.com/id/ or steamcommunity.com/profiles/",
        CONNECT,
    ]);
    app.does_not_see(&["Cancel", "Error", READY]);
    assert!(app.steam.calls().is_empty(), "it does not start on its own");

    app.click("open-page");
    let opened = app.cx.platform().opened_url();
    assert_eq!(
        opened.as_deref(),
        Some("https://steamcommunity.com/dev/apikey")
    );
}

#[gpui::test]
fn connecting_saves_the_key_and_brings_the_games(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.write(KEY, "https://steamcommunity.com/id/a-frog");
    app.click("connect");

    app.sees(&[READY, "2", "games", "1", "completed", "3", "achievements"]);
    app.sees(&["Sync", "Change key"]);
    app.does_not_see(&["Error", "Warning", CONNECT]);
    let saved = Some((ACCOUNT.to_owned(), KEY.to_owned()));
    assert_eq!(app.saved_key(), saved);
    assert_eq!(app.fields().0, "", "the key does not stay in the window");
    assert_eq!(
        app.steam.calls()[..2],
        ["ResolveVanityURL", "GetOwnedGames"]
    );
}

#[gpui::test]
fn the_fields_say_what_is_wrong_with_them(cx: &mut TestAppContext) {
    let key_problem = "That is not a Steam key. It is 32 letters and numbers, without spaces.";
    let profile_problem = "Completoad does not recognize that link. Paste the one that starts with \
         steamcommunity.com/id/ or steamcommunity.com/profiles/.";
    let mut app = App::new(cx);

    app.write("not a key", "https://example.com");
    app.click("connect");
    app.sees(&["Error", key_problem, profile_problem, CONNECT]);

    // Each one goes away when its own field changes, which has the cursor.
    app.cx.simulate_input("x");
    app.does_not_see(&[key_problem]);
    app.sees(&[profile_problem]);
    app.cx.simulate_keystrokes("tab");
    app.cx.simulate_input("x");
    app.does_not_see(&[profile_problem, "Error"]);

    app.write(KEY, "");
    app.click("connect");
    app.sees(&[profile_problem]);
    app.does_not_see(&[key_problem]);
    app.cx.simulate_input("a-frog");
    assert_eq!(app.fields().1, "a-frog", "the cursor goes to what is wrong");

    assert!(app.steam.calls().is_empty(), "it asks Steam for nothing");
    assert_eq!(app.saved_key(), None);
}

#[gpui::test]
fn a_key_in_the_field_of_the_profile_does_not_leave_the_computer(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.write(KEY, KEY);
    app.click("connect");
    app.sees(&[
        "Error",
        "Completoad does not recognize that link. Paste the one that starts with \
         steamcommunity.com/id/ or steamcommunity.com/profiles/.",
        CONNECT,
    ]);
    assert!(app.steam.calls().is_empty(), "it asks Steam for nothing");
    assert_eq!(app.saved_key(), None);
}

#[gpui::test]
fn everything_works_with_the_keyboard(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.cx.simulate_input(KEY);
    app.cx.simulate_keystrokes("tab");
    app.cx.simulate_input("a-frog");
    app.cx.simulate_keystrokes("shift-tab end");
    assert_eq!(app.fields(), (KEY.to_owned(), "a-frog".to_owned()));
    app.cx.simulate_keystrokes("enter");
    app.sees(&[READY]);

    // The first button is the one to sync.
    app.steam.calls();
    app.cx.simulate_keystrokes("tab enter");
    app.sees(&[READY]);
    assert_eq!(app.steam.calls()[0], "GetOwnedGames");
}

#[gpui::test]
fn the_key_is_never_shown(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    let key = ClipboardItem::new_string(KEY.to_owned());
    app.cx
        .update(|_, cx| cx.write_clipboard(ClipboardKind::Standard, key));
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    app.cx.simulate_keystrokes(&format!("{modifier}-v"));
    assert_eq!(app.fields().0, KEY);

    let shown = app.shown();
    assert!(shown.contains(&"•".repeat(32)), "{shown:#?}");
    assert!(!shown.iter().any(|text| text.contains(KEY)), "{shown:#?}");
}

#[gpui::test]
fn while_it_checks_the_key_nothing_can_be_changed(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.write(KEY, "a-frog");
    app.home.update_in(&mut app.cx, |home, window, cx| {
        let checking = Connect {
            checking: true,
            ..Connect::default()
        };
        home.show(Screen::Connect(checking), window, cx);
    });
    app.sees(&["Please wait", "Checking your key…", "Paste your key"]);
    app.does_not_see(&[CONNECT, "Cancel"]);

    for field in ["key", "profile"] {
        app.home.update_in(&mut app.cx, |home, window, cx| {
            let field = match field {
                "key" => &home.key_field,
                _ => &home.profile_field,
            };
            window.focus(&field.focus_handle(cx), cx);
        });
        app.cx.run_until_parked_with_frame();
        app.cx.simulate_input("xy");
        app.cx.simulate_keystrokes("backspace enter");
    }
    assert_eq!(app.fields(), (KEY.to_owned(), "a-frog".to_owned()));
    assert!(app.steam.calls().is_empty());
}

#[gpui::test]
fn while_it_works_it_says_how_far_it_is(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    let progress = Progress {
        done: 1_128,
        total: 8_204,
        finished: None,
    };
    app.home.update_in(&mut app.cx, |home, window, cx| {
        home.show(Screen::Importing(Importing::default()), window, cx);
        home.receive(Event::Progress(progress), cx);
    });
    app.sees(&[
        "Bringing in your games",
        "1,128 of 8,204",
        "You can close the app. What has arrived is saved, and you can continue with the rest later.",
    ]);
    app.does_not_see(&["Please wait", "Sync", "Cancel"]);
}

#[gpui::test]
fn a_pause_counts_down_by_itself(cx: &mut TestAppContext) {
    let pause =
        |seconds: u32| format!("Steam asked for a pause. Completoad will continue in {seconds} s.");
    let mut app = App::connected(cx);
    app.home.update_in(&mut app.cx, |home, window, cx| {
        home.show(Screen::Importing(Importing::default()), window, cx);
        home.receive(Event::Pause(Duration::from_secs(40)), cx);
    });
    app.sees(&["Bringing in your games", "Please wait", &pause(40)]);
    app.cx.advance_clock(Duration::from_secs(1));
    app.sees(&[&pause(39)]);
    for _ in 0..38 {
        app.cx.advance_clock(Duration::from_secs(1));
    }
    app.sees(&[&pause(1)]);
    app.cx.advance_clock(Duration::from_secs(1));
    app.does_not_see(&["Please wait", &pause(1), &pause(0)]);
    app.sees(&["Bringing in your games"]);
}

#[gpui::test]
fn it_opens_with_what_it_already_has(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        for id in 0..1_002 {
            let name = format!("Game {id}");
            library.save_game(Store::Steam, &name, &name).unwrap();
        }
    });
    app.sees(&[READY, "1,002", "games", "0", "completed", "achievements"]);
    app.sees(&["Sync", "Change key"]);
    app.does_not_see(&["There are no games here yet.", "Error", "Warning"]);
    assert!(app.steam.calls().is_empty(), "it does not start on its own");
}

#[gpui::test]
fn without_games_it_says_so(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |_| {});
    let empty = Texts::for_tag("en").get(TextId::LibraryEmpty);
    app.sees(&[READY, &empty, "Sync", "Change key"]);
    app.does_not_see(&["games", "completed", "achievements"]);
}

#[gpui::test]
fn it_continues_with_the_games_that_are_left(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
    });
    app.sees(&[READY, "Warning", TWO_LEFT, "Continue", "Sync", "Change key"]);
    assert!(app.steam.calls().is_empty(), "it does not start on its own");

    app.click("continue");
    app.sees(&[READY, "2", "games", "1", "completed", "3", "achievements"]);
    app.does_not_see(&["Warning", TWO_LEFT, "Continue"]);
    let calls = app.steam.calls();
    assert!(!calls.contains(&"GetOwnedGames".to_owned()), "{calls:?}");
}

#[gpui::test]
fn it_offers_to_try_again_the_games_that_arrived_incomplete(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.steam.answer("GetPlayerAchievements 2", 200, None, "");
    app.click("sync");
    let incomplete = "1 game arrived incomplete and was left as it was. Sync again to retry it.";
    app.sees(&[READY, "Warning", incomplete, "Change key"]);
    let buttons = app.shown().iter().filter(|text| *text == "Sync").count();
    assert_eq!(buttons, 1, "only the one of the notice");

    app.steam.calls();
    app.click("sync");
    assert_eq!(app.steam.calls()[0], "GetOwnedGames");
}

/// Every error before the key is saved, with the button that it offers.
#[gpui::test]
fn an_error_while_connecting_changes_nothing(cx: &mut TestAppContext) {
    let down = "Steam is not responding properly. Try again later. Your library is as it was.";
    let html = "<html></html>";
    let mut app = App::new(cx);
    type Break = fn(&FakeSteam);
    let errors: [(&str, &str, Break); 6] = [
        (
            "Steam rejected your key. Check it or create another one.",
            "Change key",
            |steam| steam.answer("ResolveVanityURL", 403, None, "<html></html>"),
        ),
        (
            "Steam does not let Completoad see your games. In your profile's privacy settings, \
             set “Game details” to public.",
            "Try again",
            |steam| steam.answer("ResolveVanityURL", 403, None, "{}"),
        ),
        (
            "There is no connection to Steam. Check your internet. Your library is as it was.",
            "Try again",
            |steam| steam.fail("ResolveVanityURL", Failure::Offline),
        ),
        (down, "Try again", |steam| {
            steam.fail("ResolveVanityURL", Failure::NoAnswer);
        }),
        (down, "Try again", |steam| {
            steam.answer("ResolveVanityURL", 500, None, "");
        }),
        (down, "Try again", |steam| {
            steam.answer("ResolveVanityURL", 429, None, "");
        }),
    ];
    for (text, button, break_steam) in errors {
        break_steam(&app.steam);
        app.write(KEY, "a-frog");
        app.click("connect");
        app.sees(&["Connect your Steam", "Error", text, button]);
        app.does_not_see(&[CONNECT, "Cancel"]);
        assert_eq!(app.fields(), (KEY.to_owned(), "a-frog".to_owned()));
        assert_eq!(app.saved_key(), None, "{text}");

        // Any change in the fields is a new attempt.
        app.cx.simulate_input("x");
        app.does_not_see(&["Error", text]);
        app.sees(&[CONNECT]);
    }

    app.steam.answer("ResolveVanityURL", 403, None, html);
    app.write(KEY, "a-frog");
    app.click("connect");
    app.click("change-key");
    app.sees(&[CONNECT]);
    assert_eq!(app.fields(), (String::new(), "a-frog".to_owned()));

    app.steam.fail("ResolveVanityURL", Failure::Offline);
    app.write(KEY, "a-frog");
    app.click("connect");
    let account = format!(r#"{{"response":{{"success":1,"steamid":"{ACCOUNT}"}}}}"#);
    app.steam.answer("ResolveVanityURL", 200, None, &account);
    app.click("retry");
    app.sees(&[READY]);
}

#[gpui::test]
fn a_key_that_the_system_does_not_keep_is_not_used(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.write(KEY, "a-frog");
    app.home.update_in(&mut app.cx, |home, window, cx| {
        let (library, account) = (home.library.take().unwrap(), ACCOUNT.to_owned());
        let key = Arc::new(Key::parse(KEY).unwrap());
        let refused = Err(std::io::Error::other("the store is locked").into());
        home.finish_saving(library, Saved { account, key }, refused, window, cx);
    });
    app.sees(&[
        "Error",
        "Completoad could not save your key on this computer, so it did not connect Steam.",
        "Try again",
    ]);
    assert!(app.steam.calls().is_empty());

    app.click("retry");
    app.sees(&[READY]);
}

#[gpui::test]
fn the_profile_has_to_exist_and_to_be_the_one_of_the_library(cx: &mut TestAppContext) {
    let mut app = App::open(cx, None, |library| {
        library
            .start_sync(Store::Steam, OTHER_ACCOUNT, &listed(1))
            .unwrap();
    });
    app.write(KEY, "a-frog");
    app.click("connect");
    app.sees(&[
        "Error",
        "This library belongs to another Steam account. Paste the link to that account.",
        CONNECT,
    ]);
    assert_eq!(app.saved_key(), None);
    assert_eq!(app.steam.calls(), ["ResolveVanityURL"]);

    let nobody = r#"{"response":{"success":42}}"#;
    app.steam.answer("ResolveVanityURL", 200, None, nobody);
    app.click("connect");
    app.sees(&[
        "Error",
        "Steam cannot find that profile. Check the link.",
        CONNECT,
    ]);
    app.cx.simulate_input("x");
    app.does_not_see(&["Error"]);
    assert_eq!(
        app.fields().1,
        "a-frogx",
        "the cursor goes to what is wrong"
    );
}

#[gpui::test]
fn a_saved_key_of_another_account_does_not_change_the_library(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        library
            .start_sync(Store::Steam, OTHER_ACCOUNT, &listed(2))
            .unwrap();
    });
    app.click("sync");
    app.sees(&[
        "Connect your Steam",
        "This library belongs to another Steam account. Paste the link to that account.",
        "Cancel",
    ]);
    app.click("cancel");
    app.sees(&[READY, TWO_LEFT]);
}

/// Every error after the key is saved, with the button that it offers.
#[gpui::test]
fn an_error_while_syncing_keeps_what_there_was(cx: &mut TestAppContext) {
    let down = "Steam is not responding properly. Try again later. Your library is as it was.";
    let mut app = App::connected(cx);
    type Break = fn(&FakeSteam);
    let errors: [(&str, &str, Break); 5] = [
        (
            "Steam rejected your key. Check it or create another one.",
            "Change key",
            |steam| steam.answer("GetOwnedGames", 401, None, "<html></html>"),
        ),
        (
            "Steam does not let Completoad see your games. In your profile's privacy settings, \
             set “Game details” to public.",
            "Try again",
            |steam| steam.answer("GetOwnedGames", 200, None, r#"{"response":{}}"#),
        ),
        (
            "There is no connection to Steam. Check your internet. Your library is as it was.",
            "Try again",
            |steam| steam.fail("GetOwnedGames", Failure::Offline),
        ),
        (down, "Try again", |steam| {
            steam.answer("GetOwnedGames", 500, None, "");
        }),
        (down, "Try again", |steam| {
            steam.answer("GetOwnedGames", 429, None, "");
        }),
    ];
    for (text, button, break_steam) in errors {
        break_steam(&app.steam);
        app.click("sync");
        app.sees(&[READY, "Error", text, button, "Sync", "Change key"]);
        app.sees(&["2", "games", "1", "completed", "3", "achievements"]);
        let buttons = app.shown().iter().filter(|text| *text == button).count();
        assert_eq!(buttons, 1, "{text}");
    }

    app.steam.calls();
    app.click("retry");
    assert_eq!(app.steam.calls()[0], "GetOwnedGames", "it starts again");
}

/// The first game arrives and Steam stops with the second one.
#[gpui::test]
fn an_error_halfway_leaves_the_rest_for_later(cx: &mut TestAppContext) {
    const CALL: &str = "GetGameAchievements 2";
    let one_left = "1 game to go. The rest are already saved.";
    let offline =
        "There is no connection to Steam. 1 game to go; check your internet and continue.";
    let down = "Steam is not responding properly. 1 game to go; wait a few minutes and continue.";
    let busy =
        "Steam is not taking more requests for now. 1 game to go; wait a few minutes and continue.";
    let private = "Steam does not let Completoad see your games. In your profile's privacy \
                   settings, set “Game details” to public.";
    let mut app = App::connected(cx);

    // An error that does not say how many are left also continues where it was.
    let player = "GetPlayerAchievements 2";
    app.steam.answer(player, 403, None, "{}");
    app.click("sync");
    app.sees(&[READY, "Error", private, "Try again"]);
    app.steam.calls();
    app.click("retry");
    let calls = app.steam.calls();
    assert_eq!(calls, [CALL, player], "it continues where it was");

    type Break = fn(&FakeSteam);
    // The last one is how many times it asks before it stops.
    let errors: [(&str, Break, usize); 3] = [
        (offline, |steam| steam.fail(CALL, Failure::Offline), 1),
        (down, |steam| steam.answer(CALL, 500, None, ""), 2),
        (down, |steam| steam.fail(CALL, Failure::NoAnswer), 2),
    ];
    for (text, break_steam, attempts) in errors {
        break_steam(&app.steam);
        app.click("sync");
        app.sees(&[READY, "Error", text, "Continue", "Sync", "Change key"]);
        app.does_not_see(&["Warning", "Try again", one_left]);
        let shown = app.shown();
        assert!(
            !shown
                .iter()
                .any(|t| t.contains("Your library is as it was")),
            "the first game did arrive: {shown:#?}"
        );

        app.steam.calls();
        app.click("continue");
        app.sees(&[READY, "Error", text, "Continue"]);
        let calls = app.steam.calls();
        assert_eq!(calls, vec![CALL; attempts], "it continues where it was");
    }

    app.steam.answer(CALL, 200, Some(84), "");
    app.click("continue");
    app.sees(&[READY, "Warning", busy, "Continue"]);
    app.does_not_see(&["Error", one_left]);

    app.steam.calls();
    app.steam.answer(CALL, 200, Some(42), "");
    app.click("continue");
    assert_eq!(app.steam.calls(), [CALL], "it continues where it was");
}

/// An earlier import has the first game left, and Steam fails before it gives the new list, which
/// also has the second one.
#[gpui::test]
fn an_error_before_the_new_list_does_not_offer_the_old_one(cx: &mut TestAppContext) {
    let one_left = "1 game to go. The rest are already saved.";
    let offline =
        "There is no connection to Steam. Check your internet. Your library is as it was.";
    let down = "Steam is not responding properly. Try again later. Your library is as it was.";
    type Break = fn(&FakeSteam, &str);
    let errors: [(&str, Break); 4] = [
        (offline, |steam, call| steam.fail(call, Failure::Offline)),
        (down, |steam, call| steam.answer(call, 500, None, "")),
        (down, |steam, call| steam.fail(call, Failure::NoAnswer)),
        (down, |steam, call| steam.answer(call, 429, None, "")),
    ];
    // The second one says which ones are programs.
    for call in ["GetOwnedGames", "GetItems"] {
        for (text, break_steam) in errors {
            let mut app = App::open(cx, Some(KEY), |library| {
                library
                    .start_sync(Store::Steam, ACCOUNT, &listed(1))
                    .unwrap();
            });
            app.sees(&[READY, "Warning", one_left, "Continue"]);

            let works = app.steam.answers.lock().unwrap()[call].clone();
            break_steam(&app.steam, call);
            for button in ["sync", "retry"] {
                app.click(button);
                app.sees(&[READY, "Error", text, "Try again", "Sync", "Change key"]);
                app.does_not_see(&["Warning", "Continue"]);
                let shown = app.shown();
                assert!(
                    !shown.iter().any(|text| text.contains("1 game to go")),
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
            app.click("retry");
            assert_eq!(
                app.steam.calls()[0],
                "GetOwnedGames",
                "it asks for the list"
            );
            app.sees(&[READY, "2", "games"]);
            app.does_not_see(&["Error", "Warning", "Continue"]);
        }
    }
}

#[gpui::test]
fn a_library_that_cannot_be_written_says_so(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.home.update_in(&mut app.cx, |home, window, cx| {
        let library = home.library.take().unwrap();
        let error = library::Error::AchievementsMissing;
        let done = Done {
            library,
            overview: None,
            again: Action::Sync,
            result: Err(error.into()),
        };
        home.finish_sync(done, window, cx);
    });
    app.sees(&[
        READY,
        "Error",
        "Completoad could not save to your library. Check that there is space on the disk.",
        "Try again",
    ]);
}

#[gpui::test]
fn the_key_can_be_changed_or_kept(cx: &mut TestAppContext) {
    let profile = format!("https://steamcommunity.com/profiles/{ACCOUNT}");
    let mut app = App::connected(cx);
    app.click("change-key");
    app.sees(&["Connect your Steam", CONNECT, "Cancel"]);
    assert_eq!(app.fields(), (String::new(), profile.clone()));

    app.click("cancel");
    app.sees(&[READY, "2", "games"]);

    // One that Steam rejects does not replace the one there was.
    let html = "<html></html>";
    app.steam.answer("GetPlayerSummaries", 403, None, html);
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.click("connect");
    app.sees(&[
        "Steam rejected your key. Check it or create another one.",
        "Change key",
        "Cancel",
    ]);
    let saved = |key: &str| Some((ACCOUNT.to_owned(), key.to_owned()));
    assert_eq!(app.saved_key(), saved(KEY));

    let somebody = r#"{"response":{"players":[{}]}}"#;
    app.steam.answer("GetPlayerSummaries", 200, None, somebody);
    app.click("change-key");
    assert_eq!(app.fields(), (String::new(), profile));
    app.cx.simulate_input(OTHER_KEY);
    app.click("connect");
    app.sees(&[READY, "2", "games"]);
    assert_eq!(app.saved_key(), saved(OTHER_KEY));
}

#[test]
fn the_words_between_asterisks_are_bold() {
    let (text, bold) = view::with_bold("In **Domain Name**, type **ñ**.");
    assert_eq!(text, "In Domain Name, type ñ.");
    let words: Vec<_> = bold.into_iter().map(|range| &text[range]).collect();
    assert_eq!(words, ["Domain Name", "ñ"]);
}
