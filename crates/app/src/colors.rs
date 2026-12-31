//! The colors of the app, in light and in dark.

use completoad_core::library::Theme;
use gpui::{App, Global, Rgba, WindowAppearance, rgb};

/// The ones that the app is using. Every part of the window reads them from here.
#[derive(Clone, Copy)]
pub struct Colors {
    /// Whether the background is a dark one.
    pub dark: bool,
    pub background: Rgba,
    pub panel: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// The lines, and the part of a progress bar that is still empty.
    pub line: Rgba,
    pub brand: Rgba,
    pub brand_hover: Rgba,
    /// The text on top of the brand color.
    pub on_brand: Rgba,
    pub progress: Rgba,
    /// What says that a game is completed.
    pub complete: Rgba,
    pub error: Rgba,
    pub error_background: Rgba,
    pub steam: Rgba,
}

impl Global for Colors {}

impl Colors {
    pub fn of(cx: &App) -> Self {
        *cx.global()
    }

    /// Changes the colors, and the frame of the window where the system draws it.
    pub fn use_theme(theme: Theme, cx: &mut App) {
        cx.set_window_appearance(match theme {
            Theme::System => None,
            Theme::Light => Some(WindowAppearance::Light),
            Theme::Dark => Some(WindowAppearance::Dark),
        });
        Self::follow(theme, cx.window_appearance(), cx);
    }

    /// The system can only change the colors of someone who chose to have the same ones. Not every
    /// system lets the app change the appearance of its window, so the one that the person chose
    /// goes first.
    pub fn follow(theme: Theme, system: WindowAppearance, cx: &mut App) {
        cx.set_global(Self::for_appearance(match theme {
            Theme::System => system,
            Theme::Light => WindowAppearance::Light,
            Theme::Dark => WindowAppearance::Dark,
        }));
        cx.refresh_windows();
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self {
                dark: false,
                background: rgb(0xfbfef2),
                panel: rgb(0xedf7d3),
                text: rgb(0x12301f),
                muted: rgb(0x4a6554),
                line: rgb(0xd3e2b4),
                brand: rgb(0xb4e03a),
                brand_hover: rgb(0xa2cf28),
                on_brand: rgb(0x12301f),
                progress: rgb(0x1f7a3d),
                complete: rgb(0x7a3fc4),
                error: rgb(0xb8234f),
                error_background: rgb(0xfdeef2),
                steam: rgb(0x0b74a8),
            },
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self {
                dark: true,
                background: rgb(0x0c2115),
                panel: rgb(0x17352a),
                text: rgb(0xf1fbdc),
                muted: rgb(0xa9c4ad),
                line: rgb(0x2f5241),
                brand: rgb(0xb4e03a),
                brand_hover: rgb(0xc8ee62),
                on_brand: rgb(0x12301f),
                progress: rgb(0xb4e03a),
                complete: rgb(0xcfb0ff),
                error: rgb(0xff9db3),
                error_background: rgb(0x3a1a26),
                steam: rgb(0x6cc7f5),
            },
        }
    }
}
