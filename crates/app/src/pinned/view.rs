//! How the pinned games are drawn.

use completoad_core::{
    covers::{Kind, Picture},
    detail::{Description, Missing},
    i18n::TextId,
    pinned::PinnedGame,
};
use gpui::{
    AnyElement, Context, Div, Font, FontWeight, Pixels, Role, SharedString, Stateful, TextRun,
    Window, canvas, div, font, list, prelude::*, px, relative, size,
};

use super::{Asked, GameId, PinnedView, Row, Stop, id_of, picture};
use crate::{
    brand,
    colors::Colors,
    covers::{Place, Shown, Wanted},
    detail::icon_of,
    home::{Style, accessible, button, menu_width, ring, section_title},
    rows,
    scrollbar::scrollbar,
    shelf::{BigCover, outline},
};

/// How tall the part of the window with the number is.
const HEADER: f32 = 206.;
/// The space at each side.
const SIDE: f32 = 36.;
/// The space between the number and what it counts.
const AFTER_NUMBER: f32 = 26.;
const TITLE: f32 = 28.;
/// The widest that the title can be, nine times its letters.
const WIDEST_TITLE: f32 = TITLE * 9.;
/// The space that the toad leaves to the title.
const BEFORE_TOAD: f32 = 16.;
/// With less than this, there is no toad.
const SMALLEST_TOAD: f32 = 90.;

const COVER: f32 = 84.;
const AFTER_COVER: f32 = 22.;
/// The space between a game and the line that goes after it.
const BETWEEN_GAMES: f32 = 24.;
const AFTER_ALL: f32 = 48.;
const BEFORE_ALL: f32 = 28.;

const SMALLEST_COLUMN: f32 = 200.;
const BETWEEN_COLUMNS: f32 = 14.;
const BETWEEN_ROWS: f32 = 2.;
/// The button that shows all the achievements, with the space before it.
const MORE: f32 = 36.;
const ICON: f32 = 44.;
/// The space around an achievement. The background that it has with the cursor goes up to there.
const AROUND: f32 = 7.;

/// How wide the achievements of a game can be.
fn beside_cover(width: f32) -> f32 {
    (width - COVER - AFTER_COVER).max(1.)
}

/// How many achievements fit in a row.
pub fn columns(width: f32) -> usize {
    let columns = (beside_cover(width) + BETWEEN_COLUMNS) / (SMALLEST_COLUMN + BETWEEN_COLUMNS);
    columns.floor().max(1.) as usize
}

fn column(width: f32) -> f32 {
    let columns = columns(width) as f32;
    (beside_cover(width) - BETWEEN_COLUMNS * (columns - 1.)) / columns
}

/// How large the letters of the number are, and how much they go to the left of their margin.
fn number_size(screen: f32) -> (f32, f32) {
    if screen <= 1_000. {
        (116., 4.)
    } else {
        (158., 6.)
    }
}

/// How wide the toad is, and how far it is from the right and from below. It gets smaller before it
/// touches the title, and it is not there if it would be too small.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toad {
    pub width: f32,
    pub right: f32,
    pub below: f32,
}

impl Toad {
    /// `screen` is the window without the menu, and `title_end` is where the title ends in it.
    pub fn new(window: f32, screen: f32, title_end: f32) -> Option<Self> {
        let (width, right, below) = if screen <= 1_000. {
            (150., 28., 18.)
        } else if window <= 1_180. {
            (180., 60., 26.)
        } else {
            (236., 120., 34.)
        };
        let width = f32::min(width, screen - right - title_end - BEFORE_TOAD);
        (width >= SMALLEST_TOAD).then_some(Self {
            width,
            right,
            below,
        })
    }
}

fn title_font(weight: FontWeight) -> Font {
    Font {
        weight,
        features: brand::even_digits(),
        ..font(brand::TITLE_FONT)
    }
}

fn run(text: &str, weight: FontWeight) -> TextRun {
    TextRun {
        len: text.len(),
        font: title_font(weight),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// How wide a number is, letter by letter, because there is less space than usual between them.
fn width_of_number(number: &str, letters: f32, window: &Window) -> f32 {
    let widths = number.chars().map(|one| {
        let one = one.to_string();
        let run = run(&one, FontWeight::BOLD);
        let line = window
            .text_system()
            .shape_line(one.into(), px(letters), &[run], None);
        f32::from(line.width()) - letters * 0.03
    });
    widths.sum()
}

/// The narrowest width with which a title takes the same lines as with the widest one, so that all
/// of its lines are about as long.
fn width_of_title(title: &str, widest: f32, window: &Window) -> f32 {
    let lines = |width: f32| {
        let run = run(title, FontWeight::SEMIBOLD);
        let text = SharedString::from(title.to_owned());
        let width = Some(px(width));
        let lines = window
            .text_system()
            .shape_text(text, px(TITLE), &[run], width, None);
        lines.map_or(1, |lines| {
            lines.iter().map(|line| line.wrap_boundaries().len()).sum()
        })
    };
    let needed: usize = lines(widest);
    let (mut too_narrow, mut enough) = (0., widest);
    while enough - too_narrow > 1. {
        let middle: f32 = (too_narrow + enough) / 2.;
        if lines(middle) > needed {
            too_narrow = middle;
        } else {
            enough = middle;
        }
    }
    enough.ceil()
}

/// About how many lines a text takes.
fn lines(text: &str, letters: f32, width: f32) -> f32 {
    let width = width.max(1.);
    (text.chars().count() as f32 * letters * 0.5 / width)
        .ceil()
        .max(1.)
}

impl PinnedView {
    /// About how tall a row is.
    pub(super) fn height(&self, index: usize) -> f32 {
        let row = &self.rows[index];
        let Some(game) = row.game().map(|game| &self.pinned.games[game]) else {
            return BEFORE_ALL + 180.;
        };
        let achievements = row.achievements();
        let columns = columns(self.width);
        let id = id_of(game);
        let rows = game.missing[achievements.clone()].chunks(columns);
        let rows = rows.map(|row| {
            let heights = row
                .iter()
                .map(|one| self.achievement_height(game, &id, one));
            heights.fold(0., f32::max) + BETWEEN_ROWS
        });
        let achievements: f32 = rows.sum();
        let height = match row {
            Row::Game { has_more, .. } => {
                let note = if game.has_left { 26. } else { 0. };
                let more = if *has_more { MORE } else { 0. };
                (35. + note + achievements + more).max(COVER * 1.5)
            }
            Row::More { .. } => MORE,
            _ => achievements,
        };
        height + if index == 0 { BEFORE_ALL } else { 0. } + self.space_after(index)
    }

    fn achievement_height(&self, game: &PinnedGame, id: &GameId, one: &Missing) -> f32 {
        let width = column(self.width);
        let name = lines(&one.name, 15., width - ICON - 26.) * 18.75;
        let rarity = if one.rarity.is_some() { 18.85 } else { 0. };
        let secret = if self.is_hidden(id, one) { 20.85 } else { 0. };
        let description = if self.is_open(id, one) {
            lines(&self.description(game, one), 14., width - 8.) * 20.3 + 6.
        } else {
            0.
        };
        (name + rarity + secret).max(ICON) + 2. * AROUND + description
    }

    fn is_last_of_game(&self, index: usize) -> bool {
        let game = |index: usize| self.rows.get(index).and_then(Row::game);
        game(index) != game(index + 1)
    }

    fn space_after(&self, index: usize) -> f32 {
        if index + 1 == self.rows.len() {
            AFTER_ALL
        } else if self.is_last_of_game(index) {
            2. * BETWEEN_GAMES + 1.
        } else {
            0.
        }
    }

    /// What the store says about an achievement, or why there is nothing.
    fn description(&self, game: &PinnedGame, one: &Missing) -> String {
        let text = match &one.description {
            Description::Visible(text) => Some(text.as_str()),
            Description::Secret(secret) => secret.reveal(),
            Description::Nothing => None,
            // A sync brings nothing about a game that is not in the store.
            Description::Unknown if game.has_left => None,
            Description::Unknown => return self.texts.get(TextId::DetailNeedsSync),
        };
        let text = text.map(str::to_owned);
        text.unwrap_or_else(|| self.texts.get(TextId::AchievementSecretEmpty))
    }

    /// The images that are seen or are about to be, from the ones that matter the most.
    fn images_near(&self, window: &Window) -> Vec<Wanted> {
        let rows: Vec<usize> = (0..self.rows.len()).collect();
        let near = rows::near(&self.list, &rows, |row| self.height(*row), window);
        let scale = window.scale_factor();
        let wanted = |picture: Option<Picture>, width: f32, height: f32| {
            let size = size(width, height).map(|side| (side * scale).round() as u32);
            picture.map(|picture| Wanted { picture, size })
        };
        let images = near.into_iter().flat_map(|row| {
            let row = &self.rows[*row];
            let game = row.game().map(|game| &self.pinned.games[game]);
            let images = game.into_iter().flat_map(|game| {
                let is_first = matches!(row, Row::Game { .. });
                let cover = is_first.then(|| {
                    let cover = picture(game, Kind::Cover, &game.cover);
                    wanted(cover, COVER, COVER * 1.5)
                });
                let icons = game.missing[row.achievements()].iter();
                let icons =
                    icons.map(|one| wanted(picture(game, Kind::Icon, &one.icon), ICON, ICON));
                cover.into_iter().chain(icons).flatten()
            });
            images.collect::<Vec<_>>()
        });
        images.collect()
    }

    fn header(&self, window: &Window, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let (games, missing) = (self.pinned.games.len() as u32, self.pinned.missing());
        let title = self.texts.get(if games == 0 {
            TextId::PinnedTitleEmpty
        } else {
            TextId::PinnedTitle { missing, games }
        });
        let number = self.texts.number(missing);
        let said = format!("{number} {title}");

        let whole = f32::from(window.viewport_size().width);
        let screen = whole - f32::from(menu_width(cx));
        let (letters, outside) = number_size(screen);
        let number_end = SIDE - outside + width_of_number(&number, letters, window);
        let title_start = number_end + AFTER_NUMBER;
        let widest = (screen - SIDE - title_start).clamp(1., WIDEST_TITLE);
        let title_width = width_of_title(&title, widest, window);
        let toad = Toad::new(whole, screen, title_start + title_width).map(|toad| {
            brand::toad(brand::Toad::Brand, toad.width)
                .debug_selector(|| "pinned-toad".to_owned())
                .absolute()
                .right(px(toad.right))
                .bottom(px(-toad.below))
        });
        let number = number.chars().map(|one| {
            div()
                .mr(px(-letters * 0.03))
                .child(SharedString::from(one.to_string()))
        });
        div()
            .flex_none()
            .h(px(HEADER))
            .relative()
            .overflow_hidden()
            .bg(colors.brand)
            .text_color(colors.on_brand)
            .children(toad)
            .child(
                div()
                    .id("pinned-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(said)
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(AFTER_NUMBER))
                    .px(px(SIDE))
                    .font_family(brand::TITLE_FONT)
                    .child(
                        div()
                            .debug_selector(|| "pinned-number".to_owned())
                            .flex_none()
                            .ml(px(-outside))
                            .flex()
                            .text_size(px(letters))
                            .line_height(relative(0.8))
                            .font_weight(FontWeight::BOLD)
                            .children(number),
                    )
                    .child(
                        div()
                            .debug_selector(|| "pinned-title".to_owned())
                            .flex_none()
                            .w(px(title_width))
                            .text_size(px(TITLE))
                            .line_height(relative(1.15))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    ),
            )
    }

    fn row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(index).cloned() else {
            return div().into_any_element();
        };
        let game = row.game().and_then(|game| self.pinned.games.get(game));
        let content = match (&row, game) {
            (Row::Game { has_more, .. }, Some(game)) => {
                let more = has_more.then(|| self.more(game, cx));
                self.game(game, &row, more, cx)
            }
            (Row::More { .. }, Some(game)) => self.more(game, cx).ml(px(COVER + AFTER_COVER)),
            (_, Some(game)) => self
                .achievements(game, &row, cx)
                .ml(px(COVER + AFTER_COVER)),
            (_, None) => self.nothing(cx),
        };
        let is_last = index + 1 == self.rows.len();
        let ends = !is_last && self.is_last_of_game(index);
        let content = div()
            .when(ends, |row| {
                let line = Colors::of(cx).line;
                row.pb(px(BETWEEN_GAMES)).border_b_1().border_color(line)
            })
            .child(content);
        div()
            .id(("row", index))
            .px(px(SIDE))
            .when(index == 0, |row| row.pt(px(BEFORE_ALL)))
            .when(ends, |row| row.pb(px(BETWEEN_GAMES)))
            .when(is_last, |row| row.pb(px(AFTER_ALL)))
            .child(content)
            .into_any_element()
    }

    /// What is seen while there is no pinned game.
    fn nothing(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let title = self.texts.get(TextId::PinnedEmptyTitle);
        let go = self.texts.get(TextId::PinnedEmptyButton);
        let go = button("pinned-empty-button", go, Style::Main, true, &colors)
            .when_some(self.handles.get(&Stop::Shelf), |button, handle| {
                button.track_focus(handle)
            })
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Asked::ShowShelf)));
        div()
            .py(px(24.))
            .max_w(px(440.))
            .child(
                section_title(title.clone())
                    .id("pinned-empty")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(title),
            )
            .child(
                div()
                    .mt(px(8.))
                    .mb(px(18.))
                    .text_color(colors.muted)
                    .child(accessible(self.texts.get(TextId::PinnedEmpty))),
            )
            .child(div().flex().child(go))
    }

    /// The cover and the name of a game, with its first achievements.
    fn game(&self, game: &PinnedGame, row: &Row, more: Option<Div>, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let count = game.count();
        let missing = self.texts.get(if game.is_new {
            TextId::PinnedMissingNew { count }
        } else {
            TextId::PinnedMissing { count }
        });
        let title = div()
            .id(SharedString::from(format!("pinned-name-{}", game.store_id)))
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(format!("{} {missing}", game.name))
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap_x(px(10.))
            .child(section_title(game.name.clone()).min_w_0())
            .child(div().text_color(colors.muted).child(missing));
        let left = game.has_left.then(|| {
            div()
                .mt(px(-2.))
                .mb(px(6.))
                .text_size(px(14.))
                .text_color(colors.muted)
                .child(accessible(self.texts.get(TextId::GameLeftLibrary)))
        });
        div()
            .flex()
            .items_start()
            .gap(px(AFTER_COVER))
            .child(self.cover(game, &colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(title.mb(px(6.)))
                    .children(left)
                    .child(self.achievements(game, row, cx).mt(px(4.)))
                    .children(more),
            )
    }

    fn cover(&self, game: &PinnedGame, colors: &Colors, cx: &Context<Self>) -> Stateful<Div> {
        let id = SharedString::from(format!("pinned-{}", game.store_id));
        let cover = picture(game, Kind::Cover, &game.cover);
        let shown = cover.map(|cover| self.images.read(cx).get(&cover));
        let cover = BigCover {
            shown: shown.unwrap_or(Shown::Nothing),
            name: &game.name,
            store_id: &game.store_id,
            has_left: game.has_left,
            width: COVER,
        };
        let name = game.name.clone();
        let opened = game.in_shelf();
        div()
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .group(id.clone())
            .role(Role::Button)
            .aria_label(self.texts.get(TextId::PinnedOpen { name }))
            .when_some(
                self.handles.get(&Stop::Game(id_of(game))),
                |cover, handle| cover.track_focus(handle),
            )
            .flex_none()
            .rounded(px(6.))
            .cursor_pointer()
            .focus_visible(|cover| cover.shadow(ring(colors.background, colors.text)))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Asked::Open(opened.clone()))))
            .child(
                cover
                    .draw(id.clone(), colors)
                    .child(outline(2., id, gpui::rgba(0), colors)),
            )
    }

    /// Some achievements of a game, in columns.
    fn achievements(&self, game: &PinnedGame, row: &Row, cx: &Context<Self>) -> Div {
        let width = column(self.width);
        let rows = game.missing[row.achievements()].chunks(columns(self.width));
        let rows = rows.map(|row| {
            let achievements = row.iter().map(|one| {
                div()
                    .flex_none()
                    .w(px(width))
                    .child(self.achievement(game, one, cx))
            });
            div()
                .flex()
                .items_start()
                .gap(px(BETWEEN_COLUMNS))
                .pb(px(BETWEEN_ROWS))
                .children(achievements)
        });
        div().children(rows)
    }

    fn achievement(&self, game: &PinnedGame, one: &Missing, cx: &Context<Self>) -> Div {
        let colors = Colors::of(cx);
        let id = id_of(game);
        let stop = Stop::Achievement(id.clone(), one.store_id.clone());
        let handle = self.handles.get(&stop).cloned();
        let (is_open, is_hidden) = (self.is_open(&id, one), self.is_hidden(&id, one));
        let rarity = one.rarity_text().map(|rarity| self.texts.get(rarity));
        let said = [Some(&one.name), rarity.as_ref()];
        let said: Vec<&str> = said.into_iter().flatten().map(String::as_str).collect();
        let said = said.join(", ");

        let icon = picture(game, Kind::Icon, &one.icon);
        let icon = icon.map(|icon| self.images.read(cx).get(&icon));
        let icon = icon_of(icon.unwrap_or(Shown::Nothing), ICON, false, &colors);
        let (game_id, one_id) = (id.clone(), one.store_id.clone());
        let secret = is_hidden.then(|| {
            let name = one.name.clone();
            let label = self.texts.get(TextId::AchievementSecretLabel { name });
            let selector = format!("pinned-secret-{}", one.store_id);
            let button = link("secret", &colors)
                .debug_selector(|| selector)
                .aria_label(label)
                .when_some(handle.clone(), |button, handle| button.track_focus(&handle))
                .pt(px(2.))
                .text_size(px(13.))
                .on_click(cx.listener({
                    let (game, one) = (id.clone(), one.store_id.clone());
                    move |view, _, window, cx| {
                        view.reveal(game.clone(), one.clone(), window, cx);
                    }
                }))
                .child(self.texts.get(TextId::AchievementSecret));
            div().flex().child(button)
        });
        let rarity = rarity.map(|rarity| {
            div()
                .text_size(px(13.))
                .text_color(colors.muted)
                .child(rarity)
        });
        let text = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.25))
                    .child(one.name.clone()),
            )
            .children(rarity)
            .children(secret);
        let tile = div()
            .id(SharedString::from(format!(
                "pinned-{}-{}",
                game.store_id, one.store_id
            )))
            .ml(px(-AROUND))
            .p(px(AROUND))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(8.))
            .child(icon)
            .child(text)
            .aria_label(said);
        let selector = format!("pinned-{}-{}", game.store_id, one.store_id);
        let tile = if is_hidden {
            tile.role(Role::ListItem)
        } else {
            tile.role(Role::Button)
                .debug_selector(|| selector)
                .aria_expanded(is_open)
                .when_some(handle, |tile, handle| tile.track_focus(&handle))
                .cursor_pointer()
                .when(is_open, |tile| tile.bg(colors.panel))
                .hover(|tile| tile.bg(colors.panel))
                .focus_visible(|tile| tile.shadow(ring(colors.background, colors.text)))
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.open_or_close(game_id.clone(), one_id.clone(), cx);
                }))
        };
        let description = is_open.then(|| {
            let text = self.description(game, one);
            div()
                .id("description")
                .debug_selector(|| "pinned-description".to_owned())
                .role(Role::Label)
                .aria_label(text.clone())
                .when_some(self.handles.get(&Stop::Description), |text, handle| {
                    text.track_focus(handle)
                })
                .mb(px(6.))
                .pr(px(8.))
                .text_size(px(14.))
                .child(text)
        });
        div().child(tile).children(description)
    }

    /// The button that shows all the achievements of a game, or only a few.
    fn more(&self, game: &PinnedGame, cx: &Context<Self>) -> Div {
        let id = id_of(game);
        let label = self.texts.get(if self.in_full.contains(&id) {
            TextId::PinnedShowLess
        } else {
            TextId::PinnedShowAll {
                count: game.count(),
            }
        });
        let selector = format!("pinned-more-{}", game.store_id);
        let button = link("more", &Colors::of(cx))
            .debug_selector(|| selector)
            .aria_label(label.clone())
            .when_some(
                self.handles.get(&Stop::More(id.clone())),
                |button, handle| button.track_focus(handle),
            )
            .py(px(4.))
            .on_click(cx.listener(move |view, _, _, cx| view.show_all(id.clone(), cx)))
            .child(label);
        div().pt(px(6.)).flex().child(button)
    }
}

/// A button that looks like a text.
fn link(id: &'static str, colors: &Colors) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .rounded(px(3.))
        .text_color(colors.progress)
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|button| button.underline())
        .focus_visible(|button| button.shadow(ring(colors.background, colors.text)))
}

impl Render for PinnedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen: Pixels = window.viewport_size().width - menu_width(cx);
        self.fit((f32::from(screen) - 2. * SIDE).max(1.), cx);
        self.keep_focused(window);
        let near = self.images_near(window);
        self.images.update(cx, |images, cx| {
            images.show(Place::Pinned, near, window, cx)
        });
        let list = list(
            self.list.clone(),
            cx.processor(|view, index, _, cx| view.row(index, cx)),
        );
        // After the list and before the bar.
        let was_drawn = cx.processor(|view, _, window, cx| view.was_drawn(window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(div().track_focus(&self.edges.before))
                    .child(list.size_full())
                    .child(div().track_focus(&self.edges.after))
                    .child(canvas(was_drawn, |_, _, _, _| {}).absolute())
                    .child(scrollbar(&self.list, &self.grab, Colors::of(cx).line)),
            )
    }
}
