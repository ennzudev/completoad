//! The covers of the games and the icons of their achievements, in folders of this computer. Each
//! one is only downloaded once.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{library::Store, steam::Http};

const STEAM_SERVER: &str = "https://shared.steamstatic.com";

/// The images of Steam take less than one.
const LARGEST_IMAGE: u64 = 5 * 1024 * 1024;

/// What the name of a file ends in until it has the whole image.
const PART: &str = ".part";

/// An image of a game, and where it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Picture {
    pub kind: Kind,
    pub store: Store,
    /// What the store calls the game.
    pub store_id: String,
    /// Where it is in the server of the store, from the folder of its kind.
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The one of the shelf.
    Cover,
    /// The one of the screen of the game.
    LargeCover,
    /// The one of an achievement. A game has many.
    Icon,
}

impl Picture {
    /// What the names of all the images of this kind that this game has had begin with.
    fn prefix(&self) -> String {
        let kind = match self.kind {
            Kind::Cover | Kind::Icon => "",
            Kind::LargeCover => "large-",
        };
        let store = match self.store {
            Store::Steam => "steam",
            Store::Xbox => "xbox",
        };
        format!("{kind}{store}-{}-", safe(&self.store_id))
    }

    fn file(&self) -> String {
        self.prefix() + &safe(&self.path)
    }

    /// Where it is, in full.
    fn address(&self) -> String {
        let folder = match self.kind {
            Kind::Cover | Kind::LargeCover => "store_item_assets",
            Kind::Icon => "community_assets",
        };
        format!("{STEAM_SERVER}/{folder}/{}", self.path)
    }
}

/// Leaves only what the name of a file can have in any system.
fn safe(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            '-' | '.' => letter,
            _ if letter.is_ascii_alphanumeric() => letter,
            _ => '_',
        })
        .collect()
}

/// An image that was in the folder, once it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved<T> {
    pub image: T,
    /// `false` if it is the one that the game had before, which serves until the new one arrives.
    pub is_current: bool,
}

/// An image that arrived from the server, once it is open.
#[derive(Debug)]
pub struct Brought<T> {
    pub image: T,
    /// Why it is not in the folder, if it could not be saved. It can be seen anyway.
    pub not_saved: Option<io::Error>,
}

/// The server of the images. It has no way to receive the key of a person.
pub trait Download: Send + Sync {
    /// What the server has for an image, or `None` if it did not arrive whole.
    fn download(&self, picture: &Picture) -> Option<Vec<u8>>;
}

impl Download for Http {
    fn download(&self, picture: &Picture) -> Option<Vec<u8>> {
        self.file(&picture.address(), LARGEST_IMAGE)
    }
}

/// The folders of the images. Several threads can use them at the same time, each one with its own
/// image.
///
/// Whoever wants an image says how to open it. Nothing takes the place of another image until it is
/// open, because one that arrives whole may still not be an image.
pub struct Covers {
    covers: PathBuf,
    /// They are apart because there are thousands of them, and looking for the cover that a game had
    /// before goes through the whole folder.
    icons: PathBuf,
}

impl Covers {
    /// Takes the folder of the app, and deletes what was left halfway the last time. The ones of
    /// the images may not exist yet.
    pub fn open(folder: &Path) -> Self {
        let covers = Self {
            covers: folder.join("covers"),
            icons: folder.join("icons"),
        };
        for folder in [&covers.covers, &covers.icons] {
            for name in names(folder).filter(|name| name.ends_with(PART)) {
                delete(folder, &name);
            }
        }
        covers
    }

    /// The image that is saved, or the one that the game had before. One that does not open is
    /// deleted, as if it was never there.
    pub fn read<T>(
        &self,
        picture: &Picture,
        open: impl Fn(&[u8]) -> Option<T>,
    ) -> Option<Saved<T>> {
        let folder = self.folder(picture);
        let read = |name: &str| {
            let image = fs::read(folder.join(name)).ok()?;
            let opened = Some(&image).filter(|image| is_whole(image));
            let opened = opened.and_then(|image| open(image));
            if opened.is_none() {
                delete(folder, name);
            }
            opened
        };
        if let Some(image) = read(&picture.file()) {
            return Some(Saved {
                image,
                is_current: true,
            });
        }
        let image = self.others(picture).find_map(|old| read(&old))?;
        Some(Saved {
            image,
            is_current: false,
        })
    }

    /// Brings an image from the server and, if it opens, saves it instead of the one that the game
    /// had before. `None` if the server does not have it, or if it did not arrive whole.
    pub fn download<T>(
        &self,
        picture: &Picture,
        server: &dyn Download,
        open: impl Fn(&[u8]) -> Option<T>,
    ) -> Option<Brought<T>> {
        let bytes = server.download(picture).filter(|image| is_whole(image))?;
        let image = open(&bytes)?;
        let saved = self.save(picture, &bytes);
        if saved.is_ok() {
            for old in self.others(picture) {
                delete(self.folder(picture), &old);
            }
        }
        Some(Brought {
            image,
            not_saved: saved.err(),
        })
    }

    /// The file has its name once it is whole, so an app that closes halfway does not leave half an
    /// image.
    fn save(&self, picture: &Picture, image: &[u8]) -> io::Result<()> {
        let (folder, name) = (self.folder(picture), picture.file());
        fs::create_dir_all(folder)?;
        let part = format!("{name}{PART}");
        let saved = fs::write(folder.join(&part), image)
            .and_then(|()| fs::rename(folder.join(&part), folder.join(name)));
        if saved.is_err() {
            delete(folder, &part);
        }
        saved
    }

    fn folder(&self, picture: &Picture) -> &Path {
        match picture.kind {
            Kind::Cover | Kind::LargeCover => &self.covers,
            Kind::Icon => &self.icons,
        }
    }

    /// The other images that a game has had in the place of this one.
    fn others(&self, picture: &Picture) -> impl Iterator<Item = String> {
        // An icon does not take the place of another one.
        let folder = (picture.kind != Kind::Icon).then(|| self.folder(picture));
        let (prefix, current) = (picture.prefix(), picture.file());
        folder.into_iter().flat_map(names).filter(move |name| {
            name.starts_with(&prefix) && *name != current && !name.ends_with(PART)
        })
    }
}

fn names(folder: &Path) -> impl Iterator<Item = String> + use<> {
    // Without a folder there are no images.
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|file| file.ok()?.file_name().into_string().ok())
}

/// If it fails, the file only takes up space. The next time that it matters, it is deleted.
fn delete(folder: &Path, name: &str) {
    let _ = fs::remove_file(folder.join(name));
}

/// Whether an image has its beginning and its end. A JPEG that was cut short can be decoded, and
/// the part that is missing is gray.
fn is_whole(image: &[u8]) -> bool {
    let mut pairs = image.windows(2);
    if image.starts_with(&[0xFF, 0xD8, 0xFF]) {
        // The header can have a smaller image, which has its own end, so the one that counts is
        // after the last place where the data begins.
        let data = pairs.rposition(|pair| pair == [0xFF, 0xDA]);
        data.is_some_and(|data| image[data..].windows(2).any(|pair| pair == [0xFF, 0xD9]))
    } else {
        image.starts_with(b"\x89PNG\r\n\x1a\n") && image.ends_with(b"IEND\xAE\x42\x60\x82")
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Read,
        sync::{Arc, Mutex},
    };

    use serde_json::json;
    use ureq::{
        Body, SendBody,
        http::{Request as Sent, Response as Received},
        middleware::MiddlewareNext,
    };

    use super::*;
    use crate::steam::{self, Key, Request, Transport};

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const PATH: &str = "steam/apps/10/library_600x900.jpg?t=1";

    type Answer = Result<Received<Body>, ureq::Error>;

    fn picture(kind: Kind, path: &str) -> Picture {
        Picture {
            kind,
            store: Store::Steam,
            store_id: "10".to_owned(),
            path: path.to_owned(),
        }
    }

    fn cover() -> Picture {
        picture(Kind::Cover, PATH)
    }

    /// The real one, but something else answers it, so it does not reach the network.
    fn server(answer: impl Fn(&Sent<SendBody<'_>>) -> Answer + Send + Sync + 'static) -> Http {
        Http::answered_by(move |sent: Sent<SendBody<'_>>, _: MiddlewareNext<'_>| answer(&sent))
    }

    fn ok(body: Body) -> Answer {
        Ok(Received::new(body))
    }

    #[test]
    fn a_cover_is_asked_without_the_key() {
        let server = server(|sent| {
            let address = sent.uri().to_string();
            if address.starts_with("https://api.steampowered.com/") {
                assert!(sent.headers().contains_key("x-webapi-key"));
                return ok(Body::builder().data("{}"));
            }
            assert_eq!(
                address,
                format!("https://shared.steamstatic.com/store_item_assets/{PATH}")
            );
            assert!(!sent.headers().contains_key("x-webapi-key"));
            let headers = format!("{:?}", sent.headers()).to_lowercase();
            assert!(!headers.contains(KEY), "{headers}");
            ok(Body::builder().data("image"))
        });
        // The same one that has just used the key.
        let key = Key::parse(KEY).unwrap();
        let request = Request {
            path: "IPlayerService/GetOwnedGames/v1",
            parameters: Vec::new(),
            key: Some(&key),
        };
        server.send(&request).unwrap();
        assert_eq!(server.download(&cover()), Some(b"image".to_vec()));
    }

    #[test]
    fn each_kind_of_image_is_asked_where_the_store_has_it() {
        // What a sync saves for an achievement whose icon has this name.
        let icon = steam::icon("10", &json!("0a1b.jpg")).unwrap();
        // The libraries from before the icons have the paths of their covers saved like this one.
        for (kind, path, address) in [
            (
                Kind::Cover,
                PATH,
                "https://shared.steamstatic.com/store_item_assets/steam/apps/10/library_600x900.jpg?t=1",
            ),
            (
                Kind::LargeCover,
                PATH,
                "https://shared.steamstatic.com/store_item_assets/steam/apps/10/library_600x900.jpg?t=1",
            ),
            (
                Kind::Icon,
                &icon,
                "https://shared.steamstatic.com/community_assets/images/apps/10/0a1b.jpg",
            ),
        ] {
            let asked = Arc::new(Mutex::new(Vec::new()));
            let seen = asked.clone();
            let server = server(move |sent| {
                seen.lock().unwrap().push(sent.uri().to_string());
                ok(Body::builder().data("Not an image"))
            });
            let folder = tempfile::tempdir().unwrap();
            let covers = Covers::open(folder.path());
            let brought = covers.download(&picture(kind, path), &server, |_| Some(()));
            assert!(brought.is_none(), "{kind:?}");
            assert_eq!(*asked.lock().unwrap(), [address], "{kind:?}");
        }
    }

    /// Breaks after the first bytes.
    struct Cut(bool);

    impl Read for Cut {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                return Err(io::ErrorKind::ConnectionReset.into());
            }
            buffer[0] = b'i';
            Ok(1)
        }
    }

    #[test]
    fn only_a_whole_answer_is_a_cover() {
        let size = |size: u64| {
            server(move |_| ok(Body::builder().reader(io::repeat(0).take(size))))
                .download(&cover())
                .map(|image| image.len() as u64)
        };
        assert_eq!(size(LARGEST_IMAGE), Some(LARGEST_IMAGE));
        assert_eq!(size(LARGEST_IMAGE + 1), None, "it is too large");

        let cut = server(|_| ok(Body::builder().reader(Cut(false))));
        assert_eq!(cut.download(&cover()), None);
        for status in [301, 404, 500] {
            let other = server(move |_| {
                let body = Body::builder().data("Something else");
                Ok(Received::builder().status(status).body(body)?)
            });
            assert_eq!(other.download(&cover()), None, "{status}");
        }
        let offline = server(|_| Err(ureq::Error::HostNotFound));
        assert_eq!(offline.download(&cover()), None);
    }
}
