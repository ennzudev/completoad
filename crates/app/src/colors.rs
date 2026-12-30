//! The colors of the app, in light and in dark.

use gpui::{Rgba, WindowAppearance, rgb};

pub struct Colors {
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
    pub error: Rgba,
    pub error_background: Rgba,
    pub warning: Rgba,
    pub warning_background: Rgba,
    pub steam: Rgba,
}

impl Colors {
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self {
                background: rgb(0xfbfef2),
                panel: rgb(0xedf7d3),
                text: rgb(0x12301f),
                muted: rgb(0x4a6554),
                line: rgb(0xd3e2b4),
                brand: rgb(0xb4e03a),
                brand_hover: rgb(0xa2cf28),
                on_brand: rgb(0x12301f),
                progress: rgb(0x1f7a3d),
                error: rgb(0xb8234f),
                error_background: rgb(0xfdeef2),
                warning: rgb(0x7a3fc4),
                warning_background: rgb(0xf4edfb),
                steam: rgb(0x0b74a8),
            },
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self {
                background: rgb(0x0c2115),
                panel: rgb(0x17352a),
                text: rgb(0xf1fbdc),
                muted: rgb(0xa9c4ad),
                line: rgb(0x2f5241),
                brand: rgb(0xb4e03a),
                brand_hover: rgb(0xc8ee62),
                on_brand: rgb(0x12301f),
                progress: rgb(0xb4e03a),
                error: rgb(0xff9db3),
                error_background: rgb(0x3a1a26),
                warning: rgb(0xcfb0ff),
                warning_background: rgb(0x2a2040),
                steam: rgb(0x6cc7f5),
            },
        }
    }
}
