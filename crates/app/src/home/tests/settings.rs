//! Changing the key from Settings.

use completoad_core::library::Theme;
use gpui::{Rgba, WindowAppearance};

use super::*;
use crate::colors::Colors;

const FORM: &str = "New Steam key";

impl App {
    /// With a key and both games, in the form to change the key.
    pub(super) fn changing_the_key(cx: &mut TestAppContext) -> Self {
        let mut app = Self::connected(cx);
        app.click("menu-settings");
        app.click("change-key");
        app
    }

    pub fn new_key(&self) -> String {
        self.home.read_with(&self.cx, |home, cx| {
            home.new_key_field.read(cx).text().to_owned()
        })
    }
}

fn saved(key: &str) -> Option<(String, String)> {
    Some((ACCOUNT.to_owned(), key.to_owned()))
}

#[gpui::test]
fn the_key_can_be_changed_or_kept(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.click("menu-settings");
    app.sees(&["Stores", "Steam", "Last sync: now"]);
    app.does_not_see(&[FORM]);

    app.click("change-key");
    app.sees(&[FORM, "Save", "Cancel", "Get a key"]);
    app.click("get-key");
    let opened = app.cx.platform().opened_url();
    assert_eq!(
        opened.as_deref(),
        Some("https://steamcommunity.com/dev/apikey")
    );
    app.cx.simulate_input(OTHER_KEY);
    app.click("close-key-form");
    app.does_not_see(&[FORM]);
    assert_eq!(app.new_key(), "", "the key does not stay in the window");
    assert!(app.steam.calls().is_empty(), "it asks Steam for nothing");

    // One that Steam rejects does not replace the one there was.
    let html = "<html></html>";
    app.steam.answer("GetPlayerSummaries", 403, None, html);
    app.click("change-key");
    app.cx.simulate_input(OTHER_KEY);
    app.cx.simulate_keystrokes("enter");
    app.sees(&[
        FORM,
        "Steam rejected your key. Check it or create another one.",
    ]);
    assert_eq!(app.saved_key(), saved(KEY));

    // It is for the same account, and the games arrive while the person is in Settings.
    let somebody = r#"{"response":{"players":[{}]}}"#;
    app.steam.answer("GetPlayerSummaries", 200, None, somebody);
    app.steam.calls();
    app.click("save-key");
    assert_eq!(app.saved_key(), saved(OTHER_KEY));
    assert_eq!(
        app.steam.calls()[..2],
        ["GetPlayerSummaries", "GetOwnedGames"]
    );
    app.does_not_see(&[FORM]);
    app.sees(&["Stores", "Last sync: now"]);
    assert_eq!(app.new_key(), "");
    app.click("menu-shelf");
    app.sees(&BOTH_GAMES);
}

/// Every reason for a new key not to be saved.
#[gpui::test]
fn a_new_key_with_a_problem_does_not_replace_the_one_there_was(cx: &mut TestAppContext) {
    let mut app = App::changing_the_key(cx);
    app.cx.simulate_input("not a key");
    app.click("save-key");
    let malformed = "That is not a Steam key. It is 32 letters and numbers, without spaces.";
    app.sees(&[FORM, malformed]);
    assert!(app.steam.calls().is_empty(), "it asks Steam for nothing");
    app.cx.simulate_input("x");
    app.does_not_see(&[malformed]);

    type Break = fn(&FakeSteam);
    let down = "Steam is not responding properly. Try again later. Your library is as it was.";
    let errors: [(&str, Break); 3] = [
        (
            "Steam rejected your key. Check it or create another one.",
            |steam| steam.answer("GetPlayerSummaries", 403, None, "<html></html>"),
        ),
        (
            "There is no connection to Steam. Check your internet. Your library is as it was.",
            |steam| steam.fail("GetPlayerSummaries", Failure::Offline),
        ),
        (down, |steam| {
            steam.answer("GetPlayerSummaries", 500, None, "")
        }),
    ];
    for (text, break_steam) in errors {
        break_steam(&app.steam);
        app.set_new_key(OTHER_KEY);
        app.click("save-key");
        app.sees(&[FORM, text]);
        assert_eq!(app.new_key(), OTHER_KEY, "it can be tried again");
        assert_eq!(app.saved_key(), saved(KEY));
    }

    app.home.update_in(&mut app.cx, |home, window, cx| {
        let (library, account) = (home.library.take().unwrap(), ACCOUNT.to_owned());
        let key = Arc::new(Key::parse(OTHER_KEY).unwrap());
        let refused = Err(std::io::Error::other("the store is locked").into());
        home.finish_saving(library, Saved { account, key }, refused, window, cx);
    });
    app.sees(&[
        FORM,
        "Completoad could not save your key on this computer, so it did not connect Steam.",
    ]);

    // The one there was still works.
    app.steam.calls();
    app.click("sync");
    assert_eq!(app.steam.calls()[0], "GetOwnedGames");
}

impl App {
    fn set_new_key(&mut self, key: &str) {
        self.home.update(&mut self.cx, |home, cx| {
            home.new_key_field
                .update(cx, |field, cx| field.set_text(key, cx));
        });
    }
}

/// The person can sync while the form is open, and what they wrote stays there.
#[gpui::test]
fn how_to_make_the_profile_public_goes_before_the_form(cx: &mut TestAppContext) {
    let mut app = App::changing_the_key(cx);
    app.cx.simulate_input("abc");
    let private = r#"{"response":{}}"#;
    app.steam.answer("GetOwnedGames", 200, None, private);
    app.click("sync");
    app.sees(&["Your profile is private"]);
    app.click("menu-shelf");
    app.click("notice-button");
    app.sees(&["Once you change it, come back here and sync.", FORM]);
    assert_eq!(app.new_key(), "abc");
    assert_eq!(
        app.buttons()[7..],
        [
            "Check the whole library",
            "Change key",
            "Sync Steam",
            "Open Steam privacy settings",
            "Save",
            "Cancel",
            "Get a key"
        ]
    );
    app.click("open-privacy");
    let opened = app.cx.platform().opened_url();
    let page = "https://steamcommunity.com/my/edit/settings";
    assert_eq!(opened.as_deref(), Some(page));

    app.click("close-key-form");
    app.does_not_see(&[FORM]);
    app.sees(&["Once you change it, come back here and sync."]);
}

#[gpui::test]
fn while_it_checks_the_new_key_it_cannot_be_changed(cx: &mut TestAppContext) {
    let mut app = App::changing_the_key(cx);
    app.set_new_key(OTHER_KEY);
    app.home.update(&mut app.cx, |home, cx| {
        home.library = None;
        home.key_form = Some(KeyForm {
            checking: true,
            problem: None,
        });
        cx.notify();
    });
    app.sees(&[FORM, "Checking your key…"]);
    for button in ["save-key", "close-key-form", "change-key", "sync"] {
        app.click(button);
    }
    app.sees(&[FORM, "Checking your key…"]);
    assert_eq!(app.new_key(), OTHER_KEY);
    assert!(app.steam.calls().is_empty());

    // It is still there if the person goes to the shelf and comes back.
    app.click("menu-shelf");
    app.sees(&BOTH_GAMES);
    app.click("menu-settings");
    app.sees(&[FORM, "Checking your key…"]);
}

impl App {
    fn background(&mut self) -> Rgba {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|_, cx| Colors::of(cx).background)
    }

    fn system_changes_to(&mut self, appearance: WindowAppearance) {
        self.home
            .update(&mut self.cx, |home, cx| home.follow(appearance, cx));
    }

    /// What the library says when the app opens again.
    pub fn saved_theme(&self) -> Theme {
        data::open_library(Some(self.folder.path()))
            .ok()
            .unwrap()
            .theme
    }
}

#[gpui::test]
fn the_theme_changes_at_once_and_stays(cx: &mut TestAppContext) {
    let light = Colors::for_appearance(WindowAppearance::Light).background;
    let dark = Colors::for_appearance(WindowAppearance::Dark).background;
    let mut app = App::connected(cx);
    app.click("menu-settings");
    app.sees(&["Appearance", "Theme", "Light", "Dark", "Same as the system"]);
    assert_eq!(app.background(), light);

    app.click("theme-dark");
    assert_eq!(app.background(), dark);
    assert_eq!(app.saved_theme(), Theme::Dark);
    let opened = data::open_library(Some(app.folder.path()));
    let (_home, mut again) = open(cx, opened, None, app.steam.clone());
    again.run_until_parked_with_frame();
    assert_eq!(again.update(|_, cx| Colors::of(cx).background), dark);

    // Only someone who chose to have the ones of the system follows it.
    app.click("theme-light");
    app.system_changes_to(WindowAppearance::Dark);
    assert_eq!(app.background(), light);
    app.click("theme-system");
    assert_eq!(app.saved_theme(), Theme::System);
    app.system_changes_to(WindowAppearance::Dark);
    assert_eq!(app.background(), dark);
    app.system_changes_to(WindowAppearance::Light);
    assert_eq!(app.background(), light);
}

#[gpui::test]
fn the_theme_is_saved_while_a_sync_works(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    let library = app
        .home
        .update(&mut app.cx, |home, _| home.library.take().unwrap());
    app.start_syncing(1, 2);
    app.click("menu-settings");
    // The last one is the one that stays.
    app.click("theme-light");
    app.click("theme-dark");
    app.sees(&["Bringing in your games"]);
    assert_eq!(app.saved_theme(), Theme::Dark);
    assert_eq!(library.theme().unwrap(), Theme::Dark);
}

#[gpui::test]
fn a_theme_that_is_not_saved_says_so(cx: &mut TestAppContext) {
    let not_saved =
        "Completoad could not save to your library. Check that there is space on the disk.";
    let mut app = App::connected(cx);
    let folder = app.home.update(&mut app.cx, |home, _| {
        home.folder
            .replace(PathBuf::from("a folder that is not there"))
    });
    app.click("menu-settings");
    app.click("theme-dark");
    app.sees(&[not_saved]);
    let dark = Colors::for_appearance(WindowAppearance::Dark).background;
    assert_eq!(app.background(), dark);

    app.home.update(&mut app.cx, |home, _| home.folder = folder);
    app.click("theme-dark");
    app.does_not_see(&[not_saved]);
    assert_eq!(app.saved_theme(), Theme::Dark);
}
