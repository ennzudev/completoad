//! What the lists of the app have in common. They only draw what is seen, so they have to be told
//! about the rest: how tall it is, and where the focus is.

use std::{collections::BTreeMap, ops::Range};

use gpui::{App, FocusHandle, ListOffset, ListState, Pixels, Window, px};

/// How much of a list has its images before anyone sees it, above and below.
const BAND: f32 = 400.;
/// How far the arrows go.
const STEP: Pixels = px(60.);

/// The ways to move a list with the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Up,
    Down,
    PageUp,
    PageDown,
    Start,
    End,
}

pub fn scroll(list: &ListState, to: Move) {
    let page = list.viewport_bounds().size.height * 0.9;
    match to {
        Move::Up => list.scroll_by(-STEP),
        Move::Down => list.scroll_by(STEP),
        Move::PageUp => list.scroll_by(-page),
        Move::PageDown => list.scroll_by(page),
        Move::Start => list.scroll_to(ListOffset::default()),
        Move::End => list.scroll_to_end(),
    }
}

/// Tells a list about how tall some rows are, which the bar needs before they are drawn. A row with
/// a handle is drawn while that handle has the focus, even if nobody sees it.
pub fn estimate(
    list: &ListState,
    rows: impl IntoIterator<Item = (usize, f32, Option<FocusHandle>)>,
) {
    let top = list.logical_scroll_top();
    let mut heights: BTreeMap<u32, Vec<_>> = BTreeMap::new();
    for (row, height, handle) in rows {
        let height = height.round() as u32;
        heights.entry(height).or_default().push((row, handle));
    }
    for (height, rows) in heights {
        // The list takes one height at a time, for the rows that it is given after it.
        list.clone().with_uniform_item_height(px(height as f32));
        for (row, handle) in rows {
            list.splice_focusable(row..row + 1, [handle]);
        }
    }
    // The row at the top goes to its start when the list is given it again.
    let now = list.logical_scroll_top();
    if (now.item_ix, now.offset_in_item) != (top.item_ix, top.offset_in_item) {
        list.scroll_to(top);
    }
}

/// The rows that a list has just not drawn.
pub fn not_drawn(list: &ListState, count: usize) -> impl Iterator<Item = usize> + use<> {
    let first = list.logical_scroll_top().item_ix;
    let is_drawn = |row: &usize| list.bounds_for_item(*row).is_some();
    let last = first + (first..count).take_while(is_drawn).count();
    (0..first).chain(last..count)
}

/// The rows that are seen or are about to be, from the ones that matter the most.
pub fn near<'a, T>(
    list: &ListState,
    rows: &'a [T],
    height: impl Fn(&T) -> f32,
    window: &Window,
) -> Vec<&'a T> {
    let top = list.logical_scroll_top();
    let (above, below) = rows.split_at(top.item_ix.min(rows.len()));
    let hidden = f32::from(top.offset_in_item);
    let window_height = f32::from(window.viewport_size().height);

    let (mut near, empty) = fill(below.iter(), &height, hidden + window_height + BAND);
    // At the end, the list goes up until it fills the window.
    let above_space = (BAND - hidden).max(0.) + (empty - BAND).max(0.);
    near.extend(fill(above.iter().rev(), &height, above_space).0);
    near
}

/// Takes rows until they fill a space, and says how much of it they leave.
fn fill<'a, T>(
    rows: impl Iterator<Item = &'a T>,
    height: impl Fn(&T) -> f32,
    mut space: f32,
) -> (Vec<&'a T>, f32) {
    let taken = rows.take_while(|row| {
        let has_space = space > 0.;
        if has_space {
            space -= height(row);
        }
        has_space
    });
    (taken.collect(), space)
}

/// What goes before and after a list. They have the focus for a moment, because the window only
/// knows what is drawn, and Tab has to go from the list to what is around it.
pub struct Edges {
    pub before: FocusHandle,
    pub after: FocusHandle,
}

/// Something in a list that can have the focus.
pub struct Stop {
    pub handle: FocusHandle,
    /// Whether Tab stops there.
    pub takes_focus: bool,
}

impl Edges {
    pub fn new(cx: &App) -> Self {
        Self {
            before: cx.focus_handle(),
            after: cx.focus_handle(),
        }
    }

    /// Moves the focus with Tab through everything that a list has, drawn or not, and gives the
    /// place of what has it then. It is `None` if the focus is not in the list.
    pub fn move_focus(
        &self,
        stops: &[Stop],
        forward: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<usize> {
        let find = |mut from: Range<usize>| {
            let takes_focus = |place: &usize| stops[*place].takes_focus;
            if forward {
                from.find(takes_focus)
            } else {
                from.rev().find(takes_focus)
            }
        };
        let focused = |window: &Window| {
            let mut stops = stops.iter();
            stops.position(|stop| stop.handle.is_focused(window))
        };

        let now = focused(window);
        let next = now.and_then(|now| {
            find(if forward {
                now + 1..stops.len()
            } else {
                0..now
            })
        });
        let next = next.or_else(|| {
            if now.is_some() {
                let edge = if forward { &self.after } else { &self.before };
                window.focus(edge, cx);
            }
            focus_next(forward, window, cx);
            // It comes from outside, so it goes through all of them.
            focused(window).and_then(|_| find(0..stops.len()))
        })?;
        window.focus(&stops[next].handle, cx);
        Some(next)
    }
}

pub fn focus_next(forward: bool, window: &mut Window, cx: &mut App) {
    if forward {
        window.focus_next(cx);
    } else {
        window.focus_prev(cx);
    }
}
