//! A thin bar that says where a list is, and that moves it.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, DispatchPhase, HitboxBehavior, IntoElement, ListState, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Rgba, Styled, canvas, fill, point, px, size,
};

/// Where the thumb was taken from while someone drags it, measured from its start.
pub type Grab = Rc<Cell<Option<Pixels>>>;

const WIDTH: Pixels = px(14.);
const THUMB_WIDTH: Pixels = px(6.);
const SHORTEST_THUMB: Pixels = px(36.);

/// Goes in the same place as the list, after it.
pub fn scrollbar(list: &ListState, grab: &Grab, color: Rgba) -> impl IntoElement {
    let (list, grab) = (list.clone(), grab.clone());
    let measured = list.clone();
    canvas(
        move |bounds, window, _| {
            let track = Track::new(&measured, bounds)?;
            Some((track, window.insert_hitbox(bounds, HitboxBehavior::Normal)))
        },
        move |_, painted, window, _| {
            let Some((track, hitbox)) = painted else {
                return;
            };
            window.paint_quad(fill(track.thumb(), color).corner_radii(THUMB_WIDTH / 2.));

            window.on_mouse_event({
                let (list, grab) = (list.clone(), grab.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    let is_here = phase == DispatchPhase::Bubble && hitbox.is_hovered(window);
                    if !is_here || event.button != MouseButton::Left {
                        return;
                    }
                    let thumb = track.thumb();
                    let from = if (thumb.top()..thumb.bottom()).contains(&event.position.y) {
                        event.position.y - thumb.top()
                    } else {
                        // It goes to where the person clicked.
                        track.length / 2.
                    };
                    grab.set(Some(from));
                    list.scrollbar_drag_started();
                    track.drag(&list, event.position.y - from);
                    cx.stop_propagation();
                    window.refresh();
                }
            });
            // The mouse can leave the bar while it drags the thumb.
            window.on_mouse_event({
                let (list, grab) = (list.clone(), grab.clone());
                move |event: &MouseMoveEvent, phase, window, _| {
                    if phase == DispatchPhase::Bubble
                        && let Some(from) = grab.get()
                    {
                        track.drag(&list, event.position.y - from);
                        window.refresh();
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
                if phase == DispatchPhase::Capture && grab.take().is_some() {
                    list.scrollbar_drag_ended();
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .right_0()
    .w(WIDTH)
}

#[derive(Clone, Copy)]
pub struct Track {
    bounds: Bounds<Pixels>,
    /// How much of the list does not fit.
    hidden: Pixels,
    scrolled: Pixels,
    /// How long the thumb is.
    length: Pixels,
}

impl Track {
    /// `None` if the whole list fits.
    pub fn new(list: &ListState, bounds: Bounds<Pixels>) -> Option<Self> {
        let hidden = list.max_offset_for_scrollbar().y;
        if hidden <= px(0.) {
            return None;
        }
        let visible = bounds.size.height;
        let length = visible * (visible / (visible + hidden));
        Some(Self {
            bounds,
            hidden,
            scrolled: -list.scroll_px_offset_for_scrollbar().y,
            length: length.max(SHORTEST_THUMB).min(visible),
        })
    }

    /// How far the thumb can go.
    fn room(&self) -> Pixels {
        (self.bounds.size.height - self.length).max(px(1.))
    }

    pub fn thumb(&self) -> Bounds<Pixels> {
        let done = (self.scrolled / self.hidden).clamp(0., 1.);
        let left = self.bounds.right() - THUMB_WIDTH - px(3.);
        let top = self.bounds.top() + self.room() * done;
        Bounds::new(point(left, top), size(THUMB_WIDTH, self.length))
    }

    /// Moves the list so that the thumb starts at a height.
    fn drag(&self, list: &ListState, top: Pixels) {
        let done = ((top - self.bounds.top()) / self.room()).clamp(0., 1.);
        if done == 1. {
            // The rows that nobody has seen can be taller than what the list expects.
            list.scroll_to_end();
            return;
        }
        list.set_offset_from_scrollbar(point(px(0.), -self.hidden * done));
    }
}
