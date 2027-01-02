//! The pinned games, each one only with what is missing in it.

#[cfg(test)]
mod tests;
mod view;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    rc::Rc,
};

use completoad_core::{
    covers::{Kind, Picture},
    detail::{Description, Missing},
    i18n::Texts,
    library::Store,
    pinned::{Pinned, PinnedGame},
    shelf::ShelfGame,
};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, ListAlignment, ListOffset, ListState, Pixels,
    Window, px,
};

use crate::{
    covers::CoverImages,
    detail::Revealed,
    rows::{self, Edges, Move},
    scrollbar::Grab,
};

/// How many achievements of each game are seen until the person asks for all of them.
const FEW: usize = 6;
/// How many rows of achievements go beside the cover of their game.
const BESIDE_COVER: usize = 2;

/// Something that only the window can do.
pub enum Asked {
    Open(ShelfGame),
    ShowShelf,
}

impl EventEmitter<Asked> for PinnedView {}

pub struct PinnedView {
    texts: Rc<Texts>,
    images: Entity<CoverImages>,
    pinned: Rc<Pinned>,
    revealed: Revealed,
    /// The games with all their achievements on the screen.
    in_full: HashSet<GameId>,
    /// The only achievement whose description is seen.
    open: Option<(GameId, String)>,
    rows: Vec<Row>,
    /// The width that the rows were made for.
    width: f32,
    /// Whether the list has not been drawn with this width.
    is_new_width: bool,
    list: ListState,
    /// A row that has to be seen, and how many times the list can still move for it. The rows
    /// around it may not be as tall as the list expects.
    aim: Option<(usize, u8)>,
    grab: Grab,
    handles: HashMap<Stop, FocusHandle>,
    /// What has the focus. The list always draws its row, so the keyboard reaches it.
    focused: Option<Stop>,
    /// What took the place of `focused`, if it is not here anymore.
    next: Option<Stop>,
    edges: Edges,
}

pub type GameId = (Store, String);

pub fn id_of(game: &PinnedGame) -> GameId {
    (game.store, game.store_id.clone())
}

/// Something that the list draws as a whole. A game can have hundreds of achievements, so it takes
/// several. `game` is its place, and `achievements` are the places of some of its own.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    /// There is no game.
    Nothing,
    /// The cover and the name, with the first achievements. `has_more` says whether the button goes
    /// after them, because there are no others.
    Game {
        game: usize,
        achievements: Range<usize>,
        has_more: bool,
    },
    Achievements {
        game: usize,
        achievements: Range<usize>,
    },
    /// The button that shows all of them, or only a few.
    More { game: usize },
}

impl Row {
    fn game(&self) -> Option<usize> {
        match self {
            Self::Nothing => None,
            Self::Game { game, .. } | Self::Achievements { game, .. } | Self::More { game } => {
                Some(*game)
            }
        }
    }

    fn achievements(&self) -> Range<usize> {
        match self {
            Self::Game { achievements, .. } | Self::Achievements { achievements, .. } => {
                achievements.clone()
            }
            Self::Nothing | Self::More { .. } => 0..0,
        }
    }
}

/// Something that can have the focus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Stop {
    /// The cover of a game, which opens it.
    Game(GameId),
    /// An achievement, or the button that shows its secret.
    Achievement(GameId, String),
    /// The description that is open. Tab does not stop there.
    Description,
    More(GameId),
    /// The button that goes to the shelf, when there is nothing else.
    Shelf,
}

impl PinnedView {
    pub fn new(
        texts: Rc<Texts>,
        images: Entity<CoverImages>,
        revealed: Revealed,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        Self {
            texts,
            images,
            pinned: Rc::default(),
            revealed,
            in_full: HashSet::new(),
            open: None,
            rows: Vec::new(),
            width: 0.,
            is_new_width: true,
            list: ListState::new(0, ListAlignment::Top, px(0.)),
            aim: None,
            grab: Grab::default(),
            handles: HashMap::new(),
            focused: None,
            next: None,
            edges: Edges::new(cx),
        }
    }

    /// Shows what the library has. What the person was looking at does not move.
    pub fn set(&mut self, pinned: Rc<Pinned>, cx: &mut Context<Self>) {
        let held = self.held();
        let before = self.stops();
        self.pinned = pinned;
        let games: HashMap<_, _> = (self.pinned.games.iter())
            .map(|game| (id_of(game), game))
            .collect();
        self.in_full.retain(|id| games.contains_key(id));
        self.open = self.open.take().filter(|(id, one)| {
            let missing = games.get(id).map(|game| &game.missing);
            missing.is_some_and(|missing| missing.iter().any(|other| other.store_id == *one))
        });
        self.arrange(cx);
        self.go_to(&held);
        self.find_next(&before);
        cx.notify();
    }

    /// If what had the focus is not here anymore, chooses what goes in its place: what was after
    /// it, or before it if there was nothing else.
    fn find_next(&mut self, before: &[(Stop, usize)]) {
        let now: HashSet<Stop> = self.stops().into_iter().map(|(stop, _)| stop).collect();
        let next = self.next.take();
        let Some(focused) = self.focused.as_ref().filter(|stop| !now.contains(stop)) else {
            return;
        };
        // If it was already gone, what took its place can leave too.
        let gone = next.as_ref().unwrap_or(focused);
        let Some(place) = before.iter().position(|(stop, _)| stop == gone) else {
            return;
        };
        let (before, after) = before.split_at(place);
        let mut closest = after.iter().chain(before.iter().rev());
        let closest = closest.find(|(stop, _)| now.contains(stop));
        self.next = match closest {
            Some((stop, _)) => Some(stop.clone()),
            None => self.stops().first().map(|(stop, _)| stop.clone()),
        };
    }

    /// What gets the focus when it is lost, if there is something in its place.
    pub fn next_focus(&mut self, window: &Window) -> Option<FocusHandle> {
        let next = self.next.take()?;
        // Since the screen was last drawn, the focus may have gone somewhere else.
        let lost = self.handles.get(self.focused.as_ref()?)?;
        let next = self.handles.get(&next)?;
        lost.is_focused(window).then(|| next.clone())
    }

    /// Gives the focus to a game without moving the list. It does nothing if it is not here.
    pub fn focus(&self, id: GameId, window: &mut Window, cx: &mut Context<Self>) {
        if self.pinned.games.iter().any(|game| id_of(game) == id)
            && let Some(handle) = self.handles.get(&Stop::Game(id))
        {
            window.focus(handle, cx);
        }
    }

    /// Makes the rows for another width.
    fn fit(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.width == width {
            return;
        }
        let same_columns = view::columns(self.width) == view::columns(width);
        self.width = width;
        self.is_new_width = true;
        if !same_columns {
            let held = self.held();
            self.arrange(cx);
            self.go_to(&held);
        }
    }

    /// Makes the rows again.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        let before = self.rows.len();
        self.rows = self.make_rows();
        for (stop, _) in self.stops() {
            let handle = || cx.focus_handle().tab_stop(true);
            self.handles.entry(stop).or_insert_with(handle);
        }
        self.list.splice(0..before, self.rows.len());
        self.estimate(0..self.rows.len());
    }

    fn make_rows(&self) -> Vec<Row> {
        let columns = view::columns(self.width);
        let mut rows = Vec::new();
        for (index, game) in self.pinned.games.iter().enumerate() {
            let count = game.missing.len();
            let shown = if self.in_full.contains(&id_of(game)) {
                count
            } else {
                count.min(FEW)
            };
            let beside = shown.min(columns * BESIDE_COVER);
            rows.push(Row::Game {
                game: index,
                achievements: 0..beside,
                has_more: count > FEW && beside == shown,
            });
            let rest = (beside..shown).step_by(columns);
            rows.extend(rest.map(|first| Row::Achievements {
                game: index,
                achievements: first..(first + columns).min(shown),
            }));
            if count > FEW && beside < shown {
                rows.push(Row::More { game: index });
            }
        }
        if rows.is_empty() {
            rows.push(Row::Nothing);
        }
        rows
    }

    /// What goes at the top of the list, to keep it there when the rows change. It goes first, and
    /// then the rest from the closest, in case it is not there anymore.
    fn held(&self) -> (Vec<Stop>, Pixels) {
        let top = self.list.logical_scroll_top();
        let (before, after) = self.rows.split_at(top.item_ix.min(self.rows.len()));
        let rows = after.iter().chain(before.iter().rev());
        // The description that is open can close meanwhile.
        let stops = rows.flat_map(|row| self.stops_of(row));
        let marks = stops.filter(|stop| *stop != Stop::Description).collect();
        (marks, top.offset_in_item)
    }

    /// Leaves at the top of the list what was there, or what was closest to it.
    fn go_to(&mut self, (marks, offset): &(Vec<Stop>, Pixels)) {
        let places: HashMap<Stop, usize> = self.stops().into_iter().collect();
        let mut marks = marks.iter().enumerate();
        let found = marks.find_map(|(order, mark)| Some((order, *places.get(mark)?)));
        let (order, row) = found.unwrap_or((1, 0));
        self.list.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: if order == 0 { *offset } else { px(0.) },
        });
    }

    /// Tells the list about how tall some rows are, and which ones have something with the focus.
    fn estimate(&self, rows: impl IntoIterator<Item = usize>) {
        let rows = rows
            .into_iter()
            .map(|index| (index, self.height(index), self.keeps(index)));
        rows::estimate(&self.list, rows);
    }

    /// The handle that keeps a row drawn.
    fn keeps(&self, row: usize) -> Option<FocusHandle> {
        let focused = self.focused.as_ref()?;
        let has_focus = self.stops_of(&self.rows[row]).contains(focused);
        has_focus
            .then(|| self.handles.get(focused).cloned())
            .flatten()
    }

    /// Tells the list which row has to be drawn even if nobody sees it.
    fn keep_focused(&mut self, window: &Window) {
        let mut handles = self.handles.iter();
        let focused = handles.find(|(_, handle)| handle.is_focused(window));
        let focused = focused.map(|(stop, _)| stop.clone());
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        self.next = None;
        let row = self.focused.as_ref().and_then(|stop| self.row_of(stop));
        self.estimate(row);
    }

    /// What has to wait until the list is drawn.
    fn was_drawn(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.is_new_width {
            self.is_new_width = false;
            self.estimate(rows::not_drawn(&self.list, self.rows.len()));
        }
        let Some((row, tries)) = self.aim.take() else {
            return;
        };
        let visible = self.list.viewport_bounds();
        let is_seen = self.list.bounds_for_item(row).is_some_and(|row| {
            let hidden = (visible.top() - row.top()).max(row.bottom() - visible.bottom());
            hidden < px(0.5)
        });
        if is_seen || tries == 0 {
            return;
        }
        self.list.scroll_to_reveal_item(row);
        self.aim = Some((row, tries - 1));
        let view = cx.entity().downgrade();
        window.defer(cx, move |_, cx| {
            let _ = view.update(cx, |_, cx| cx.notify());
        });
    }

    /// Moves the list only as much as a row needs to be seen.
    fn show_row(&mut self, row: usize) {
        self.list.scroll_to_reveal_item(row);
        self.aim = Some((row, 3));
    }

    /// What can have the focus in a row, in order.
    fn stops_of(&self, row: &Row) -> Vec<Stop> {
        let Some(game) = row.game().and_then(|game| self.pinned.games.get(game)) else {
            return vec![Stop::Shelf];
        };
        let id = id_of(game);
        match row {
            Row::More { .. } => vec![Stop::More(id)],
            _ => {
                let (cover, more) = match row {
                    Row::Game { has_more, .. } => (
                        Some(Stop::Game(id.clone())),
                        has_more.then(|| Stop::More(id.clone())),
                    ),
                    _ => (None, None),
                };
                let achievements = game.missing[row.achievements()].iter().flat_map(|one| {
                    let description = self.is_open(&id, one).then_some(Stop::Description);
                    let one = Stop::Achievement(id.clone(), one.store_id.clone());
                    [Some(one), description].into_iter().flatten()
                });
                cover.into_iter().chain(achievements).chain(more).collect()
            }
        }
    }

    /// Everything that can have the focus, in order, with the row where it is.
    fn stops(&self) -> Vec<(Stop, usize)> {
        let rows = self.rows.iter().enumerate();
        rows.flat_map(|(index, row)| {
            let stops = self.stops_of(row).into_iter();
            stops.map(move |stop| (stop, index))
        })
        .collect()
    }

    fn row_of(&self, stop: &Stop) -> Option<usize> {
        let stops = self.stops().into_iter();
        stops
            .filter_map(|(other, row)| (other == *stop).then_some(row))
            .next()
    }

    /// Moves the focus with Tab, from one thing to the next one.
    pub fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.stops();
        let stops = all.iter().map(|(stop, _)| rows::Stop {
            handle: self.handles[stop].clone(),
            takes_focus: *stop != Stop::Description,
        });
        let stops: Vec<_> = stops.collect();
        if let Some(now) = self.edges.move_focus(&stops, forward, window, cx) {
            self.show_row(all[now].1);
        }
        cx.notify();
    }

    pub fn scroll(&mut self, to: Move, cx: &mut Context<Self>) {
        self.aim = None;
        rows::scroll(&self.list, to);
        cx.notify();
    }

    fn is_open(&self, game: &GameId, one: &Missing) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|(id, open)| id == game && *open == one.store_id)
    }

    /// Whether the description is a secret that the person did not ask for yet.
    fn is_hidden(&self, (store, game): &GameId, one: &Missing) -> bool {
        let id = (*store, game.clone(), one.store_id.clone());
        matches!(one.description, Description::Secret(_)) && !self.revealed.borrow().contains(&id)
    }

    /// Opens a description and closes the one before, or closes it if it was open.
    fn open_or_close(&mut self, game: GameId, one: String, cx: &mut Context<Self>) {
        let now = Some((game, one));
        self.show_description(if self.open == now { None } else { now }, cx);
    }

    /// Shows a secret, which gets the focus.
    fn reveal(
        &mut self,
        (store, game): GameId,
        one: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let secret = (store, game.clone(), one.clone());
        self.revealed.borrow_mut().insert(secret);
        self.show_description(Some(((store, game), one)), cx);
        if let Some(handle) = self.handles.get(&Stop::Description) {
            window.focus(handle, cx);
        }
    }

    fn show_description(&mut self, now: Option<(GameId, String)>, cx: &mut Context<Self>) {
        let held = self.held();
        self.open = now;
        self.arrange(cx);
        self.go_to(&held);
        cx.notify();
    }

    /// Shows all the achievements of a game, or only a few. The button stays where it is seen.
    fn show_all(&mut self, game: GameId, cx: &mut Context<Self>) {
        let held = self.held();
        if !self.in_full.remove(&game) {
            self.in_full.insert(game.clone());
        }
        self.arrange(cx);
        self.go_to(&held);
        if let Some(row) = self.row_of(&Stop::More(game)) {
            self.show_row(row);
        }
        cx.notify();
    }
}

pub fn cover_of(game: &PinnedGame) -> Option<Picture> {
    picture(game, Kind::Cover, &game.cover)
}

fn picture(game: &PinnedGame, kind: Kind, path: &Option<String>) -> Option<Picture> {
    Some(Picture {
        kind,
        store: game.store,
        store_id: game.store_id.clone(),
        path: path.clone()?,
    })
}
