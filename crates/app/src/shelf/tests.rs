//! How the games are arranged, and what stays in its place when they change.

use std::{cell::RefCell, sync::Arc};

use completoad_core::{
    covers::{Download, Downloaded, Picture},
    library::{Achievement, Details, Library, ListedGame, Progress, Timestamp},
};
use gpui::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, size,
};
use tempfile::TempDir;

use super::*;
use crate::scrollbar::Track;

impl ShelfView {
    /// The names, in the order of the shelf.
    pub fn games(&self) -> Vec<String> {
        let sections = self.shelf.sections().into_iter();
        let games = sections.flat_map(|section| section.games);
        games.map(|game| game.name).collect()
    }

    /// The names in the first row that is seen, and how much of it is hidden above.
    pub fn first_row(&self) -> (Vec<String>, Pixels) {
        let top = self.list.logical_scroll_top();
        (names(&self.rows[top.item_ix]), top.offset_in_item)
    }
}

fn names(row: &Row) -> Vec<String> {
    match row {
        Row::Heading { .. } => Vec::new(),
        Row::Games { games, .. } => games.iter().map(|game| game.name.clone()).collect(),
    }
}

/// No game has a cover here.
struct NoServer;

impl Download for NoServer {
    fn download(&self, picture: &Picture, _: Option<Timestamp>) -> Downloaded {
        panic!("nobody expected {picture:?}");
    }
}

/// A window that only has the shelf.
struct App {
    shelf: Entity<ShelfView>,
    /// The names of the games that the person opened.
    opened: Rc<RefCell<Vec<String>>>,
    library: Library,
    cx: VisualTestContext,
    _folder: TempDir,
}

impl App {
    fn new(cx: &mut TestAppContext, prepare: impl FnOnce(&mut Library)) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut library = Library::open(&folder.path().join("library.db")).unwrap();
        prepare(&mut library);
        let games = Shelf::read(&library).unwrap();
        let (shelf, mut cx) = cx.add_window_view(|_, cx| {
            cx.set_global(Colors::for_appearance(gpui::WindowAppearance::Light));
            let images = cx.new(|_| CoverImages::new(Arc::new(NoServer)));
            let mut shelf = ShelfView::new(Rc::new(Texts::for_tag("en")), images, cx);
            shelf.set(games, cx);
            shelf
        });
        let opened = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let opened = opened.clone();
            cx.subscribe(&shelf, move |_, Open(game), _| {
                opened.borrow_mut().push(game.name.clone());
            })
            .detach();
        });
        let mut app = Self {
            shelf,
            opened,
            library,
            cx,
            _folder: folder,
        };
        app.cx.simulate_accessibility_activation();
        app.resize(960., 640.);
        app
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.cx.run_until_parked_with_frame();
    }

    /// A sync finishes with a game.
    fn arrives(&mut self, name: &str, unlocked: u32, total: u32) {
        save(&mut self.library, name, unlocked, total);
        let game = self.library.game(Store::Steam, name).unwrap().unwrap();
        self.shelf.update(&mut self.cx, |shelf, cx| {
            shelf.update(Finished::Saved(game), cx)
        });
        self.cx.run_until_parked_with_frame();
    }

    fn wheel(&mut self, down: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-down))),
            ..Default::default()
        });
        self.cx.run_until_parked_with_frame();
    }

    fn first_row(&self) -> (Vec<String>, Pixels) {
        self.shelf.read_with(&self.cx, |shelf, _| shelf.first_row())
    }

    fn rows(&self) -> Vec<Row> {
        self.shelf
            .read_with(&self.cx, |shelf, _| shelf.rows.clone())
    }

    fn scroll(&mut self, to: Move) {
        self.shelf
            .update(&mut self.cx, |shelf, cx| shelf.scroll(to, cx));
        self.cx.run_until_parked_with_frame();
    }

    fn shown(&mut self) -> Vec<String> {
        crate::home::tests::shown(&mut self.cx)
    }
}

fn save(library: &mut Library, name: &str, unlocked: u32, total: u32) {
    let game = library.save_game(Store::Steam, name, name).unwrap();
    let achievements: Vec<_> = (0..total)
        .map(|index| Achievement {
            store_id: index.to_string(),
            name: String::new(),
            description: None,
            icon: None,
            secret: None,
            rarity: None,
            progress: if index < unlocked {
                Progress::Unlocked { at: None }
            } else {
                Progress::Pending
            },
        })
        .collect();
    library
        .save_achievements(game, &achievements, Timestamp(1_700_000_000))
        .unwrap();
}

/// Games to finish, from the one that misses the least.
fn to_finish(count: u32) -> impl FnOnce(&mut Library) {
    move |library| {
        for index in 0..count {
            save(library, &format!("Game {index:03}"), 1, index + 10);
        }
    }
}

#[gpui::test]
fn each_section_has_as_many_columns_as_fit(cx: &mut TestAppContext) {
    let mut app = App::new(cx, |library| {
        to_finish(8)(library);
        for index in 0..12 {
            save(library, &format!("Unplayed {index:02}"), 0, 5);
        }
    });
    let columns =
        |app: &App| -> Vec<usize> { app.rows().iter().map(|row| names(row).len()).collect() };
    // The first number of each section is its title.
    assert_eq!(columns(&app), [0, 3, 3, 2, 0, 5, 5, 2]);
    app.resize(1_600., 1_000.);
    assert_eq!(columns(&app), [0, 6, 2, 0, 9, 3]);
    app.resize(300., 640.);
    assert_eq!(columns(&app).len(), 22, "there is always one");
}

#[gpui::test]
fn a_screen_reader_says_each_game_at_once(cx: &mut TestAppContext) {
    let mut app = App::new(cx, |library| {
        let listed = |name: &str, minutes| ListedGame {
            store_id: name.to_owned(),
            name: name.to_owned(),
            cover: None,
            playtime_minutes: Some(minutes),
            program: false,
            details: Details::default(),
        };
        for name in ["Gone", "Late", "Pond"] {
            save(library, name, 3, 4);
        }
        save(library, "Full", 2, 2);
        save(library, "Soundtrack", 0, 0);
        let mut games = vec![listed("Late", 5), listed("Pond", 5), listed("New", 5)];
        games.extend([listed("Full", 5), listed("Soundtrack", 0)]);
        library.start_sync(Store::Steam, "1", &games).unwrap();
        for name in ["Late", "New"] {
            library
                .leave_incomplete(Store::Steam, name, Timestamp(1_700_000_000))
                .unwrap();
        }
    });
    app.resize(1_600., 1_400.);
    assert_eq!(
        app.shown(),
        [
            "To finish 4",
            "Gone, 3 of 4, No longer in your Steam",
            "Late, 3 of 4, Not updated",
            "Pond, 3 of 4",
            "New, Achievements not brought in yet",
            "At 100% 1",
            "Full, 2 of 2",
            "No achievements 1",
            "Soundtrack",
        ]
    );
}

#[gpui::test]
fn what_the_person_sees_stays_in_its_place_when_a_game_arrives(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(60));
    app.wheel(1_500.);
    let (seen, hidden) = app.first_row();
    assert!(hidden > px(0.) && seen.len() == 3, "{seen:?} {hidden:?}");
    let held = &seen[0];

    // Each one goes before all of them and moves the rest one place.
    for index in 0..7 {
        app.arrives(&format!("New {index}"), 9, 10);
        let (now, still_hidden) = app.first_row();
        assert!(now.contains(held), "{held} not in {now:?}");
        assert_eq!(still_hidden, hidden);
    }

    // The game itself goes to another section, so the next one stays.
    app.arrives(held, 1, 1);
    let (now, still_hidden) = app.first_row();
    assert!(now.contains(&seen[1]), "{seen:?} {now:?}");
    assert_eq!(still_hidden, hidden);

    // Everything is in its place if the person moves it later.
    app.wheel(700.);
    let (seen, hidden) = app.first_row();
    app.arrives("New 7", 9, 10);
    let (now, still_hidden) = app.first_row();
    assert!(now.contains(&seen[0]), "{seen:?} {now:?}");
    assert_eq!(still_hidden, hidden);
}

#[gpui::test]
fn at_the_start_the_new_games_are_seen(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(60));
    app.arrives("New", 9, 10);
    assert_eq!(app.first_row(), (vec![], px(0.)));
    assert!(app.shown().contains(&"New, 9 of 10".to_owned()));
}

#[gpui::test]
fn another_width_keeps_what_the_person_sees(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(90));
    app.wheel(2_500.);
    let (seen, _) = app.first_row();
    for (width, height) in [(1_600., 1_000.), (1_180., 700.), (960., 640.)] {
        app.resize(width, height);
        let (now, _) = app.first_row();
        assert!(now.contains(&seen[0]), "{width}: {seen:?} {now:?}");
    }
}

#[gpui::test]
fn the_keyboard_moves_the_shelf(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(60));
    let start = app.first_row();
    app.scroll(Move::Down);
    let (_, one_step) = app.first_row();
    app.scroll(Move::PageDown);
    assert_ne!(app.first_row().1, one_step);
    app.scroll(Move::PageUp);
    app.scroll(Move::Up);
    assert_eq!(app.first_row(), start);
    app.scroll(Move::End);
    assert!(app.shown().contains(&"Game 059, 1 of 69".to_owned()));
    app.scroll(Move::Start);
    assert_eq!(app.first_row(), start);
}

#[gpui::test]
fn the_bar_can_be_dragged(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(60));
    let bar = |y| Point::new(px(953.), px(y));
    let none = Modifiers::default();
    app.cx.simulate_mouse_down(bar(5.), MouseButton::Left, none);
    // The mouse can leave the bar.
    let end = point(px(500.), px(639.));
    app.cx.simulate_mouse_move(end, MouseButton::Left, none);
    app.cx.run_until_parked_with_frame();
    app.cx.simulate_mouse_up(end, MouseButton::Left, none);
    assert!(app.shown().contains(&"Game 059, 1 of 69".to_owned()));

    let (seen, _) = app.first_row();
    app.cx.simulate_mouse_move(bar(5.), None, none);
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.first_row().0, seen, "nobody is dragging it now");
}

/// As many games of each kind as someone can have, with names that take one line or more.
fn a_common_library(library: &mut Library) {
    const NAMES: [&str; 8] = [
        "Pond",
        "Lily Racer",
        "The Long Night of the Frogs",
        "Swamp Tactics: Definitive Edition",
        "Croak",
        "Mudskipper Adventures 2",
        "Reeds",
        "Sir Toad and the Lake of Glass",
    ];
    let kinds = [(31, 3, 9), (11, 5, 5), (61, 0, 5), (4, 0, 0)];
    let games = kinds
        .into_iter()
        .flat_map(|(count, unlocked, total)| std::iter::repeat_n((unlocked, total), count));
    for (index, (unlocked, total)) in games.enumerate() {
        let name = format!("{} {index}", NAMES[index % NAMES.len()]);
        save(library, &name, unlocked, total);
    }
}

impl App {
    fn go_to(&mut self, row: usize) {
        self.shelf.update(&mut self.cx, |shelf, cx| {
            shelf.list.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
            cx.notify();
        });
        self.cx.run_until_parked_with_frame();
    }

    /// Where the bar starts and how long it is, from the first row to the last one.
    fn bars(&mut self) -> Vec<(f32, f32)> {
        let last = self.rows().len() - 1;
        let bar = |quarter| {
            self.go_to(last * quarter / 4);
            self.shelf.read_with(&self.cx, |shelf, _| {
                let track = Track::new(&shelf.list, shelf.list.viewport_bounds());
                let thumb = track.unwrap().thumb();
                (thumb.top().into(), thumb.size.height.into())
            })
        };
        (0..=4).map(bar).collect()
    }

    /// The bar is almost the same after the list draws every row and knows how tall they are.
    #[track_caller]
    fn check_bar(&mut self) {
        let before = self.bars();
        for row in 0..self.rows().len() {
            self.go_to(row);
        }
        let after = self.bars();
        for ((top, length), (real_top, real_length)) in before.iter().zip(&after) {
            let is_close = (top - real_top).abs() < 6. && (length / real_length - 1.).abs() < 0.03;
            assert!(is_close, "{before:?} {after:?}");
        }
    }
}

#[gpui::test]
fn the_bar_is_right_before_all_the_rows_are_seen(cx: &mut TestAppContext) {
    let mut app = App::new(cx, a_common_library);
    app.check_bar();
    // With the same columns and with others.
    for (width, height) in [(1_000., 640.), (1_600., 1_000.), (960., 640.)] {
        app.resize(width, height);
        app.check_bar();
    }
    // The first section moves one place, and the list has not drawn it like that.
    app.arrives("The Last Pond Before the Sea", 9, 10);
    app.check_bar();
}

#[test]
fn a_game_without_a_cover_always_has_the_same_color() {
    assert_eq!(color_of("620"), color_of("620"));
    let mut colors: Vec<u32> = (0..6).map(|id| color_of(&id.to_string())).collect();
    colors.sort_unstable();
    colors.dedup();
    assert_eq!(colors.len(), 6, "they are not all the same");
}

impl App {
    /// Where the cover of a game is, or `None` if it is not drawn.
    fn cover(&mut self, game: &str) -> Option<Bounds<Pixels>> {
        self.cx.run_until_parked_with_frame();
        let selector = format!("cover-steam-{game}");
        self.cx.debug_bounds(selector.leak())
    }

    fn press(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        self.cx.run_until_parked_with_frame();
    }

    /// The person presses Tab, or Shift and Tab.
    fn tab(&mut self, forward: bool) {
        self.shelf.update_in(&mut self.cx, |shelf, window, cx| {
            shelf.move_focus(forward, window, cx);
        });
        self.cx.run_until_parked_with_frame();
    }

    /// The name of the game that has the focus.
    fn focused(&mut self) -> Option<String> {
        self.shelf.update_in(&mut self.cx, |shelf, window, _| {
            let (_, game) = shelf.focused(window)?;
            Some(game.name.clone())
        })
    }

    fn opened(&self) -> Vec<String> {
        self.opened.take()
    }
}

#[gpui::test]
fn a_game_opens_with_a_click_with_enter_and_with_space(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(4));
    let second = app.cover("Game 001").unwrap().center();
    app.cx.simulate_click(second, Modifiers::default());
    assert_eq!(app.opened(), ["Game 001"]);
    assert_eq!(app.focused().as_deref(), Some("Game 001"));
    for key in ["enter", "space"] {
        app.tab(true);
        app.press(key);
    }
    assert_eq!(app.opened(), ["Game 002", "Game 003"]);
}

#[gpui::test]
fn tab_goes_through_every_game_even_if_it_is_not_drawn(cx: &mut TestAppContext) {
    let mut app = App::new(cx, |library| {
        to_finish(40)(library);
        for index in 40..60 {
            save(library, &format!("Game {index:03}"), 5, 5);
        }
    });
    let all: Vec<_> = (0..60).map(|index| format!("Game {index:03}")).collect();
    let window = px(640.);
    let mut go = |forward, expected: &[String]| {
        for name in expected {
            app.tab(forward);
            assert_eq!(app.focused().as_ref(), Some(name));
            let cover = app.cover(name).expect("it is drawn");
            // All of it, with its outline.
            assert!(cover.top() >= px(6.), "{name}: {cover:?}");
            assert!(cover.bottom() + px(6.) <= window, "{name}: {cover:?}");
        }
    };
    go(true, &all);
    let back: Vec<_> = all.iter().rev().skip(1).cloned().collect();
    go(false, &back);
}

#[gpui::test]
fn the_focus_stays_in_its_game(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(60));
    for _ in 0..2 {
        app.tab(true);
    }
    assert_eq!(app.focused().as_deref(), Some("Game 001"));
    // It is far from what is seen, and the games before it change.
    app.scroll(Move::End);
    for index in 0..4 {
        app.arrives(&format!("New {index}"), 9, 10);
    }
    let has_focus = app.cx.update(|window, cx| window.focused(cx).is_some());
    assert!(has_focus);
    assert_eq!(app.focused().as_deref(), Some("Game 001"));
    app.press("enter");
    assert_eq!(app.opened(), ["Game 001"], "the keyboard still reaches it");
    app.tab(true);
    assert_eq!(app.focused().as_deref(), Some("Game 002"));
    assert!(app.cover("Game 002").unwrap().bottom() < px(640.));
}

/// The color of what goes around a cover, 3 pixels away from it, or `None`.
fn outline(app: &mut App, game: &str) -> Option<u32> {
    let cover = app.cover(game).unwrap();
    app.cx.update(|window, _| {
        let around = cover.dilate(px(6.)).scale(window.scale_factor());
        let quads = window.painted_quads();
        let outline = quads.iter().find(|quad| {
            quad.bounds == around && quad.border_widths.top.0 == 3. * window.scale_factor()
        })?;
        let color = outline.border_color;
        (color.a > 0.).then(|| Rgba::from(color).into())
    })
}

#[gpui::test]
fn the_outline_does_not_move_any_cover(cx: &mut TestAppContext) {
    let mut app = App::new(cx, to_finish(9));
    let places = |app: &mut App| -> Vec<_> {
        (0..6)
            .map(|index| app.cover(&format!("Game {index:03}")).unwrap())
            .collect()
    };
    let colors = Colors::for_appearance(gpui::WindowAppearance::Light);
    let before = places(&mut app);
    assert_eq!(outline(&mut app, "Game 001"), None);

    let name = before[1].bottom_left() + point(px(10.), px(20.));
    app.cx.simulate_mouse_move(name, None, Modifiers::default());
    assert_eq!(outline(&mut app, "Game 001"), Some(colors.brand.into()));
    assert_eq!(outline(&mut app, "Game 000"), None);
    assert_eq!(places(&mut app), before);

    app.press("a");
    app.tab(true);
    assert_eq!(outline(&mut app, "Game 000"), Some(colors.text.into()));
    assert_eq!(
        outline(&mut app, "Game 001"),
        None,
        "the keyboard has it now"
    );
    assert_eq!(places(&mut app), before);

    // It is only for the keyboard.
    app.cx.simulate_mouse_move(name, None, Modifiers::default());
    assert_eq!(outline(&mut app, "Game 000"), None);
}
