//! What makes the app look like Completoad: its letters, its logo and its icons.

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use gpui::{
    App, FontFeatureTag, FontFeatures, Image, ImageFormat, Img, Svg, img, prelude::*, px, svg,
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

fn drawing(source: &str) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::SVG, source.into()))
}

#[derive(Clone, Copy)]
pub enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Icon {
    fn source(self) -> &'static [u8] {
        match self {
            Self::Minimize => include_bytes!("../assets/icons/minimize.svg"),
            Self::Maximize => include_bytes!("../assets/icons/maximize.svg"),
            Self::Restore => include_bytes!("../assets/icons/restore.svg"),
            Self::Close => include_bytes!("../assets/icons/close.svg"),
        }
    }
}

/// An icon of the buttons of the window, with the space around it.
pub fn window_icon(icon: Icon) -> Svg {
    svg().data(icon.source()).w(px(46.)).h(px(36.))
}
