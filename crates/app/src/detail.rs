//! A game: what is missing in it, and what the person already has.
//!
//! The shelf already knows its name and its progress, so that is seen at once. The rest is read
//! from the library through another connection, because a sync can have the one of the window.

mod view;

pub use view::icon_of;

#[cfg(test)]
pub mod tests;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ops::Range,
    path::PathBuf,
    rc::Rc,
};

use completoad_core::{
    covers::{Kind, Picture},
    detail::{Description, Detail},
    i18n::{TextId, Texts},
    library::Store,
    moment::TimeZone,
    shelf::{Note, ShelfGame},
};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, ListAlignment, ListOffset,
    ListState, Pixels, Task, Window, prelude::*, px, size,
};

use crate::{
    covers::{CoverImages, Shown, Wanted},
    data::{self, Unreadable},
    rows::{self, Edges, Move},
    scrollbar::Grab,
};

/// The secrets that the person asked to see since the app opened, each one with its game.
pub type Revealed = Rc<RefCell<HashSet<(Store, String, String)>>>;

/// From how many missing achievements there is a bar to jump to the ones that the person has.
const MANY: usize = 30;

/// The space that an icon has between what is fixed and the end of the list.
const AROUND_ICONS: Pixels = px(8.);

/// Something that only the window can do.
pub enum Asked {
    Back,
    /// The same, because there is nothing to show about the game anymore.
    Leave,
    Pin,
    Unpin,
    Sync,
}

impl EventEmitter<Asked> for DetailView {}

/// The focus goes to the button that goes back.
impl Focusable for DetailView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handles[&Stop::Back].clone()
    }
}

pub struct DetailView {
    texts: Rc<Texts>,
    zone: TimeZone,
    images: Entity<CoverImages>,
    /// Where the library is.
    folder: Option<PathBuf>,
    /// What the shelf knew when it was opened.
    game: ShelfGame,
    /// `None` until the library answers.
    detail: Option<Detail>,
    /// Whether the library did not answer the last time.
    is_unreadable: bool,
    reading: Task<()>,
    revealed: Revealed,
    /// The achievement that is seen in full, among the ones that the person has.
    chosen: Option<String>,
    /// The achievement that the person found, until the list has where to show it.
    found: Option<String>,
    /// The same, once it is among the ones that are missing.
    marked: Option<String>,
    pin: Pin,
    /// The screen where the way back goes.
    goes_back_to: TextId,
    /// Whether a sync can start now.
    can_sync: bool,
    /// Whether those buttons keep the focus when they stop working.
    keeps_focus: bool,
    rows: Vec<Row>,
    /// The width that the rows were made for.
    width: f32,
    /// Whether the list has not been drawn with this width.
    is_new_width: bool,
    list: ListState,
    /// Where a row has to be. The rows above it may not be as tall as the list expects, so it is
    /// checked once they are drawn.
    aim: Option<Aim>,
    grab: Grab,
    /// How tall the achievement that is seen in full was the last time.
    chosen_height: Pixels,
    handles: HashMap<Stop, FocusHandle>,
    /// What has the focus. The list always draws its row, so the keyboard reaches it.
    focused: Option<Stop>,
    edges: Edges,
}

/// What the button to pin the game says.
#[derive(Default)]
struct Pin {
    /// Whether the game is pinned, as the window knows.
    is_pinned: bool,
    /// What the person asked for, until the library has it.
    asked: Option<bool>,
    /// How many times they asked, and the library did not answer yet.
    waiting: u32,
    /// Whether the last one could not be saved.
    not_saved: bool,
}

#[derive(Clone, Copy)]
struct Aim {
    row: usize,
    to: Goal,
    /// How many times it can still be corrected.
    tries: u8,
}

#[derive(Clone, Copy)]
enum Goal {
    /// It is enough that nothing fixed hides it.
    InSight,
    /// At some distance from the top.
    FromTop(Pixels),
    /// As close to the center as it can be, with nothing over it.
    Center,
}

/// Something that the list draws as a whole.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    /// The name of the game and what is known about it.
    Top,
    /// Where the bar to jump goes.
    Jump,
    MissingTitle,
    NeedsSync,
    /// The place of an achievement among the ones that are missing.
    Missing(usize),
    UnlockedTitle,
    /// Where the achievement that is seen in full goes.
    Chosen,
    /// The places of some achievements among the ones that the person has.
    Icons(Range<usize>),
    NoAchievements,
    NotBroughtIn,
    Unreadable,
    End,
}

/// Something that Tab goes to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Stop {
    Back,
    Pin,
    ToMissing,
    ToUnlocked,
    Sync,
    /// The secret of an achievement.
    Secret(String),
    /// The achievements that the person has. Tab only stops in the one that is seen in full.
    Unlocked,
    OpenAgain,
}

/// What was at the top of the list, to keep it there when the rows change.
struct Held {
    /// It goes first. Then the ones that went after it and the ones that went before, from the
    /// closest, in case it is not there anymore.
    marks: Vec<Mark>,
    offset_in_item: Pixels,
}

/// What tells a row from the others, even if it is in another place later.
enum Mark {
    Row(Row),
    Missing(String),
    Icon(usize),
}

impl DetailView {
    pub fn new(
        texts: Rc<Texts>,
        zone: TimeZone,
        images: Entity<CoverImages>,
        folder: Option<PathBuf>,
        game: ShelfGame,
        revealed: Revealed,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let mut view = Self {
            texts,
            zone,
            images,
            folder,
            game,
            detail: None,
            is_unreadable: false,
            reading: Task::ready(()),
            revealed,
            chosen: None,
            found: None,
            marked: None,
            pin: Pin::default(),
            goes_back_to: TextId::MenuShelf,
            can_sync: false,
            keeps_focus: false,
            rows: Vec::new(),
            width: 0.,
            is_new_width: true,
            list: ListState::new(0, ListAlignment::Top, px(0.)),
            aim: None,
            grab: Grab::default(),
            chosen_height: px(78.),
            handles: HashMap::new(),
            focused: None,
            edges: Edges::new(cx),
        };
        view.arrange(cx);
        view.read(cx);
        view
    }

    /// The game that it is about.
    pub fn id(&self) -> (Store, String) {
        (self.game.store, self.game.store_id.clone())
    }

    /// Says whether the buttons that start a sync work now, and if they keep the focus when they do
    /// not.
    pub fn allow_sync(&mut self, can_sync: bool, keeps_focus: bool) {
        self.can_sync = can_sync;
        self.keeps_focus = keeps_focus;
    }

    /// Says which screen the way back goes to.
    pub fn goes_back_to(&mut self, screen: TextId) {
        self.goes_back_to = screen;
    }

    /// Says whether the game is among the pinned ones.
    pub fn set_pinned(&mut self, is_pinned: bool) {
        self.pin.is_pinned = is_pinned;
    }

    fn is_pinned(&self) -> bool {
        self.pin.asked.unwrap_or(self.pin.is_pinned)
    }

    /// Only a game with something missing can be pinned.
    fn can_be_pinned(&self) -> bool {
        let detail = self.detail.as_ref().filter(|_| !self.is_unreadable);
        detail.is_some_and(|detail| !detail.missing.is_empty())
    }

    /// Pins the game, or takes it out. The button says so at once, so that the next click does the
    /// opposite.
    fn change_pin(&mut self, cx: &mut Context<Self>) {
        let pins = !self.is_pinned();
        self.pin.asked = Some(pins);
        self.pin.waiting += 1;
        self.pin.not_saved = false;
        cx.emit(if pins { Asked::Pin } else { Asked::Unpin });
        cx.notify();
    }

    /// The library answered one of those.
    pub fn pin_ended(&mut self, not_saved: bool, cx: &mut Context<Self>) {
        self.pin.waiting = self.pin.waiting.saturating_sub(1);
        self.pin.not_saved = not_saved;
        if self.pin.waiting == 0 {
            self.pin.asked = None;
        }
        cx.notify();
    }

    /// Reads the game again. What is on the screen stays until the library answers.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let (store, store_id) = (self.game.store, self.game.store_id.clone());
        let read =
            cx.background_spawn(
                async move { data::read_detail(folder.as_deref(), store, &store_id) },
            );
        self.reading = cx.spawn(async move |view, cx| {
            let detail = read.await;
            let _ = view.update(cx, |view, cx| view.has_read(detail, cx));
        });
    }

    fn has_read(&mut self, read: Result<Option<Detail>, Unreadable>, cx: &mut Context<Self>) {
        let detail = match read {
            Ok(Some(detail)) => Some(detail),
            Ok(None) => return cx.emit(Asked::Leave),
            Err(Unreadable) => None,
        };
        let held = self.held();
        self.is_unreadable = detail.is_none();
        if let Some(detail) = detail {
            if self.chosen.is_none() {
                self.chosen = detail.unlocked.first().map(|one| one.store_id.clone());
            }
            self.detail = Some(detail);
        }
        self.arrange(cx);
        self.go_to(&held);
        self.show_found();
        cx.notify();
    }

    /// Takes the person to an achievement that they found, or only takes the mark out of the one
    /// before.
    pub fn show_achievement(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.marked = None;
        self.found = id;
        self.show_found();
        cx.notify();
    }

    /// Leaves in the center the achievement that the person found. One that the person has is the
    /// one that is seen in full, and one that is missing is marked. It waits while the list has no
    /// achievements, such as when the game could not be read.
    fn show_found(&mut self) {
        let mut rows = self.rows.iter();
        let has_any = rows.any(|row| matches!(row, Row::Missing(_) | Row::Chosen));
        let (Some(detail), true) = (&self.detail, has_any) else {
            return;
        };
        let Some(id) = self.found.take() else {
            return;
        };
        let (missing, unlocked) = (&detail.missing, &detail.unlocked);
        let row = if let Some(place) = missing.iter().position(|one| one.store_id == id) {
            self.marked = Some(id);
            Row::Missing(place)
        } else if let Some(place) = unlocked.iter().position(|one| one.store_id == id) {
            self.choose(place);
            Row::Chosen
        } else {
            return;
        };
        if let Some(row) = self.place_of(&row) {
            self.put_at(row, Goal::Center);
        }
    }

    fn held(&self) -> Held {
        let top = self.list.logical_scroll_top();
        let (before, after) = self.rows.split_at(top.item_ix.min(self.rows.len()));
        // The end is always there, so it says nothing about where the person was.
        let after = after.iter().filter(|row| **row != Row::End);
        let rows = after.chain(before.iter().rev());
        let mark = |row: &Row| match row {
            Row::Missing(index) => {
                let one = &self.detail.as_ref()?.missing[*index];
                Some(Mark::Missing(one.store_id.clone()))
            }
            Row::Icons(icons) => Some(Mark::Icon(icons.start)),
            row => Some(Mark::Row(row.clone())),
        };
        Held {
            marks: rows.filter_map(mark).collect(),
            offset_in_item: top.offset_in_item,
        }
    }

    /// Leaves at the top of the list what was there, or what was closest to it.
    fn go_to(&mut self, held: &Held) {
        let missing = self.detail.iter().flat_map(|detail| &detail.missing);
        let missing: HashMap<_, _> = missing.map(|one| &one.store_id).zip(0..).collect();
        let place = |mark: &Mark| match mark {
            Mark::Row(row) => self.place_of(row),
            Mark::Missing(id) => self.place_of(&Row::Missing(*missing.get(id)?)),
            Mark::Icon(index) => {
                let has_it = |row: &Row| matches!(row, Row::Icons(icons) if icons.end > *index);
                self.rows.iter().position(has_it)
            }
        };
        let mut marks = held.marks.iter().enumerate();
        // The name of the game is always there.
        let found = marks.find_map(|(order, mark)| Some((order, place(mark)?)));
        let (order, row) = found.unwrap_or_default();
        if order == 0 {
            self.list.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: held.offset_in_item,
            });
        } else {
            self.put_at(row, Goal::FromTop(self.hidden_above(&self.rows[row])));
        }
    }

    fn place_of(&self, row: &Row) -> Option<usize> {
        self.rows.iter().position(|other| other == row)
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
        let mut rows = vec![Row::Top];
        match &self.detail {
            _ if self.is_unreadable => rows.push(Row::Unreadable),
            None => {}
            Some(detail) if detail.note == Some(Note::NotBroughtIn) => rows.push(Row::NotBroughtIn),
            Some(detail) if detail.progress().is_none() => rows.push(Row::NoAchievements),
            Some(detail) => {
                let (missing, unlocked) = (detail.missing.len(), detail.unlocked.len());
                if missing > MANY && unlocked > 0 {
                    rows.push(Row::Jump);
                }
                if missing > 0 {
                    rows.push(Row::MissingTitle);
                    if detail.needs_sync {
                        rows.push(Row::NeedsSync);
                    }
                    rows.extend((0..missing).map(Row::Missing));
                }
                if unlocked > 0 {
                    let columns = view::columns(self.width);
                    rows.extend([Row::UnlockedTitle, Row::Chosen]);
                    rows.extend(
                        (0..unlocked)
                            .step_by(columns)
                            .map(|first| Row::Icons(first..(first + columns).min(unlocked))),
                    );
                }
            }
        }
        rows.push(Row::End);
        rows
    }

    /// Tells the list about how tall some rows are, and which ones have something with the focus.
    fn estimate(&self, rows: impl IntoIterator<Item = usize>) {
        let rows = rows.into_iter().map(|index| {
            let row = &self.rows[index];
            (index, self.height(row), self.keeps(row))
        });
        rows::estimate(&self.list, rows);
    }

    /// The handle that keeps a row drawn: the one that has the focus, if the row has several.
    fn keeps(&self, row: &Row) -> Option<FocusHandle> {
        // The bar to jump is always drawn.
        if *row == Row::Jump {
            return None;
        }
        let mut stops = self.stops_of(row);
        let first = stops.next()?;
        let focused = stops.find(|stop| self.focused.as_ref() == Some(stop));
        self.handles.get(&focused.unwrap_or(first)).cloned()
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
        let has_it = |(stop, row)| (self.focused.as_ref() == Some(&stop)).then_some(row);
        let row = self.stops().into_iter().find_map(has_it);
        self.estimate(row);
    }

    /// With another width, the list forgets how tall the rows are.
    fn estimate_again(&mut self) {
        self.is_new_width = false;
        self.estimate(rows::not_drawn(&self.list, self.rows.len()));
    }

    fn stops_of(&self, row: &Row) -> impl Iterator<Item = Stop> + use<> {
        let stops = match row {
            Row::Top => {
                let pin = self.can_be_pinned().then_some(Stop::Pin);
                [Stop::Back].into_iter().chain(pin).collect()
            }
            Row::Jump => vec![Stop::ToMissing, Stop::ToUnlocked],
            Row::NeedsSync | Row::NotBroughtIn => vec![Stop::Sync],
            Row::Unreadable => vec![Stop::OpenAgain],
            Row::Missing(index) => {
                let one = self.detail.as_ref().map(|detail| &detail.missing[*index]);
                let secret = one.filter(|one| matches!(one.description, Description::Secret(_)));
                let secret = secret.map(|one| Stop::Secret(one.store_id.clone()));
                secret.into_iter().collect()
            }
            Row::Icons(icons) => {
                let has_chosen = self.chosen_place().is_some_and(|one| icons.contains(&one));
                has_chosen.then_some(Stop::Unlocked).into_iter().collect()
            }
            _ => Vec::new(),
        };
        stops.into_iter()
    }

    /// Everything that can have the focus, in order, with the row where it is.
    fn stops(&self) -> Vec<(Stop, usize)> {
        let rows = self.rows.iter().enumerate();
        rows.flat_map(|(index, row)| self.stops_of(row).map(move |stop| (stop, index)))
            .collect()
    }

    /// Whether Tab stops there now.
    fn takes_focus(&self, stop: &Stop) -> bool {
        match stop {
            Stop::Sync => self.can_sync,
            Stop::Secret(id) => !self.is_revealed(id),
            _ => true,
        }
    }

    fn has_focus(&self, stop: &Stop, window: &Window) -> bool {
        let handle = self.handles.get(stop);
        handle.is_some_and(|handle| handle.is_focused(window))
    }

    /// Moves the focus with Tab, from one thing to the next one.
    pub fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.stops();
        let stops = all.iter().map(|(stop, _)| rows::Stop {
            handle: self.handles[stop].clone(),
            takes_focus: self.takes_focus(stop),
        });
        let stops: Vec<_> = stops.collect();
        if let Some(now) = self.edges.move_focus(&stops, forward, window, cx) {
            self.show_row(all[now].1);
        }
        cx.notify();
    }

    /// How much of the top of the list hides a row, because something is fixed there.
    fn hidden_above(&self, row: &Row) -> Pixels {
        let bar = match self.place_of(&Row::Jump) {
            Some(_) => view::JUMP,
            None => px(0.),
        };
        match row {
            Row::Icons(_) => bar + self.chosen_height + AROUND_ICONS,
            Row::Top | Row::Jump => px(0.),
            _ => bar,
        }
    }

    /// Moves the list only as much as a row needs to be seen, below what is fixed.
    fn show_row(&mut self, index: usize) {
        let row = &self.rows[index];
        let above = self.hidden_above(row);
        let top = self.list.logical_scroll_top();
        let visible = self.list.viewport_bounds();
        let is_above = match self.list.bounds_for_item(index) {
            Some(bounds) => bounds.top() < visible.top() + above,
            None => index < top.item_ix,
        };
        if !is_above {
            self.list.scroll_to_reveal_item(index);
            let now = self.list.logical_scroll_top();
            let moved = (now.item_ix, now.offset_in_item) != (top.item_ix, top.offset_in_item);
            if moved && matches!(row, Row::Icons(_)) {
                self.list.scroll_by(AROUND_ICONS);
            }
        } else if *row != Row::Jump {
            // The bar to jump stays at the top, so it is the only one that does not need this.
            self.put(index, above);
        }
        self.aim = Some(Aim {
            row: index,
            to: Goal::InSight,
            tries: 3,
        });
    }

    /// Leaves a row at some distance from the top, as far as the list knows.
    fn put(&self, row: usize, from_top: Pixels) {
        self.list.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        });
        self.list.scroll_by(-from_top);
    }

    /// The same, and corrects it once the rows around it are drawn.
    fn put_at(&mut self, row: usize, to: Goal) {
        let height = px(self.height(&self.rows[row]));
        self.put(row, self.goal_top(row, height, to));
        self.aim = Some(Aim { row, to, tries: 3 });
    }

    /// How far from the top a row has to be. If it only has to be in sight, the least.
    fn goal_top(&self, row: usize, height: Pixels, to: Goal) -> Pixels {
        let least = self.hidden_above(&self.rows[row]);
        match to {
            Goal::InSight => least,
            Goal::FromTop(from_top) => from_top,
            Goal::Center => {
                let visible = self.list.viewport_bounds().size.height;
                let empty = match self.rows[row] {
                    Row::Chosen => view::ABOVE_CHOSEN,
                    _ => px(0.),
                };
                ((visible - height - empty) / 2.).max(least)
            }
        }
    }

    /// Moves the list if what was drawn is not where it was meant to be.
    fn correct_aim(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(aim) = self.aim.take() else {
            return;
        };
        let Some(bounds) = self.list.bounds_for_item(aim.row) else {
            return;
        };
        let top = bounds.top() - self.list.viewport_bounds().top();
        let too_low = top - self.goal_top(aim.row, bounds.size.height, aim.to);
        let too_low = match aim.to {
            Goal::InSight => too_low.min(px(0.)),
            Goal::FromTop(_) | Goal::Center => too_low,
        };
        if too_low.abs() < px(0.5) || aim.tries == 0 {
            return;
        }
        self.list.scroll_by(too_low);
        self.aim = Some(Aim {
            tries: aim.tries - 1,
            ..aim
        });
        let view = cx.entity().downgrade();
        window.defer(cx, move |_, cx| {
            let _ = view.update(cx, |_, cx| cx.notify());
        });
    }

    /// Moves the list, or chooses another achievement if one of them has the focus.
    pub fn scroll(&mut self, to: Move, window: &Window, cx: &mut Context<Self>) {
        let chosen = self
            .chosen_place()
            .filter(|_| self.has_focus(&Stop::Unlocked, window));
        let columns = view::columns(self.width);
        let last = self.unlocked() - usize::from(self.unlocked() > 0);
        match (chosen, to) {
            (Some(now), Move::Up) => self.choose_with_keyboard(now.checked_sub(columns), cx),
            (Some(now), Move::Down) => self.choose_with_keyboard(Some(now + columns), cx),
            (Some(_), Move::Start) => self.choose_with_keyboard(Some(0), cx),
            (Some(_), Move::End) => self.choose_with_keyboard(Some(last), cx),
            _ => {
                self.aim = None;
                rows::scroll(&self.list, to);
                cx.notify();
            }
        }
    }

    /// Chooses the achievement at one side, if one of them has the focus.
    pub fn choose_beside(&mut self, forward: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.has_focus(&Stop::Unlocked, window) {
            return;
        }
        let beside = self.chosen_place().and_then(|now| {
            if forward {
                now.checked_add(1)
            } else {
                now.checked_sub(1)
            }
        });
        self.choose_with_keyboard(beside, cx);
    }

    fn choose_with_keyboard(&mut self, place: Option<usize>, cx: &mut Context<Self>) {
        let Some(place) = place.filter(|place| *place < self.unlocked()) else {
            return;
        };
        self.choose(place);
        cx.notify();
        let has_it = |row: &Row| matches!(row, Row::Icons(icons) if icons.contains(&place));
        if let Some(row) = self.rows.iter().position(has_it) {
            self.show_row(row);
        }
    }

    /// Shows in full one of the achievements that the person has.
    fn choose(&mut self, place: usize) {
        let before = self.chosen_place();
        let unlocked = self.detail.iter().flat_map(|detail| &detail.unlocked);
        self.chosen = unlocked
            .into_iter()
            .nth(place)
            .map(|one| one.store_id.clone());
        let changed = [before, Some(place)];
        let is_changed = |row: &Row| {
            let Row::Icons(icons) = row else {
                return false;
            };
            changed.iter().flatten().any(|place| icons.contains(place))
        };
        // The focus is in another row now.
        self.estimate((0..self.rows.len()).filter(|row| is_changed(&self.rows[*row])));
    }

    fn unlocked(&self) -> usize {
        self.detail
            .as_ref()
            .map_or(0, |detail| detail.unlocked.len())
    }

    /// The place of the achievement that is seen in full.
    fn chosen_place(&self) -> Option<usize> {
        let unlocked = &self.detail.as_ref()?.unlocked;
        let is_chosen = |id: &String| unlocked.iter().position(|one| one.store_id == *id);
        let first = (!unlocked.is_empty()).then_some(0);
        self.chosen.as_ref().and_then(is_chosen).or(first)
    }

    fn is_revealed(&self, id: &str) -> bool {
        self.revealed.borrow().contains(&self.secret(id))
    }

    fn secret(&self, id: &str) -> (Store, String, String) {
        let game = &self.game;
        (game.store, game.store_id.clone(), id.to_owned())
    }

    /// Shows a secret. The focus stays in its achievement.
    fn reveal(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.revealed.borrow_mut().insert(self.secret(id));
        if let Some(handle) = self.handles.get(&Stop::Secret(id.to_owned())) {
            window.focus(handle, cx);
        }
        cx.notify();
    }

    /// Takes the person to one of the sections.
    fn jump(&mut self, to: &Row, cx: &mut Context<Self>) {
        // Its title goes just below the bar.
        const TITLE: Pixels = px(44.);
        if let Some(row) = self.place_of(to) {
            self.put_at(row, Goal::FromTop(TITLE - px(self.space_above(to))));
            cx.notify();
        }
    }

    /// What is in the store about the game, or what the shelf knew.
    fn cover(&self, kind: Kind) -> Option<Picture> {
        let path = match (&self.detail, kind) {
            (Some(detail), Kind::LargeCover) => detail.details.large_cover.clone(),
            (Some(detail), _) => detail.cover.clone(),
            (None, Kind::LargeCover) => None,
            (None, _) => self.game.cover.clone(),
        };
        self.picture(kind, path)
    }

    fn picture(&self, kind: Kind, path: Option<String>) -> Option<Picture> {
        Some(Picture {
            kind,
            store: self.game.store,
            store_id: self.game.store_id.clone(),
            path: path?,
        })
    }

    /// The cover that goes at the left. The small one is there while the large one arrives, if the
    /// shelf had it, and stays there if the large one does not.
    fn shown_cover(&self, cx: &Context<Self>) -> Shown {
        let images = self.images.read(cx);
        let of = |kind| self.cover(kind).map(|picture| images.get(&picture));
        let small = of(Kind::Cover).unwrap_or(Shown::Nothing);
        match (of(Kind::LargeCover), small) {
            (Some(Shown::Image(image)), _) | (_, Shown::Image(image)) => Shown::Image(image),
            (Some(Shown::NotYet), _) | (_, Shown::NotYet) => Shown::NotYet,
            // Nobody knows yet whether there is a large one.
            _ if self.detail.is_none() && !self.is_unreadable => Shown::NotYet,
            _ => Shown::Nothing,
        }
    }

    /// The images that are seen or are about to be, from the ones that matter the most.
    fn images_near(&self, window: &Window, cx: &Context<Self>) -> Vec<Wanted> {
        let scale = window.scale_factor();
        // It changes only from time to time while someone changes the size of the window.
        const STEP: f32 = 300.;
        let height = f32::from(window.viewport_size().height) * scale;
        let height = (height / STEP).ceil() * STEP;
        let cover = size(height / 1.5, height).map(|side| side.round() as u32);
        let large = self.cover(Kind::LargeCover);
        let has_large = (large.as_ref())
            .is_some_and(|large| !matches!(self.images.read(cx).get(large), Shown::Nothing));
        // The library says it in a moment, and the shelf keeps the one that it had.
        let is_reading = self.detail.is_none() && !self.is_unreadable;
        let small = self.cover(Kind::Cover);
        let small = small.filter(|_| !has_large && !is_reading);
        let covers = large.into_iter().chain(small);
        let covers = covers.map(|picture| Wanted {
            picture,
            size: cover,
        });

        let side = (view::ICON * scale).round() as u32;
        let icons = self.icons_near(window).into_iter().map(|path| Wanted {
            picture: path,
            size: size(side, side),
        });
        covers.chain(icons).collect()
    }

    fn icons_near(&self, window: &Window) -> Vec<Picture> {
        let Some(detail) = &self.detail else {
            return Vec::new();
        };
        let near = rows::near(&self.list, &self.rows, |row| self.height(row), window);
        let mut icons = Vec::new();
        for row in near {
            match row {
                Row::Missing(index) => icons.push(&detail.missing[*index].icon),
                Row::Icons(places) => {
                    icons.extend(detail.unlocked[places.clone()].iter().map(|one| &one.icon));
                    // It is above all of them.
                    let chosen = self
                        .chosen_place()
                        .map(|place| &detail.unlocked[place].icon);
                    icons.extend(chosen);
                }
                _ => {}
            }
        }
        let mut seen = HashSet::new();
        icons
            .into_iter()
            .filter_map(|path| self.picture(Kind::Icon, path.clone()))
            .filter(|picture| seen.insert(picture.path.clone()))
            .collect()
    }
}
