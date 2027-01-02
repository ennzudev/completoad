//! Which covers are asked for, and which ones stay in memory. Every image is made up.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Mutex,
};

use completoad_core::{
    covers::{Downloaded, Kind},
    i18n::Texts,
    library::{Details, Library, ListedGame, Store, Timestamp},
    shelf::Shelf,
};
use gpui::{Entity, Render, TestAppContext, VisualTestContext, WindowAppearance, px, size};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use tempfile::TempDir;

use super::*;
use crate::{colors::Colors, rows::Move, shelf::ShelfView};

/// Gives the same image for each path, except the ones that a test breaks.
#[derive(Default)]
pub struct FakeServer {
    broken: Mutex<HashMap<String, Downloaded>>,
    asked: Mutex<Vec<String>>,
    /// What the person turns off while the first image arrives.
    turns_off: Mutex<Option<Arc<AtomicBool>>>,
}

impl Download for FakeServer {
    fn download(&self, picture: &Picture, _: Option<Timestamp>) -> Downloaded {
        self.asked.lock().unwrap().push(picture.path.clone());
        if let Some(is_used) = self.turns_off.lock().unwrap().take() {
            is_used.store(false, Ordering::Relaxed);
        }
        let broken = self.broken.lock().unwrap().get(&picture.path).cloned();
        broken.unwrap_or_else(|| Downloaded::Image(png(20, 30)))
    }
}

impl FakeServer {
    /// The covers since the last time that a test asked.
    pub fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    pub fn breaks(&self, path: &str, answer: Option<Vec<u8>>) {
        self.answers(path, answer.map_or(Downloaded::Nothing, Downloaded::Image));
    }

    fn answers(&self, path: &str, answer: Downloaded) {
        self.broken.lock().unwrap().insert(path.to_owned(), answer);
    }

    pub fn works(&self) {
        self.broken.lock().unwrap().clear();
    }
}

impl CoverImages {
    /// The addresses of the images that are in memory.
    pub fn in_memory(&self) -> Vec<String> {
        let mut paths: Vec<_> = self.ready.keys().map(|one| one.path.clone()).collect();
        paths.sort_unstable();
        paths
    }

    /// The addresses of the images that a place asked for.
    pub fn asked_by(&self, place: Place) -> Vec<String> {
        let asked = self.asked[place as usize].iter();
        asked.map(|one| one.picture.path.clone()).collect()
    }
}

pub fn png(width: u32, height: u32) -> Vec<u8> {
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

/// It has the beginning and the end of an image, and nobody can decode what is between them.
fn not_an_image() -> Vec<u8> {
    let mut image = png(20, 30);
    let middle = image.len() / 2;
    image[10..middle].fill(0);
    image
}

struct App {
    shelf: Entity<ShelfView>,
    images: Entity<CoverImages>,
    server: Arc<FakeServer>,
    cx: VisualTestContext,
    folder: TempDir,
}

fn path(game: usize) -> String {
    format!("steam/apps/{game}/cover.png?t=1")
}

fn cover(game: usize) -> Picture {
    Picture {
        kind: Kind::Cover,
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
            .leave_incomplete(Store::Steam, &game.store_id, Timestamp(0))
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
        let images = cx.new(|_| CoverImages::new(server.clone()));
        images.update(cx, |images, _| {
            images.open(Arc::new(Covers::open(folder.path())));
        });
        let (shelf, cx) = cx.add_window_view(|_, cx| {
            cx.set_global(Colors::for_appearance(WindowAppearance::Light));
            ShelfView::new(Rc::new(Texts::for_tag("en")), images.clone(), cx)
        });
        let app = Self {
            shelf,
            images,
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
        self.images.read_with(&self.cx, |images, _| {
            let ready = images.ready.iter();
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
    fn sees(&self, cover: &Picture) -> &'static str {
        self.images
            .read_with(&self.cx, |images, _| match images.get(cover) {
                Shown::Image(_) => "image",
                Shown::NotYet => "not yet",
                Shown::Nothing => "name",
            })
    }

    /// What a new sync does.
    fn try_again(&mut self) {
        self.images.update(&mut self.cx, CoverImages::try_again);
        self.cx.run_until_parked_with_frame();
    }

    /// The files of the covers.
    fn files(&self) -> Vec<PathBuf> {
        let files = std::fs::read_dir(self.folder.path().join("covers"));
        let files = files.into_iter().flatten();
        files.map(|file| file.unwrap().path()).collect()
    }

    fn in_folder(&self) -> usize {
        self.files().len()
    }

    /// Goes to the end and comes back, so the first covers have to be read again.
    fn come_back(&mut self) {
        for to in [Move::End, Move::Start] {
            self.scroll(to);
            self.cx.run_until_parked_with_frame();
        }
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
    let images = app.images.clone();
    app.shelf.update_in(&mut app.cx, |shelf, window, cx| {
        shelf.set(games, cx);
        let _ = shelf.render(window, cx);
        assert_eq!(images.read(cx).loading.len(), AT_ONCE);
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
    app.server.breaks(&path(0), None);
    app.server.breaks(&path(1), Some(b"<html>".to_vec()));
    app.server.breaks(&path(2), Some(not_an_image()));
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
fn without_the_server_what_is_in_the_folder_is_all_there_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let games = shelf_with(folder.path(), 25);
    let mut app = App::empty(cx, folder);
    // The others were already waiting for their turn.
    let is_used = app
        .images
        .read_with(&app.cx, |images, _| images.uses_server.clone());
    *app.server.turns_off.lock().unwrap() = Some(is_used);
    app.set(games);
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.server.asked().len(), 1);
    let with_image = app.games_with_image();
    assert_eq!(with_image.len(), 1);
    app.try_again();
    app.come_back();
    assert_eq!(app.server.asked(), Vec::<String>::new());
    assert_eq!(app.games_with_image(), with_image);
    let other = (0..25).find(|game| *game != with_image[0]).unwrap();
    assert_eq!(app.sees(&cover(other)), "name");

    app.images
        .update(&mut app.cx, |images, cx| images.use_server(true, cx));
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.server.asked().len(), 24);
    assert_eq!(app.games_with_image().len(), 25);
}

#[gpui::test]
fn the_one_before_is_seen_until_the_new_one_arrives(cx: &mut TestAppContext) {
    let mut app = App::new(cx, 1);
    let new = Picture {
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
    library
        .leave_incomplete(Store::Steam, "0", Timestamp(0))
        .unwrap();

    app.server.breaks(&new.path, None);
    app.server.asked();
    app.set(Shelf::read(&library).unwrap());
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.sees(&new), "image");
    assert_eq!(app.server.asked(), [new.path.as_str()]);
    let old = app.images();
    let files = app.files();

    // It arrives whole, but it does not open.
    app.server.breaks(&new.path, Some(not_an_image()));
    app.try_again();
    assert_eq!(app.server.asked(), [new.path.as_str()]);
    assert_eq!(app.sees(&new), "image");
    assert_eq!(app.files(), files, "the one before is still there");

    app.server.works();
    app.try_again();
    assert_eq!(app.server.asked(), [new.path.as_str()]);
    assert_eq!(app.sees(&new), "image");
    assert_ne!(app.images()[0].1.id, old[0].1.id);
    assert_eq!(app.in_folder(), 1);
}

#[gpui::test]
fn a_cover_that_only_has_another_mark_is_asked_about_once(cx: &mut TestAppContext) {
    let mut app = App::new(cx, 1);
    let marked = Picture {
        path: path(0).replace("?t=1", "?t=2"),
        ..cover(0)
    };
    app.server.answers(&marked.path, Downloaded::NotChanged);
    app.server.asked();
    let want = |app: &mut App, wanted: Vec<Wanted>| {
        app.images.update_in(&mut app.cx, |images, window, cx| {
            images.show(Place::Detail, wanted, window, cx);
        });
        app.cx.run_until_parked_with_frame();
    };
    let wanted = Wanted {
        picture: marked.clone(),
        size: gpui::size(20, 30),
    };
    want(&mut app, vec![wanted.clone()]);
    assert_eq!(app.sees(&marked), "image");
    assert_eq!(app.server.asked(), [marked.path.as_str()]);
    assert_eq!(app.in_folder(), 1);

    app.try_again();
    want(&mut app, Vec::new());
    want(&mut app, vec![wanted]);
    assert_eq!(app.sees(&marked), "image");
    assert!(app.server.asked().is_empty());
}

#[gpui::test]
fn a_file_that_is_broken_arrives_again_at_once(cx: &mut TestAppContext) {
    let mut app = App::new(cx, 600);
    app.come_back();
    let files = app.files();
    let (first, second) = (path(0), path(1));
    let break_file = |start: &str, content: &[u8]| {
        let is_it = |file: &&PathBuf| {
            file.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(start)
        };
        std::fs::write(files.iter().find(is_it).unwrap(), content).unwrap();
    };

    app.scroll(Move::End);
    app.cx.run_until_parked_with_frame();
    break_file("steam-0-", b"half");
    break_file("steam-1-", &not_an_image());
    app.server.breaks(&second, None);
    app.server.asked();
    app.scroll(Move::Start);
    app.cx.run_until_parked_with_frame();
    let mut asked = app.server.asked();
    asked.sort_unstable();
    assert_eq!(asked, [first, second], "only the ones that were broken");
    assert_eq!(
        (app.sees(&cover(0)), app.sees(&cover(1))),
        ("image", "name")
    );
    assert_eq!(app.in_folder(), files.len() - 1);

    // The one that did not arrive is not asked for again until the next sync.
    app.server.works();
    app.come_back();
    assert_eq!(app.server.asked(), Vec::<String>::new());
    app.try_again();
    assert_eq!(app.server.asked(), [path(1)]);
    assert_eq!(app.sees(&cover(1)), "image");
}

#[gpui::test]
fn a_cover_that_cannot_be_saved_is_seen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("covers"), "This is not a folder.").unwrap();
    let games = shelf_with(folder.path(), 600);
    let mut app = App::empty(cx, folder);
    app.set(games);
    app.cx.run_until_parked_with_frame();
    assert_eq!(app.sees(&cover(0)), "image");
    app.server.asked();
    app.come_back();
    assert_eq!(app.sees(&cover(0)), "image");
    assert!(
        app.server.asked().contains(&path(0)),
        "it is only in memory"
    );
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
    let size = |width, height, wanted: u32, format| {
        let wanted = size(wanted, wanted * 3 / 2);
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
fn an_icon_is_a_square() {
    let icon = |side| {
        let image = decode(&encoded(side, side, ImageFormat::Jpeg), size(52, 52)).unwrap();
        image.size(0).map(|side| side.0)
    };
    assert_eq!(icon(256), size(52, 52));
    assert_eq!(icon(32), size(32, 32));
}

#[test]
fn an_image_that_several_places_need_is_only_once() {
    let wanted = |game, width| Wanted {
        picture: cover(game),
        size: size(width, width * 3 / 2),
    };
    let shelf = vec![wanted(0, 140), wanted(1, 140), wanted(2, 140)];
    let detail = vec![wanted(1, 320), wanted(3, 320)];
    let search = vec![wanted(4, 28), wanted(3, 28)];
    let pinned = vec![wanted(2, 84), wanted(6, 84)];
    let menu = vec![wanted(5, 24), wanted(0, 24)];
    assert_eq!(
        all_of(&[shelf, detail, search, pinned, menu]),
        [
            wanted(4, 28),
            wanted(3, 320),
            wanted(1, 320),
            wanted(2, 140),
            wanted(6, 84),
            wanted(0, 140),
            wanted(5, 24)
        ]
    );
}

#[test]
fn the_colors_are_the_ones_of_the_image() {
    let image = decode(&png(2, 3), size(2, 3)).unwrap();
    assert_eq!(image.as_bytes(0).unwrap()[..4], [0, 100, 200, 255]);
}
