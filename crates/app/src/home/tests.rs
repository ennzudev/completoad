//! What each situation shows. Steam is a fake one, and the password store is the one that GPUI has
//! for tests, in memory. Every key, account and game is made up.

mod alone;
mod check;
mod closed_menu;
mod game;
mod notices;
mod pinned;
mod pinned_screen;
mod search;
mod settings;
mod syncing;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::Mutex,
};

use completoad_core::{
    covers::{Covers, Downloaded, Picture},
    library::{Details, ListedGame, Store, Timestamp},
    pinned::Pinned,
    steam::{Failure, Key, Request, Response},
};
use futures::FutureExt;
use gpui::{
    ClipboardItem, ClipboardKind, Focusable, Modifiers, Role, TestAppContext, VisualTestContext,
};
use tempfile::TempDir;

use super::{key::Saved, *};
use crate::data;

const KEY: &str = "0123456789ABCDEF0123456789abcdef";
const OTHER_KEY: &str = "FEDCBA9876543210FEDCBA9876543210";
const ACCOUNT: &str = "70000000000000001";
const OTHER_ACCOUNT: &str = "70000000000000002";
const CREDENTIAL: &str = "a name for the tests";
/// When everything begins to happen.
const NOW: Timestamp = Timestamp(1_700_000_000);

thread_local! {
    /// The clock of the system.
    static CLOCK: Cell<Timestamp> = const { Cell::new(NOW) };
    /// What someone does while Steam answers a call, and the call.
    static MEANWHILE: RefCell<Option<Meanwhile>> = const { RefCell::new(None) };
}

type Meanwhile = (String, Box<dyn FnOnce()>);

/// Something happens in the middle of a sync. Everything in a test is in the same thread.
fn meanwhile(call: &str) {
    let act = MEANWHILE.take();
    match act {
        Some((expected, act)) if expected == call => act(),
        other => MEANWHILE.set(other),
    }
}

/// Answers each call with what a test decides, and remembers which ones there were.
#[derive(Default)]
struct FakeSteam {
    answers: Mutex<HashMap<String, Result<Response, Failure>>>,
    calls: Mutex<Vec<String>>,
    /// The images that were downloaded.
    images: Mutex<Vec<String>>,
    /// What the account has: the id of each game, its name and its minutes.
    games: Mutex<Vec<(u32, String, u32)>>,
}

impl Transport for FakeSteam {
    fn send(&self, request: &Request<'_>) -> Result<Response, Failure> {
        let call = request.path.split('/').nth(1).unwrap().to_owned();
        let game = request.parameters.iter().find(|(name, _)| *name == "appid");
        let with_game = game.map(|(_, game)| format!("{call} {game}"));
        let name = with_game.clone().unwrap_or_else(|| call.clone());
        self.calls.lock().unwrap().push(name.clone());
        meanwhile(&name);

        let answers = self.answers.lock().unwrap();
        let answer = answers.get(&name).or_else(|| answers.get(&call));
        answer
            .unwrap_or_else(|| panic!("nobody expected {name}"))
            .clone()
    }
}

impl Download for FakeSteam {
    fn download(&self, picture: &Picture, _: Option<Timestamp>) -> Downloaded {
        assert!(
            picture.path.ends_with(".png"),
            "nobody expected {picture:?}"
        );
        self.images.lock().unwrap().push(picture.path.clone());
        Downloaded::Image(crate::covers::tests::png(20, 30))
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
        steam.owns(&[(1, "Lily Pads", 60), (2, "Pond Racer", 5)]);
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

    /// The account has these games from now on, each one with its minutes.
    fn owns(&self, games: &[(u32, &str, u32)]) {
        let games = games
            .iter()
            .map(|&(id, name, time)| (id, name.to_owned(), time));
        *self.games.lock().unwrap() = games.collect();
        self.list();
    }

    /// Someone plays every game for a minute, so there may be something new in all of them.
    fn plays(&self) {
        for (_, _, minutes) in &mut *self.games.lock().unwrap() {
            *minutes += 1;
        }
        self.list();
    }

    fn list(&self) {
        let games = self.games.lock().unwrap();
        let listed = games.iter().map(|(id, name, minutes)| {
            format!(r#"{{"appid":{id},"name":"{name}","playtime_forever":{minutes}}}"#)
        });
        let listed = listed.collect::<Vec<_>>().join(",");
        let count = games.len();
        let list = format!(r#"{{"response":{{"game_count":{count},"games":[{listed}]}}}}"#);
        self.answer("GetOwnedGames", 200, None, &list);
    }

    fn fail(&self, call: &str, failure: Failure) {
        let mut answers = self.answers.lock().unwrap();
        answers.insert(call.to_owned(), Err(failure));
    }

    /// A call answers again what it did at the beginning.
    fn works(&self, call: &str) {
        let first = Self::with_two_games().answers.into_inner().unwrap();
        let mut answers = self.answers.lock().unwrap();
        answers.remove(call);
        let answer = first.into_iter().find(|(name, _)| name == call);
        answers.extend(answer);
    }

    /// The calls since the last time that a test asked.
    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }
}

/// The window, as someone who uses the app finds it.
#[derive(Clone)]
struct App {
    home: Entity<Home>,
    cx: VisualTestContext,
    steam: Arc<FakeSteam>,
    folder: Rc<TempDir>,
}

impl App {
    /// `prepare` leaves the library as it was when the app was closed. The app does not sync on its
    /// own, unless that is what it leaves.
    fn open(
        cx: &mut TestAppContext,
        key: Option<&str>,
        prepare: impl FnOnce(&mut Library),
    ) -> Self {
        Self::open_in("en", cx, key, prepare)
    }

    fn open_in(
        language: &str,
        cx: &mut TestAppContext,
        key: Option<&str>,
        prepare: impl FnOnce(&mut Library),
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut library = Library::open(&folder.path().join("library.db")).unwrap();
        library.save_syncs_on_its_own(false).unwrap();
        prepare(&mut library);
        CLOCK.set(NOW);
        let opened = Opened {
            theme: library.theme().unwrap(),
            syncs_on_its_own: library.syncs_on_its_own().unwrap(),
            uses_steam: library.uses(Store::Steam).unwrap(),
            menu_is_open: library.menu_is_open().unwrap(),
            contents: Contents::read(&library).unwrap(),
            pinned: Pinned::read(&library).unwrap(),
            library,
            covers: Arc::new(Covers::open(folder.path())),
        };

        if let Some(key) = key {
            cx.update(|cx| cx.write_credentials(CREDENTIAL, ACCOUNT, key.as_bytes()))
                .detach();
        }
        close(cx);
        let steam = Arc::new(FakeSteam::with_two_games());
        let path = folder.path().to_owned();
        let (home, cx) = open_in(language, cx, Ok(opened), Some(path), steam.clone());
        Self {
            home,
            cx,
            steam,
            folder: Rc::new(folder),
        }
    }

    /// Without a key and without games, as the first time.
    fn new(cx: &mut TestAppContext) -> Self {
        Self::open(cx, None, |_| {})
    }

    /// The first time, once the person wants to connect Steam.
    fn connecting(cx: &mut TestAppContext) -> Self {
        let mut app = Self::new(cx);
        app.click("connect-steam");
        app
    }

    /// With both games already in the library.
    fn connected(cx: &mut TestAppContext) -> Self {
        let mut app = Self::connecting(cx);
        app.write(KEY, "a-frog");
        app.click("connect");
        assert_eq!(app.steam.calls().len(), 7);
        app
    }

    /// Time passes, both in the clock of the system and in what the app waits for.
    fn minutes_pass(&mut self, minutes: i64) {
        for _ in 0..minutes {
            self.computer_sleeps(60);
            self.cx.advance_clock(Duration::from_secs(60));
        }
        self.cx.run_until_parked_with_frame();
    }

    /// Only the clock of the system goes on.
    fn computer_sleeps(&self, seconds: i64) {
        CLOCK.set(Timestamp(CLOCK.get().0 + seconds));
    }

    /// Someone does something while Steam answers the next call with this name.
    fn meanwhile(&self, call: &str, act: impl FnOnce(&mut Self) + 'static) {
        let mut app = self.clone();
        let before = MEANWHILE.replace(Some((call.to_owned(), Box::new(move || act(&mut app)))));
        assert!(before.is_none(), "what was before never happened");
    }

    /// Whether what had to happen in the middle of a sync did.
    #[track_caller]
    fn it_happened(&self) {
        assert!(MEANWHILE.take().is_none(), "nobody asked for that");
    }

    /// What each button says, in the order of the keyboard. The games of the shelf and the buttons
    /// of the window are not here. The pinned ones of the menu are.
    fn buttons(&mut self) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        let shelf = |home: &Home, cx: &gpui::App| home.shelf.read(cx).games();
        let games = self.home.read_with(&self.cx, shelf);
        let is_game = |label: &str| {
            let rest = |game: &String| label.strip_prefix(game.as_str());
            let mut rest = games.iter().filter_map(rest);
            let is_pinned = label.ends_with(" to go");
            !is_pinned && rest.any(|rest| rest.is_empty() || rest.starts_with(", "))
        };
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let buttons = tree.nodes.iter().map(|(_, node)| node);
            let buttons = buttons.filter(|node| node.role() == Role::Button);
            let labels = buttons.filter_map(|node| node.label().map(str::to_owned));
            let of_window = ["Minimize", "Maximize", "Restore", "Close"];
            labels
                .filter(|label| !of_window.contains(&label.as_str()) && !is_game(label))
                .collect()
        })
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
    library: Result<Opened, Problem>,
    folder: Option<PathBuf>,
    steam: Arc<impl Transport + Download + 'static>,
) -> (Entity<Home>, VisualTestContext) {
    open_in("en", cx, library, folder, steam)
}

fn open_in(
    language: &str,
    cx: &mut TestAppContext,
    library: Result<Opened, Problem>,
    folder: Option<PathBuf>,
    steam: Arc<impl Transport + Download + 'static>,
) -> (Entity<Home>, VisualTestContext) {
    cx.update(|cx| {
        cx.bind_keys(key_bindings());
        cx.bind_keys(crate::search::key_bindings());
        cx.bind_keys(text_field::key_bindings());
    });
    let connection = Connection {
        transport: steam.clone(),
        covers: steam,
        sleep: |_, _| meanwhile("a pause"),
        now: || CLOCK.get(),
        zone: || TimeZone::UTC,
        credential: CREDENTIAL.to_owned(),
    };
    let (home, cx) = cx.add_window_view(|window, cx| {
        Home::new(
            Texts::for_tag(language),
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

/// Someone closes the app. Otherwise it would go on next to the one that opens, with the same clock.
fn close(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for window in cx.windows() {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
    });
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
            details: Details::default(),
        })
        .collect()
}

/// What the button that closes the menu says.
const CLOSE_MENU: &str = if cfg!(target_os = "macos") {
    "Close the menu (⌘ B)"
} else {
    "Close the menu (Ctrl B)"
};
const OPEN_SEARCH: &str = if cfg!(target_os = "macos") {
    "cmd-k"
} else {
    "ctrl-k"
};
const CONNECT: &str = "Connect and bring in my games";
/// What the shelf has with both games.
const BOTH_GAMES: [&str; 4] = [
    "To finish 1",
    "Pond Racer, 1 of 2",
    "At 100% 1",
    "Lily Pads, 2 of 2",
];
const START: &str = "Bring in your Steam games";
const NOT_OPENED: &str = "Completoad could not open your library";

/// Opens the window with a library that does not open.
fn closed(cx: &mut TestAppContext, problem: Problem, folder: Option<PathBuf>) -> App {
    let steam = Arc::new(FakeSteam::with_two_games());
    let (home, cx) = open(cx, Err(problem), folder, steam.clone());
    App {
        home,
        cx,
        steam,
        folder: Rc::new(tempfile::tempdir().unwrap()),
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
    app.sees(&[NOT_OPENED, detail, &path]);
    // There is no menu.
    assert_eq!(app.buttons(), ["Try again", "Open the folder"]);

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
    app.sees(&[START, "Shelf"]);
}

#[gpui::test]
fn a_library_from_a_newer_version_offers_to_download_it(cx: &mut TestAppContext) {
    let folder = PathBuf::from("data");
    let mut app = closed(cx, Problem::TooNew, Some(folder));
    app.sees(&[
        "Your library is from a newer version",
        "You used it with a newer Completoad than this one. Your data is fine, you only need to \
         update the app to open it.",
        "Close",
    ]);
    app.does_not_see(&[NOT_OPENED, "data"]);
    assert_eq!(app.buttons(), ["Download the new version"]);

    app.click("download");
    let opened = app.cx.platform().opened_url();
    assert_eq!(
        opened.as_deref(),
        Some("https://github.com/ennzudev/completoad/releases/latest")
    );
}

#[gpui::test]
fn without_a_folder_there_is_none_to_open(cx: &mut TestAppContext) {
    let mut app = closed(cx, Problem::Unavailable, None);
    app.sees(&[NOT_OPENED, "Try again"]);
    app.does_not_see(&["Open the folder"]);
    app.click("open-again");
    app.sees(&[NOT_OPENED, "Try again"]);
}

#[gpui::test]
fn without_a_key_it_asks_for_one(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    let bring = "Completoad reads your library, your hours and your achievements with a key of your \
                 own, which stays on this computer.";
    app.sees(&[START, bring]);
    assert_eq!(
        app.buttons(),
        [
            CLOSE_MENU,
            "Shelf",
            "Pinned",
            "Connect a store",
            "Settings",
            "Connect Steam"
        ]
    );

    app.click("connect-steam");
    app.sees(&[
        "Connect your Steam",
        "In Domain Name, type localhost, accept the terms and choose Register. \
         Steam may ask you to confirm on your phone.",
        "Paste your key",
        "Paste the link to your profile",
        "It starts with steamcommunity.com/id/ or steamcommunity.com/profiles/",
        CONNECT,
    ]);
    app.does_not_see(&["Error", START, "Shelf"]);
    assert!(app.steam.calls().is_empty(), "it does not start on its own");

    app.click("open-page");
    let opened = app.cx.platform().opened_url();
    assert_eq!(
        opened.as_deref(),
        Some("https://steamcommunity.com/dev/apikey")
    );

    app.click("cancel");
    app.sees(&[START, "Shelf"]);
}

/// The password store of the system can take a moment.
#[gpui::test]
fn it_does_not_ask_for_a_key_before_it_knows_that_there_is_none(cx: &mut TestAppContext) {
    let mut app = App::new(cx);
    app.home.update(&mut app.cx, |home, cx| {
        home.key = SavedKey::Reading;
        cx.notify();
    });
    app.does_not_see(&[START, "Connect a store", "There are no games here yet."]);
    app.sees(&["Shelf", "Sync"]);
}

#[gpui::test]
fn connecting_saves_the_key_and_brings_the_games(cx: &mut TestAppContext) {
    let mut app = App::connecting(cx);
    app.write(KEY, "https://steamcommunity.com/id/a-frog");
    app.click("connect");

    app.sees(&BOTH_GAMES);
    assert_eq!(
        app.buttons(),
        [CLOSE_MENU, "Search", "Shelf", "Pinned", "Sync", "Settings"]
    );
    app.does_not_see(&["Error", CONNECT]);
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
    let mut app = App::connecting(cx);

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
    let mut app = App::connecting(cx);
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
    let mut app = App::connecting(cx);
    app.cx.simulate_input(KEY);
    app.cx.simulate_keystrokes("tab");
    app.cx.simulate_input("a-frog");
    app.cx.simulate_keystrokes("shift-tab end");
    assert_eq!(app.fields(), (KEY.to_owned(), "a-frog".to_owned()));
    app.cx.simulate_keystrokes("enter");
    app.sees(&BOTH_GAMES);

    // Close the menu, Search, Shelf, Pinned, Sync.
    app.steam.calls();
    app.cx.simulate_keystrokes("tab tab tab tab tab enter");
    app.sees(&BOTH_GAMES);
    assert_eq!(app.steam.calls()[0], "GetOwnedGames");
}

#[gpui::test]
fn the_key_is_never_shown(cx: &mut TestAppContext) {
    let mut app = App::connecting(cx);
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
    let mut app = App::connecting(cx);
    app.write(KEY, "a-frog");
    app.home.update_in(&mut app.cx, |home, window, cx| {
        let checking = Connect {
            checking: true,
            ..Connect::new(Back::Games)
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

/// Every error before the key is saved, with the button that it offers.
#[gpui::test]
fn an_error_while_connecting_changes_nothing(cx: &mut TestAppContext) {
    let down = "Steam is not responding properly. Try again later. Your library is as it was.";
    let html = "<html></html>";
    let mut app = App::connecting(cx);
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
        app.sees(&["Cancel"]);
        app.does_not_see(&[CONNECT]);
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
    app.click("clear-key");
    app.sees(&[CONNECT]);
    assert_eq!(app.fields(), (String::new(), "a-frog".to_owned()));

    app.steam.fail("ResolveVanityURL", Failure::Offline);
    app.write(KEY, "a-frog");
    app.click("connect");
    let account = format!(r#"{{"response":{{"success":1,"steamid":"{ACCOUNT}"}}}}"#);
    app.steam.answer("ResolveVanityURL", 200, None, &account);
    app.click("retry");
    app.sees(&BOTH_GAMES);
}

#[gpui::test]
fn a_key_that_the_system_does_not_keep_is_not_used(cx: &mut TestAppContext) {
    let mut app = App::connecting(cx);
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
    app.sees(&BOTH_GAMES);
}

#[gpui::test]
fn the_profile_has_to_exist_and_to_be_the_one_of_the_library(cx: &mut TestAppContext) {
    let mut app = App::open(cx, None, |library| {
        library
            .start_sync(Store::Steam, OTHER_ACCOUNT, &listed(1))
            .unwrap();
    });
    app.click("menu-settings");
    app.click("open-connect");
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

    // It goes back to where the person was.
    app.click("cancel");
    app.sees(&["Stores", "Not connected."]);
}

#[test]
fn the_words_between_asterisks_are_bold() {
    let (text, bold) = view::with_bold("In **Domain Name**, type **ñ**.");
    assert_eq!(text, "In Domain Name, type ñ.");
    let words: Vec<_> = bold.into_iter().map(|range| &text[range]).collect();
    assert_eq!(words, ["Domain Name", "ñ"]);
}
