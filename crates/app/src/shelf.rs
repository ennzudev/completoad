//! The shelf: every game with its cover, in the sections that the core decides.

#[cfg(test)]
mod tests;

use std::{collections::HashMap, mem, rc::Rc};

use completoad_core::{
    covers::{Kind, Picture},
    i18n::{TextId, Texts},
    library::Store,
    shelf::{Note, Section, SectionKind, Shelf, ShelfGame},
    steam::Finished,
};
use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, ListAlignment,
    ListOffset, ListState, ObjectFit, Pixels, Rgba, Role, SharedString, Window, canvas, div, img,
    list, prelude::*, px, relative, rgb, size,
};

use crate::{
    brand,
    colors::Colors,
    covers::{CoverImages, Place as Shows, Shown, Wanted},
    home::menu_width,
    rows::{self, Edges, Move},
    scrollbar::{Grab, scrollbar},
};

/// The space at each side of the games.
const SIDE: f32 = 36.;
/// The space after a section.
const AFTER_SECTION: f32 = 44.;
/// The space above a row of games, where the outline of a cover fits.
const ABOVE_GAMES: f32 = 8.;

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
    /// What gives the focus to each game, whether it is drawn or not.
    handles: HashMap<GameId, FocusHandle>,
    /// The game that has the focus. The list always draws its row, so the keyboard reaches it.
    focused: Option<GameId>,
    edges: Edges,
}

/// The person wants to see a game.
pub struct Open(pub ShelfGame);

impl EventEmitter<Open> for ShelfView {}

/// What tells a game from the others.
type GameId = (Store, String);

fn id_of(game: &ShelfGame) -> GameId {
    (game.store, game.store_id.clone())
}

fn is(game: &ShelfGame, (store, store_id): &GameId) -> bool {
    game.store == *store && game.store_id == *store_id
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

    fn games(&self) -> &[ShelfGame] {
        match self {
            Self::Heading { .. } => &[],
            Self::Games { games, .. } => games,
        }
    }

    fn height(&self, width: f32) -> f32 {
        match self {
            Self::Heading { .. } => 36. - ABOVE_GAMES,
            Self::Games { kind, games, last } => {
                let grid = Grid::new(*kind, width);
                let more = if *last {
                    AFTER_SECTION - grid.below + ABOVE_GAMES
                } else {
                    0.
                };
                grid.height(games) + more
            }
        }
    }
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
            handles: HashMap::new(),
            focused: None,
            edges: Edges::new(cx),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.shelf.is_empty()
    }

    /// Shows what the library has.
    pub fn set(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        self.shelf = shelf;
        self.arrange();
        self.make_handles(cx);
        cx.notify();
    }

    /// Shows a game that a sync just finished with.
    pub fn update(&mut self, finished: Finished, cx: &mut Context<Self>) {
        self.shelf.update(finished);
        self.arrange();
        self.make_handles(cx);
        cx.notify();
    }

    fn all(&self) -> impl Iterator<Item = (usize, &ShelfGame)> {
        let rows = self.rows.iter().enumerate();
        rows.flat_map(|(row, games)| games.games().iter().map(move |game| (row, game)))
    }

    /// Gives a handle to each game. The ones that already had one keep it, and the focus with it.
    /// One that is not here anymore loses both, and is like any other if it comes back.
    fn make_handles(&mut self, cx: &mut Context<Self>) {
        let mut before = mem::take(&mut self.handles);
        let handles = self.all().map(|(_, game)| {
            let id = id_of(game);
            let handle = before.remove(&id);
            let handle = handle.unwrap_or_else(|| cx.focus_handle().tab_stop(true));
            (id, handle)
        });
        self.handles = handles.collect();
        let has_handle = |id: &GameId| self.handles.contains_key(id);
        self.focused = self.focused.take().filter(has_handle);
    }

    /// The game that has the focus, and its place among all of them.
    fn focused(&self, window: &Window) -> Option<(usize, &ShelfGame)> {
        let (id, _) = (self.handles.iter()).find(|(_, handle)| handle.is_focused(window))?;
        let games = self.all().map(|(_, game)| game).enumerate();
        games.into_iter().find(|(_, game)| is(game, id))
    }

    /// Gives the focus to a game without moving the shelf. It does nothing if the game is not here.
    pub fn focus(
        &mut self,
        store: Store,
        store_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(handle) = self.handles.get(&(store, store_id.to_owned())) {
            window.focus(handle, cx);
        }
    }

    /// Moves the focus with Tab, from one game to the next one.
    pub fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let stops = self.all().map(|(_, game)| rows::Stop {
            handle: self.handles[&id_of(game)].clone(),
            takes_focus: true,
        });
        let stops: Vec<_> = stops.collect();
        self.edges.move_focus(&stops, forward, window, cx);
        self.keep_focused(window);
        if let Some(row) = self.focused_row() {
            self.list.scroll_to_reveal_item(row);
        }
        cx.notify();
    }

    fn focused_row(&self) -> Option<usize> {
        let id = self.focused.as_ref()?;
        let (row, _) = self.all().find(|(_, game)| is(game, id))?;
        Some(row)
    }

    /// Tells the list which row has to be drawn even if nobody sees it.
    fn keep_focused(&mut self, window: &Window) {
        let focused = self.focused(window).map(|(_, game)| id_of(game));
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if let Some(row) = self.focused_row() {
            self.estimate([row]);
        }
    }

    /// The handle that keeps a row drawn.
    fn keeps(&self, row: &Row) -> Option<FocusHandle> {
        let id = self.focused.as_ref()?;
        let has_focus = row.games().iter().any(|game| is(game, id));
        has_focus.then(|| self.handles.get(id).cloned()).flatten()
    }

    pub fn scroll(&mut self, to: Move, cx: &mut Context<Self>) {
        rows::scroll(&self.list, to);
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
        let keep = rows[before..before + new].iter().map(|row| self.keeps(row));
        self.list.splice_focusable(old, keep);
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
    fn estimate(&self, rows: impl IntoIterator<Item = usize>) {
        let rows = rows.into_iter().map(|index| {
            let row = &self.rows[index];
            (index, row.height(self.width), self.keeps(row))
        });
        rows::estimate(&self.list, rows);
    }

    /// With another width, the list forgets how tall the rows are, and gives the same height to
    /// all the ones that it does not draw.
    fn estimate_again(&mut self) {
        self.is_new_width = false;
        self.estimate(rows::not_drawn(&self.list, self.rows.len()));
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
        let height = |row: &Row| row.height(self.width);
        let near = rows::near(&self.list, &self.rows, height, window);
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

    fn row(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = Colors::of(cx);
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };
        let above = if index == 0 { 4. } else { 0. };
        let row = match row {
            Row::Heading { kind, games } => self.heading(*kind, *games, &colors).into_any_element(),
            Row::Games { kind, games, last } => {
                let grid = Grid::new(*kind, self.width);
                let below = if *last {
                    AFTER_SECTION
                } else {
                    grid.below - ABOVE_GAMES
                };
                let images = self.images.read(cx);
                let games = games
                    .iter()
                    .map(|game| self.game(game, grid, images, window, cx));
                div()
                    .flex()
                    .items_start()
                    .gap(px(grid.gap))
                    .pt(px(ABOVE_GAMES))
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
            .pb(px(14. - ABOVE_GAMES))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().text_color(colors.muted).child(games))
    }

    /// The cover of a game, with an outline while it has the cursor or the keyboard.
    fn cover(
        &self,
        game: &ShelfGame,
        width: f32,
        images: &CoverImages,
        window: &Window,
        colors: &Colors,
    ) -> Div {
        let group = element_id(game);
        let handle = self.handles.get(&id_of(game));
        let has_keyboard = window.last_input_was_keyboard()
            && handle.is_some_and(|handle| handle.is_focused(window));
        let shown = cover_of(game).map_or(Shown::Nothing, |cover| images.get(&cover));
        let color = if has_keyboard {
            colors.text
        } else {
            gpui::rgba(0)
        };
        let cover = BigCover {
            shown,
            name: &game.name,
            store_id: &game.store_id,
            has_left: game.note == Some(Note::LeftLibrary),
            width,
        };
        cover
            .draw(group.clone(), colors)
            .debug_selector(|| format!("cover-{group}"))
            .child(outline(3., group, color, colors))
    }

    /// A game, which is a single thing for a screen reader.
    fn game(
        &self,
        game: &ShelfGame,
        grid: Grid,
        images: &CoverImages,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = Colors::of(cx);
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
                .child(progress_bar(done, px(4.), colors.line, colors.progress).mt(px(8.)))
                .child(line(text))
        });
        let opened = game.clone();
        div()
            .id(element_id(game))
            .group(element_id(game))
            .role(Role::Button)
            .aria_label(said)
            .when_some(self.handles.get(&id_of(game)), |game, handle| {
                game.track_focus(handle)
            })
            .cursor_pointer()
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Open(opened.clone()))))
            .flex_none()
            .w(px(grid.cover))
            .child(self.cover(game, grid.cover, images, window, &colors))
            .child(name)
            .children(progress)
            .children(note.map(line))
    }
}

pub fn cover_of(game: &ShelfGame) -> Option<Picture> {
    Some(Picture {
        kind: Kind::Cover,
        store: game.store,
        store_id: game.store_id.clone(),
        path: game.cover.clone()?,
    })
}

/// A cover that can be clicked. What changes with the cursor does it for the whole `group`.
pub struct BigCover<'a> {
    pub shown: Shown,
    pub name: &'a str,
    pub store_id: &'a str,
    /// Whether the store no longer lists the game.
    pub has_left: bool,
    pub width: f32,
}

impl BigCover<'_> {
    pub fn draw(self, group: SharedString, colors: &Colors) -> Div {
        let Self {
            shown,
            name,
            store_id,
            has_left,
            width,
        } = self;
        let face = |gray: bool| {
            let face = div().absolute().inset_0().rounded(px(6.));
            match shown.clone() {
                Shown::Image(image) => face.child(
                    img(image)
                        .size_full()
                        .rounded(px(6.))
                        .object_fit(ObjectFit::Cover)
                        .grayscale(gray),
                ),
                Shown::NotYet => face.bg(colors.panel),
                Shown::Nothing => face.child(no_cover(name, store_id, width, gray)),
            }
        };
        div()
            .relative()
            .w(px(width))
            .h(px(width * 1.5))
            // The cursor gives its colors back to a game that left.
            .when(has_left, |cover| {
                let dim = face(true).opacity(0.42);
                let bright = face(false).invisible();
                cover
                    .child(dim.group_hover(group.clone(), |dim| dim.invisible()))
                    .child(bright.group_hover(group, |bright| bright.visible()))
            })
            .when(!has_left, |cover| cover.child(face(false)))
    }
}

/// What goes around a cover, at some distance. It has the color of the brand with the cursor.
pub fn outline(distance: f32, group: SharedString, color: Rgba, colors: &Colors) -> Div {
    const WIDTH: f32 = 3.;
    div()
        .absolute()
        .inset(px(-distance - WIDTH))
        .rounded(px(6. + distance + WIDTH))
        .border_3()
        .border_color(color)
        .group_hover(group, |outline| outline.border_color(colors.brand))
}

/// A thin bar with a part that is already done, from 0 to 1.
pub fn progress_bar(done: f32, height: Pixels, empty: Rgba, full: Rgba) -> Div {
    let radius = height / 2.;
    // What is inside a rounded box is not cut to its shape.
    let done_part = div()
        .h_full()
        .w(relative(done))
        .rounded_l(radius)
        .when(done >= 1., |part| part.rounded_r(radius))
        .bg(full);
    div()
        .h(height)
        .rounded(radius)
        .overflow_hidden()
        .bg(empty)
        .child(done_part)
}

fn element_id(game: &ShelfGame) -> SharedString {
    let store = match game.store {
        Store::Steam => "steam",
        Store::Xbox => "xbox",
    };
    SharedString::from(format!("{store}-{}", game.store_id))
}

/// The name of a game over its color.
pub fn no_cover(name: &str, store_id: &str, width: f32, gray: bool) -> Div {
    plain_cover(store_id, gray)
        .flex()
        .items_end()
        .p(px(width * 0.09))
        .text_color(gpui::white())
        .font_family(brand::TITLE_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(width * 0.15))
        .line_height(relative(1.1))
        .child(div().min_w_0().child(name.to_owned()))
}

/// A cover so small that its name would not be read. `waiting` is its color until it arrives.
pub fn small_cover(shown: Shown, store_id: &str, has_left: bool, waiting: Rgba) -> Div {
    let cover = div().flex_none().rounded(px(3.));
    let cover = match shown {
        Shown::Image(image) => cover.child(
            img(image)
                .size_full()
                .rounded(px(3.))
                .object_fit(ObjectFit::Cover)
                .grayscale(has_left),
        ),
        Shown::NotYet => cover.bg(waiting),
        Shown::Nothing => cover.child(plain_cover(store_id, has_left).rounded(px(3.))),
    };
    cover.when(has_left, |cover| cover.opacity(0.42))
}

/// A color, which is always the same one for the same game.
fn plain_cover(store_id: &str, gray: bool) -> Div {
    let color = rgb(color_of(store_id));
    let color = if gray {
        gpui::Hsla::from(color).grayscale()
    } else {
        color.into()
    };
    div().size_full().rounded(px(6.)).bg(color)
}

fn color_of(store_id: &str) -> u32 {
    let sum: u32 = store_id.bytes().map(u32::from).sum();
    NO_COVER[sum as usize % NO_COVER.len()]
}

impl Render for ShelfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = window.viewport_size().width - menu_width(cx);
        self.fit((f32::from(width) - 2. * SIDE).max(1.));
        self.keep_focused(window);
        let near = self.covers_near(window);
        self.images
            .update(cx, |images, cx| images.show(Shows::Shelf, near, window, cx));
        let colors = Colors::of(cx);
        div()
            .size_full()
            .relative()
            .child(div().track_focus(&self.edges.before))
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|shelf, index, window, cx| shelf.row(index, window, cx)),
                )
                .size_full(),
            )
            .child(div().track_focus(&self.edges.after))
            .when(self.is_new_width, |shelf| {
                // After the list and before the bar.
                let estimate = cx.processor(|shelf, _, _, _| shelf.estimate_again());
                shelf.child(canvas(estimate, |_, _, _, _| {}).absolute())
            })
            .child(scrollbar(&self.list, &self.grab, colors.line))
    }
}
