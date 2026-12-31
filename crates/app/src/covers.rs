//! The covers that are on the screen. The rest are let go, because all of them together would not
//! fit in the memory that the app can use.

#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    sync::Arc,
    time::Duration,
};

use completoad_core::covers::{Cover, Covers, Download, Error, Saved};
use gpui::{App, Context, ImageFrame, RenderImage, Task, Window};
use image::{ImageReader, Limits, imageops::FilterType};

use crate::shelf::ShelfView;

/// How many covers are read or downloaded at the same time.
const AT_ONCE: usize = 4;

/// The longest side that an image can have. A larger one is not a cover.
const LONGEST_SIDE: u32 = 4096;

/// A cover that has to be on the screen, and the width in which it is seen, in pixels of the
/// screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub cover: Cover,
    pub width: u32,
}

pub struct CoverImages {
    server: Arc<dyn Download>,
    /// `None` until the library opens.
    folder: Option<Arc<Covers>>,
    /// The ones that matter the most go first.
    wanted: Vec<Wanted>,
    ready: HashMap<Cover, Ready>,
    loading: HashMap<Cover, Task<()>>,
    /// With the width of the last time that it was tried.
    failed: HashMap<Cover, (Failed, u32)>,
}

struct Ready {
    image: Arc<RenderImage>,
    /// The width that it was asked for.
    width: u32,
    /// `false` if it is the one that the game had before.
    is_current: bool,
}

/// What there is of a cover that did not arrive. Nobody asks for it again until the next sync.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failed {
    Nothing,
    /// The one that the game had before is still in the folder.
    HasOld,
}

/// What can be shown of a cover.
pub enum Shown {
    Image(Arc<RenderImage>),
    /// It can still arrive.
    NotYet,
    Nothing,
}

impl CoverImages {
    pub fn new(server: Arc<dyn Download>) -> Self {
        Self {
            server,
            folder: None,
            wanted: Vec::new(),
            ready: HashMap::new(),
            loading: HashMap::new(),
            failed: HashMap::new(),
        }
    }

    pub fn open(&mut self, folder: Arc<Covers>) {
        self.folder = Some(folder);
    }

    /// Lets the ones that failed be asked for again.
    pub fn try_again(&mut self) {
        self.failed.clear();
    }

    pub fn get(&self, cover: &Cover) -> Shown {
        match self.ready.get(cover) {
            Some(ready) => Shown::Image(ready.image.clone()),
            None if self.has_nothing(cover) => Shown::Nothing,
            None => Shown::NotYet,
        }
    }

    /// Lets go of every cover that is not here, and brings the ones that are missing.
    pub fn show(&mut self, wanted: Vec<Wanted>, window: &mut Window, cx: &mut Context<ShelfView>) {
        if self.wanted != wanted {
            let covers: HashSet<&Cover> = wanted.iter().map(|wanted| &wanted.cover).collect();
            for (_, ready) in self.ready.extract_if(|cover, _| !covers.contains(cover)) {
                cx.drop_image(ready.image, Some(window));
            }
            self.wanted = wanted;
        }
        self.load_more(cx);
    }

    /// The ones that nobody wants anymore never start.
    fn load_more(&mut self, cx: &mut Context<ShelfView>) {
        let Some(folder) = &self.folder else {
            return;
        };
        for wanted in &self.wanted {
            if self.loading.len() == AT_ONCE {
                break;
            }
            if self.loading.contains_key(&wanted.cover) || !self.is_missing(wanted) {
                continue;
            }
            let server = self.server.clone();
            let server = (!self.failed.contains_key(&wanted.cover)).then_some(server);
            let task = load(wanted.clone(), folder.clone(), server, cx);
            self.loading.insert(wanted.cover.clone(), task);
        }
    }

    fn is_missing(&self, Wanted { cover, width }: &Wanted) -> bool {
        let failed = self.failed.get(cover);
        match self.ready.get(cover) {
            Some(ready) if ready.width == *width => !ready.is_current && failed.is_none(),
            // The folder can have it for this width. If it does not, the one before stays.
            Some(_) => failed.is_none_or(|(_, tried)| tried != width),
            None => !self.has_nothing(cover),
        }
    }

    fn has_nothing(&self, cover: &Cover) -> bool {
        matches!(self.failed.get(cover), Some((Failed::Nothing, _)))
    }

    fn arrived(&mut self, wanted: &Wanted, image: RenderImage, is_current: bool, cx: &mut App) {
        // It is saved in the folder if someone wants it later.
        if !self.wanted.iter().any(|other| other.cover == wanted.cover) {
            return;
        }
        let ready = Ready {
            image: Arc::new(image),
            width: wanted.width,
            is_current,
        };
        if let Some(before) = self.ready.insert(wanted.cover.clone(), ready) {
            cx.drop_image(before.image, None);
        }
    }

    /// It ended, well or not.
    fn finished(
        &mut self,
        Wanted { cover, width }: &Wanted,
        failed: Option<Failed>,
        cx: &mut Context<ShelfView>,
    ) {
        self.loading.remove(cover);
        if let Some(failed) = failed {
            self.failed.insert(cover.clone(), (failed, *width));
        }
        self.load_more(cx);
    }
}

/// Shows the cover of the folder, and then downloads it if it is not the current one. Without a
/// server, what is in the folder is all there is.
fn load(
    wanted: Wanted,
    folder: Arc<Covers>,
    server: Option<Arc<dyn Download>>,
    cx: &mut Context<ShelfView>,
) -> Task<()> {
    cx.spawn(async move |shelf, cx| {
        let Wanted { cover, width } = wanted.clone();
        let read = cx.background_executor().spawn({
            let (folder, cover) = (folder.clone(), cover.clone());
            async move { read(&folder, &cover, width) }
        });
        let (mut failed, may_download) = match read.await {
            Found::Image { image, is_current } => {
                let _ = shelf.update(cx, |shelf, cx| {
                    shelf.covers.arrived(&wanted, image, is_current, cx);
                    cx.notify();
                });
                let failed = (!is_current).then_some(Failed::HasOld);
                (failed, !is_current)
            }
            Found::Nothing => (Some(Failed::Nothing), true),
            Found::Broken => (Some(Failed::Nothing), false),
        };
        if let Some(server) = server.filter(|_| may_download) {
            let download = cx.background_executor().spawn({
                let cover = cover.clone();
                async move { download(&folder, &cover, &*server, width) }
            });
            if let Some(image) = download.await {
                failed = None;
                let _ = shelf.update(cx, |shelf, cx| {
                    shelf.covers.arrived(&wanted, image, true, cx);
                });
            }
        }
        let _ = shelf.update(cx, |shelf, cx| {
            shelf.covers.finished(&wanted, failed, cx);
            cx.notify();
        });
    })
}

/// What the folder has.
enum Found {
    Image {
        image: RenderImage,
        is_current: bool,
    },
    Nothing,
    /// It was not an image, and it is no longer there.
    Broken,
}

fn read(folder: &Covers, cover: &Cover, width: u32) -> Found {
    let Saved { image, is_current } = match folder.read(cover) {
        Ok(Some(saved)) => saved,
        Ok(None) => return Found::Nothing,
        Err(_) => return Found::Broken,
    };
    match decode(&image, width) {
        Some(image) => Found::Image { image, is_current },
        None if is_current => {
            folder.forget(cover);
            Found::Broken
        }
        // The new one takes its place.
        None => Found::Nothing,
    }
}

fn download(
    folder: &Covers,
    cover: &Cover,
    server: &dyn Download,
    width: u32,
) -> Option<RenderImage> {
    let image = match folder.download(cover, server) {
        Ok(image) => image,
        Err(error) => {
            // The others are normal: a game without a cover, or no connection.
            if let Error::NotSaved(_) = error {
                eprintln!("Could not bring a cover: {error}");
            }
            return None;
        }
    };
    let decoded = decode(&image, width);
    if decoded.is_none() {
        folder.forget(cover);
    }
    decoded
}

/// Leaves an image in the size in which it is seen. It is never made larger.
fn decode(bytes: &[u8], width: u32) -> Option<RenderImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    reader.limits(limits);
    let mut image = reader.decode().ok()?;

    // A cover is two wide and three tall. One with another shape fills that space.
    let (across, down) = (f64::from(image.width()), f64::from(image.height()));
    let (width, height) = (f64::from(width), f64::from(width) * 1.5);
    let smaller = (width / across).max(height / down);
    if smaller < 1. {
        let side = |side: f64| ((side * smaller).round() as u32).max(1);
        image = image.resize_exact(side(across), side(down), FilterType::CatmullRom);
    }

    let image = image.into_rgba8();
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame = ImageFrame::from_bgra(width, height, pixels, Duration::ZERO).ok()?;
    Some(RenderImage::from_frames([frame]))
}
