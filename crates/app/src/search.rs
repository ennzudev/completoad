//! The search, which goes on top of the screen that is open. It reads the library each time that it
//! opens, and what arrives meanwhile does not change what it finds.

use std::{path::PathBuf, rc::Rc, sync::Arc};

use completoad_core::{
    covers::{Kind, Picture},
    i18n::{TextId, Texts},
    search::{Found, FoundAchievement, Group, Search, Text},
    shelf::{Note, ShelfGame},
};
use gpui::{
    AnyElement, App, BoxShadow, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyBinding, ListAlignment, ListState, MouseMoveEvent, ObjectFit, Pixels, Point,
    Role, SharedString, Stateful, Task, Window, actions, div, img, list, prelude::*, px, relative,
    rgba, size,
};

use crate::{
    colors::Colors,
    covers::{CoverImages, Place, Shown, Wanted},
    data::{self, Unreadable},
    detail::icon_of,
    home::{Style, button},
    scrollbar::{Grab, scrollbar},
    shelf::{cover_of, plain_cover},
    text_field::{Edited, Submit, TextField},
    title_bar,
};

const WIDTH: f32 = 580.;
/// Where it starts, from the top of the window.
const TOP: f32 = 90.;
/// The space around the results.
const AROUND: f32 = 8.;
/// The most that the results take. The rest of them are below.
const TALLEST: f32 = 390.;
/// How large the image of a game is.
const COVER: (f32, f32) = (28., 42.);
/// The same, for an achievement.
const ICON: f32 = 32.;

actions!(search, [Close]);

/// Chooses the next result, or the one before.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = search, no_json)]
pub struct ChooseNext(pub bool);

pub fn key_bindings() -> impl IntoIterator<Item = KeyBinding> {
    let context = Some("Search");
    [
        KeyBinding::new("up", ChooseNext(false), context),
        KeyBinding::new("down", ChooseNext(true), context),
        KeyBinding::new("escape", Close, context),
    ]
}

/// What the person wants.
pub enum Asked {
    Close,
    /// To see a game, or one of its achievements.
    Open {
        game: Arc<ShelfGame>,
        achievement: Option<String>,
    },
}

pub struct SearchBox {
    texts: Rc<Texts>,
    images: Entity<CoverImages>,
    folder: Option<PathBuf>,
    field: Entity<TextField>,
    library: Library,
    reading: Task<()>,
    rows: Vec<Row>,
    /// The row that Enter opens.
    chosen: usize,
    list: ListState,
    grab: Grab,
    /// Where the cursor was the last time that it moved, or that the results did.
    mouse: Point<Pixels>,
}

enum Library {
    Reading,
    Ready(Search),
    Unreadable,
}

/// Something that the list draws as a whole.
enum Row {
    Title { text: String, count: String },
    Game(Arc<ShelfGame>),
    Achievement(FoundAchievement),
}

impl Row {
    /// The space above it, inside of it.
    fn above(&self, index: usize) -> f32 {
        match self {
            Self::Title { .. } if index > 0 => 8.,
            _ => 0.,
        }
    }

    fn height(&self, index: usize) -> f32 {
        self.above(index)
            + match self {
                Self::Title { .. } => 31.,
                Self::Game(_) => 54.,
                Self::Achievement(one) if one.text == Text::Nothing => 46.,
                Self::Achievement(_) => 51.,
            }
    }
}

impl EventEmitter<Asked> for SearchBox {}

impl Focusable for SearchBox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl SearchBox {
    pub fn new(
        texts: Rc<Texts>,
        images: Entity<CoverImages>,
        folder: Option<PathBuf>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| TextField::in_search(texts.get(TextId::SearchPlaceholder), cx));
        // It is drawn here, so what changes in it changes this.
        cx.observe(&field, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&field, window, |search, _, _: &Edited, window, cx| {
            search.find(window, cx);
        })
        .detach();
        let mut search = Self {
            texts,
            images,
            folder,
            field,
            library: Library::Reading,
            reading: Task::ready(()),
            rows: Vec::new(),
            chosen: 0,
            list: ListState::new(0, ListAlignment::Top, px(0.)).measure_all(),
            grab: Grab::default(),
            mouse: window.mouse_position(),
        };
        search.read(window, cx);
        search
    }

    fn read(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.library = Library::Reading;
        let folder = self.folder.clone();
        let reading = cx.background_spawn(async move { data::read_search(folder.as_deref()) });
        self.reading = cx.spawn_in(window, async move |search, cx| {
            let read = reading.await;
            let _ = search.update_in(cx, |search, window, cx| {
                search.library = match read {
                    Ok(library) => Library::Ready(library),
                    Err(Unreadable) => Library::Unreadable,
                };
                search.find(window, cx);
            });
        });
        cx.notify();
    }

    /// Looks for what is written, and chooses the first one.
    fn find(&mut self, window: &Window, cx: &mut Context<Self>) {
        let found = match &self.library {
            Library::Ready(library) => library.find(self.field.read(cx).text()),
            Library::Reading | Library::Unreadable => Found::default(),
        };
        let (games, achievements) = (found.games, found.achievements);
        self.rows = self
            .title(TextId::SearchGames, &games)
            .into_iter()
            .collect();
        self.rows.extend(games.shown.into_iter().map(Row::Game));
        let title = self.title(TextId::SearchAchievements, &achievements);
        self.rows.extend(title);
        self.rows
            .extend(achievements.shown.into_iter().map(Row::Achievement));

        self.list.reset(self.rows.len());
        // After the title.
        self.chosen = 1;
        self.mouse = window.mouse_position();
        cx.notify();
    }

    fn title<T>(&self, text: TextId, group: &Group<T>) -> Option<Row> {
        let (shown, total) = (group.shown.len() as u32, group.total);
        let count = if total > shown {
            self.texts.get(TextId::SearchCount { shown, total })
        } else {
            self.texts.number(shown)
        };
        let text = self.texts.get(text);
        (shown > 0).then_some(Row::Title { text, count })
    }

    /// After the last one comes the first one.
    fn choose_next(&mut self, forward: bool, window: &Window, cx: &mut Context<Self>) {
        let rows = self.rows.iter().enumerate();
        let results = rows.filter(|(_, row)| !matches!(row, Row::Title { .. }));
        let results: Vec<_> = results.map(|(index, _)| index).collect();
        let Some(now) = results.iter().position(|index| *index == self.chosen) else {
            return;
        };
        let step = if forward { 1 } else { results.len() - 1 };
        self.chosen = results[(now + step) % results.len()];
        // The first one of each title is seen with it.
        let above = self.chosen - 1;
        if matches!(self.rows[above], Row::Title { .. }) {
            self.list.scroll_to_reveal_item(above);
        }
        self.list.scroll_to_reveal_item(self.chosen);
        self.mouse = window.mouse_position();
        cx.notify();
    }

    /// The person pressed Enter.
    fn submit(&mut self, window: &Window, cx: &mut Context<Self>) {
        match self.library {
            Library::Unreadable => self.read(window, cx),
            _ => self.open(self.chosen, cx),
        }
    }

    fn open(&self, index: usize, cx: &mut Context<Self>) {
        let (game, achievement) = match self.rows.get(index) {
            Some(Row::Game(game)) => (game.clone(), None),
            Some(Row::Achievement(one)) => (one.game.clone(), Some(one.store_id.clone())),
            Some(Row::Title { .. }) | None => return,
        };
        cx.emit(Asked::Open { game, achievement });
    }

    fn images(&self, window: &Window) -> Vec<Wanted> {
        let scale = window.scale_factor();
        let size =
            |width: f32, height| size(width, height).map(|side| (side * scale).round() as u32);
        let wanted = self.rows.iter().filter_map(|row| match row {
            Row::Title { .. } => None,
            Row::Game(game) => Some(Wanted {
                picture: cover_of(game)?,
                size: size(COVER.0, COVER.1),
            }),
            Row::Achievement(one) => Some(Wanted {
                picture: picture_of(one)?,
                size: size(ICON, ICON),
            }),
        });
        wanted.collect()
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(index) else {
            return div().into_any_element();
        };
        let element = match row {
            Row::Title { text, count } => title_row(text, count, cx).into_any_element(),
            Row::Game(game) => self.game(index, game, cx).into_any_element(),
            Row::Achievement(one) => self.achievement(index, one, cx).into_any_element(),
        };
        div()
            .px(px(AROUND))
            .pt(px(row.above(index)))
            .when(index == 0, |row| row.pt(px(AROUND)))
            .when(index + 1 == self.rows.len(), |row| row.pb(px(AROUND)))
            .child(element)
            .into_any_element()
    }

    fn game(&self, index: usize, game: &ShelfGame, cx: &mut Context<Self>) -> Stateful<Div> {
        let has_left = game.note == Some(Note::LeftLibrary);
        let shown = cover_of(game).map(|cover| self.images.read(cx).get(&cover));
        let cover = div().w(px(COVER.0)).h(px(COVER.1)).rounded(px(3.));
        let cover = match shown.unwrap_or(Shown::Nothing) {
            Shown::Image(image) => cover.child(
                img(image)
                    .size_full()
                    .rounded(px(3.))
                    .object_fit(ObjectFit::Cover)
                    .grayscale(has_left),
            ),
            Shown::NotYet => cover.bg(Colors::of(cx).panel),
            Shown::Nothing => cover.child(plain_cover(&game.store_id, has_left).rounded(px(3.))),
        };
        let progress = match (game.progress, game.note) {
            (Some((unlocked, total)), _) => TextId::GameProgress { unlocked, total },
            (None, Some(Note::NotBroughtIn)) => TextId::GameNoAchievementsYet,
            (None, _) => TextId::SearchNoAchievements,
        };
        self.result(
            index,
            format!("found-{}", game.store_id),
            cover.when(has_left, |cover| cover.opacity(0.42)),
            &game.name,
            has_left.then(|| self.texts.get(TextId::GameLeftLibrary)),
            &self.texts.get(progress),
            cx,
        )
    }

    fn achievement(
        &self,
        index: usize,
        one: &FoundAchievement,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let shown = picture_of(one).map(|icon| self.images.read(cx).get(&icon));
        let shown = shown.unwrap_or(Shown::Nothing);
        let icon = icon_of(shown, ICON, !one.unlocked, &Colors::of(cx));
        let text = match &one.text {
            Text::Nothing => None,
            Text::Visible(text) => Some(text.clone()),
            Text::Secret => Some(self.texts.get(TextId::SearchSecret)),
        };
        self.result(
            index,
            format!("found-{}-{}", one.game.store_id, one.store_id),
            icon.when(!one.unlocked, |icon| icon.opacity(0.5)),
            &one.name,
            text,
            &one.game.name,
            cx,
        )
    }

    /// Something that the person can open, which is a single thing for a screen reader.
    #[expect(clippy::too_many_arguments)]
    fn result(
        &self,
        index: usize,
        id: String,
        image: Div,
        name: &str,
        text: Option<String>,
        beside: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let is_chosen = index == self.chosen;
        let said = [Some(name), text.as_deref(), Some(beside)];
        let said: Vec<_> = said.into_iter().flatten().collect();
        let line = |text: &str| {
            div()
                .truncate()
                .line_height(relative(1.35))
                .child(one_line(text))
        };
        let small = |text: &str| line(text).text_size(px(14.)).text_color(colors.muted);
        let row = &self.rows[index];
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(|| id)
            .role(Role::ListBoxOption)
            .aria_label(said.join(", "))
            .aria_selected(is_chosen)
            .when(is_chosen, |result| {
                result.aria_active_descendant().bg(colors.panel)
            })
            .flex()
            .items_center()
            .gap(px(13.))
            .h(px(row.height(index)))
            .px(px(12.))
            .rounded(px(7.))
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |search, event: &MouseMoveEvent, _, cx| {
                // The results can move under a cursor that is still.
                let moved = event.position != search.mouse && event.pressed_button.is_none();
                if moved && search.chosen != index {
                    search.chosen = index;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |search, _, _, cx| search.open(index, cx)))
            .child(div().flex_none().w(px(ICON)).child(image))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line(name).font_weight(FontWeight::SEMIBOLD))
                    .children(text.as_deref().map(small)),
            )
            .child(small(beside).flex_none().max_w(px(170.)))
    }

    /// What goes below the field, if there is something to say.
    fn below(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let colors = Colors::of(cx);
        let message = |id: &'static str, role: Role, text: TextId| {
            let text = self.texts.get(text);
            div()
                .id(id)
                .role(role)
                .aria_label(text.clone())
                .p(px(AROUND + 12.))
                .child(text)
        };
        match &self.library {
            Library::Unreadable => {
                let label = self.texts.get(TextId::ButtonRetry);
                let retry = button("search-retry", label, Style::Quiet, true, &colors)
                    // The field keeps the focus.
                    .capture_any_mouse_down(|_, window, _| window.prevent_default())
                    .on_click(cx.listener(|search, _, window, cx| search.read(window, cx)));
                let problem = message("search-error", Role::Alert, TextId::SearchError)
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.35))
                    .child(div().flex().mt(px(12.)).child(retry));
                Some(problem)
            }
            _ if !self.rows.is_empty() => {
                let rows = self.rows.iter().enumerate();
                let heights = rows.map(|(index, row)| row.height(index));
                let height = heights.sum::<f32>() + 2. * AROUND;
                let rows = list(
                    self.list.clone(),
                    cx.processor(|search, index, _, cx| search.row(index, cx)),
                );
                let results = div()
                    .id("search-results")
                    .role(Role::ListBox)
                    .aria_label(self.texts.get(TextId::SearchField))
                    .relative()
                    .h(px(height.min(TALLEST)))
                    .child(rows.size_full())
                    // The screen rounds the heights, so what fits can be a bit taller.
                    .when(height > TALLEST, |results| {
                        results.child(scrollbar(&self.list, &self.grab, colors.line))
                    });
                Some(results)
            }
            Library::Ready(_) if !self.field.read(cx).text().trim().is_empty() => {
                let nothing = message("search-empty", Role::Status, TextId::SearchEmpty);
                Some(nothing.text_color(colors.muted))
            }
            Library::Reading | Library::Ready(_) => None,
        }
    }
}

fn title_row(text: &str, count: &str, cx: &App) -> Stateful<Div> {
    div()
        .id(SharedString::from(text.to_owned()))
        .role(Role::Label)
        .aria_label(format!("{text} {count}"))
        .flex()
        .gap(px(6.))
        .h(px(31.))
        .pt(px(8.))
        .px(px(12.))
        .text_size(px(13.))
        .text_color(Colors::of(cx).muted)
        .child(text.to_owned())
        .child(count.to_owned())
}

fn picture_of(one: &FoundAchievement) -> Option<Picture> {
    Some(Picture {
        kind: Kind::Icon,
        store: one.game.store,
        store_id: one.game.store_id.clone(),
        path: one.icon.clone()?,
    })
}

/// What a store writes can have several lines.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Render for SearchBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wanted = self.images(window);
        self.images.update(cx, |images, cx| {
            images.show(Place::Search, wanted, window, cx);
        });
        let colors = Colors::of(cx);
        let below = self.below(cx);
        let field = self
            .field
            .update(cx, |field, cx| field.with_results(below, cx));
        let shadow = BoxShadow::new(px(0.), px(16.), rgba(0x00000066).into()).blur_radius(px(48.));
        let panel = div()
            .id("search")
            .debug_selector(|| "search".to_owned())
            .role(Role::Dialog)
            .aria_label(self.texts.get(TextId::SearchField))
            .occlude()
            .w(px(WIDTH))
            .rounded(px(12.))
            .border_1()
            .border_color(colors.line)
            .bg(colors.background)
            .shadow(vec![shadow])
            .on_mouse_move(cx.listener(|search, event: &MouseMoveEvent, _, _| {
                search.mouse = event.position;
            }))
            .child(field);
        // The top of the window still moves it.
        let outside = div()
            .id("outside")
            .absolute()
            .top(title_bar::HEIGHT)
            .bottom_0()
            .left_0()
            .right_0()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Asked::Close)));
        div()
            .key_context("Search")
            .on_action(
                cx.listener(|search, ChooseNext(forward): &ChooseNext, window, cx| {
                    search.choose_next(*forward, window, cx);
                }),
            )
            .on_action(cx.listener(|search, _: &Submit, window, cx| search.submit(window, cx)))
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(Asked::Close)))
            .absolute()
            .inset_0()
            // Nothing behind it knows about the cursor.
            .occlude()
            .bg(rgba(0x0c211599))
            .child(outside)
            .child(
                div()
                    .absolute()
                    .top(px(TOP))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(panel),
            )
    }
}
