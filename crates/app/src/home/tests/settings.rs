//! Changing the key from Settings.

use super::*;

const FORM: &str = "New Steam key";

impl App {
    /// With a key and both games, in the form to change the key.
    fn changing_the_key(cx: &mut TestAppContext) -> Self {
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
    app.sees(&["Stores", "Steam", "Connected."]);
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
    app.sees(&["Stores", "Connected."]);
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
