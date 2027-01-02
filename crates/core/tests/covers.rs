//! No test uses the network. The images are only the beginning and the end of one.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use completoad_core::{
    covers::{Covers, Download, Downloaded, Kind, Picture},
    library::{Store, Timestamp},
};
use tempfile::TempDir;

/// Has one image, or none, and remembers what it was asked for.
struct FakeServer {
    answer: Downloaded,
    asked: Mutex<Vec<String>>,
    /// The date of the last question.
    since: Mutex<Option<Timestamp>>,
}

impl Default for FakeServer {
    fn default() -> Self {
        Self::that_says(Downloaded::Nothing)
    }
}

impl FakeServer {
    fn with(image: &[u8]) -> Self {
        Self::that_says(Downloaded::Image(image.to_owned()))
    }

    fn that_says(answer: Downloaded) -> Self {
        Self {
            answer,
            asked: Mutex::default(),
            since: Mutex::default(),
        }
    }

    fn since(&self) -> Option<Timestamp> {
        *self.since.lock().unwrap()
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Download for FakeServer {
    fn download(&self, picture: &Picture, since: Option<Timestamp>) -> Downloaded {
        self.asked.lock().unwrap().push(picture.path.clone());
        *self.since.lock().unwrap() = since;
        self.answer.clone()
    }
}

/// The folder of the app. The ones of the images do not exist until there is one.
struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("a temporary folder can be created"))
    }

    fn path(&self) -> PathBuf {
        self.0.path().join("covers")
    }

    fn open(&self) -> Covers {
        Covers::open(self.0.path())
    }

    /// The names of the covers.
    fn files(&self) -> Vec<String> {
        names(&self.path())
    }

    /// The names of the icons.
    fn icons(&self) -> Vec<String> {
        names(&self.0.path().join("icons"))
    }
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten();
    let mut names: Vec<_> = files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

const HEADER: [u8; 4] = [0xFF, 0xD8, 0xFF, 0xE0];
const DATA: [u8; 2] = [0xFF, 0xDA];
const END: [u8; 2] = [0xFF, 0xD9];

/// Its header has a smaller image, as some do.
fn jpeg(content: &[u8]) -> Vec<u8> {
    let thumbnail = [&HEADER[..], &DATA, b"small", &END].concat();
    [&HEADER[..], &thumbnail, &DATA, content, &END].concat()
}

fn png(content: &[u8]) -> Vec<u8> {
    let end = b"\0\0\0\0IEND\xAE\x42\x60\x82";
    [b"\x89PNG\r\n\x1a\n", content, end].concat()
}

const OLD: &str = "steam/apps/10/library_600x900.jpg?t=1";
const NEW: &str = "steam/apps/10/0a1b/library_capsule.jpg?t=2";

fn cover(path: &str) -> Picture {
    Picture {
        kind: Kind::Cover,
        store: Store::Steam,
        store_id: "10".to_owned(),
        path: path.to_owned(),
    }
}

fn large(path: &str) -> Picture {
    Picture {
        kind: Kind::LargeCover,
        ..cover(path)
    }
}

fn icon(path: &str) -> Picture {
    Picture {
        kind: Kind::Icon,
        ..cover(path)
    }
}

/// What an image that nobody can decode has inside. It looks whole.
const NOT_AN_IMAGE: &[u8] = b"not an image";

/// Whoever shows an image opens it. Here, that is only looking at it.
fn open(image: &[u8]) -> Option<Vec<u8>> {
    let is_good = !image
        .windows(NOT_AN_IMAGE.len())
        .any(|part| part == NOT_AN_IMAGE);
    is_good.then(|| image.to_owned())
}

/// The image of a cover, and whether it is the one that the store has now.
fn read(covers: &Covers, path: &str) -> Option<(Vec<u8>, bool)> {
    let saved = covers.read(&cover(path), open)?;
    Some((saved.image, saved.is_current))
}

/// Brings an image, which has to arrive and stay in the folder.
#[track_caller]
fn bring(covers: &Covers, picture: &Picture, image: &[u8]) -> Vec<u8> {
    let brought = covers
        .download(picture, &FakeServer::with(image), open)
        .expect("it arrives");
    assert!(brought.not_saved.is_none(), "{:?}", brought.not_saved);
    brought.image
}

#[test]
fn a_cover_is_downloaded_only_once() {
    let folder = Folder::new();
    for (path, image, name) in [
        (
            OLD,
            jpeg(b"cover"),
            "steam-10-steam_apps_10_library_600x900.jpg_t_1",
        ),
        (
            "steam/apps/10/portrait.png",
            png(b"cover"),
            "steam-10-steam_apps_10_portrait.png",
        ),
    ] {
        let covers = folder.open();
        let server = FakeServer::with(&image);
        assert_ne!(read(&covers, path), Some((image.clone(), true)));
        let brought = covers.download(&cover(path), &server, open).unwrap();
        assert_eq!(brought.image, image);
        assert_eq!(server.asked(), [path]);
        assert_eq!(folder.files(), [name]);

        // `read` has no way to reach the server.
        assert_eq!(read(&covers, path), Some((image.clone(), true)));
        assert_eq!(read(&folder.open(), path), Some((image, true)));
    }
}

#[test]
fn the_old_cover_stays_until_the_new_one_opens() {
    let folder = Folder::new();
    let covers = folder.open();
    let (old, new) = (jpeg(b"old"), jpeg(b"new"));
    bring(&covers, &cover(OLD), &old);
    // Its id starts with the same digits.
    let other = Picture {
        store_id: "100".to_owned(),
        ..cover(OLD)
    };
    bring(&covers, &other, &old);
    let files = folder.files();

    assert_eq!(read(&covers, NEW), Some((old.clone(), false)));
    for (reason, server) in [
        ("the server does not have it", FakeServer::default()),
        (
            "it looks whole, but it is not an image",
            FakeServer::with(&jpeg(NOT_AN_IMAGE)),
        ),
    ] {
        let brought = covers.download(&cover(NEW), &server, open);
        assert!(brought.is_none(), "{reason}");
        assert_eq!(server.asked(), [NEW], "{reason}");
        assert_eq!(folder.files(), files, "{reason}");
        assert_eq!(read(&covers, NEW), Some((old.clone(), false)), "{reason}");
    }

    bring(&covers, &cover(NEW), &new);
    assert_eq!(read(&covers, NEW), Some((new, true)));
    assert_eq!(
        folder.files(),
        [
            "steam-10-steam_apps_10_0a1b_library_capsule.jpg_t_2",
            "steam-100-steam_apps_10_library_600x900.jpg_t_1",
        ],
        "the old one is no longer there"
    );
    assert_eq!(
        covers.read(&other, open).map(|saved| saved.image),
        Some(old)
    );
}

fn broken_images() -> Vec<(&'static str, Vec<u8>)> {
    let half = |image: Vec<u8>| image[..image.len() - 5].to_owned();
    vec![
        ("empty", Vec::new()),
        ("a page", b"<html>Not here</html>".to_vec()),
        ("half a JPEG", half(jpeg(b"a cover"))),
        ("only the header of a JPEG", HEADER.to_vec()),
        ("half a PNG", half(png(b"a cover"))),
        ("something that nobody can decode", jpeg(NOT_AN_IMAGE)),
    ]
}

#[test]
fn a_cover_that_does_not_arrive_whole_leaves_no_file() {
    let folder = Folder::new();
    let covers = folder.open();
    let servers = broken_images()
        .into_iter()
        .map(|(reason, image)| (reason, FakeServer::with(&image)))
        .chain([("nothing", FakeServer::default())]);
    for (reason, server) in servers {
        let brought = covers.download(&cover(OLD), &server, open);
        assert!(brought.is_none(), "{reason}");
        assert_eq!(server.asked(), [OLD], "{reason}");
        assert!(folder.files().is_empty(), "{reason}: {:?}", folder.files());
        assert_eq!(read(&covers, OLD), None, "{reason}");
    }
}

#[test]
fn a_file_that_is_broken_is_deleted_as_if_it_was_never_there() {
    let folder = Folder::new();
    let covers = folder.open();
    let good = jpeg(b"cover");
    let breaks = |name: &str, image: &[u8]| fs::write(folder.path().join(name), image).unwrap();
    for (reason, image) in broken_images() {
        bring(&covers, &cover(OLD), &good);
        let old = folder.files().remove(0);
        breaks(&old, &image);
        assert_eq!(read(&covers, OLD), None, "{reason}");
        assert!(folder.files().is_empty(), "{reason}");

        // The one before is broken, and the new one has not arrived.
        bring(&covers, &cover(OLD), &good);
        breaks(&old, &image);
        assert_eq!(read(&covers, NEW), None, "{reason}");
        assert!(folder.files().is_empty(), "{reason}");

        // The new one is broken, and the one before is still there.
        bring(&covers, &cover(OLD), &good);
        breaks(
            "steam-10-steam_apps_10_0a1b_library_capsule.jpg_t_2",
            &image,
        );
        assert_eq!(read(&covers, NEW), Some((good.clone(), false)), "{reason}");
        assert_eq!(folder.files(), [old], "{reason}");
    }
}

#[test]
fn what_an_interrupted_download_left_is_deleted_at_the_beginning() {
    let folder = Folder::new();
    let covers = folder.open();
    bring(&covers, &cover(OLD), &jpeg(b"cover"));
    bring(&covers, &icon("a.jpg"), &jpeg(b"icon"));
    let (saved, icons) = (folder.files(), folder.icons());
    let write = |name: &str| fs::write(folder.path().join(name), b"half").unwrap();
    write(&format!("{}.part", saved[0]));
    write("steam-20-other.jpg.part");
    write("../icons/steam-20-other.jpg.part");
    assert_eq!(read(&covers, NEW).unwrap().0, jpeg(b"cover"));

    folder.open();
    assert_eq!(folder.files(), saved);
    assert_eq!(folder.icons(), icons);
}

#[test]
fn a_cover_that_cannot_be_saved_is_still_seen() {
    let folder = Folder::new();
    fs::write(folder.path(), "This is not a folder.").unwrap();
    let covers = folder.open();
    let server = FakeServer::with(&jpeg(b"cover"));
    let brought = covers.download(&cover(OLD), &server, open).unwrap();
    assert_eq!(brought.image, jpeg(b"cover"));
    let error = brought.not_saved.expect("there is nowhere to save it");
    assert!(!error.to_string().is_empty());
    assert_eq!(read(&covers, OLD), None);
}

#[test]
fn a_cover_that_cannot_be_saved_does_not_take_the_one_before_with_it() {
    let folder = Folder::new();
    let covers = folder.open();
    bring(&covers, &cover(OLD), &jpeg(b"old"));
    let files = folder.files();
    // Nothing can be written where the new one goes until it is whole.
    let name = "steam-10-steam_apps_10_0a1b_library_capsule.jpg_t_2.part";
    fs::create_dir(folder.path().join(name)).unwrap();

    let server = FakeServer::with(&jpeg(b"new"));
    let brought = covers.download(&cover(NEW), &server, open).unwrap();
    assert_eq!(brought.image, jpeg(b"new"));
    assert!(brought.not_saved.is_some());
    assert_eq!(read(&covers, NEW), Some((jpeg(b"old"), false)));
    assert!(files.iter().all(|file| folder.files().contains(file)));
}

#[test]
fn each_kind_of_image_only_takes_the_place_of_its_own_kind() {
    let folder = Folder::new();
    let covers = folder.open();
    let image = |picture: &Picture| {
        let saved = covers.read(picture, open)?;
        saved.is_current.then_some(saved.image)
    };
    let (small, big) = (jpeg(b"small"), jpeg(b"large"));
    // The same path, so that only the kind tells them apart.
    bring(&covers, &cover(OLD), &small);
    assert_eq!(covers.read(&large(OLD), open), None, "it is another image");
    bring(&covers, &large(OLD), &big);
    let icons = [icon("apps/10/a.jpg"), icon("apps/10/b.jpg")];
    for icon in &icons {
        bring(&covers, icon, &small);
    }
    assert_eq!(
        (image(&cover(OLD)), image(&large(OLD))),
        (Some(small), Some(big))
    );
    assert_eq!(folder.files().len(), 2);
    assert_eq!(
        folder.icons(),
        ["steam-10-apps_10_a.jpg", "steam-10-apps_10_b.jpg"]
    );
    assert_eq!(covers.read(&icon("apps/10/c.jpg"), open), None);

    let new = jpeg(b"new");
    bring(&covers, &large(NEW), &new);
    assert_eq!(image(&cover(OLD)), Some(jpeg(b"small")));
    assert_eq!(image(&large(NEW)), Some(new.clone()));
    bring(&covers, &cover(NEW), &new);
    assert_eq!(image(&large(NEW)), Some(new));
    assert_eq!(folder.files().len(), 2, "only the ones before are gone");
    assert_eq!(folder.icons().len(), 2);
}

#[test]
fn a_strange_path_stays_inside_of_the_folder() {
    let folder = Folder::new();
    let covers = folder.open();
    for path in [
        "../../library.db",
        "D:\\library.db",
        "a/../../b",
        "ñ:*|<>\"",
    ] {
        bring(&covers, &cover(path), &jpeg(b"cover"));
        let files = folder.files();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].starts_with("steam-10-"), "{files:?}");
        assert!(read(&covers, path).unwrap().1);
    }
    let above = |path: &Path| fs::read_dir(path).unwrap().count();
    assert_eq!(above(folder.0.path()), 1, "only the folder of the covers");
}

/// The same as `OLD`, after something in the page of the game changed.
const OLD_AGAIN: &str = "steam/apps/10/library_600x900.jpg?t=2";

/// When the image before was downloaded.
const SAVED_AT: u64 = 1_700_000_000;
const A_DAY_BEFORE: Timestamp = Timestamp(1_700_000_000 - 24 * 60 * 60);

fn saved_at(folder: &Folder, name: &str) -> SystemTime {
    let file = fs::metadata(folder.path().join(name)).unwrap();
    file.modified().unwrap()
}

/// Saves an image as if it was downloaded long ago, and gives the name of its file.
fn bring_long_ago(folder: &Folder, picture: &Picture, image: &[u8]) -> String {
    let before = folder.files();
    bring(&folder.open(), picture, image);
    let mut files = folder.files().into_iter();
    let name = files.find(|name| !before.contains(name)).unwrap();
    let file = fs::File::options()
        .write(true)
        .open(folder.path().join(&name))
        .unwrap();
    let long_ago = UNIX_EPOCH + Duration::from_secs(SAVED_AT);
    file.set_modified(long_ago).unwrap();
    name
}

#[test]
fn a_cover_that_only_has_another_mark_does_not_arrive_again() {
    for picture in [cover, large] {
        let folder = Folder::new();
        let covers = folder.open();
        let image = jpeg(b"cover");
        let old = bring_long_ago(&folder, &picture(OLD), &image);
        let date = saved_at(&folder, &old);

        let server = FakeServer::that_says(Downloaded::NotChanged);
        let brought = covers.download(&picture(OLD_AGAIN), &server, open).unwrap();
        assert_eq!(server.since(), Some(A_DAY_BEFORE));
        assert!(brought.not_saved.is_none());
        assert_eq!(brought.image, image);
        let new = old.replace("_t_1", "_t_2");
        assert_eq!(folder.files(), [&*new], "only with its new name");
        assert_eq!(fs::read(folder.path().join(&new)).unwrap(), image);
        assert_eq!(saved_at(&folder, &new), date);
        let saved = covers.read(&picture(OLD_AGAIN), open).unwrap();
        assert!(saved.is_current);
    }
}

#[test]
fn a_cover_with_another_mark_that_did_change_arrives() {
    let folder = Folder::new();
    let covers = folder.open();
    let (old, new) = (jpeg(b"old"), jpeg(b"new"));
    let name = bring_long_ago(&folder, &cover(OLD), &old);

    let server = FakeServer::default();
    assert!(covers.download(&cover(OLD_AGAIN), &server, open).is_none());
    assert_eq!(server.since(), Some(A_DAY_BEFORE));
    assert_eq!(folder.files(), [name]);
    assert_eq!(read(&covers, OLD_AGAIN), Some((old, false)));

    let server = FakeServer::with(&new);
    let brought = covers.download(&cover(OLD_AGAIN), &server, open).unwrap();
    assert_eq!(server.since(), Some(A_DAY_BEFORE));
    assert_eq!(brought.image, new);
    assert_eq!(folder.files().len(), 1);
    assert_eq!(read(&covers, OLD_AGAIN), Some((new, true)));
}

#[test]
fn an_image_is_asked_for_whole_if_there_is_not_the_same_one() {
    let image = jpeg(b"new");
    let asks = |folder: &Folder, picture: &Picture| {
        let server = FakeServer::with(&image);
        let brought = folder.open().download(picture, &server, open);
        assert!(brought.is_some());
        server.since()
    };
    let folder = Folder::new();
    assert_eq!(asks(&folder, &cover(OLD)), None, "there is nothing");
    assert_eq!(asks(&folder, &cover(NEW)), None, "it is another image");
    assert_eq!(asks(&folder, &large(OLD_AGAIN)), None, "the other is small");
    // A name that begins in the same way.
    let longer = "steam/apps/10/library_600x900.jpg.png?t=3";
    asks(&folder, &cover(longer));
    assert_eq!(asks(&folder, &cover(OLD)), None);
    asks(&folder, &icon("apps/10/a.jpg?t=1"));
    assert_eq!(asks(&folder, &icon("apps/10/a.jpg?t=2")), None);

    // The one before is broken.
    for (reason, broken) in broken_images() {
        let folder = Folder::new();
        let name = bring_long_ago(&folder, &cover(OLD), &image);
        fs::write(folder.path().join(name), broken).unwrap();
        assert_eq!(asks(&folder, &cover(OLD_AGAIN)), None, "{reason}");
        assert_eq!(folder.files().len(), 1, "{reason}");
    }
}

#[test]
fn a_server_that_says_that_nothing_changed_without_being_asked_has_no_image() {
    let folder = Folder::new();
    let covers = folder.open();
    let server = FakeServer::that_says(Downloaded::NotChanged);
    assert!(covers.download(&cover(OLD), &server, open).is_none());
    bring(&covers, &cover(OLD), &jpeg(b"old"));
    let files = folder.files();
    assert!(covers.download(&cover(NEW), &server, open).is_none());
    assert_eq!(folder.files(), files);
}
