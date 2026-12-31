//! No test uses the network. The images are only the beginning and the end of one.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use completoad_core::{
    covers::{Cover, Covers, Download},
    library::Store,
};
use tempfile::TempDir;

/// Has one image, or none, and remembers what it was asked for.
#[derive(Default)]
struct FakeServer {
    image: Option<Vec<u8>>,
    asked: Mutex<Vec<String>>,
}

impl FakeServer {
    fn with(image: &[u8]) -> Self {
        Self {
            image: Some(image.to_owned()),
            ..Self::default()
        }
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Download for FakeServer {
    fn download(&self, path: &str) -> Option<Vec<u8>> {
        self.asked.lock().unwrap().push(path.to_owned());
        self.image.clone()
    }
}

/// A folder for the covers, which does not exist until there is one.
struct Folder(TempDir);

impl Folder {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("a temporary folder can be created"))
    }

    fn path(&self) -> PathBuf {
        self.0.path().join("covers")
    }

    fn open(&self) -> Covers {
        Covers::open(self.path())
    }

    /// The names of its files.
    fn files(&self) -> Vec<String> {
        let files = fs::read_dir(self.path()).into_iter().flatten();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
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

fn cover(path: &str) -> Cover {
    Cover {
        store: Store::Steam,
        store_id: "10".to_owned(),
        path: path.to_owned(),
    }
}

/// The image of a cover, and whether it is the one that the store has now.
fn read(covers: &Covers, path: &str) -> Option<(Vec<u8>, bool)> {
    let saved = covers.read(&cover(path)).expect("it can be read")?;
    Some((saved.image, saved.is_current))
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
        assert_eq!(covers.download(&cover(path), &server).unwrap(), image);
        assert_eq!(server.asked(), [path]);
        assert_eq!(folder.files(), [name]);

        // `read` has no way to reach the server.
        assert_eq!(read(&covers, path), Some((image.clone(), true)));
        assert_eq!(read(&folder.open(), path), Some((image, true)));
    }
}

#[test]
fn the_old_cover_stays_until_the_new_one_is_saved() {
    let folder = Folder::new();
    let covers = folder.open();
    let (old, new) = (jpeg(b"old"), jpeg(b"new"));
    covers
        .download(&cover(OLD), &FakeServer::with(&old))
        .unwrap();
    // Its id starts with the same digits.
    let other = Cover {
        store_id: "100".to_owned(),
        ..cover(OLD)
    };
    covers.download(&other, &FakeServer::with(&old)).unwrap();

    assert_eq!(read(&covers, NEW), Some((old.clone(), false)));
    covers
        .download(&cover(NEW), &FakeServer::default())
        .expect_err("the server does not have it");
    assert_eq!(read(&covers, NEW), Some((old.clone(), false)));

    covers
        .download(&cover(NEW), &FakeServer::with(&new))
        .unwrap();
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
        covers.read(&other).unwrap().map(|saved| saved.image),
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
        covers
            .download(&cover(OLD), &server)
            .expect_err("there is no cover");
        assert_eq!(server.asked(), [OLD], "{reason}");
        assert!(folder.files().is_empty(), "{reason}: {:?}", folder.files());
        assert_eq!(read(&covers, OLD), None, "{reason}");
    }
}

#[test]
fn a_file_that_is_broken_is_deleted() {
    let folder = Folder::new();
    let covers = folder.open();
    let save = |image: &[u8]| {
        covers
            .download(&cover(OLD), &FakeServer::with(&jpeg(b"cover")))
            .unwrap();
        let file = folder.path().join(&folder.files()[0]);
        fs::write(file, image).unwrap();
    };
    for (reason, image) in broken_images() {
        save(&image);
        covers.read(&cover(OLD)).expect_err("the file is broken");
        assert!(folder.files().is_empty(), "{reason}");
        assert_eq!(read(&covers, OLD), None, "{reason}");
    }

    // It looks whole, but nobody could decode it.
    save(&jpeg(b"not a cover"));
    covers.forget(&cover(OLD));
    assert!(folder.files().is_empty());
    covers.forget(&cover(OLD));
}

#[test]
fn what_an_interrupted_download_left_is_deleted_at_the_beginning() {
    let folder = Folder::new();
    let covers = folder.open();
    covers
        .download(&cover(OLD), &FakeServer::with(&jpeg(b"cover")))
        .unwrap();
    let saved = folder.files();
    let write = |name: &str| fs::write(folder.path().join(name), b"half").unwrap();
    write(&format!("{}.part", saved[0]));
    write("steam-20-other.jpg.part");
    assert_eq!(read(&covers, NEW).unwrap().0, jpeg(b"cover"));

    folder.open();
    assert_eq!(folder.files(), saved);
}

#[test]
fn a_cover_that_cannot_be_saved_is_an_error() {
    let folder = Folder::new();
    fs::write(folder.path(), "This is not a folder.").unwrap();
    let covers = folder.open();
    let error = covers
        .download(&cover(OLD), &FakeServer::with(&jpeg(b"cover")))
        .expect_err("there is nowhere to save it");
    assert!(!error.to_string().is_empty());
    assert_eq!(read(&covers, OLD), None);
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
        covers
            .download(&cover(path), &FakeServer::with(&jpeg(b"cover")))
            .unwrap();
        let files = folder.files();
        assert_eq!(files.len(), 1, "{files:?}");
        assert!(files[0].starts_with("steam-10-"), "{files:?}");
        assert!(read(&covers, path).unwrap().1);
    }
    let above = |path: &Path| fs::read_dir(path).unwrap().count();
    assert_eq!(above(folder.0.path()), 1, "only the folder of the covers");
}
