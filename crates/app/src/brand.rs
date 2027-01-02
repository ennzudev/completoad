//! What makes the app look like Completoad: its letters, its logo and its icons.

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use gpui::{
    App, FontFeatureTag, FontFeatures, Image, ImageFormat, Img, Rgba, Svg, img, prelude::*, px, svg,
};

/// The letters of the app, except the titles.
pub const TEXT_FONT: &str = "Figtree";
/// The letters of the titles, always in semibold.
pub const TITLE_FONT: &str = "Fredoka";
/// The letters of a path, which are the ones of the system.
pub const PATH_FONT: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// Puts the letters in the app. If it cannot, the app uses the ones of the system.
pub fn add_fonts(cx: &App) {
    let fonts = [
        &include_bytes!("../assets/figtree/Figtree.ttf")[..],
        &include_bytes!("../assets/fredoka/Fredoka.ttf")[..],
    ];
    let fonts = fonts.map(Cow::Borrowed).to_vec();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Could not add the letters of the app: {error:#}");
    }
}

/// Makes every digit as wide as the others, so that a number that changes does not move.
pub fn even_digits() -> FontFeatures {
    static FEATURES: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures::new(FontFeatureTag::new(*b"tnum").map(|tag| (tag, 1))));
    FEATURES.clone()
}

/// The logo on top of a background, which can be a dark one.
pub fn logo(on_dark: bool) -> Img {
    static ON_LIGHT: LazyLock<Arc<Image>> =
        LazyLock::new(|| drawing(include_str!("../assets/completoad-logo-light.svg")));
    static ON_DARK: LazyLock<Arc<Image>> =
        LazyLock::new(|| drawing(include_str!("../assets/completoad-logo-dark.svg")));

    let logo = if on_dark { &ON_DARK } else { &ON_LIGHT };
    const HEIGHT: f32 = 26.;
    img(Arc::clone(logo))
        .flex_none()
        .h(px(HEIGHT))
        .w(px(HEIGHT * 3558.921 / 744.))
}

/// What is behind the toad of the logo.
#[derive(Clone, Copy)]
pub enum Toad {
    /// A light background, where it has the color of what is already done.
    Light,
    Dark,
    Brand,
}

pub fn toad(toad: Toad, width: f32) -> Img {
    const ON_BRAND_SOURCE: &str = include_str!("../assets/completoad-symbol-light.svg");
    static ON_LIGHT: LazyLock<Arc<Image>> =
        LazyLock::new(|| drawing(&ON_BRAND_SOURCE.replace("#12301f", "#1f7a3d")));
    static ON_BRAND: LazyLock<Arc<Image>> = LazyLock::new(|| drawing(ON_BRAND_SOURCE));
    static ON_DARK: LazyLock<Arc<Image>> =
        LazyLock::new(|| drawing(include_str!("../assets/completoad-symbol-dark.svg")));

    let toad = match toad {
        Toad::Light => &ON_LIGHT,
        Toad::Dark => &ON_DARK,
        Toad::Brand => &ON_BRAND,
    };
    img(Arc::clone(toad))
        .flex_none()
        .w(px(width))
        .h(px(width * 744. / 828.))
}

fn drawing(source: &str) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::SVG, source.into()))
}

#[derive(Clone, Copy)]
pub enum Icon {
    Menu,
    Search,
    Shelf,
    Sync,
    Settings,
    Pause,
    Alert,
    Offline,
    Back,
    Trophy,
    Pinned,
    /// The same, for what is already pinned.
    PinnedFull,
    Minimize,
    Maximize,
    Restore,
    Close,
}

const PINNED: &str = include_str!("../assets/icons/pinned.svg");

impl Icon {
    fn source(self) -> &'static [u8] {
        match self {
            Self::Menu => include_bytes!("../assets/icons/menu.svg"),
            Self::Search => include_bytes!("../assets/icons/search.svg"),
            Self::Shelf => include_bytes!("../assets/icons/shelf.svg"),
            Self::Sync => include_bytes!("../assets/icons/sync.svg"),
            Self::Settings => include_bytes!("../assets/icons/settings.svg"),
            Self::Pause => include_bytes!("../assets/icons/pause.svg"),
            Self::Alert => include_bytes!("../assets/icons/alert.svg"),
            Self::Offline => include_bytes!("../assets/icons/offline.svg"),
            Self::Back => include_bytes!("../assets/icons/back.svg"),
            Self::Trophy => include_bytes!("../assets/icons/trophy.svg"),
            Self::Pinned => PINNED.as_bytes(),
            Self::PinnedFull => {
                static FULL: LazyLock<String> =
                    LazyLock::new(|| PINNED.replace(r#"fill="none""#, r##"fill="#000""##));
                FULL.as_bytes()
            }
            Self::Minimize => include_bytes!("../assets/icons/minimize.svg"),
            Self::Maximize => include_bytes!("../assets/icons/maximize.svg"),
            Self::Restore => include_bytes!("../assets/icons/restore.svg"),
            Self::Close => include_bytes!("../assets/icons/close.svg"),
        }
    }
}

/// An icon that goes with a text, in the same color.
pub fn icon(icon: Icon, color: Rgba) -> Svg {
    svg()
        .data(icon.source())
        .flex_none()
        .size(px(18.))
        .text_color(color)
}

/// The toad of the logo in a single color, which goes with what is completed.
pub fn mark(color: Rgba) -> Svg {
    svg()
        .data(include_bytes!("../assets/icons/mark.svg"))
        .flex_none()
        .w(px(18.))
        .h(px(16.))
        .text_color(color)
}

/// An icon of the buttons of the window, with the space around it.
pub fn window_icon(icon: Icon) -> Svg {
    svg().data(icon.source()).w(px(46.)).h(px(36.))
}
