//! The shelf: every game with its cover, in the sections that the core decides.

#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    rc::Rc,
};

use completoad_core::{
    covers::{Kind, Picture},
    i18n::{TextId, Texts},
    library::Store,
    shelf::{Note, Section, SectionKind, Shelf, ShelfGame},
    steam::Finished,
};
use gpui::{
    AnyElement, Context, Div, ElementId, Entity, FontWeight, ListAlignment, ListOffset, ListState,
    ObjectFit, Pixels, Rgba, Role, SharedString, Window, canvas, div, img, list, prelude::*, px,
    relative, rgb, size,
};

use crate::{
    brand,
    colors::Colors,
    covers::{CoverImages, Shown, Wanted},
    scrollbar::{Grab, scrollbar},
};

/// The space at each side of the games.
const SIDE: f32 = 36.;
/// The space after a section.
const AFTER_SECTION: f32 = 44.;
/// How far the arrows go.
const STEP: Pixels = px(60.);
/// How much of the shelf has its covers before anyone sees it, above and below.
const BAND: f32 = 400.;

/// The colors behind the name of a game without a cover.
const NO_COVER: [u32; 6] = [0x2c6e63, 0x7a4a1d, 0x5a3f8f, 0x8f3350, 0x2d5c8f, 0x4d6b1f];

pub struct ShelfView {
    texts: Rc<Texts>,
    shelf: Shelf,
    rows: Vec<Row>,
    /// The width that the rows were made for.
    width: f32,
    /// Whether the list has not been drawn with this width.
    is_new_width: bool,
    list: ListState,
    held: Option<Held>,
    grab: Grab,
    images: Entity<CoverImages>,
}

/// Something that the list draws as a whole.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Heading {
        kind: SectionKind,
        games: u32,
    },
    Games {
        kind: SectionKind,
        games: Vec<ShelfGame>,
        /// Whether the section ends here.
        last: bool,
    },
}

/// Something that keeps its place while the rows change.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    Heading(SectionKind),
    /// A game that goes to another section is no longer in its place.
    Game(SectionKind, Store, String),
}

/// What the person was looking at. The view follows it, so that nothing jumps when a game arrives.
struct Held {
    place: Place,
    /// Where the list was left. If it is somewhere else, the person moved it.
    top: ListOffset,
}

/// The ways to move the shelf with the keyboard.
#[derive(Clone, Copy, PartialEq)]
pub enum Move {
    Up,
    Down,
    PageUp,
    PageDown,
    Start,
    End,
}

/// How the games of a section are arranged.
#[derive(Clone, Copy)]
struct Grid {
    columns: usize,
    /// The width of each cover.
    cover: f32,
    /// The space between two covers.
    gap: f32,
    /// The space between two rows.
    below: f32,
    big: bool,
}

impl Grid {
    /// The games to finish are bigger. There are as many columns as fit with their smallest width.
    fn new(kind: SectionKind, width: f32) -> Self {
        let big = kind == SectionKind::ToFinish;
        let (smallest, gap, below) = if big {
            (168., 22., 28.)
        } else {
            (112., 18., 22.)
        };
        let columns = ((width + gap) / (smallest + gap)).floor().max(1.);
        Self {
            columns: columns as usize,
            cover: (width - gap * (columns - 1.)) / columns,
            gap,
            below,
            big,
        }
    }

    /// The widest that a cover can be, which does not change with every width of the window.
    fn widest(&self) -> f32 {
        if self.big { 240. } else { 140. }
    }

    /// About how tall a row is. The name with the most lines decides it.
    fn height(&self, games: &[ShelfGame]) -> f32 {
        let (letters, texts) = if self.big { (16., 45.) } else { (14., 8.) };
        let longest = games.iter().map(|game| game.name.chars().count()).max();
        // About how wide a letter is, with the space that is left at the end of each line.
        let name = longest.unwrap_or_default() as f32 * letters * 0.6;
        let lines = (name / self.cover).ceil().max(1.);
        self.cover * 1.5 + texts + lines * letters * 1.3 + self.below
    }
}

impl Row {
    /// Everything that is in the row and can be followed.
    fn places(&self) -> Vec<Place> {
        match self {
            Self::Heading { kind, .. } => vec![Place::Heading(*kind)],
            Self::Games { kind, games, .. } => games
                .iter()
                .map(|game| Place::Game(*kind, game.store, game.store_id.clone()))
                .collect(),
        }
    }

    fn height(&self, width: f32) -> f32 {
        match self {
            Self::Heading { .. } => 36.,
            Self::Games { kind, games, last } => {
                let grid = Grid::new(*kind, width);
                let more = if *last {
                    AFTER_SECTION - grid.below
                } else {
                    0.
                };
                grid.height(games) + more
            }
        }
    }
}

/// Takes rows until they fill a space, and says how much of it they leave.
fn fill<'a>(
    rows: impl Iterator<Item = &'a Row>,
    width: f32,
    mut space: f32,
) -> (Vec<&'a Row>, f32) {
    let taken = rows.take_while(|row| {
        let has_space = space > 0.;
        if has_space {
            space -= row.height(width);
        }
        has_space
    });
    (taken.collect(), space)
}

fn rows(sections: Vec<Section>, width: f32) -> Vec<Row> {
    let mut rows = Vec::new();
    for Section { kind, games } in sections {
        rows.push(Row::Heading {
            kind,
            games: u32::try_from(games.len()).unwrap_or(u32::MAX),
        });
        let columns = Grid::new(kind, width).columns;
        let in_rows = games.chunks(columns);
        let last = in_rows.len() - 1;
        rows.extend(in_rows.enumerate().map(|(index, games)| Row::Games {
            kind,
            games: games.to_vec(),
            last: index == last,
        }));
    }
    rows
}

impl ShelfView {
    pub fn new(texts: Rc<Texts>, images: Entity<CoverImages>, cx: &mut Context<Self>) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        Self {
            texts,
            shelf: Shelf::default(),
            rows: Vec::new(),
            width: 0.,
            is_new_width: true,
            list: ListState::new(0, ListAlignment::Top, px(0.)),
            held: None,
            grab: Grab::default(),
            images,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shelf.is_empty()
    }

    /// Shows what the library has.
    pub fn set(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        self.shelf = shelf;
        self.arrange();
        cx.notify();
    }

    /// Shows a game that a sync just finished with.
    pub fn update(&mut self, finished: Finished, cx: &mut Context<Self>) {
        self.shelf.update(finished);
        self.arrange();
        cx.notify();
    }

    pub fn scroll(&mut self, to: Move, cx: &mut Context<Self>) {
        let page = self.list.viewport_bounds().size.height * 0.9;
        match to {
            Move::Up => self.list.scroll_by(-STEP),
            Move::Down => self.list.scroll_by(STEP),
            Move::PageUp => self.list.scroll_by(-page),
            Move::PageDown => self.list.scroll_by(page),
            Move::Start => self.list.scroll_to(ListOffset::default()),
            Move::End => self.list.scroll_to_end(),
        }
        cx.notify();
    }

    /// Makes the rows for another width.
    fn fit(&mut self, width: f32) {
        if self.width == width {
            return;
        }
        let columns = |width| {
            [SectionKind::ToFinish, SectionKind::Completed]
                .map(|kind| Grid::new(kind, width).columns)
        };
        let same_columns = columns(self.width) == columns(width);
        self.width = width;
        self.is_new_width = true;
        if !same_columns {
            self.arrange();
        }
    }

    /// Makes the rows again. The list only forgets the ones that changed, and the person keeps
    /// looking at the same games.
    fn arrange(&mut self) {
        let rows = rows(self.shelf.sections(), self.width);
        let same = |(old, new): &(&Row, &Row)| old == new;
        let before = self.rows.iter().zip(&rows).take_while(same).count();
        let shortest = self.rows.len().min(rows.len());
        let after = (self.rows.iter().rev().zip(rows.iter().rev()))
            .take(shortest - before)
            .take_while(same)
            .count();
        let (old, new) = (before..self.rows.len() - after, rows.len() - after - before);
        if old.is_empty() && new == 0 {
            return;
        }

        let top = self.list.logical_scroll_top();
        let held = self.find_held(top, &rows);
        self.list.splice(old, new);
        self.rows = rows;
        // With another width, all of them have to wait until the list is drawn.
        if !self.is_new_width {
            self.estimate(before..before + new);
        }
        self.held = match held {
            Some((place, row)) => {
                self.list.scroll_to(ListOffset {
                    item_ix: row,
                    ..top
                });
                Some(Held {
                    place,
                    top: self.list.logical_scroll_top(),
                })
            }
            None => {
                self.list.scroll_to(ListOffset::default());
                None
            }
        };
    }

    /// Tells the list about how tall some rows are. The bar needs it before they are drawn.
    fn estimate(&self, rows: Range<usize>) {
        let mut heights: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for row in rows {
            let height = self.rows[row].height(self.width).round() as u32;
            heights.entry(height).or_default().push(row);
        }
        for (height, rows) in heights {
            // The list takes one height at a time, for the rows that it is given after it.
            (self.list.clone()).with_uniform_item_height(px(height as f32));
            for row in rows {
                self.list.splice(row..row + 1, 1);
            }
        }
    }

    /// With another width, the list forgets how tall the rows are, and gives the same height to
    /// all the ones that it does not draw.
    fn estimate_again(&mut self) {
        self.is_new_width = false;
        let first = self.list.logical_scroll_top().item_ix;
        let drawn = |row: &usize| self.list.bounds_for_item(*row).is_some();
        let last = first + (first..self.rows.len()).take_while(drawn).count();
        self.estimate(0..first);
        self.estimate(last..self.rows.len());
    }

    /// What the person is looking at, and the row where it goes. It is `None` at the start, which
    /// stays at the start.
    fn find_held(&self, top: ListOffset, rows: &[Row]) -> Option<(Place, usize)> {
        if top.item_ix == 0 && top.offset_in_item <= px(0.) {
            return None;
        }
        let new: HashMap<Place, usize> = rows
            .iter()
            .enumerate()
            .flat_map(|(index, row)| row.places().into_iter().map(move |place| (place, index)))
            .collect();
        let held = self.held.as_ref().filter(|held| {
            held.top.item_ix == top.item_ix && held.top.offset_in_item == top.offset_in_item
        });
        let places = self.rows[top.item_ix.min(self.rows.len())..]
            .iter()
            .flat_map(Row::places);
        // If it is no longer there, the next one that still is.
        places
            .skip_while(|place| held.is_some_and(|held| held.place != *place))
            .find_map(|place| Some((new.get(&place).copied()?, place)))
            .map(|(row, place)| (place, row))
            // They all left, so the end is what is closest.
            .or_else(|| Some((rows.last()?.places().pop()?, rows.len() - 1)))
    }

    /// The covers that are seen or are about to be, from the ones that matter the most.
    fn covers_near(&self, window: &Window) -> Vec<Wanted> {
        let top = self.list.logical_scroll_top();
        let (above, below) = self.rows.split_at(top.item_ix.min(self.rows.len()));
        let hidden = f32::from(top.offset_in_item);
        let window_height = f32::from(window.viewport_size().height);

        let space = hidden + window_height + BAND;
        let (mut near, empty) = fill(below.iter(), self.width, space);
        // At the end, the list goes up until it fills the window.
        let above_space = (BAND - hidden).max(0.) + (empty - BAND).max(0.);
        near.extend(fill(above.iter().rev(), self.width, above_space).0);

        let scale = window.scale_factor();
        let games = near.iter().flat_map(|row| match row {
            Row::Heading { .. } => Default::default(),
            Row::Games { kind, games, .. } => {
                let width = Grid::new(*kind, self.width).widest() * scale;
                let covers = games.iter().filter_map(cover_of);
                let size = size(width, width * 1.5).map(|side| side.round() as u32);
                covers
                    .map(|picture| Wanted { picture, size })
                    .collect::<Vec<_>>()
            }
        });
        games.collect()
    }

    fn row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let colors = Colors::of(cx);
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };
        let above = if index == 0 { 4. } else { 0. };
        let row = match row {
            Row::Heading { kind, games } => self.heading(*kind, *games, &colors).into_any_element(),
            Row::Games { kind, games, last } => {
                let grid = Grid::new(*kind, self.width);
                let below = if *last { AFTER_SECTION } else { grid.below };
                let images = self.images.read(cx);
                let games = games
                    .iter()
                    .map(|game| self.game(game, grid, images, &colors));
                div()
                    .flex()
                    .items_start()
                    .gap(px(grid.gap))
                    .pb(px(below))
                    .children(games)
                    .into_any_element()
            }
        };
        div()
            .px(px(SIDE))
            .pt(px(above))
            .child(row)
            .into_any_element()
    }

    fn heading(&self, kind: SectionKind, games: u32, colors: &Colors) -> impl IntoElement {
        let (id, title) = match kind {
            SectionKind::ToFinish => ("to-finish", TextId::ShelfToFinish),
            SectionKind::Completed => ("completed", TextId::ShelfCompleted),
            SectionKind::NotStarted => ("not-started", TextId::ShelfNotStarted),
            SectionKind::NoAchievements => ("no-achievements", TextId::ShelfNoAchievements),
        };
        let (title, games) = (self.texts.get(title), self.texts.number(games));
        div()
            .id(id)
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(format!("{title} {games}"))
            .flex()
            .gap(px(6.))
            .pb(px(14.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_color(colors.muted).child(games))
    }

    fn cover(&self, game: &ShelfGame, width: f32, images: &CoverImages, colors: &Colors) -> Div {
        let left = game.note == Some(Note::LeftLibrary);
        let shown = cover_of(game).map_or(Shown::Nothing, |cover| images.get(&cover));
        div()
            .w(px(width))
            .h(px(width * 1.5))
            .rounded(px(6.))
            .when(left, |cover| cover.opacity(0.42))
            .map(|cover| match shown {
                Shown::Image(image) => cover.child(
                    img(image)
                        .size_full()
                        .rounded(px(6.))
                        .object_fit(ObjectFit::Cover)
                        .grayscale(left),
                ),
                Shown::NotYet => cover.bg(colors.panel),
                Shown::Nothing => cover.child(no_cover(game, width, left)),
            })
    }

    /// A game, which is a single thing for a screen reader.
    fn game(
        &self,
        game: &ShelfGame,
        grid: Grid,
        images: &CoverImages,
        colors: &Colors,
    ) -> impl IntoElement + use<> {
        let progress = game.progress.map(|(unlocked, total)| {
            let text = self.texts.get(TextId::GameProgress { unlocked, total });
            (text, unlocked as f32 / total as f32)
        });
        let note = game.note.map(|note| {
            self.texts.get(match note {
                Note::LeftLibrary => TextId::GameLeftLibrary,
                Note::NotUpdated => TextId::GameNotUpdated,
                Note::NotBroughtIn => TextId::GameNoAchievementsYet,
            })
        });
        let said = [
            Some(&game.name),
            progress.as_ref().map(|(text, _)| text),
            note.as_ref(),
        ];
        let said: Vec<&str> = said.into_iter().flatten().map(String::as_str).collect();
        let said = said.join(", ");

        let line = |text: String| {
            div()
                .mt(px(3.))
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(text)
        };
        let name = div()
            .line_height(relative(1.3))
            .map(|name| {
                if grid.big {
                    name.mt(px(10.)).font_weight(FontWeight::SEMIBOLD)
                } else {
                    name.mt(px(8.))
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                }
            })
            .child(game.name.clone());
        // In the other sections the title already says how the games are.
        let progress = progress.filter(|_| grid.big).map(|(text, done)| {
            div()
                .child(progress_bar(done, colors.line, colors.progress).mt(px(8.)))
                .child(line(text))
        });
        div()
            .id(element_id(game))
            .role(Role::ListItem)
            .aria_label(said)
            .flex_none()
            .w(px(grid.cover))
            .child(self.cover(game, grid.cover, images, colors))
            .child(name)
            .children(progress)
            .children(note.map(line))
    }
}

fn cover_of(game: &ShelfGame) -> Option<Picture> {
    Some(Picture {
        kind: Kind::Cover,
        store: game.store,
        store_id: game.store_id.clone(),
        path: game.cover.clone()?,
    })
}

/// A thin bar with a part that is already done, from 0 to 1.
pub fn progress_bar(done: f32, empty: Rgba, full: Rgba) -> Div {
    div()
        .h(px(4.))
        .rounded(px(2.))
        .overflow_hidden()
        .bg(empty)
        .child(div().h_full().w(relative(done)).bg(full))
}

fn element_id(game: &ShelfGame) -> ElementId {
    let store = match game.store {
        Store::Steam => "steam",
        Store::Xbox => "xbox",
    };
    ElementId::Name(SharedString::from(format!("{store}-{}", game.store_id)))
}

/// The name of a game over a color, which is always the same one for the same game.
fn no_cover(game: &ShelfGame, width: f32, gray: bool) -> Div {
    let color = rgb(color_of(&game.store_id));
    let color = if gray {
        gpui::Hsla::from(color).grayscale()
    } else {
        color.into()
    };
    div()
        .size_full()
        .flex()
        .items_end()
        .p(px(width * 0.09))
        .rounded(px(6.))
        .bg(color)
        .text_color(gpui::white())
        .font_family(brand::TITLE_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(width * 0.15))
        .line_height(relative(1.1))
        .child(div().min_w_0().child(game.name.clone()))
}

fn color_of(store_id: &str) -> u32 {
    let sum: u32 = store_id.bytes().map(u32::from).sum();
    NO_COVER[sum as usize % NO_COVER.len()]
}

impl Render for ShelfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width - crate::home::MENU_WIDTH;
        self.fit((f32::from(width) - 2. * SIDE).max(1.));
        let near = self.covers_near(window);
        self.images
            .update(cx, |images, cx| images.show(near, window, cx));
        let colors = Colors::of(cx);
        div()
            .size_full()
            .relative()
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|shelf, index, _, cx| shelf.row(index, cx)),
                )
                .size_full(),
            )
            .when(self.is_new_width, |shelf| {
                // After the list and before the bar.
                let estimate = cx.processor(|shelf, _, _, _| shelf.estimate_again());
                shelf.child(canvas(estimate, |_, _, _, _| {}).absolute())
            })
            .child(scrollbar(&self.list, &self.grab, colors.line))
    }
}
