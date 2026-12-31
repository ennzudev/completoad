//! Which covers are asked for, and which ones stay in memory. Every image is made up.

use std::{path::Path, rc::Rc, sync::Mutex};

use completoad_core::{
    i18n::Texts,
    library::{Details, Library, ListedGame, Store},
    shelf::Shelf,
};
use gpui::{Entity, Render, TestAppContext, VisualTestContext, WindowAppearance, px, size};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;

use super::*;
use crate::{colors::Colors, shelf::Move};

/// Gives the same image for each path, except the ones that a test breaks.
#[derive(Default)]
struct FakeServer {
    broken: Mutex<HashMap<String, Option<Vec<u8>>>>,
    asked: Mutex<Vec<String>>,
}

impl Download for FakeServer {
    fn download(&self, path: &str) -> Option<Vec<u8>> {
        self.asked.lock().unwrap().push(path.to_owned());
        let broken = self.broken.lock().unwrap().get(path).cloned();
        broken.unwrap_or_else(|| Some(png(20, 30)))
    }
}

impl FakeServer {
    /// The covers since the last time that a test asked.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn breaks(&self, path: &str, answer: Option<Vec<u8>>) {
        self.broken.lock().unwrap().insert(path.to_owned(), answer);
    }

    fn works(&self) {
        self.broken.lock().unwrap().clear();
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    encoded(width, height, ImageFormat::Png)
}

fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([200, 100, 0]));
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image)
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}

struct App {
    shelf: Entity<ShelfView>,
    server: Arc<FakeServer>,
    cx: VisualTestContext,
    folder: TempDir,
}

fn path(game: usize) -> String {
    format!("steam/apps/{game}/cover.png?t=1")
}

fn cover(game: usize) -> Cover {
    Cover {
        store: Store::Steam,
        store_id: game.to_string(),
        path: path(game),
    }
}

/// A shelf where each game has not been played, so the order is the one of the names.
fn shelf_with(folder: &Path, games: usize) -> Shelf {
    let mut library = Library::open(&folder.join("library.db")).unwrap();
    let listed: Vec<_> = (0..games)
        .map(|game| ListedGame {
            store_id: game.to_string(),
            name: format!("Game {game:03}"),
            cover: Some(path(game)),
            playtime_minutes: Some(0),
            program: false,
            details: Details::default(),
        })
        .collect();
    library.start_sync(Store::Steam, "1", &listed).unwrap();
    for game in &listed {
        library
            .leave_incomplete(Store::Steam, &game.store_id)
            .unwrap();
    }
    Shelf::read(&library).unwrap()
}

impl App {
    fn new(cx: &mut TestAppContext, games: usize) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let shelf = shelf_with(folder.path(), games);
        let mut app = Self::empty(cx, folder);
        app.set(shelf);
        app.cx.run_until_parked_with_frame();
        app
    }

    fn empty(cx: &mut TestAppContext, folder: TempDir) -> Self {
        let server = Arc::new(FakeServer::default());
        let (shelf, cx) = cx.add_window_view(|_, cx| {
            cx.set_global(Colors::for_appearance(WindowAppearance::Light));
            let mut shelf = ShelfView::new(Rc::new(Texts::for_tag("en")), server.clone());
            let covers = Covers::open(folder.path().join("covers"));
            shelf.covers.open(Arc::new(covers));
            shelf
        });
        let app = Self {
            shelf,
            server,
            cx,
            folder,
        };
        app.cx.simulate_resize(size(px(960.), px(640.)));
        app.cx.run_until_parked_with_frame();
        app
    }

    fn set(&mut self, games: Shelf) {
        self.shelf
            .update(&mut self.cx, |shelf, cx| shelf.set(games, cx));
    }

    fn scroll(&mut self, to: Move) {
        self.shelf
            .update(&mut self.cx, |shelf, cx| shelf.scroll(to, cx));
    }

    /// The images in memory, in the order of the games.
    fn images(&self) -> Vec<(usize, Arc<RenderImage>)> {
        self.shelf.read_with(&self.cx, |shelf, _| {
            let ready = shelf.covers.ready.iter();
            let mut images: Vec<_> = ready
                .map(|(cover, ready)| (cover.store_id.parse().unwrap(), ready.image.clone()))
                .collect();
            images.sort_by_key(|(game, _)| *game);
            images
        })
    }

    fn games_with_image(&self) -> Vec<usize> {
        self.images().into_iter().map(|(game, _)| game).collect()
    }

    /// What is seen in the place of a cover.
    fn sees(&self, cover: &Cover) -> &'static str {
        self.shelf
            .read_with(&self.cx, |shelf, _| match shelf.covers.get(cover) {
                Shown::Image(_) => "image",
                Shown::NotYet => "not yet",
                Shown::Nothing => "name",
            })
    }

    /// What a new sync does.
    fn try_again(&mut self) {
        self.shelf.update(&mut self.cx, |shelf, cx| {
            shelf.covers.try_again();
            cx.notify();
        });
        self.cx.run_until_parked_with_frame();
    }

    fn in_folder(&self) -> usize {
        let files = std::fs::read_dir(self.folder.path().join("covers"));
        files.map_or(0, Iterator::count)
    }
}

#[gpui::test]
fn only_the_covers_near_what_is_seen_are_in_memory(cx: &mut TestAppContext) {
    let mut app = App::new(cx, 600);
    // Five columns, with rows of about 220: the ones of the window and 400 more.
    let first: Vec<usize> = (0..25).collect();
    assert_eq!(app.games_with_image(), first);
    assert_eq!(app.server.asked().len(), first.len());
    let images = app.images();

    app.scroll(Move::End);
    app.cx.run_until_parked_with_frame();
    let last = app.games_with_image();
    assert!(last[0] > 550 && last.contains(&599), "{last:?}");
    let asked = app.server.asked();
    assert_eq!(
        asked.len(),
        last.len(),
        "it does not ask for the ones between"
    );
    app.cx.update(|window, _| {
        for (game, image) in images {
            let is_there = window.has_image_frame_atlas_entry(image.id, 0);
            assert!(!is_there, "{game} is still in the video memory");
        }
    });

    // They are in the folder now, so nobody downloads them again.
    app.scroll(Move::Start);
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.games_with_image(), first);
    assert_eq!(app.server.asked(), Vec::<String>::new());
}

#[gpui::test]
fn the_ones_that_are_no_longer_seen_do_not_start(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let games = shelf_with(folder.path(), 600);
    let mut app = App::empty(cx, folder);
    app.shelf.update_in(&mut app.cx, |shelf, window, cx| {
        shelf.set(games, cx);
        let _ = shelf.render(window, cx);
        assert_eq!(shelf.covers.loading.len(), AT_ONCE);
        // The person goes to the end before any of them arrives.
        shelf.scroll(Move::End, cx);
        let _ = shelf.render(window, cx);
    });
    app.cx.run_until_parked_with_frame();
    let asked = app.server.asked();
    let from_the_start = asked.iter().filter(|asked| {
        let first = 0..100;
        first.into_iter().any(|game| **asked == path(game))
    });
    assert_eq!(from_the_start.count(), AT_ONCE, "{asked:?}");
    assert!(app.games_with_image()[0] > 550);
}

#[gpui::test]
fn a_cover_that_does_not_arrive_leaves_the_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let games = shelf_with(folder.path(), 5);
    let mut app = App::empty(cx, folder);
    let mut not_an_image = png(20, 30);
    let middle = not_an_image.len() / 2;
    not_an_image[10..middle].fill(0);
    app.server.breaks(&path(0), None);
    app.server.breaks(&path(1), Some(b"<html>".to_vec()));
    app.server.breaks(&path(2), Some(not_an_image));
    app.server.breaks(&path(3), Some(png(5_000, 1)));
    app.set(games);
    app.cx.run_until_parked_with_frame();
    for game in 0..4 {
        assert_eq!(app.sees(&cover(game)), "name", "{game}");
    }
    assert_eq!(app.sees(&cover(4)), "image");
    assert_eq!(app.in_folder(), 1, "only the image that can be seen");

    // It does not insist until the next sync.
    app.server.works();
    app.server.asked();
    app.cx.simulate_resize(size(px(1_000.), px(700.)));
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.server.asked(), Vec::<String>::new());
    app.try_again();
    assert_eq!(app.games_with_image(), [0, 1, 2, 3, 4]);
    assert_eq!(app.server.asked().len(), 4);
}

#[gpui::test]
fn the_one_before_is_seen_until_the_new_one_arrives(cx: &mut TestAppContext) {
    let mut app = App::new(cx, 1);
    let new = Cover {
        path: "steam/apps/0/new/cover.png".to_owned(),
        ..cover(0)
    };
    let mut library = Library::open(&app.folder.path().join("library.db")).unwrap();
    let game = ListedGame {
        store_id: "0".to_owned(),
        name: "Game".to_owned(),
        cover: Some(new.path.clone()),
        playtime_minutes: Some(0),
        program: false,
        details: Details::default(),
    };
    library.start_sync(Store::Steam, "1", &[game]).unwrap();
    library.leave_incomplete(Store::Steam, "0").unwrap();

    app.server.breaks(&new.path, None);
    app.server.asked();
    app.set(Shelf::read(&library).unwrap());
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.sees(&new), "image");
    assert_eq!(app.server.asked(), [new.path.as_str()]);
    let old = app.images();

    app.server.works();
    app.try_again();
    assert_eq!(app.server.asked(), [new.path.as_str()]);
    assert_eq!(app.sees(&new), "image");
    assert_ne!(app.images()[0].1.id, old[0].1.id);
    assert_eq!(app.in_folder(), 1);
}

#[gpui::test]
fn another_scale_has_its_own_images(cx: &mut TestAppContext) {
    let app = &mut App::new(cx, 3);
    let before = app.images();
    app.server.asked();
    app.cx.simulate_scale_factor_change(1.5);
    app.cx.run_until_parked_with_frame();
    let after = app.images();
    assert_eq!(after.len(), 3);
    assert_ne!(before[0].1.id, after[0].1.id);
    assert_eq!(app.server.asked(), Vec::<String>::new());
}

impl App {
    /// Moves the window to a screen with another scale. It fails if the covers never stop loading.
    #[track_caller]
    fn change_scale(&mut self, scale: f32) {
        self.cx.simulate_scale_factor_change(scale);
        self.cx.run_frame();
        let stops = (0..1_000).any(|_| !self.cx.tick());
        assert!(stops, "it keeps loading them");
        self.cx.run_until_parked_with_frame();
    }

    fn image_ids(&self) -> Vec<gpui::ImageId> {
        let images = self.images().into_iter();
        images.map(|(_, image)| image.id).collect()
    }
}

/// The folder can be deleted while the app is open.
#[gpui::test]
fn a_cover_that_is_no_longer_there_is_tried_once_with_each_scale(cx: &mut TestAppContext) {
    let app = &mut App::new(cx, 3);
    let all = [path(0), path(1), path(2)];
    let before = app.image_ids();
    std::fs::remove_dir_all(app.folder.path().join("covers")).unwrap();
    for path in &all {
        app.server.breaks(path, None);
    }
    app.server.asked();

    app.change_scale(1.5);
    let mut asked = app.server.asked();
    asked.sort_unstable();
    assert_eq!(asked, all);
    // The ones that were there are still seen, also if the person goes back to the first scale.
    assert_eq!(app.image_ids(), before);
    app.server.works();
    for scale in [2., 1., 1.5] {
        app.change_scale(scale);
        assert_eq!(app.image_ids(), before);
        assert_eq!(app.server.asked(), Vec::<String>::new());
    }

    // The next sync brings them.
    app.try_again();
    assert_eq!(app.server.asked().len(), 3);
    for (before, after) in before.into_iter().zip(app.image_ids()) {
        assert_ne!(before, after);
    }
    app.change_scale(1.);
    assert_eq!(app.server.asked(), Vec::<String>::new(), "they are saved");
}

#[test]
fn an_image_is_never_made_larger() {
    let size = |width, height, wanted, format| {
        let image = decode(&encoded(width, height, format), wanted).unwrap();
        let size = image.size(0);
        (size.width.0, size.height.0)
    };
    assert_eq!(size(300, 450, 140, ImageFormat::Jpeg), (140, 210));
    assert_eq!(size(600, 900, 300, ImageFormat::Png), (300, 450));
    assert_eq!(size(300, 450, 360, ImageFormat::Jpeg), (300, 450));
    // It fills the space of a cover without changing its shape.
    assert_eq!(size(800, 600, 200, ImageFormat::Png), (400, 300));
}

#[test]
fn the_colors_are_the_ones_of_the_image() {
    let image = decode(&png(2, 3), 2).unwrap();
    assert_eq!(image.as_bytes(0).unwrap()[..4], [0, 100, 200, 255]);
}
