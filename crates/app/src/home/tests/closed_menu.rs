//! The menu when it is closed: its icons, what each one says, its dot and the notice that opens
//! beside it. The games are made up.

use completoad_core::{
    library::{self, Achievement},
    steam::Failure,
};
use gpui::{Bounds, Modifiers, point, px, size};

use super::{
    super::{menu, sync::Syncing},
    alone::{LIST, OFFLINE, on_its_own, up_to_date},
    game::unlocked,
    notices::NOT_SAVED,
    pinned::with_pinned,
    pinned_screen::{all_pending, pending},
    *,
};

pub(super) const SWITCH: &str = if cfg!(target_os = "macos") {
    "cmd-b"
} else {
    "ctrl-b"
};
const OPEN_MENU: &str = if cfg!(target_os = "macos") {
    "Open the menu (⌘ B)"
} else {
    "Open the menu (Ctrl B)"
};
const SEARCH: &str = if cfg!(target_os = "macos") {
    "Search (⌘ K)"
} else {
    "Search (Ctrl K)"
};
const JUST_NOW: &str = "Sync (last time: now)";
const INCOMPLETE: &str = "1 incomplete game";

/// The library as `prepare` leaves it, with the menu closed.
fn closed(prepare: impl FnOnce(&mut Library)) -> impl FnOnce(&mut Library) {
    |library| {
        library.save_menu_is_open(false).unwrap();
        prepare(library);
    }
}

fn one_incomplete(steam: &FakeSteam) {
    steam.answer("GetPlayerAchievements 2", 200, None, "");
}

impl App {
    fn menu_is_open(&mut self) -> bool {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|_, cx| menu::is_open(cx))
    }

    /// Whether the name of a button is written beside it.
    pub(super) fn is_named(&mut self, name: &str) -> bool {
        self.cx.run_until_parked_with_frame();
        let selector = format!("name {name}").leak();
        self.cx.debug_bounds(selector).is_some()
    }

    pub(super) fn point_at(&mut self, selector: &'static str) {
        let at = self.bounds(selector).center();
        self.move_cursor_to(at);
    }

    fn move_cursor_to(&mut self, at: gpui::Point<gpui::Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.run_until_parked_with_frame();
    }

    /// Where the cursor is on top of nothing.
    fn point_away(&mut self) {
        self.move_cursor_to(point(px(700.), px(620.)));
    }

    /// Whether the dot of the icon to sync says that there is a problem. `None` without a dot.
    pub(super) fn dot(&mut self) -> Option<bool> {
        let dots = [("menu-dot", false), ("menu-dot-error", true)];
        let mut dots = dots.into_iter().filter(|(dot, _)| self.is_drawn(dot));
        dots.next().map(|(_, is_error)| is_error)
    }

    fn notice_is_beside(&mut self) -> bool {
        self.is_drawn("floating-notice")
    }
}

#[gpui::test]
fn the_menu_closes_and_opens_in_every_screen(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[1, 2]));
    for (button, label) in [
        ("menu-shelf", "Shelf"),
        ("menu-pinned", "Pinned, 3 achievements to go"),
        ("menu-settings", "Settings"),
        // It is in the list, which the closed menu does not have.
        ("menu-game-2", "Game 2, 2 achievements to go"),
    ] {
        app.click(button);
        app.focus_on(label);
        for (is_open, name) in [(false, OPEN_MENU), (true, CLOSE_MENU)] {
            app.press(SWITCH);
            assert_eq!(app.menu_is_open(), is_open, "{button}");
            assert_eq!(app.focused().as_deref(), Some(name), "{button}");
        }

        // The focus is in the screen.
        app.press("shift-tab");
        let focused = app.focused();
        assert!(focused.is_some(), "{button}");
        for is_open in [false, true] {
            app.press(SWITCH);
            assert_eq!(app.menu_is_open(), is_open, "{button}");
            assert_eq!(app.focused(), focused, "{button}");
        }

        for is_open in [false, true] {
            app.click("menu-switch");
            assert_eq!(app.menu_is_open(), is_open, "{button}");
        }
    }
}

#[gpui::test]
fn the_menu_does_not_touch_what_the_person_writes(cx: &mut TestAppContext) {
    let mut app = App::changing_the_key(cx);
    app.cx.simulate_input("abc");
    let focused = app.focused();
    app.press(SWITCH);
    assert!(!app.menu_is_open());
    assert_eq!(app.focused(), focused);
    app.cx.simulate_input("d");
    assert_eq!(app.new_key(), "abcd");
}

#[gpui::test]
fn the_menu_stays_as_it_is_where_nobody_sees_it(cx: &mut TestAppContext) {
    let mut app = App::connecting(cx);
    app.press(SWITCH);
    assert!(app.menu_is_open());

    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[]));
    app.look_for("game 1");
    app.press(SWITCH);
    assert!(app.menu_is_open());
    app.press("enter");
    assert!(app.detail().is_some(), "the search is still the same one");
}

#[gpui::test]
fn the_menu_opens_as_the_person_left_it(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[1]));
    assert!(app.menu_is_open());
    for is_open in [false, true] {
        app.press(SWITCH);
        app.open_again();
        assert_eq!(app.menu_is_open(), is_open);
    }

    // If it is not saved, it lasts until the app closes, and there is no reason to say it.
    app.cannot_save();
    app.press(SWITCH);
    assert!(!app.menu_is_open());
    assert_eq!(app.dot(), None);
    app.open_again();
    assert!(app.menu_is_open());
}

/// On Windows the top of the button is as high as the title bar, which would take its clicks. In the
/// tests of Linux the system draws that bar, and there is nothing to look at.
#[cfg(not(target_os = "linux"))]
#[gpui::test]
fn the_title_bar_leaves_the_button_of_the_menu_out(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), with_pinned(3, &[1]));
    app.cx.run_until_parked_with_frame();
    for is_open in [true, false] {
        let button = app.bounds("menu-switch");
        let mut areas = Vec::new();
        for part in ["whole", "before", "above", "after"] {
            let selector = format!("title-bar-{part}").leak();
            areas.extend(app.cx.debug_bounds(selector));
        }
        assert!(!areas.is_empty(), "{is_open}");
        for area in &areas {
            assert!(!area.intersects(&button), "{is_open}: {area:?} {button:?}");
        }
        // The window still moves from anywhere else.
        for (x, y) in [(2, 30), (230, 2), (300, 2), (300, 30)] {
            let place = point(px(x as f32), px(y as f32));
            let moves = areas.iter().any(|area| area.contains(&place));
            assert!(moves, "{is_open}: {place:?}");
        }
        app.press(SWITCH);
    }
}

#[gpui::test]
fn the_closed_menu_has_the_same_buttons_without_the_list(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), closed(with_pinned(3, &[1, 2])));
    let pinned = "Pinned, 3 achievements to go";
    let icons = [OPEN_MENU, SEARCH, "Shelf", pinned, "Sync", "Settings"];
    assert_eq!(app.buttons(), icons);
    app.does_not_see(&["Pinned games"]);

    // The keyboard goes through them in the same order, and then to the screen.
    for icon in icons {
        app.press("tab");
        assert_eq!(app.focused().as_deref(), Some(icon));
        let name = if icon == "Sync" { JUST_NOW } else { icon };
        assert!(app.is_named(name), "{name}");
    }
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Game 1, 0 of 1"));

    for (icon, name, seen) in [
        ("menu-pinned", pinned, "3 achievements to finish 2 games"),
        ("menu-settings", "Settings", "Stores"),
        ("menu-shelf", "Shelf", "Not started 3"),
    ] {
        app.click(icon);
        app.sees(&[seen]);
        assert!(!app.menu_is_open());
        let is_button = |node: &gpui::accesskit::Node| node.role() == Role::Button;
        let current = app.labels(|node| is_button(node) && node.is_selected() == Some(true));
        assert_eq!(current, [name]);
    }
    app.click("menu-search");
    app.press("escape");
    assert_eq!(app.focused().as_deref(), Some(SEARCH));
}

#[gpui::test]
fn each_icon_says_its_name_under_the_cursor(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), closed(with_pinned(3, &[1, 2])));
    for (icon, name) in [
        ("menu-switch", OPEN_MENU),
        ("menu-search", SEARCH),
        ("menu-shelf", "Shelf"),
        ("menu-pinned", "Pinned, 3 achievements to go"),
        ("menu-sync", JUST_NOW),
        ("menu-settings", "Settings"),
    ] {
        app.point_at(icon);
        assert!(app.is_named(name), "{name}");
        let (icon, name) = (app.bounds(icon), app.bounds(format!("name {name}").leak()));
        assert_eq!(name.left(), icon.right() + px(14.));
        assert!((name.center().y - icon.center().y).abs() < px(1.));
    }
    // Only one at a time.
    assert!(!app.is_named(JUST_NOW));

    // Who presses it with the mouse does not want to read it.
    app.click("menu-settings");
    app.point_away();
    assert_eq!(app.focused().as_deref(), Some("Settings"));
    assert!(!app.is_named("Settings"));

    // The open menu already says them, except for the button without any words.
    app.press(SWITCH);
    app.point_at("menu-shelf");
    assert!(!app.is_named("Shelf"));
    app.point_at("menu-switch");
    assert!(app.is_named(CLOSE_MENU));
}

/// What is under the cursor can go away before the cursor does.
#[gpui::test]
fn no_name_stays_after_its_icon(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), closed(with_pinned(3, &[1])));
    // A screen reader does not use the keyboard, which also forgets the cursor.
    let switch = |app: &mut App| {
        let home = app.home.clone();
        app.cx.update(|window, cx| {
            home.update(cx, |home, cx| home.switch_menu(window, cx));
        });
        app.cx.run_until_parked_with_frame();
    };
    app.point_at("menu-shelf");
    assert!(app.is_named("Shelf"));
    switch(&mut app);
    app.point_away();
    switch(&mut app);
    assert!(!app.is_named("Shelf"));
}

/// What the icon says in Spanish and in English, and whether its dot is the one of a problem.
fn says(app: &mut App, name: &str, dot: Option<bool>) {
    app.point_at("menu-sync");
    assert!(app.is_named(name), "{name}");
    assert_eq!(app.dot(), dot, "{name}");
    app.point_away();
}

#[gpui::test]
fn the_icon_to_sync_says_what_is_going_on(cx: &mut TestAppContext) {
    let say = [
        [
            "Sincronizar (última vez: hace 12 min)",
            "Sincronizar",
            "Sincronizando",
            "Sincronizando, 9 de 17",
            "Sincronizando, 1,128 de 8,204",
            "Conectar una tienda",
            "Ajustes",
        ],
        [
            "Sync (last time: 12 min ago)",
            "Sync",
            "Syncing",
            "Syncing, 9 of 17",
            "Syncing, 1,128 of 8,204",
            "Connect a store",
            "Settings",
        ],
    ];
    // Nobody knows when the last sync was.
    let saved = |library: &mut Library| {
        library.save_game(Store::Steam, "1", "Game 1").unwrap();
    };
    let mut app = App::open(cx, None, closed(|_| {}));
    says(&mut app, "Connect a store", None);
    for (tag, texts) in ["es", "en"].into_iter().zip(say) {
        let [last, sync, syncing, check, first, connect, settings] = texts;
        let mut app = App::open_in(tag, cx, Some(KEY), closed(saved));
        says(&mut app, sync, None);
        app.click("menu-sync");
        assert_eq!(app.steam.calls()[0], LIST);

        app.minutes_pass(12);
        says(&mut app, last, None);
        // The time changes, so a screen reader does not say it with the name.
        assert!(app.buttons().contains(&sync.to_owned()));

        for (is_check, progress, name) in [
            (false, None, syncing),
            (false, Some((1, 2)), syncing),
            (true, None, syncing),
            (true, Some((9, 17)), check),
        ] {
            app.home.update(&mut app.cx, |home, cx| {
                home.syncing = Some(Syncing {
                    is_check,
                    progress,
                    ..Syncing::default()
                });
                cx.notify();
            });
            says(&mut app, name, None);
            app.click("menu-sync");
            assert!(!app.notice_is_beside());
        }
        app.start_syncing(1_128, 8_204);
        says(&mut app, first, None);
        app.pause(30);
        says(&mut app, first, None);

        let off = |library: &mut Library| library.save_uses(Store::Steam, false).unwrap();
        let mut app = App::open_in(tag, cx, Some(KEY), closed(off));
        says(&mut app, connect, None);
        app.click("menu-sync");
        let chosen = app.labels(|node| node.is_selected() == Some(true));
        assert!(chosen.contains(&settings.to_owned()), "{chosen:?}");
    }
}

#[gpui::test]
fn the_dot_says_that_there_is_something_to_tell(cx: &mut TestAppContext) {
    for (tag, incomplete, not_saved) in [
        ("es", "1 juego incompleto", "No se pudo guardar"),
        ("en", INCOMPLETE, NOT_SAVED[0]),
    ] {
        let mut app = App::synced(tag, cx);
        app.press(SWITCH);
        assert_eq!(app.dot(), None);
        app.sync_with(one_incomplete);
        says(&mut app, incomplete, Some(false));
        app.stop_with(library::Error::AchievementsMissing.into(), false);
        says(&mut app, not_saved, Some(true));

        // The notice is the same one of the open menu, and it is not there twice.
        app.does_not_see(&[incomplete]);
        app.press(SWITCH);
        app.sees(&[not_saved]);
        assert_eq!(app.dot(), None);
    }
}

#[gpui::test]
fn the_dot_does_not_blink_while_the_app_tries_without_internet(cx: &mut TestAppContext) {
    let mut app = App::open(
        cx,
        Some(KEY),
        closed(|library| {
            up_to_date(library);
            on_its_own(library);
        }),
    );
    app.steam.fail(LIST, Failure::Offline);
    app.minutes_pass(31);
    says(&mut app, OFFLINE, Some(false));
    app.meanwhile(LIST, |app| says(app, OFFLINE, Some(false)));
    app.minutes_pass(5);
    app.it_happened();
}

#[gpui::test]
fn the_notice_opens_beside_the_closed_menu(cx: &mut TestAppContext) {
    let mut app = App::synced("en", cx);
    app.press(SWITCH);
    app.sync_with(one_incomplete);
    app.click("cover-steam-2");
    let is_closed = |app: &mut App| {
        assert!(!app.notice_is_beside());
        app.does_not_see(&["Hide"]);
        assert!(app.detail().is_some(), "the game is still open");
    };
    is_closed(&mut app);

    // It opens with the focus in its button, and it covers the names of the icons.
    app.click("menu-sync");
    assert!(app.notice_is_beside());
    app.sees(&[INCOMPLETE]);
    assert_eq!(app.focused().as_deref(), Some("Try again"));
    assert!(!app.is_named(INCOMPLETE));
    let (notice, icon) = (app.bounds("floating-notice"), app.bounds("menu-sync"));
    let window = app.cx.update(|window, _| window.viewport_size());
    assert_eq!(
        notice.left() - app.cx.update(|_, cx| menu::menu_width(cx)),
        px(10.)
    );
    assert_eq!(window.height - notice.bottom(), px(12.));
    assert_eq!(notice.size.width, px(248.));
    assert!(icon.right() < notice.left());

    // The first Escape is for the notice, and the next one for the game.
    app.press("escape");
    is_closed(&mut app);
    assert_eq!(app.focused().as_deref(), Some(INCOMPLETE));
    app.press("enter");
    assert!(app.notice_is_beside());
    app.press("escape escape");
    assert!(app.detail().is_none());

    // Another press in the icon closes it, and it does not open again.
    app.click("cover-steam-2");
    app.click("menu-sync");
    assert!(app.notice_is_beside());
    app.click("menu-sync");
    is_closed(&mut app);
    assert_eq!(app.focused().as_deref(), Some(INCOMPLETE));
    app.click("menu-sync");
    assert!(app.notice_is_beside());

    // A press in the notice does not close it, and one anywhere else does.
    let inside = app.bounds("floating-notice").origin + point(px(4.), px(4.));
    app.cx.simulate_click(inside, Modifiers::default());
    assert!(app.notice_is_beside());
    app.cx
        .simulate_click(point(px(700.), px(620.)), Modifiers::default());
    is_closed(&mut app);

    // So does what takes its place.
    app.click("menu-sync");
    app.press(SWITCH);
    assert!(!app.notice_is_beside());
    assert_eq!(app.focused().as_deref(), Some(CLOSE_MENU));
    app.press(SWITCH);
    assert!(!app.notice_is_beside());
    app.click("menu-sync");
    app.look_for("pond");
    assert!(!app.notice_is_beside());
    app.press("escape");
    assert_eq!(app.focused().as_deref(), Some(INCOMPLETE));
}

#[gpui::test]
fn the_buttons_of_the_notice_do_the_same_beside_the_menu(cx: &mut TestAppContext) {
    let mut app = App::synced("en", cx);
    app.press(SWITCH);
    app.sync_with(one_incomplete);

    // It works, and the focus goes to the icon even if it has nothing to do for now.
    app.click("menu-sync");
    app.meanwhile(LIST, |app| {
        assert!(!app.notice_is_beside());
        assert_eq!(app.focused().as_deref(), Some("Syncing"));
    });
    app.press("enter");
    app.it_happened();
    assert_eq!(app.steam.calls()[0], LIST);
    assert_eq!(app.focused().as_deref(), Some(INCOMPLETE));

    app.click("menu-sync");
    app.press("tab");
    assert_eq!(app.focused().as_deref(), Some("Hide"));
    app.press("enter");
    assert!(!app.notice_is_beside());
    assert_eq!(app.dot(), None);
    assert_eq!(app.focused().as_deref(), Some("Sync"));
    app.open_again();
    assert_eq!(app.dot(), None);

    // One that goes to another screen leaves the focus where the person has something to do.
    app.steam.answer(LIST, 403, None, "");
    app.click("menu-sync");
    assert_eq!(app.dot(), Some(true));
    app.click("menu-sync");
    app.click("notice-button");
    assert!(!app.notice_is_beside());
    app.sees(&["New Steam key"]);
    assert_eq!(app.focused().as_deref(), Some("New Steam key"));
    assert!(!app.menu_is_open());
}

#[gpui::test]
fn the_notice_beside_the_menu_follows_what_happens(cx: &mut TestAppContext) {
    let mut app = App::synced("en", cx);
    app.press(SWITCH);
    app.sync_with(one_incomplete);
    app.click("menu-sync");

    // There is something else to tell.
    app.stop_with(library::Error::AchievementsMissing.into(), false);
    assert!(app.notice_is_beside());
    app.sees(&[NOT_SAVED[0]]);
    assert_eq!(app.focused().as_deref(), Some("Try again"));

    // There is nothing to tell.
    app.home.update(&mut app.cx, |home, cx| {
        home.stopped = None;
        home.last_sync.incomplete = 0;
        cx.notify();
    });
    assert!(!app.notice_is_beside());
    assert_eq!(app.focused().as_deref(), Some("Sync"));
    app.sync_with(one_incomplete);
    assert!(!app.notice_is_beside(), "it does not open alone");

    // The focus was somewhere else.
    app.click("menu-sync");
    app.press("tab tab tab");
    let focused = app.focused();
    app.home.update(&mut app.cx, |home, cx| {
        home.last_sync.incomplete = 0;
        cx.notify();
    });
    assert!(!app.notice_is_beside());
    assert_eq!(app.focused(), focused);
}

/// The icon does not sync directly, so the notice has to.
#[gpui::test]
fn without_internet_the_notice_beside_the_menu_can_sync(cx: &mut TestAppContext) {
    for (tag, offline, sync) in [
        ("es", "Sin internet", "Sincronizar"),
        ("en", OFFLINE, "Sync"),
    ] {
        let mut app = App::synced(tag, cx);
        app.sync_with(|steam| steam.fail(LIST, Failure::Offline));
        app.sees(&[offline]);
        assert!(!app.is_drawn("notice-button"));

        app.press(SWITCH);
        app.click("menu-sync");
        assert!(app.steam.calls().is_empty());
        assert_eq!(app.focused().as_deref(), Some(sync));
        app.steam.plays();
        app.click("notice-button");
        assert_eq!(app.steam.calls()[0], LIST);
    }
}

#[gpui::test]
fn what_the_person_sees_stays_when_the_menu_changes(cx: &mut TestAppContext) {
    let mut app = App::open(cx, Some(KEY), |library| {
        let listed = listed(80);
        library.start_sync(Store::Steam, ACCOUNT, &listed).unwrap();
        let long = (0..400).map(|id| unlocked(&format!("{id:03}")));
        let long: Vec<_> = long.chain(all_pending(300)).collect();
        for game in &listed[1..] {
            let all = [pending("a")];
            library.finish_game(Store::Steam, game, &all, NOW).unwrap();
        }
        let long: Vec<_> = (long.into_iter().enumerate())
            .map(|(index, one)| Achievement {
                store_id: format!("{index:03}"),
                ..one
            })
            .collect();
        library
            .finish_game(Store::Steam, &listed[0], &long, NOW)
            .unwrap();
        library.pin(Store::Steam, "1").unwrap();
    });

    app.cx.simulate_resize(size(px(1_100.), px(640.)));
    app.click("menu-pinned");
    app.click("pinned-more-1");
    let covers: Vec<_> = (1..=80).map(|id| format!("cover-steam-{id}")).collect();
    let missing = (400..700).map(|id| format!("pinned-1-{id}")).collect();
    let unlocked = (0..400).map(|id| format!("unlocked-{id:03}")).collect();
    for (screen, things, keys) in [
        ("menu-shelf", covers, "pagedown pagedown pagedown"),
        ("menu-pinned", missing, "pageup pageup pageup"),
        ("menu-game-1", unlocked, "end pageup"),
    ] {
        app.click(screen);
        let places = |app: &mut App| -> Vec<(&'static str, Bounds<gpui::Pixels>)> {
            app.cx.run_until_parked_with_frame();
            let things = things.iter().map(|thing| &*thing.clone().leak());
            let seen = things.filter_map(|one| Some((one, app.cx.debug_bounds(one)?)));
            let mut seen: Vec<_> = seen
                .filter(|(_, at)| at.top() >= px(36.) && at.bottom() <= px(640.))
                .collect();
            seen.sort_by_key(|(_, at)| (at.top(), at.left()));
            seen
        };
        let columns = |seen: &[(&str, Bounds<gpui::Pixels>)]| {
            let row = seen.iter().filter(|(_, at)| at.top() == seen[0].1.top());
            row.count()
        };
        app.press(keys);

        let before = places(&mut app);
        assert!(before.len() > 1, "{screen}: {before:?}");
        for end in [things.first(), things.last()] {
            let is_end = |(one, _): &(&str, _)| Some(*one) == end.map(|end| &**end);
            assert!(!before.iter().any(is_end), "{screen}: it is not halfway");
        }
        for _ in 0..2 {
            let now = places(&mut app);
            app.press(SWITCH);
            let after = places(&mut app);
            // With other columns, its row can begin above, where some of it is hidden.
            let (first, _) = before[0];
            let at = app.cx.debug_bounds(first);
            assert!(
                at.is_some_and(|at| at.bottom() > px(0.) && at.top() < px(640.)),
                "{screen}: {first} {at:?}"
            );
            assert_ne!(columns(&now), columns(&after), "{screen}");
        }
    }
}
