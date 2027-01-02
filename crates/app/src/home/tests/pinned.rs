//! How someone pins games and finds them in the menu. The games are made up.

use completoad_core::{
    library::Achievement,
    steam::{Finished, Progress},
};
use gpui::{px, size};

use super::{
    super::sync::Event,
    closed_menu::SWITCH,
    game::{achievement, games, unlocked},
    pinned_screen::pending,
    *,
};
use crate::covers::Place;

/// Games to finish, where each one is missing as many achievements as its number. These are pinned,
/// in this order.
pub(super) fn with_pinned(count: u32, pinned: &[u32]) -> impl FnOnce(&mut Library) {
    move |library| {
        games(count)(library);
        for id in pinned {
            library.pin(Store::Steam, &id.to_string()).unwrap();
        }
    }
}

fn to_go(id: u32) -> String {
    let s = if id == 1 { "" } else { "s" };
    format!("Game {id}, {id} achievement{s} to go")
}

impl App {
    /// The games of the menu, as a screen reader says them. They are the ones that are drawn.
    pub(super) fn pinned_in_menu(&mut self) -> Vec<String> {
        let buttons = self.buttons().into_iter();
        let games = buttons.filter(|label| label.ends_with(" to go"));
        // That is the button of the screen with all of them.
        games
            .filter(|label| !label.starts_with("Pinned, "))
            .collect()
    }

    /// Whether all of it is between the top of the window and its end.
    fn is_whole(&mut self, selector: &'static str) -> bool {
        let bounds = self.bounds(selector);
        let height = self.cx.update(|window, _| window.viewport_size().height);
        bounds.top() >= px(0.) && bounds.bottom() <= height
    }

    /// Another window, or another connection, changes the library.
    pub(super) fn other_library(&self) -> Library {
        Library::open(&self.folder.path().join("library.db")).unwrap()
    }
}

/// A sync that has the library ends with a game.
pub(super) fn finish(app: &mut App, library: &mut Library, id: u32, all: &[Achievement]) {
    let game = &listed(id)[id as usize - 1];
    library
        .finish_game(Store::Steam, game, all, Timestamp(1_700_000_000))
        .unwrap();
    let saved = library.game(Store::Steam, &id.to_string());
    app.receive(Event::Progress(Progress {
        done: 1,
        total: 4,
        finished: Some(Finished::Saved(saved.unwrap().unwrap())),
    }));
}

/// Games with a cover, where each one is missing an achievement with its icon. All of them are
/// pinned, the last one first, so the menu and the shelf do not begin with the same ones.
pub(super) fn with_images(count: u32) -> impl FnOnce(&mut Library) {
    move |library| {
        let mut games = listed(count);
        for game in &mut games {
            game.cover = Some(format!("{}/cover.png", game.store_id));
        }
        library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        for game in games.iter().rev() {
            let one = Achievement {
                icon: Some(format!("{}/icon.png", game.store_id)),
                ..pending("a")
            };
            library
                .finish_game(Store::Steam, game, &[one], NOW)
                .unwrap();
            library.pin(Store::Steam, &game.store_id).unwrap();
        }
    }
}

impl App {
    /// The images that a place asked for. The others may need some of them too.
    pub(super) fn asked_by(&mut self, place: Place) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        (self.home).read_with(&self.cx, |home, cx| home.images.read(cx).asked_by(place))
    }
}

#[track_caller]
fn has(images: &[String], some: &[&str]) {
    for one in some {
        assert!(images.iter().any(|image| image == one), "{one}: {images:?}");
    }
}

#[track_caller]
fn has_none(images: &[String], some: &[impl AsRef<str>]) {
    for one in some {
        let one = one.as_ref();
        assert!(
            !images.iter().any(|image| image == one),
            "{one}: {images:?}"
        );
    }
}

#[gpui::test]
fn the_screen_only_has_the_images_that_are_seen(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_images(40));
    app.cx.simulate_resize(size(px(960.), px(640.)));
    assert!(app.asked_by(Place::Pinned).is_empty());
    let (first, last) = (
        ["40/cover.png", "40/icon.png"],
        ["1/cover.png", "1/icon.png"],
    );

    app.click("menu-pinned");
    let asked = app.asked_by(Place::Pinned);
    has(&asked, &first);
    has_none(&asked, &last);
    has(&app.images(), &first);

    app.scroll_pinned_to(crate::rows::Move::End);
    let asked = app.asked_by(Place::Pinned);
    has(&asked, &last);
    has_none(&asked, &first);
    has(&app.images(), &last);
    has_none(&app.images(), &["40/icon.png"]);

    // Someone who comes back from a game finds them there.
    app.click("pinned-1");
    assert_eq!(app.asked_by(Place::Pinned), asked);
    app.click("back");
    for through in ["pinned-1", "menu-pinned"] {
        for leave in ["menu-shelf", "menu-settings"] {
            app.click("menu-pinned");
            app.scroll_pinned_to(crate::rows::Move::End);
            app.click(through);
            has(&app.images(), &["1/icon.png"]);
            app.click(leave);
            let case = format!("{through} {leave}");
            assert!(app.asked_by(Place::Pinned).is_empty(), "{case}");
            let icons = app
                .images()
                .into_iter()
                .filter(|one| one.ends_with("icon.png"));
            assert_eq!(icons.count(), 0, "{case}");
        }
    }
}

#[gpui::test]
fn the_menu_only_has_the_covers_of_its_list(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_images(60));
    app.cx.simulate_resize(size(px(960.), px(640.)));
    let asked = app.asked_by(Place::Menu);
    has(&asked, &["60/cover.png"]);
    has_none(&asked, &["1/cover.png", "60/icon.png"]);

    // The shelf has its own ones, and it is not in front of the menu.
    let shelf = app.asked_by(Place::Shelf);
    let only_there = asked.iter().filter(|one| !shelf.contains(one));
    let only_there: Vec<_> = only_there.map(String::as_str).collect();
    assert!(!only_there.is_empty());
    has(&app.images(), &only_there);

    app.press(SWITCH);
    assert!(app.asked_by(Place::Menu).is_empty());
    has_none(&app.images(), &only_there);
    app.press(SWITCH);
    assert_eq!(app.asked_by(Place::Menu), asked);
    has(&app.images(), &only_there);

    app.home.update(&mut app.cx, |home, cx| {
        home.menu_list.scroll_to_end();
        cx.notify();
    });
    let now = app.asked_by(Place::Menu);
    has(&now, &["1/cover.png"]);
    has_none(&now, &["60/cover.png"]);
}

#[gpui::test]
fn a_game_is_pinned_from_its_screen(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[]));
    app.sees(&["Pinned games", "None yet."]);
    app.click("cover-steam-2");
    app.click("pin");
    app.sees(&["Unpin"]);
    app.does_not_see(&["Pin", "None yet."]);
    assert_eq!(app.pinned_in_menu(), [to_go(2)]);

    app.press("escape");
    app.click("cover-steam-1");
    // It is the one after the way back.
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    app.press("enter");
    assert_eq!(app.focused().as_deref(), Some("Unpin"));
    assert_eq!(app.pinned_in_menu(), [to_go(2), to_go(1)]);

    // It lasts.
    app.open_again();
    assert_eq!(app.pinned_in_menu(), [to_go(2), to_go(1)]);
    app.click("menu-game-2");
    app.press("tab");
    app.press("space");
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    assert_eq!(app.pinned_in_menu(), [to_go(1)]);
}

#[gpui::test]
fn two_quick_clicks_leave_the_game_as_it_was(cx: &mut TestAppContext) {
    for (pinned, button) in [(&[][..], "Pin"), (&[2][..], "Unpin")] {
        let mut app = App::open(cx, Some(KEY), with_pinned(3, pinned));
        let before = app.pinned_in_menu();
        app.click("cover-steam-2");
        // Nothing is drawn or saved between them.
        app.cx.run_until_parked_with_frame();
        let at = app.cx.debug_bounds("pin").unwrap().center();
        app.cx.update(|window, cx| {
            for _ in 0..2 {
                let down = gpui::MouseDownEvent {
                    position: at,
                    button: gpui::MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                };
                let up = gpui::MouseUpEvent {
                    position: at,
                    button: gpui::MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                };
                window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx);
                window.dispatch_event(gpui::PlatformInput::MouseUp(up), cx);
            }
        });
        app.sees(&[button]);
        assert_eq!(app.pinned_in_menu(), before);
        let library = app.other_library();
        assert_eq!(
            Pinned::read(&library).unwrap().games.len(),
            pinned.len(),
            "{button}"
        );
    }
}

#[gpui::test]
fn a_game_that_cannot_be_saved_is_not_pinned(cx: &mut TestAppContext) {
    let not_saved = "Completoad could not save to your library. Check that there is space on the \
                     disk.";
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[]));
    app.click("cover-steam-2");
    let folder = app.cannot_save();
    app.click("pin");
    app.sees(&["Pin", not_saved]);
    app.does_not_see(&["Unpin"]);
    assert_eq!(app.pinned_in_menu(), Vec::<String>::new());

    app.home
        .update(&mut app.cx, |home, _| home.folder = folder.clone());
    app.click("pin");
    app.sees(&["Unpin"]);
    app.does_not_see(&[not_saved]);
    app.cannot_save();
    app.click("pin");
    app.sees(&["Unpin", not_saved]);

    // It is not there the next time.
    app.home.update(&mut app.cx, |home, _| home.folder = folder);
    app.press("escape");
    app.click("cover-steam-2");
    app.sees(&["Unpin"]);
    app.does_not_see(&[not_saved]);
    assert_eq!(app.pinned_in_menu(), [to_go(2)]);
}

#[gpui::test]
fn the_menu_opens_the_pinned_games(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[3, 1]));
    app.click("menu-game-1");
    app.sees(&["Game 1", "0 of 1", "Unpin"]);
    let detail = app.detail();
    assert!(detail.is_some());
    // It is already open.
    app.click("menu-game-1");
    assert_eq!(app.detail(), detail);
    app.click("menu-game-3");
    assert_ne!(app.detail(), detail);
    app.sees(&["Game 3", "0 of 3"]);

    // It says which one is open.
    let current = app.cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let nodes = tree.nodes.iter().map(|(_, node)| node);
        let current = nodes.filter(|node| node.is_selected() == Some(true));
        let labels = current.filter_map(|node| node.label().map(str::to_owned));
        labels.collect::<Vec<_>>()
    });
    assert_eq!(current, [to_go(3)]);
}

/// The smallest window, with a notice and more pinned games than the ones that fit.
fn with_a_full_menu(cx: &mut TestAppContext) -> App {
    let mut app = App::open(cx, Some(KEY), |library| {
        with_pinned(17, &(1..=15).collect::<Vec<_>>())(library);
        let games = listed(17);
        library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        for (index, game) in games.iter().enumerate().skip(1) {
            let all: Vec<_> = (0..=index)
                .map(|one| achievement(&one.to_string()))
                .collect();
            library
                .finish_game(Store::Steam, game, &all, Timestamp(1_700_000_000))
                .unwrap();
        }
        library.leave_incomplete(Store::Steam, "1", NOW).unwrap();
    });
    app.cx.simulate_resize(size(px(960.), px(640.)));
    app.sees(&["1 incomplete game"]);
    app
}

const BOTTOM: [&str; 4] = ["notice-button", "notice-hide", "menu-sync", "menu-settings"];

#[gpui::test]
fn the_list_of_the_menu_scrolls_and_the_rest_stays(cx: &mut TestAppContext) {
    let mut app = with_a_full_menu(cx);
    let bottom = BOTTOM.map(|button| app.bounds(button));
    for button in BOTTOM {
        assert!(app.is_whole(button), "{button}");
    }
    let seen = app.pinned_in_menu();
    assert!(seen.len() < 15, "{seen:?}");
    assert_eq!(seen[0], to_go(1));

    app.press("end");
    app.click("cover-steam-16");
    app.click("pin");
    let seen = app.pinned_in_menu();
    assert_eq!(seen.last(), Some(&to_go(16)), "{seen:?}");
    let last = app.bounds("menu-game-16");
    assert!(last.bottom() <= bottom[0].top(), "{last:?}");
    assert_eq!(BOTTOM.map(|button| app.bounds(button)), bottom);

    // The ones before are still there.
    app.click("pin");
    let seen = app.pinned_in_menu();
    assert_eq!(seen.last(), Some(&to_go(15)), "{seen:?}");
    assert_eq!(BOTTOM.map(|button| app.bounds(button)), bottom);
}

#[gpui::test]
fn the_keyboard_reaches_every_pinned_game(cx: &mut TestAppContext) {
    let mut app = with_a_full_menu(cx);
    // Close the menu, Search, Shelf, Pinned.
    app.press("tab tab tab tab");
    let screen = "Pinned, 120 achievements to go";
    assert_eq!(app.focused().as_deref(), Some(screen));
    let is_seen = |app: &mut App, id: u32| {
        assert_eq!(app.focused(), Some(to_go(id)));
        let row = app.bounds(format!("menu-game-{id}").leak());
        let notice = app.bounds("notice-button");
        let pinned = app.bounds("menu-pinned");
        assert!(row.top() > pinned.bottom(), "{id}: {row:?}");
        assert!(row.bottom() < notice.top(), "{id}: {row:?}");
    };
    for id in 1..=15 {
        app.press("tab");
        is_seen(&mut app, id);
    }
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Try again"));
    for id in (1..=15).rev() {
        app.press("shift-tab");
        is_seen(&mut app, id);
    }
    app.press("shift-tab");
    assert_eq!(app.focused().as_deref(), Some(screen));

    // The ones that nobody sees are not the next ones.
    app.home.update(&mut app.cx, |home, cx| {
        home.menu_list.scroll_to_end();
        cx.notify();
    });
    let drawn = app.pinned_in_menu();
    assert_ne!(drawn[0], to_go(1));
    app.press("tab");
    is_seen(&mut app, 1);
}

#[gpui::test]
fn a_game_can_be_pinned_while_a_sync_works(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[3]));
    app.click("cover-steam-2");
    let mut library = app.start_sync();
    app.click("pin");
    assert_eq!(app.pinned_in_menu(), [to_go(3), to_go(2)]);

    // The sync ends with both, and the menu says what is left.
    let all = [unlocked("0"), achievement("1"), achievement("2")];
    finish(&mut app, &mut library, 3, &all);
    let now = ["Game 3, 2 achievements to go".to_owned(), to_go(2)];
    assert_eq!(app.pinned_in_menu(), now);

    // One that is complete is not pinned anymore, and the focus goes back.
    assert_eq!(app.focused().as_deref(), Some("Unpin"));
    finish(&mut app, &mut library, 2, &[unlocked("0"), unlocked("1")]);
    assert_eq!(app.pinned_in_menu(), now[..1]);
    app.does_not_see(&["Pin", "Unpin"]);
    assert_eq!(app.focused().as_deref(), Some("Shelf"));
    app.press("escape");
    assert_eq!(app.detail(), None, "Escape goes back");
}

/// What a sync read before the person pinned a game does not take it out.
#[gpui::test]
fn the_end_of_a_sync_keeps_what_was_pinned_meanwhile(cx: &mut TestAppContext) {
    let mut app = App::connected(cx);
    app.steam.plays();
    app.click("cover-steam-2");
    app.meanwhile("GetPlayerAchievements 2", |app| app.click("pin"));
    app.click("menu-sync");
    app.it_happened();
    let pinned = ["Pond Racer, 1 achievement to go"];
    assert_eq!(app.pinned_in_menu(), pinned);
    app.sees(&["Unpin"]);
    app.open_again();
    assert_eq!(app.pinned_in_menu(), pinned);
}

#[gpui::test]
fn the_button_to_pin_keeps_the_focus_when_nobody_sees_it(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(60, &[]));
    app.press("end");
    app.click("cover-steam-59");
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    app.press("end");
    assert!(!app.is_in_sight("pin"));
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    for width in [1_200., 960.] {
        app.cx.simulate_resize(size(px(width), px(640.)));
        assert_eq!(app.focused().as_deref(), Some("Pin"), "{width}");
    }
    app.press("home");
    assert!(app.is_in_sight("pin"));
    assert_eq!(app.focused().as_deref(), Some("Pin"));
    app.press("end");
    app.press("enter");
    assert_eq!(app.focused().as_deref(), Some("Unpin"));
}
