//! The covers and the icons that are on the screen. The rest are let go, because all of them
//! together would not fit in the memory that the app can use.

#[cfg(test)]
pub mod tests;

use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use completoad_core::{
    covers::{Covers, Download, Downloaded, Picture},
    library::Timestamp,
};
use gpui::{App, Context, ImageFrame, RenderImage, Size, Task, Window, prelude::*};
use image::{ImageReader, Limits, imageops::FilterType};

/// How many images are read or downloaded at the same time.
const AT_ONCE: usize = 4;

/// The longest side that an image can have. A larger one is not a cover.
const LONGEST_SIDE: u32 = 4096;

/// An image that has to be on the screen, and the size in which it is seen, in pixels of the
/// screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub picture: Picture,
    pub size: Size<u32>,
}

/// Who shows images. Each one says which ones it needs, and does not take the ones of the others.
#[derive(Clone, Copy)]
pub enum Place {
    Shelf,
    Detail,
    Search,
    Pinned,
    Menu,
}

pub struct CoverImages {
    server: Arc<dyn Download>,
    /// Whether the server can be asked for anything.
    uses_server: Arc<AtomicBool>,
    /// `None` until the library opens.
    folder: Option<Arc<Covers>>,
    /// What each place asked for.
    asked: [Vec<Wanted>; 5],
    /// All of it, with each image only once. The ones that matter the most go first.
    wanted: Vec<Wanted>,
    ready: HashMap<Picture, Ready>,
    loading: HashMap<Picture, Task<()>>,
    /// With the size of the last time that it was tried.
    failed: HashMap<Picture, (Failed, Size<u32>)>,
}

struct Ready {
    image: Arc<RenderImage>,
    /// The size that it was asked for.
    size: Size<u32>,
    /// `false` if it is the one that the game had before.
    is_current: bool,
}

/// What there is of an image that did not arrive. Nobody asks for it again until the next sync.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Failed {
    Nothing,
    /// The one that the game had before is still in the folder.
    HasOld,
}

/// What can be shown of an image.
#[derive(Clone)]
pub enum Shown {
    Image(Arc<RenderImage>),
    /// It can still arrive.
    NotYet,
    Nothing,
}

/// Every download goes through here, also the ones that were waiting for their turn when the person
/// turned the server off.
struct WhileItIsUsed {
    server: Arc<dyn Download>,
    is_used: Arc<AtomicBool>,
}

impl Download for WhileItIsUsed {
    fn download(&self, picture: &Picture, since: Option<Timestamp>) -> Downloaded {
        if self.is_used.load(Ordering::Relaxed) {
            self.server.download(picture, since)
        } else {
            Downloaded::Nothing
        }
    }
}

impl CoverImages {
    pub fn new(server: Arc<dyn Download>) -> Self {
        let uses_server = Arc::new(AtomicBool::new(true));
        let server = Arc::new(WhileItIsUsed {
            server,
            is_used: uses_server.clone(),
        });
        Self {
            server,
            uses_server,
            folder: None,
            asked: Default::default(),
            wanted: Vec::new(),
            ready: HashMap::new(),
            loading: HashMap::new(),
            failed: HashMap::new(),
        }
    }

    pub fn open(&mut self, folder: Arc<Covers>) {
        self.folder = Some(folder);
    }

    /// Without the server, what is in the folder is all there is. With it again, what was missing
    /// is asked for.
    pub fn use_server(&mut self, uses_server: bool, cx: &mut Context<Self>) {
        self.uses_server.store(uses_server, Ordering::Relaxed);
        if uses_server {
            self.try_again(cx);
        }
    }

    /// Lets the ones that failed be asked for again.
    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        self.failed.clear();
        cx.notify();
    }

    pub fn get(&self, picture: &Picture) -> Shown {
        match self.ready.get(picture) {
            Some(ready) => Shown::Image(ready.image.clone()),
            None if self.has_nothing(picture) => Shown::Nothing,
            None => Shown::NotYet,
        }
    }

    /// Lets go of every image that no place needs anymore, and brings the ones that are missing.
    pub fn show(
        &mut self,
        place: Place,
        wanted: Vec<Wanted>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = &mut self.asked[place as usize];
        if *asked != wanted {
            *asked = wanted;
            self.wanted = all_of(&self.asked);
            let pictures: HashSet<_> = self.wanted.iter().map(|wanted| &wanted.picture).collect();
            for (_, ready) in self
                .ready
                .extract_if(|picture, _| !pictures.contains(picture))
            {
                cx.drop_image(ready.image, Some(window));
            }
        }
        self.load_more(cx);
    }

    /// The ones that nobody wants anymore never start.
    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = &self.folder else {
            return;
        };
        for wanted in &self.wanted {
            if self.loading.len() == AT_ONCE {
                break;
            }
            if self.loading.contains_key(&wanted.picture) || !self.is_missing(wanted) {
                continue;
            }
            let server = self.server.clone();
            let server = (!self.failed.contains_key(&wanted.picture)).then_some(server);
            let task = load(wanted.clone(), folder.clone(), server, cx);
            self.loading.insert(wanted.picture.clone(), task);
        }
    }

    fn is_missing(&self, Wanted { picture, size }: &Wanted) -> bool {
        let failed = self.failed.get(picture);
        match self.ready.get(picture) {
            Some(ready) if ready.size == *size => !ready.is_current && failed.is_none(),
            // The folder can have it for this size. If it does not, the one before stays.
            Some(_) => failed.is_none_or(|(_, tried)| tried != size),
            None => !self.has_nothing(picture),
        }
    }

    fn has_nothing(&self, picture: &Picture) -> bool {
        matches!(self.failed.get(picture), Some((Failed::Nothing, _)))
    }

    fn arrived(&mut self, wanted: &Wanted, image: RenderImage, is_current: bool, cx: &mut App) {
        // It is saved in the folder if someone wants it later.
        let mut still_wanted = self.wanted.iter();
        if !still_wanted.any(|other| other.picture == wanted.picture) {
            return;
        }
        let ready = Ready {
            image: Arc::new(image),
            size: wanted.size,
            is_current,
        };
        if let Some(before) = self.ready.insert(wanted.picture.clone(), ready) {
            cx.drop_image(before.image, None);
        }
    }

    /// It ended, well or not.
    fn finished(
        &mut self,
        Wanted { picture, size }: &Wanted,
        failed: Option<Failed>,
        cx: &mut Context<Self>,
    ) {
        self.loading.remove(picture);
        if let Some(failed) = failed {
            self.failed.insert(picture.clone(), (failed, *size));
        }
        self.load_more(cx);
    }
}

/// What all the places need. The ones that go in front of the others when they need something are
/// first, and the small ones of the menu are last. An image that several need is only once, in its
/// largest size.
fn all_of([shelf, detail, search, pinned, menu]: &[Vec<Wanted>; 5]) -> Vec<Wanted> {
    let mut all: Vec<Wanted> = Vec::new();
    let mut places: HashMap<&Picture, usize> = HashMap::new();
    let all_places = [search, detail, pinned, shelf, menu];
    for wanted in all_places.into_iter().flatten() {
        match places.get(&wanted.picture) {
            Some(place) => all[*place].size = all[*place].size.max(&wanted.size),
            None => {
                places.insert(&wanted.picture, all.len());
                all.push(wanted.clone());
            }
        }
    }
    all
}

/// Shows the image of the folder, and then downloads it if it is not the current one. Without a
/// server, what is in the folder is all there is.
fn load(
    wanted: Wanted,
    folder: Arc<Covers>,
    server: Option<Arc<dyn Download>>,
    cx: &mut Context<CoverImages>,
) -> Task<()> {
    cx.spawn(async move |images, cx| {
        let read = cx.background_spawn({
            let (folder, wanted) = (folder.clone(), wanted.clone());
            async move { folder.read(&wanted.picture, |image| decode(image, wanted.size)) }
        });
        let mut failed = match read.await {
            Some(saved) => {
                let _ = images.update(cx, |images, cx| {
                    images.arrived(&wanted, saved.image, saved.is_current, cx);
                    cx.notify();
                });
                (!saved.is_current).then_some(Failed::HasOld)
            }
            None => Some(Failed::Nothing),
        };
        if let Some(server) = server.filter(|_| failed.is_some()) {
            let download = cx.background_spawn({
                let wanted = wanted.clone();
                async move { download(&folder, &wanted, &*server) }
            });
            if let Some(image) = download.await {
                failed = None;
                let _ = images.update(cx, |images, cx| images.arrived(&wanted, image, true, cx));
            }
        }
        let _ = images.update(cx, |images, cx| {
            images.finished(&wanted, failed, cx);
            cx.notify();
        });
    })
}

fn download(folder: &Covers, wanted: &Wanted, server: &dyn Download) -> Option<RenderImage> {
    let open = |image: &[u8]| decode(image, wanted.size);
    let brought = folder.download(&wanted.picture, server, open)?;
    if let Some(error) = brought.not_saved {
        eprintln!("Could not save an image: {error}");
    }
    Some(brought.image)
}

/// Leaves an image in the size in which it is seen. It is never made larger.
fn decode(bytes: &[u8], size: Size<u32>) -> Option<RenderImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    reader.limits(limits);
    let mut image = reader.decode().ok()?;

    // One with another shape fills that space.
    let (across, down) = (f64::from(image.width()), f64::from(image.height()));
    let (width, height) = (f64::from(size.width), f64::from(size.height));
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
