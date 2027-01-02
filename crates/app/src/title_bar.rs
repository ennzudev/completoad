//! The top of the window, which moves it and has its buttons. macOS draws its own ones.

use completoad_core::i18n::{TextId, Texts};
use gpui::{
    AccessibleAction, AnyElement, App, Decorations, Pixels, Rgba, Role, Window, WindowControlArea,
    div, prelude::*, px,
};

use crate::{
    brand::{self, Icon},
    colors::Colors,
};

pub const HEIGHT: Pixels = px(36.);

/// Goes on top of the rest of the window, so nothing that can be clicked goes under it. `on_brand`
/// says whether the top of the screen has the color of the brand.
pub fn title_bar(texts: &Texts, on_brand: bool, window: &Window, cx: &App) -> Option<AnyElement> {
    let drawn_by_the_system =
        cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Server);
    if drawn_by_the_system {
        return None;
    }

    let area = div()
        .id("title-bar")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(HEIGHT)
        .flex()
        .justify_end()
        .window_control_area(WindowControlArea::Drag)
        // Windows moves the window by itself.
        .when(!cfg!(windows), |bar| {
            bar.on_mouse_down(gpui::MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    double_click(window);
                } else {
                    window.start_window_move();
                }
            })
        });
    if cfg!(target_os = "macos") {
        return Some(area.into_any_element());
    }

    let (zoom, zoom_icon) = if window.is_maximized() {
        (TextId::WindowRestore, Icon::Restore)
    } else {
        (TextId::WindowMaximize, Icon::Maximize)
    };
    let controls = [
        (
            WindowControlArea::Min,
            TextId::WindowMinimize,
            Icon::Minimize,
        ),
        (WindowControlArea::Max, zoom, zoom_icon),
        (WindowControlArea::Close, TextId::ButtonClose, Icon::Close),
    ];
    let colors = Colors::of(cx);
    let (color, hover) = if on_brand {
        (colors.on_brand, colors.brand_hover)
    } else {
        (colors.text, colors.line)
    };
    let controls =
        controls.map(|(area, label, icon)| control(area, texts.get(label), icon, color, hover));
    Some(area.children(controls).into_any_element())
}

/// A button of the window. The keyboard has its own shortcuts for them in every system.
fn control(
    area: WindowControlArea,
    label: String,
    icon: Icon,
    color: Rgba,
    hover: Rgba,
) -> impl IntoElement {
    let id = match area {
        WindowControlArea::Min => "window-minimize",
        WindowControlArea::Max => "window-zoom",
        WindowControlArea::Close => "window-close",
        WindowControlArea::Drag => "window-drag",
    };
    let run = move |window: &mut Window| match area {
        WindowControlArea::Min => window.minimize_window(),
        WindowControlArea::Max => window.zoom_window(),
        WindowControlArea::Close => window.remove_window(),
        WindowControlArea::Drag => {}
    };
    div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .role(Role::Button)
        .aria_label(label)
        .occlude()
        .window_control_area(area)
        .on_a11y_action(AccessibleAction::Click, move |_, window, _| run(window))
        // Windows already does it when the button is released.
        .when(!cfg!(windows), |button| {
            button.on_click(move |_, window, _| run(window))
        })
        .hover(move |button| button.bg(hover))
        .child(brand::window_icon(icon).text_color(color))
}

#[cfg(target_os = "macos")]
fn double_click(window: &mut Window) {
    window.titlebar_double_click();
}

#[cfg(not(target_os = "macos"))]
fn double_click(window: &mut Window) {
    window.zoom_window();
}
