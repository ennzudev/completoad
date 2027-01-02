use gpui::{Bounds, Pixels};

use super::{
    PinnedView,
    view::{Toad, columns},
};

impl PinnedView {
    /// How many rows a game takes.
    pub fn rows_of(&self, game: usize) -> usize {
        let rows = self.rows.iter();
        rows.filter(|row| row.game() == Some(game)).count()
    }

    /// Where the row with the focus is, and where the list is.
    pub fn focused_row(&self) -> Option<(Bounds<Pixels>, Bounds<Pixels>)> {
        let row = self.row_of(self.focused.as_ref()?)?;
        Some((self.list.bounds_for_item(row)?, self.list.viewport_bounds()))
    }
}

/// The space that the achievements of a game and its cover have next to an open menu, with no
/// space at the sides.
fn width(window: f32) -> f32 {
    window - 252. - 72.
}

#[test]
fn as_many_achievements_as_fit_go_in_a_row() {
    assert_eq!(columns(0.), 1, "before anyone knows how wide the window is");
    assert_eq!(columns(width(960.)), 2);
    assert_eq!(columns(width(1_600.)), 5);
}

#[test]
fn the_toad_never_touches_the_title() {
    let whole = |window: f32, title_end| Toad::new(window, window - 252., title_end);
    let toad = |width, right, below| {
        Some(Toad {
            width,
            right,
            below,
        })
    };
    assert_eq!(whole(1_600., 500.), toad(236., 120., 34.));
    assert_eq!(whole(1_253., 400.), toad(236., 120., 34.));
    // Next to an open menu, there is less space than a smaller window without it.
    assert_eq!(whole(1_252., 400.), toad(150., 28., 18.));
    let closed = |window: f32, title_end| Toad::new(window, window - 60., title_end);
    assert_eq!(closed(1_181., 400.), toad(236., 120., 34.));
    assert_eq!(closed(1_180., 400.), toad(180., 60., 26.));
    assert_eq!(closed(1_060., 400.), toad(150., 28., 18.));

    // It gets smaller before it touches the title, and then it goes away.
    let screen = 960. - 252.;
    for title_end in 300..700 {
        let title_end = title_end as f32;
        if let Some(toad) = whole(960., title_end) {
            assert!(screen - toad.right - toad.width > title_end, "{title_end}");
            assert!(toad.width >= 90., "{title_end}");
        }
    }
    assert!(whole(960., 560.).unwrap().width < 150.);
    assert_eq!(whole(960., 600.), None);
}
