//! What the screen of a game says, and how someone moves in it. The games are made up.

use std::sync::Arc;

use completoad_core::{
    covers::Covers,
    library::{Achievement, Details, Library, ListedGame, Progress, Reviews, Timestamp},
    shelf::Shelf,
};
use gpui::{
    Bounds, Modifiers, Render, Role, ScrollDelta, ScrollEvent, TestAppContext, Toggled,
    VisualTestContext, WindowAppearance, div, point, relative,
};
use tempfile::TempDir;

use super::*;
use crate::{colors::Colors, covers::tests::FakeServer, home::menu_width};

/// 21 June 2022, at 8:05.
const LAST: Timestamp = Timestamp(1_655_798_700);
const NOW: Timestamp = Timestamp(1_800_000_000);
const DAY: i64 = 24 * 60 * 60;

/// Leaves the space of the menu, and has the text of the window.
struct Root(Entity<DetailView>);

impl Render for Root {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let detail = div().flex_1().min_w_0().h_full().child(self.0.clone());
        let menu = div().flex_none().w(menu_width(cx));
        let window = div().text_size(px(15.)).line_height(relative(1.45));
        window.size_full().flex().child(menu).child(detail)
    }
}

/// A window that only has a game.
struct App {
    view: Entity<DetailView>,
    images: Entity<CoverImages>,
    server: Arc<FakeServer>,
    library: Library,
    game: ListedGame,
    cx: VisualTestContext,
    folder: TempDir,
}

impl App {
    fn open(cx: &mut TestAppContext, language: &str, prepare: impl FnOnce(&mut Library)) -> Self {
        Self::open_with(cx, language, Arc::default(), prepare)
    }

    fn open_with(
        cx: &mut TestAppContext,
        language: &str,
        server: Arc<FakeServer>,
        prepare: impl FnOnce(&mut Library),
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut library = Library::open(&folder.path().join("library.db")).unwrap();
        prepare(&mut library);
        let sections = Shelf::read(&library).unwrap().sections();
        let game = sections[0].games[0].clone();
        let covers = Arc::new(Covers::open(folder.path()));
        cx.update(|cx| cx.set_global(Colors::for_appearance(WindowAppearance::Light)));
        let images = cx.new(|_| CoverImages::new(server.clone()));
        images.update(cx, |images, _| images.open(covers));
        let texts = Rc::new(Texts::for_tag(language));
        let view = cx.new(|cx| {
            let folder = Some(folder.path().to_owned());
            let revealed = Revealed::default();
            DetailView::new(
                texts,
                TimeZone::UTC,
                images.clone(),
                folder,
                game,
                revealed,
                cx,
            )
        });
        view.update(cx, |view, _| view.allow_sync(true, false));
        let root = view.clone();
        let (_, cx) = cx.add_window_view(|_, _| Root(root));
        let mut app = Self {
            view,
            images,
            server,
            library,
            game: pond(),
            cx,
            folder,
        };
        app.cx.simulate_accessibility_activation();
        app.resize(960., 640.);
        app
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx.simulate_resize(size(px(width), px(height)));
        self.cx.run_until_parked_with_frame();
    }

    fn shown(&mut self) -> Vec<String> {
        crate::home::tests::shown(&mut self.cx)
    }

    #[track_caller]
    fn sees(&mut self, text: &str) {
        let shown = self.shown();
        assert!(
            shown.iter().any(|one| one == text),
            "{text:?} not in {shown:#?}"
        );
    }

    #[track_caller]
    fn does_not_see(&mut self, text: &str) {
        let shown = self.shown();
        assert!(
            !shown.iter().any(|one| one == text),
            "{text:?} in {shown:#?}"
        );
    }

    fn bounds(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        self.cx.run_until_parked_with_frame();
        self.cx.debug_bounds(selector.to_owned().leak())
    }

    #[track_caller]
    fn click(&mut self, selector: &str) {
        let bounds = self.bounds(selector);
        let bounds = bounds.unwrap_or_else(|| panic!("there is no {selector:?}"));
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        self.cx.run_until_parked_with_frame();
    }

    fn press(&mut self, key: &str) {
        self.cx.simulate_keystrokes(key);
        self.cx.run_until_parked_with_frame();
    }

    fn tab(&mut self, forward: bool) {
        self.view.update_in(&mut self.cx, |view, window, cx| {
            view.move_focus(forward, window, cx);
        });
        self.cx.run_until_parked_with_frame();
    }

    fn scroll(&mut self, to: Move) {
        self.view
            .update_in(&mut self.cx, |view, window, cx| view.scroll(to, window, cx));
        self.cx.run_until_parked_with_frame();
    }

    fn wheel(&mut self, delta: f32, at: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: point(px(750.), px(at)),
            delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
            ..Default::default()
        });
        self.cx.run_until_parked_with_frame();
    }

    fn beside(&mut self, forward: bool) {
        self.view.update_in(&mut self.cx, |view, window, cx| {
            view.choose_beside(forward, window, cx);
        });
        self.cx.run_until_parked_with_frame();
    }

    fn focused(&mut self) -> Option<Stop> {
        self.view.update_in(&mut self.cx, |view, window, _| {
            let mut stops = view.stops().into_iter();
            let (stop, _) = stops.find(|(stop, _)| view.has_focus(stop, window))?;
            Some(stop)
        })
    }

    /// What the buttons that can be on or off say, if they are on.
    fn chosen(&mut self) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let on = nodes.filter(|node| node.toggled() == Some(Toggled::True));
            on.filter_map(|node| node.label().map(str::to_owned))
                .collect()
        })
    }

    /// A sync finishes with the game.
    fn sync(&mut self, achievements: &[Achievement]) {
        save(&mut self.library, &self.game, achievements);
        self.view.update(&mut self.cx, |view, cx| view.read(cx));
        self.cx.run_until_parked_with_frame();
    }
}

fn save(library: &mut Library, game: &ListedGame, achievements: &[Achievement]) {
    library
        .start_sync(Store::Steam, "me", std::slice::from_ref(game))
        .unwrap();
    library
        .finish_game(Store::Steam, game, achievements, NOW)
        .unwrap();
}

/// A game with everything that the store can say.
fn pond() -> ListedGame {
    ListedGame {
        store_id: "10".to_owned(),
        name: "Pond".to_owned(),
        cover: Some("10/small.jpg".to_owned()),
        playtime_minutes: Some(150),
        program: false,
        details: Details {
            large_cover: Some("10/large.jpg".to_owned()),
            developers: Some("Frog House".to_owned()),
            released_at: Some(Timestamp(1_500_000_000)),
            reviews: Some(Reviews {
                positive: 90,
                count: 12_345,
            }),
        },
    }
}

/// A game that nobody knows anything about.
fn bare() -> ListedGame {
    ListedGame {
        playtime_minutes: Some(0),
        cover: None,
        details: Details::default(),
        ..pond()
    }
}

fn pending(id: &str) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: format!("Name {id}"),
        description: Some(format!("How to {id}")),
        icon: Some(format!("10/{id}.jpg")),
        secret: Some(false),
        rarity: Some(125),
        progress: Progress::Pending,
    }
}

fn unlocked(id: &str, at: i64) -> Achievement {
    Achievement {
        progress: Progress::Unlocked {
            at: Some(Timestamp(at)),
        },
        ..pending(id)
    }
}

/// `missing` that the person does not have, from `m000`, and `got` that they have, from `u000`,
/// which is the newest.
fn many(missing: u16, got: u16) -> Vec<Achievement> {
    let missing = (0..missing).map(|index| Achievement {
        rarity: Some(1000 - index),
        ..pending(&format!("m{index:03}"))
    });
    let got =
        (0..got).map(|index| unlocked(&format!("u{index:03}"), LAST.0 - i64::from(index) * DAY));
    missing.chain(got).collect()
}

fn with(game: ListedGame, all: Vec<Achievement>) -> impl Fn(&mut Library) {
    move |library| save(library, &game, &all)
}

/// Opens the same game in English and in Spanish, and compares all of what it says.
#[track_caller]
fn says(
    cx: &mut TestAppContext,
    prepare: impl Fn(&mut Library),
    english: &[&str],
    spanish: &[&str],
) {
    for (language, expected) in [("en", english), ("es", spanish)] {
        let mut app = App::open(cx, language, &prepare);
        // So that all of it is drawn.
        app.resize(1_600., 1_400.);
        assert_eq!(app.shown(), expected, "{language}");
    }
}

const TOP_EN: [&str; 7] = [
    "Shelf",
    "Pond",
    "Steam",
    "Frog House",
    "Jul 14, 2017",
    "4.5 ★ from 12,345",
    "2.5 h played",
];
const TOP_ES: [&str; 7] = [
    "Estante",
    "Pond",
    "Steam",
    "Frog House",
    "14 jul 2017",
    "4.5 ★ de 12,345",
    "2.5 h jugadas",
];

fn and<'a>(top: [&'a str; 7], rest: &[&'a str]) -> Vec<&'a str> {
    [&top[..], rest].concat()
}

#[gpui::test]
fn a_game_says_what_is_missing_and_what_the_person_has(cx: &mut TestAppContext) {
    let all = vec![
        pending("a"),
        Achievement {
            rarity: Some(700),
            ..pending("b")
        },
        unlocked("c", LAST.0),
        unlocked("d", LAST.0 - DAY),
    ];
    says(
        cx,
        with(pond(), all),
        &and(
            TOP_EN,
            &[
                "2 of 4",
                "Pin",
                "Missing 2, from most to least common",
                "Name b, How to b, 70% of players have it",
                "Name a, How to a, 12.5% of players have it",
                "Unlocked 2",
                "Name c",
                "Name d",
                "Name c, How to c, Jun 21, 2022, 8:05 AM",
            ],
        ),
        &and(
            TOP_ES,
            &[
                "2 de 4",
                "Fijar",
                "Faltan 2, del más común al más raro",
                "Name b, How to b, Lo tiene el 70%",
                "Name a, How to a, Lo tiene el 12.5%",
                "Ya los tienes 2",
                "Name c",
                "Name d",
                "Name c, How to c, 21 jun 2022, 8:05 a.m.",
            ],
        ),
    );
}

#[gpui::test]
fn a_completed_game_says_when(cx: &mut TestAppContext) {
    let done = vec![unlocked("a", LAST.0)];
    says(
        cx,
        with(pond(), done.clone()),
        &and(
            TOP_EN,
            &[
                "1 of 1",
                "Completed on Jun 21, 2022, 8:05 AM",
                "Unlocked 1",
                "Name a",
                "Name a, How to a, Jun 21, 2022, 8:05 AM",
            ],
        ),
        &and(
            TOP_ES,
            &[
                "1 de 1",
                "Completado el 21 jun 2022, 8:05 a.m.",
                "Ya los tienes 1",
                "Name a",
                "Name a, How to a, 21 jun 2022, 8:05 a.m.",
            ],
        ),
    );

    // One that the store does not say when.
    let no_date = Achievement {
        progress: Progress::Unlocked { at: None },
        ..pending("a")
    };
    says(
        cx,
        with(pond(), vec![no_date]),
        &and(
            TOP_EN,
            &[
                "1 of 1",
                "Completed on Jan 15, 2027, approximate date",
                "Unlocked 1",
                "Name a",
                "Name a, How to a",
            ],
        ),
        &and(
            TOP_ES,
            &[
                "1 de 1",
                "Completado el 15 ene 2027, fecha aproximada",
                "Ya los tienes 1",
                "Name a",
                "Name a, How to a",
            ],
        ),
    );

    // One that came out later.
    let later = vec![unlocked("a", LAST.0), pending("b")];
    says(
        cx,
        move |library| {
            save(library, &pond(), &done);
            save(library, &pond(), &later);
        },
        &and(
            TOP_EN,
            &[
                "1 of 2",
                "Completed on Jun 21, 2022, 8:05 AM. 1 new achievement came out later.",
                "Pin",
                "Missing 1",
                "Name b, How to b, 12.5% of players have it",
                "Unlocked 1",
                "Name a",
                "Name a, How to a, Jun 21, 2022, 8:05 AM",
            ],
        ),
        &and(
            TOP_ES,
            &[
                "1 de 2",
                "Completado el 21 jun 2022, 8:05 a.m. Después salió 1 logro nuevo.",
                "Fijar",
                "Falta 1",
                "Name b, How to b, Lo tiene el 12.5%",
                "Ya los tienes 1",
                "Name a",
                "Name a, How to a, 21 jun 2022, 8:05 a.m.",
            ],
        ),
    );
}

#[gpui::test]
fn what_nobody_knows_is_not_there(cx: &mut TestAppContext) {
    let nothing = Achievement {
        description: None,
        icon: None,
        rarity: None,
        ..pending("a")
    };
    says(
        cx,
        with(bare(), vec![nothing]),
        &[
            "Shelf",
            "Pond",
            "Steam",
            "0 of 1",
            "Pin",
            "Missing 1",
            "Name a",
        ],
        &[
            "Estante", "Pond", "Steam", "0 de 1", "Fijar", "Falta 1", "Name a",
        ],
    );
    says(
        cx,
        with(bare(), Vec::new()),
        &["Shelf", "Pond", "Steam", "This game has no achievements."],
        &["Estante", "Pond", "Steam", "Este juego no tiene logros."],
    );
}

#[gpui::test]
fn a_game_says_how_it_is(cx: &mut TestAppContext) {
    let left = |library: &mut Library| {
        save(library, &bare(), &[pending("a")]);
        let other = ListedGame {
            store_id: "20".to_owned(),
            ..bare()
        };
        library.start_sync(Store::Steam, "me", &[other]).unwrap();
    };
    says(
        cx,
        left,
        &[
            "Shelf",
            "Pond",
            "Steam",
            "0 of 1",
            "It is no longer in your Steam library. Your achievements stay here.",
            "Pin",
            "Missing 1",
            "Name a, How to a, 12.5% of players have it",
        ],
        &[
            "Estante",
            "Pond",
            "Steam",
            "0 de 1",
            "Ya no está en tu biblioteca de Steam. Tus logros se quedan aquí.",
            "Fijar",
            "Falta 1",
            "Name a, How to a, Lo tiene el 12.5%",
        ],
    );

    let incomplete = |library: &mut Library| {
        let game = std::slice::from_ref(&bare()).to_vec();
        library.start_sync(Store::Steam, "me", &game).unwrap();
        library.leave_incomplete(Store::Steam, "10", NOW).unwrap();
    };
    let old = move |library: &mut Library| {
        save(library, &bare(), &[pending("a")]);
        incomplete(library);
    };
    says(
        cx,
        old,
        &[
            "Shelf",
            "Pond",
            "Steam",
            "0 of 1",
            "It was not updated in the last sync. You see what was saved last.",
            "Pin",
            "Missing 1",
            "Name a, How to a, 12.5% of players have it",
        ],
        &[
            "Estante",
            "Pond",
            "Steam",
            "0 de 1",
            "No se actualizó en la última sincronización. Ves lo último que se guardó.",
            "Fijar",
            "Falta 1",
            "Name a, How to a, Lo tiene el 12.5%",
        ],
    );
    says(
        cx,
        incomplete,
        &[
            "Shelf",
            "Pond",
            "Steam",
            "Achievements not brought in yet",
            "Steam did not deliver them complete. The next sync tries again.",
            "Try again",
        ],
        &[
            "Estante",
            "Pond",
            "Steam",
            "Logros sin traer",
            "Steam no los entregó completos. Se intenta otra vez en la próxima sincronización.",
            "Reintentar",
        ],
    );
}

fn secret(id: &str) -> Achievement {
    Achievement {
        secret: Some(true),
        rarity: None,
        ..pending(id)
    }
}

#[gpui::test]
fn a_secret_is_only_seen_when_the_person_asks(cx: &mut TestAppContext) {
    let silent = Achievement {
        description: None,
        ..secret("c")
    };
    let all = vec![secret("a"), secret("b"), silent];
    let (reveal_en, reveal_es) = (
        ["a", "b", "c"].map(|id| format!("Secret, reveal the description of Name {id}")),
        ["a", "b", "c"].map(|id| format!("Secreto, revelar la descripción de Name {id}")),
    );
    says(
        cx,
        with(bare(), all.clone()),
        &[
            "Shelf",
            "Pond",
            "Steam",
            "0 of 3",
            "Pin",
            "Missing 3, from most to least common",
            &reveal_en[0],
            "Name a",
            &reveal_en[1],
            "Name b",
            &reveal_en[2],
            "Name c",
        ],
        &[
            "Estante",
            "Pond",
            "Steam",
            "0 de 3",
            "Fijar",
            "Faltan 3, del más común al más raro",
            &reveal_es[0],
            "Name a",
            &reveal_es[1],
            "Name b",
            &reveal_es[2],
            "Name c",
        ],
    );

    let mut app = App::open(cx, "en", with(bare(), all.clone()));
    app.click("secret-b");
    app.sees("How to b");
    app.sees(&reveal_en[0]);
    app.does_not_see(&reveal_en[1]);
    app.does_not_see("How to a");
    // The focus stays there, and Tab goes on from there.
    assert_eq!(app.focused(), Some(Stop::Secret("b".to_owned())));
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Secret("c".to_owned())));
    app.press("enter");
    app.sees("Steam does not give the description.");
    app.tab(false);
    assert_eq!(
        app.focused(),
        Some(Stop::Secret("a".to_owned())),
        "b is not a button"
    );

    app.sync(&all);
    app.sees("How to b");
    app.does_not_see("How to a");
}

#[gpui::test]
fn without_a_sync_no_description_is_seen(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..pending("a")
    };
    says(
        cx,
        with(bare(), vec![unknown]),
        &[
            "Shelf",
            "Pond",
            "Steam",
            "0 of 1",
            "Pin",
            "Missing 1",
            "Sync to see the descriptions. Until then, we do not know which ones are secret.",
            "Sync",
            "Name a, 12.5% of players have it",
        ],
        &[
            "Estante",
            "Pond",
            "Steam",
            "0 de 1",
            "Fijar",
            "Falta 1",
            "Sincroniza para ver las descripciones. Antes de eso no sabemos cuáles son secretas.",
            "Sincronizar",
            "Name a, Lo tiene el 12.5%",
        ],
    );
}

#[gpui::test]
fn the_wheel_moves_the_list_from_anywhere(cx: &mut TestAppContext) {
    // The cursor finds what is fixed at the top, and what was under it is still the list.
    for (missing, got) in [(3, 22), (30, 22)] {
        let mut app = App::open(cx, "en", with(pond(), many(missing, got)));
        for _ in 0..80 {
            app.wheel(-60., 400.);
        }
        let last = app.bounds("unlocked-u021").unwrap();
        assert_eq!(last.bottom(), px(640. - 48.));
    }

    let mut app = App::open(cx, "en", with(pond(), many(31, 200)));
    app.click("jump-unlocked");
    let title = app.bounds("title-unlocked").unwrap();
    for fixed in ["jump", "chosen"] {
        let at = app.bounds(fixed).unwrap().center().y;
        app.wheel(60., f32::from(at));
    }
    let moved = app.bounds("title-unlocked").unwrap().top() - title.top();
    assert!((moved - px(120.)).abs() < px(1.), "{moved:?}");
}

#[gpui::test]
fn the_list_knows_how_tall_each_row_is(cx: &mut TestAppContext) {
    let secret = Achievement {
        secret: Some(true),
        ..pending("secret")
    };
    let mut all = many(31, 40);
    all.push(secret);
    let mut app = App::open(cx, "en", with(pond(), all));
    for width in [960., 1_600.] {
        app.resize(width, 5_000.);
        app.view.read_with(&app.cx, |view, _| {
            // What is above depends on how long the name and the names of the developers are.
            for (index, row) in view.rows.iter().enumerate().skip(1) {
                let bounds = view.list.bounds_for_item(index).unwrap();
                let wrong = bounds.size.height - px(view.height(row));
                // Each scale of the screen rounds the lines in its own way.
                assert!(wrong.abs() < px(1.), "{wrong:?} {width} {row:?}");
            }
        });
    }
}

#[gpui::test]
fn the_bar_to_jump_hides_what_goes_under_it(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(31, 200)));
    let bar = app.bounds("jump").unwrap();
    let column = app
        .view
        .read_with(&app.cx, |view, _| view.list.viewport_bounds());
    assert_eq!((bar.left(), bar.right()), (column.left(), column.right()));
}

#[gpui::test]
fn a_long_game_has_a_bar_to_jump(cx: &mut TestAppContext) {
    for (missing, got) in [(30, 1), (31, 0)] {
        let mut app = App::open(cx, "en", with(pond(), many(missing, got)));
        assert_eq!(app.bounds("jump-unlocked"), None, "{missing} and {got}");
    }

    let mut app = App::open(cx, "en", with(pond(), many(31, 1)));
    assert!(app.chosen().contains(&"Missing 31".to_owned()));
    app.click("jump-unlocked");
    app.sees("Unlocked 1");
    assert!(app.chosen().contains(&"Unlocked 1".to_owned()));
    assert!(!app.chosen().contains(&"Missing 31".to_owned()));

    let mut app = App::open(cx, "en", with(pond(), many(31, 200)));
    app.click("jump-unlocked");
    let title = app.bounds("title-unlocked").unwrap();
    let bar = app.bounds("jump-unlocked").unwrap();
    // With the space between both sections.
    assert_eq!(title.top() + px(34.), px(36. + 44.));
    assert!(bar.bottom() < title.top() + px(34.));
    assert_eq!(app.chosen(), ["Name u000", "Unlocked 200"]);
    app.click("jump-missing");
    assert_eq!(app.bounds("title-missing").unwrap().top(), px(36. + 44.));
    assert_eq!(app.chosen(), ["Missing 31"]);
    app.scroll(Move::End);
    assert_eq!(app.chosen(), ["Unlocked 200"]);
}

#[gpui::test]
fn the_chosen_one_stays_in_sight(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(1, 200)));
    app.click("unlocked-u002");
    app.sees("Name u002, How to u002, Jun 19, 2022, 8:05 AM");
    let free = app.bounds("chosen").unwrap().top();
    for _ in 0..3 {
        app.scroll(Move::PageDown);
    }
    let fixed = app.bounds("chosen").unwrap();
    assert!(free > fixed.top());
    assert_eq!(fixed.top(), px(36.));
    app.sees("Name u002, How to u002, Jun 19, 2022, 8:05 AM");

    // The bar to jump goes above it.
    let mut app = App::open(cx, "en", with(pond(), many(31, 200)));
    app.scroll(Move::End);
    assert_eq!(app.bounds("chosen").unwrap().top(), px(36. + 46.));
}

#[gpui::test]
fn the_keyboard_chooses_among_the_ones_that_the_person_has(cx: &mut TestAppContext) {
    let mut all = many(2, 200);
    all[0].secret = Some(true);
    let mut app = App::open(cx, "en", with(pond(), all));
    app.view.update_in(&mut app.cx, |view, window, cx| {
        window.focus(&view.focus_handle(cx), cx);
    });
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Pin));
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Secret("m000".to_owned())));
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Unlocked));

    let columns = view::columns(app.view.read_with(&app.cx, |view, _| view.width));
    let mut expected = 0;
    let columns = columns as isize;
    for by in [1, columns, columns, -1, -columns, 1] {
        match by {
            1 | -1 => app.beside(by == 1),
            _ if by > 0 => app.scroll(Move::Down),
            _ => app.scroll(Move::Up),
        }
        expected += by;
        assert_eq!(app.chosen(), [format!("Name u{expected:03}")]);
        let shown = app.shown();
        let full = format!("Name u{expected:03}, How to u{expected:03}, ");
        assert!(shown.iter().any(|one| one.starts_with(&full)), "{shown:#?}");
    }

    // Every one of them is seen below the one in full, all the way down and up.
    app.scroll(Move::End);
    assert_eq!(app.chosen(), ["Name u199"]);
    let is_seen = |app: &mut App, place: isize| {
        let icon = app
            .bounds(&format!("unlocked-u{place:03}"))
            .expect("it is drawn");
        let full = app.bounds("chosen").unwrap();
        assert!(
            icon.top() >= full.bottom() + px(6.),
            "{place}: {icon:?} {full:?}"
        );
        assert!(icon.bottom() <= px(640.), "{place}: {icon:?}");
    };
    is_seen(&mut app, 199);
    let mut place = 199;
    while place >= columns {
        app.scroll(Move::Up);
        place -= columns;
        assert_eq!(app.chosen(), [format!("Name u{place:03}")]);
        is_seen(&mut app, place);
    }
    app.scroll(Move::Up);
    assert_eq!(
        app.chosen(),
        [format!("Name u{place:03}")],
        "there is nothing above"
    );
    app.scroll(Move::Start);
    assert_eq!(app.chosen(), ["Name u000"]);
    for place in (columns..200).step_by(columns as usize) {
        app.scroll(Move::Down);
        is_seen(&mut app, place);
    }

    // Tab enters once and leaves.
    app.tab(false);
    assert_eq!(app.focused(), Some(Stop::Secret("m000".to_owned())));
    app.tab(true);
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Back), "it goes around the window");
}

#[gpui::test]
fn the_keyboard_reaches_every_secret(cx: &mut TestAppContext) {
    let mut all = many(60, 1);
    for one in &mut all[..60] {
        one.secret = Some(true);
    }
    let mut app = App::open(cx, "en", with(pond(), all));
    app.view.update_in(&mut app.cx, |view, window, cx| {
        window.focus(&view.focus_handle(cx), cx);
    });
    // Pin, Missing, Unlocked.
    app.tab(true);
    app.tab(true);
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::ToUnlocked));
    let mut go = |forward: bool, index: usize| {
        app.tab(forward);
        let id = format!("m{index:03}");
        assert_eq!(app.focused(), Some(Stop::Secret(id.clone())));
        let button = app.bounds(&format!("secret-{id}")).expect("it is drawn");
        let bar = app.bounds("jump-missing").unwrap();
        assert!(button.top() >= bar.bottom(), "{id}: {button:?}");
        assert!(button.bottom() <= px(640.), "{id}: {button:?}");
    };
    for index in 0..60 {
        go(true, index);
    }
    for index in (0..59).rev() {
        go(false, index);
    }
}

#[gpui::test]
fn a_sync_changes_the_game_without_moving_it(cx: &mut TestAppContext) {
    let mut all = many(40, 200);
    let mut app = App::open(cx, "en", with(pond(), all.clone()));
    app.click("jump-unlocked");
    app.click("unlocked-u007");
    app.click("jump-missing");
    for _ in 0..12 {
        app.scroll(Move::Down);
    }
    let first = |app: &App| {
        app.view.read_with(&app.cx, |view, _| {
            let top = view.list.logical_scroll_top();
            let Row::Missing(place) = view.rows[top.item_ix] else {
                panic!("{:?}", view.rows[top.item_ix]);
            };
            let missing = &view.detail.as_ref().unwrap().missing;
            (missing[place].store_id.clone(), top.offset_in_item)
        })
    };
    let before = first(&app);
    assert!(before.1 > px(0.) && before.0 != "m000", "{before:?}");

    all[0].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(first(&app), before);
    app.click("jump-unlocked");
    app.sees("Unlocked 201");
    assert_eq!(app.chosen(), ["Name u007", "Unlocked 201"]);

    // The same, looking at the ones that the person has.
    app.scroll(Move::PageDown);
    let top = |app: &App| {
        app.view.read_with(&app.cx, |view, _| {
            let top = view.list.logical_scroll_top();
            (view.rows[top.item_ix].clone(), top.offset_in_item)
        })
    };
    let title = app.bounds("chosen").unwrap();
    let before = top(&app);
    assert!(matches!(before.0, Row::Icons(_)), "{before:?}");
    all[1].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(app.bounds("chosen").unwrap(), title);
    assert_eq!(top(&app), before);
    app.sees("Name u007, How to u007, Jun 14, 2022, 8:05 AM");
    assert_eq!(app.chosen(), ["Unlocked 202"]);
}

impl App {
    /// Moves the list until a row is the one at the top, a little hidden.
    fn leave_at_the_top(&mut self, row: &Row) {
        self.view.update(&mut self.cx, |view, cx| {
            view.list.scroll_to(ListOffset {
                item_ix: view.place_of(row).unwrap(),
                offset_in_item: px(5.),
            });
            cx.notify();
        });
        self.cx.run_until_parked_with_frame();
        assert_eq!(self.at_the_top(), (row.clone(), px(5.)));
    }

    fn at_the_top(&self) -> (Row, Pixels) {
        self.view.read_with(&self.cx, |view, _| {
            let top = view.list.logical_scroll_top();
            (view.rows[top.item_ix].clone(), top.offset_in_item)
        })
    }
}

/// Where the list begins, below the buttons of the window.
const LIST: Pixels = px(36.);

#[gpui::test]
fn the_next_one_is_at_the_top_when_the_notice_to_sync_goes_away(cx: &mut TestAppContext) {
    let unknown = |all: Vec<Achievement>| -> Vec<Achievement> {
        let unknown = |one| Achievement {
            secret: None,
            ..one
        };
        all.into_iter().map(unknown).collect()
    };
    let mut all = many(20, 200);
    let mut app = App::open(cx, "en", with(pond(), unknown(all.clone())));
    app.leave_at_the_top(&Row::NeedsSync);
    app.sync(&all);
    assert_eq!(app.at_the_top(), (Row::Missing(0), px(0.)));
    assert_eq!(app.bounds("icon-m000").unwrap().top(), LIST + px(10.));

    // The person got the one that went after it.
    let mut app = App::open(cx, "en", with(pond(), unknown(all.clone())));
    app.leave_at_the_top(&Row::NeedsSync);
    all[0].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(app.at_the_top(), (Row::Missing(0), px(0.)));
    assert_eq!(app.bounds("icon-m001").unwrap().top(), LIST + px(10.));

    // The bar to jump does not hide it.
    let all = many(40, 200);
    let mut app = App::open(cx, "en", with(pond(), unknown(all.clone())));
    app.leave_at_the_top(&Row::NeedsSync);
    app.sync(&all);
    let bar = app.bounds("jump").unwrap();
    assert_eq!(
        app.bounds("icon-m000").unwrap().top(),
        bar.bottom() + px(10.)
    );
}

#[gpui::test]
fn the_next_one_is_at_the_top_when_the_bar_to_jump_goes_away(cx: &mut TestAppContext) {
    let mut all = many(31, 200);
    let mut app = App::open(cx, "en", with(pond(), all.clone()));
    app.leave_at_the_top(&Row::Jump);
    all[7].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(app.at_the_top(), (Row::MissingTitle, px(0.)));
    assert_eq!(app.bounds("title-missing").unwrap().top(), LIST);
}

#[gpui::test]
fn the_next_one_is_at_the_top_when_nothing_is_missing(cx: &mut TestAppContext) {
    let got = |all: &[Achievement]| -> Vec<Achievement> {
        let got = |one: &Achievement| Achievement {
            progress: Progress::Unlocked { at: Some(LAST) },
            ..one.clone()
        };
        all.iter().map(got).collect()
    };
    let all = many(3, 200);
    let mut app = App::open(cx, "en", with(pond(), all.clone()));
    app.leave_at_the_top(&Row::MissingTitle);
    app.sync(&got(&all));
    assert_eq!(app.at_the_top(), (Row::UnlockedTitle, px(0.)));
    assert_eq!(app.bounds("title-unlocked").unwrap().top(), LIST);

    // Nothing that went after it is still there, so the closest one is above.
    let all = many(200, 0);
    let mut app = App::open(cx, "en", with(pond(), all.clone()));
    app.leave_at_the_top(&Row::MissingTitle);
    app.sync(&got(&all));
    assert_eq!(app.at_the_top(), (Row::Top, px(0.)));
}

fn image_of(app: &mut App) -> &'static str {
    app.cx.run_until_parked_with_frame();
    app.view
        .update(&mut app.cx, |view, cx| match view.shown_cover(cx) {
            Shown::Image(_) => "image",
            Shown::NotYet => "waiting",
            Shown::Nothing => "name",
        })
}

#[gpui::test]
fn an_image_that_does_not_arrive_has_something_in_its_place(cx: &mut TestAppContext) {
    let large = "10/large.jpg".to_owned();
    let small = "10/small.jpg".to_owned();
    let all = || many(2, 1);

    let mut app = App::open(cx, "en", with(pond(), all()));
    assert_eq!(image_of(&mut app), "image");
    let in_memory = |app: &App| {
        app.images
            .read_with(&app.cx, |images, _| images.in_memory())
    };
    assert!(in_memory(&app).contains(&large));
    assert!(!in_memory(&app).contains(&small), "nobody needs it");

    let server = Arc::new(FakeServer::default());
    server.breaks(&large, None);
    server.breaks("10/m000.jpg", None);
    let mut app = App::open_with(cx, "en", server.clone(), with(pond(), all()));
    assert_eq!(image_of(&mut app), "image");
    assert!(in_memory(&app).contains(&small), "the small one");
    // An icon that did not arrive takes the same space.
    let row = |app: &mut App, id| app.bounds(&format!("icon-{id}")).unwrap().size;
    assert_eq!(row(&mut app, "m000"), row(&mut app, "m001"));
    assert_eq!(row(&mut app, "m000"), size(px(52.), px(52.)));

    server.breaks(&small, None);
    let mut app = App::open_with(cx, "en", server, with(pond(), all()));
    assert_eq!(image_of(&mut app), "name");
    let mut app = App::open(cx, "en", with(bare(), all()));
    assert_eq!(image_of(&mut app), "name");
}

#[gpui::test]
fn without_network_a_saved_game_is_complete(cx: &mut TestAppContext) {
    let server = Arc::new(FakeServer::default());
    let mut app = App::open_with(cx, "en", server.clone(), with(pond(), many(2, 1)));
    let (seen, images) = (app.shown(), image_of(&mut app));
    let in_memory = |app: &App| {
        app.images
            .read_with(&app.cx, |images, _| images.in_memory())
    };
    let saved = in_memory(&app);
    assert_eq!(saved.len(), 4);
    assert_eq!(server.asked().len(), 4);

    // The app is closed and opened again.
    for path in &saved {
        server.breaks(path, None);
    }
    let covers = Arc::new(Covers::open(app.folder.path()));
    let again = app.cx.new(|_| CoverImages::new(server.clone()));
    again.update(&mut app.cx, |images, _| images.open(covers));
    app.view.update(&mut app.cx, |view, cx| {
        cx.observe(&again, |_, _, cx| cx.notify()).detach();
        view.images = again.clone();
        cx.notify();
    });
    app.images = again;
    assert_eq!(app.shown(), seen);
    assert_eq!(image_of(&mut app), images);
    assert_eq!(in_memory(&app), saved);
    assert_eq!(server.asked(), Vec::<String>::new());
}

#[gpui::test]
fn only_the_icons_that_are_seen_are_asked_for(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(539, 231)));
    let asked = app.server.asked();
    let last = |asked: &[String]| asked.iter().filter(|path| path.starts_with("10/m")).count();
    assert!((5..=20).contains(&last(&asked)), "{asked:?}");
    assert!(
        !asked.iter().any(|path| path.starts_with("10/u")),
        "{asked:?}"
    );

    app.click("jump-unlocked");
    let asked = app.server.asked();
    let got = asked.iter().filter(|path| path.starts_with("10/u")).count();
    assert!((60..=180).contains(&got), "{got}");
    let in_memory = app
        .images
        .read_with(&app.cx, |images, _| images.in_memory());
    assert!(in_memory.len() < 200, "{}", in_memory.len());
}

#[gpui::test]
fn a_game_that_cannot_be_read_can_be_tried_again(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(2, 1)));
    let seen = app.shown();
    let folder = app.folder.path().to_owned();
    // A folder where there is nothing to read.
    let elsewhere = app.folder.path().join("library.db");
    app.view.update(&mut app.cx, |view, cx| {
        view.folder = Some(elsewhere);
        view.detail = None;
        view.read(cx);
    });
    assert_eq!(
        app.shown(),
        [
            "Shelf",
            "Pond",
            "Steam",
            "1 of 3",
            "Completoad could not open your library",
            "Try again",
        ]
    );
    assert_eq!(image_of(&mut app), "image", "the one of the shelf");

    app.click("read-again");
    app.sees("Completoad could not open your library");
    app.view
        .update(&mut app.cx, |view, _| view.folder = Some(folder));
    app.click("read-again");
    assert_eq!(app.shown(), seen);
}

#[gpui::test]
fn a_sync_starts_from_here_only_if_it_can(cx: &mut TestAppContext) {
    let unknown = Achievement {
        secret: None,
        ..pending("a")
    };
    let mut app = App::open(cx, "en", with(pond(), vec![unknown]));
    let asked = Rc::new(RefCell::new(0));
    app.cx.update(|_, cx| {
        let asked = asked.clone();
        cx.subscribe(&app.view, move |_, event, _| {
            assert!(matches!(event, Asked::Sync));
            *asked.borrow_mut() += 1;
        })
        .detach();
    });
    app.click("detail-sync");
    assert_eq!(asked.take(), 1);

    app.view.update(&mut app.cx, |view, cx| {
        view.allow_sync(false, false);
        cx.notify();
    });
    app.click("detail-sync");
    assert_eq!(asked.take(), 0);
    app.view.update_in(&mut app.cx, |view, window, cx| {
        window.focus(&view.focus_handle(cx), cx);
    });
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Pin));
    app.tab(true);
    assert_eq!(app.focused(), Some(Stop::Back), "Tab does not stop in it");
}

#[gpui::test]
fn the_column_can_be_narrow_or_wide(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(3, 40)));
    let width = |app: &App| app.view.read_with(&app.cx, |view, _| view.width);
    assert!(width(&app) <= 520.);
    // Not all of it fits, so it can move.
    app.resize(1_600., 800.);
    assert!(width(&app) > 520.);
    // Someone looking at something keeps looking at it.
    app.click("unlocked-u030");
    app.scroll(Move::PageDown);
    app.resize(960., 640.);
    assert_eq!(app.chosen(), ["Name u030"]);
    app.sees("Name u030, How to u030, May 22, 2022, 8:05 AM");
}

#[gpui::test]
fn it_says_so_to_a_screen_reader(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(31, 2)));
    app.cx.run_until_parked_with_frame();
    let roles = app.cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let nodes = tree.nodes.iter().map(|(_, node)| node);
        nodes
            .filter_map(|node| Some((node.role(), node.label()?.to_owned())))
            .collect::<Vec<_>>()
    });
    for expected in [
        (Role::Button, "Shelf"),
        (Role::Heading, "Pond"),
        (Role::Heading, "Missing 31, from most to least common"),
        (
            Role::ListItem,
            "Name m000, How to m000, 100% of players have it",
        ),
        (Role::Button, "Unlocked 2"),
    ] {
        let expected = (expected.0, expected.1.to_owned());
        assert!(roles.contains(&expected), "{expected:?} not in {roles:#?}");
    }
}

impl App {
    /// The person found an achievement of the game that is open, or the game itself.
    fn find(&mut self, id: Option<&str>) {
        self.view.update(&mut self.cx, |view, cx| {
            view.show_achievement(id.map(str::to_owned), cx);
        });
        // The list moves again once it knows how tall the rows are.
        for _ in 0..5 {
            self.cx.run_until_parked_with_frame();
        }
    }

    /// The names of the rows that are marked, as a screen reader says them.
    fn marked(&mut self) -> Vec<String> {
        self.cx.run_until_parked_with_frame();
        self.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update().expect("there was a frame");
            let nodes = tree.nodes.iter().map(|(_, node)| node);
            let marked = nodes.filter(|node| node.is_selected() == Some(true));
            marked
                .filter_map(|node| Some(node.label()?.split(',').next()?.to_owned()))
                .collect()
        })
    }

    fn offset(&self) -> Pixels {
        self.view.read_with(&self.cx, |view, _| {
            view.list.scroll_px_offset_for_scrollbar().y
        })
    }

    /// Checks that something is whole, below what is fixed, and says how far it is from the center.
    #[track_caller]
    fn off_center(&mut self, selector: &str) -> Pixels {
        let bounds = self.bounds(selector).expect("it is drawn");
        let above = self.bounds("jump").map_or(LIST, |bar| bar.bottom());
        assert!(bounds.top() >= above, "{bounds:?} {above:?}");
        assert!(bounds.bottom() <= px(640.), "{bounds:?}");
        (bounds.center().y - (LIST + px(640.)) / 2.).abs()
    }
}

#[gpui::test]
fn a_missing_one_that_was_found_is_marked_in_the_center(cx: &mut TestAppContext) {
    // The letters are twice as wide as what the list expects.
    let long = "W".repeat(900);
    let mut all = many(539, 231);
    // The ones above it are not as tall as the list expects.
    for one in &mut all[240..250] {
        one.description = Some(long.clone());
    }
    all[250].secret = Some(true);
    let mut app = App::open(cx, "en", with(pond(), all));
    assert_eq!(app.marked(), [""; 0]);
    for id in ["m538", "m250", "m237", "m020"] {
        app.find(Some(id));
        assert!(app.off_center(&format!("marked-{id}")) < px(2.), "{id}");
        assert_eq!(app.marked(), [format!("Name {id}")]);
    }
    // It is still a secret.
    app.find(Some("m250"));
    app.sees("Secret, reveal the description of Name m250");

    // The first ones cannot be in the center of a tall window.
    app.resize(960., 1_000.);
    app.find(Some("m000"));
    assert_eq!(app.offset(), px(0.));

    // The mark goes under the line of its row, and a little outside.
    let mark = app.bounds("marked-m000").unwrap();
    let icon = app.bounds("icon-m000").unwrap();
    assert_eq!(mark.left(), icon.left() - px(10.));
    assert_eq!(mark.right(), px(960. - 32. + 10.));

    // Without another one, there is no mark, and the list stays.
    app.scroll(Move::PageDown);
    let before = app.offset();
    app.find(None);
    assert_eq!((app.marked().len(), app.offset()), (0, before));
}

#[gpui::test]
fn one_that_the_person_has_is_chosen_in_the_center_when_it_is_found(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(539, 231)));
    app.find(Some("m003"));
    app.find(Some("u230"));
    app.sees("Name u230, How to u230, Nov 3, 2021, 8:05 AM");
    assert!(app.off_center("chosen") < px(2.));
    assert!(app.chosen().iter().all(|one| !one.starts_with("Name ")));
    assert_eq!(app.marked(), [""; 0]);
    app.scroll(Move::End);
    assert!(app.chosen().contains(&"Name u230".to_owned()));
}

#[gpui::test]
fn what_was_found_waits_until_the_library_answers(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(539, 231)));
    let open = |app: &mut App, id: &str| {
        app.view.update(&mut app.cx, |view, cx| {
            view.detail = None;
            view.chosen = None;
            view.arrange(cx);
            view.read(cx);
            view.show_achievement(Some(id.to_owned()), cx);
        });
        for _ in 0..5 {
            app.cx.run_until_parked_with_frame();
        }
    };
    open(&mut app, "m538");
    assert!(app.off_center("marked-m538") < px(2.));
    open(&mut app, "u230");
    app.sees("Name u230, How to u230, Nov 3, 2021, 8:05 AM");

    // One that is not there anymore leaves the game as always.
    open(&mut app, "gone");
    assert_eq!((app.marked().len(), app.offset()), (0, px(0.)));
    let chosen = app.view.read_with(&app.cx, |view, _| view.chosen.clone());
    assert_eq!(chosen.as_deref(), Some("u000"));
}

#[gpui::test]
fn the_last_one_that_was_found_waits_until_the_game_can_be_read(cx: &mut TestAppContext) {
    let mut app = App::open(cx, "en", with(pond(), many(539, 231)));
    let folder = app.folder.path().to_owned();
    let break_it = |app: &mut App| {
        // A folder where there is nothing to read.
        let elsewhere = app.folder.path().join("library.db");
        app.view.update(&mut app.cx, |view, cx| {
            view.folder = Some(elsewhere);
            view.read(cx);
        });
        app.sees("Completoad could not open your library");
    };
    let try_again = |app: &mut App| {
        let folder = Some(folder.clone());
        app.view.update(&mut app.cx, |view, _| view.folder = folder);
        app.click("read-again");
        for _ in 0..5 {
            app.cx.run_until_parked_with_frame();
        }
    };

    break_it(&mut app);
    app.find(Some("u230"));
    app.find(Some("m300"));
    // It fails again.
    app.click("read-again");
    app.sees("Completoad could not open your library");
    try_again(&mut app);
    assert!(app.off_center("marked-m300") < px(2.));
    let chosen = |app: &App| app.view.read_with(&app.cx, |view, _| view.chosen.clone());
    assert_eq!(chosen(&app).as_deref(), Some("u000"));

    // The game itself leaves none waiting.
    break_it(&mut app);
    app.find(Some("m300"));
    app.find(None);
    try_again(&mut app);
    assert_eq!((app.marked().len(), app.offset()), (0, px(0.)));
}

#[gpui::test]
fn what_was_found_waits_until_the_game_has_its_achievements(cx: &mut TestAppContext) {
    for (state, is_incomplete) in [
        ("Achievements not brought in yet", true),
        ("This game has no achievements.", false),
    ] {
        for (id, place) in [("m538", "marked-m538"), ("u230", "chosen")] {
            let mut app = App::open(cx, "en", |library| {
                if is_incomplete {
                    library.start_sync(Store::Steam, "me", &[pond()]).unwrap();
                    library.leave_incomplete(Store::Steam, "10", NOW).unwrap();
                } else {
                    save(library, &pond(), &[]);
                }
            });
            app.sees(state);
            // A sync saved them, and the search saw them before the game did.
            save(&mut app.library, &pond(), &many(539, 231));
            app.find(Some(id));
            app.sees(state);
            app.view.update(&mut app.cx, |view, cx| view.read(cx));
            for _ in 0..5 {
                app.cx.run_until_parked_with_frame();
            }
            assert!(app.off_center(place) < px(2.), "{state}, {id}");
        }
    }
}

#[gpui::test]
fn the_mark_lasts_until_the_person_gets_it(cx: &mut TestAppContext) {
    let mut all = many(200, 40);
    let mut app = App::open(cx, "en", with(pond(), all.clone()));
    app.find(Some("m150"));
    let before = app.bounds("marked-m150").unwrap();
    all[3].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(app.marked(), ["Name m150"]);
    assert_eq!(app.bounds("marked-m150").unwrap(), before);

    // The person moved the list, and it does not go back.
    app.scroll(Move::Start);
    all[4].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    assert_eq!(app.offset(), px(0.));

    all[150].progress = Progress::Unlocked { at: Some(NOW) };
    app.sync(&all);
    app.resize(960., 20_000.);
    app.sees("Name m151, How to m151, 84.9% of players have it");
    assert_eq!(app.marked(), [""; 0]);
}
