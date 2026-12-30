//! The covers of the games, in a folder of this computer. Each one is only downloaded once.

use std::{error, fmt, fs, io, path::PathBuf};

use crate::{library::Store, steam::Http};

const STEAM_SERVER: &str = "https://shared.steamstatic.com/store_item_assets";

/// The covers of Steam take less than one.
const LARGEST_IMAGE: u64 = 5 * 1024 * 1024;

/// What the name of a file ends in until it has the whole image.
const PART: &str = ".part";

/// Which cover it is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cover {
    pub store: Store,
    pub store_id: String,
    /// Where it is in the server of the store.
    pub path: String,
}

impl Cover {
    /// What the names of all the covers that this game has had begin with.
    fn prefix(&self) -> String {
        let store = match self.store {
            Store::Steam => "steam",
            Store::Xbox => "xbox",
        };
        format!("{store}-{}-", safe(&self.store_id))
    }

    fn file(&self) -> String {
        self.prefix() + &safe(&self.path)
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

/// An image that was in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub image: Vec<u8>,
    /// `false` if it is the one that the game had before, which serves until the new one arrives.
    pub is_current: bool,
}

/// Why there is no cover.
#[derive(Debug)]
pub enum Error {
    /// The server does not have it, or it did not arrive whole.
    NotDownloaded,
    /// The file was not a whole image. It is no longer there.
    Broken,
    NotSaved(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDownloaded => f.write_str("the cover did not arrive"),
            Self::Broken => f.write_str("the file of the cover was broken"),
            Self::NotSaved(error) => write!(f, "the cover was not saved: {error}"),
        }
    }
}

impl error::Error for Error {}

/// The server of the covers. It has no way to receive the key of a person.
pub trait Download: Send + Sync {
    /// What is at a path of the server, or `None` if it did not arrive whole.
    fn download(&self, path: &str) -> Option<Vec<u8>>;
}

impl Download for Http {
    fn download(&self, path: &str) -> Option<Vec<u8>> {
        self.file(&format!("{STEAM_SERVER}/{path}"), LARGEST_IMAGE)
    }
}

/// The folder. Several threads can use it at the same time, each one with its own cover.
pub struct Covers {
    folder: PathBuf,
}

impl Covers {
    /// Deletes what was left halfway the last time. The folder may not exist yet.
    pub fn open(folder: PathBuf) -> Self {
        let covers = Self { folder };
        for name in covers.names().filter(|name| name.ends_with(PART)) {
            covers.delete(&name);
        }
        covers
    }

    /// The cover that is saved, or the one that the game had before.
    pub fn read(&self, cover: &Cover) -> Result<Option<Saved>, Error> {
        let current = cover.file();
        let saved = |name: &str, is_current| {
            let image = fs::read(self.folder.join(name)).ok()?;
            Some((image, is_current))
        };
        let found = saved(&current, true)
            .map(|found| (current, found))
            .or_else(|| {
                let old = self.others(cover).next()?;
                let found = saved(&old, false)?;
                Some((old, found))
            });
        let Some((name, (image, is_current))) = found else {
            return Ok(None);
        };
        if !is_whole(&image) {
            self.delete(&name);
            return Err(Error::Broken);
        }
        Ok(Some(Saved { image, is_current }))
    }

    /// Brings the cover from the server and saves it instead of the one that the game had before.
    pub fn download(&self, cover: &Cover, server: &dyn Download) -> Result<Vec<u8>, Error> {
        let image = server
            .download(&cover.path)
            .filter(|image| is_whole(image))
            .ok_or(Error::NotDownloaded)?;
        self.save(&cover.file(), &image).map_err(Error::NotSaved)?;
        for old in self.others(cover) {
            self.delete(&old);
        }
        Ok(image)
    }

    /// Deletes a cover that turned out not to be an image.
    pub fn forget(&self, cover: &Cover) {
        self.delete(&cover.file());
    }

    /// The file has its name once it is whole, so an app that closes halfway does not leave half a
    /// cover.
    fn save(&self, name: &str, image: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let part = format!("{name}{PART}");
        let saved = fs::write(self.folder.join(&part), image)
            .and_then(|()| fs::rename(self.folder.join(&part), self.folder.join(name)));
        if saved.is_err() {
            self.delete(&part);
        }
        saved
    }

    /// The other covers that a game has had.
    fn others(&self, cover: &Cover) -> impl Iterator<Item = String> + use<> {
        let (prefix, current) = (cover.prefix(), cover.file());
        self.names().filter(move |name| {
            name.starts_with(&prefix) && *name != current && !name.ends_with(PART)
        })
    }

    fn names(&self) -> impl Iterator<Item = String> + use<> {
        // Without a folder there are no covers.
        fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .filter_map(|file| file.ok()?.file_name().into_string().ok())
    }

    /// If it fails, the file only takes up space. The next time that it matters, it is deleted.
    fn delete(&self, name: &str) {
        let _ = fs::remove_file(self.folder.join(name));
    }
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
    use std::io::Read;

    use ureq::{
        Body, SendBody,
        http::{Request as Sent, Response as Received},
        middleware::MiddlewareNext,
    };

    use super::*;
    use crate::steam::{Key, Request, Transport};

    const KEY: &str = "0123456789abcdef0123456789abcdef";
    const PATH: &str = "steam/apps/10/library_600x900.jpg?t=1";

    type Answer = Result<Received<Body>, ureq::Error>;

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
        assert_eq!(server.download(PATH), Some(b"image".to_vec()));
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
                .download(PATH)
                .map(|image| image.len() as u64)
        };
        assert_eq!(size(LARGEST_IMAGE), Some(LARGEST_IMAGE));
        assert_eq!(size(LARGEST_IMAGE + 1), None, "it is too large");

        let cut = server(|_| ok(Body::builder().reader(Cut(false))));
        assert_eq!(cut.download(PATH), None);
        for status in [301, 404, 500] {
            let other = server(move |_| {
                let body = Body::builder().data("Something else");
                Ok(Received::builder().status(status).body(body)?)
            });
            assert_eq!(other.download(PATH), None, "{status}");
        }
        let offline = server(|_| Err(ureq::Error::HostNotFound));
        assert_eq!(offline.download(PATH), None);
    }
}
