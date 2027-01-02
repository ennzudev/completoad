//! The games that the person pinned: how they change, and their list in the menu.

use std::{collections::HashMap, mem, rc::Rc};

use completoad_core::{
    covers::{Kind, Picture},
    i18n::TextId,
    library::Store,
    pinned::{Pinned, PinnedGame},
    shelf::ShelfGame,
    steam::Finished,
};
use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight, ListAlignment, ListOffset,
    ListState, Role, SharedString, Stateful, Window, div, list, prelude::*, px, size,
};

use super::{
    Home, Screen,
    menu::{self, dark, menu_background},
    view::ring,
};
use crate::{
    colors::Colors,
    covers::{Place, Shown, Wanted},
    data,
    detail::DetailView,
    rows::{self, Edges},
    scrollbar::{Grab, scrollbar},
    shelf::small_cover,
};

/// How tall each game of the menu is, and the space after the last one.
const ROW: f32 = 44.;
const AFTER_LAST: f32 = 8.;
/// How large its cover is.
const COVER: (f32, f32) = (24., 36.);
/// What the list takes of the space at each side of the menu, for the outline of the keyboard.
const AROUND: f32 = 4.;

/// The list of the menu.
pub struct MenuList {
    list: ListState,
    /// What gives the focus to each game, in the same order.
    handles: Vec<FocusHandle>,
    edges: Edges,
    grab: Grab,
}

impl MenuList {
    pub fn new(cx: &App) -> Self {
        Self {
            list: ListState::new(0, ListAlignment::Top, px(0.)),
            handles: Vec::new(),
            edges: Edges::new(cx),
            grab: Grab::default(),
        }
    }

    pub fn scroll_to_end(&self) {
        self.list.scroll_to_end();
    }
}

type GameId = (Store, String);

fn id_of(game: &PinnedGame) -> GameId {
    (game.store, game.store_id.clone())
}

impl Home {
    pub(super) fn is_pinned(&self, (store, store_id): &GameId) -> bool {
        let mut games = self.pinned.games.iter();
        games.any(|game| game.store == *store && game.store_id == *store_id)
    }

    /// Reads the pinned games again, with everything that is on its way to the library.
    pub(super) fn read_pinned(&mut self, cx: &mut Context<Self>) {
        self.in_library(
            data::read_pinned,
            |home, pinned, cx| {
                if let Ok(pinned) = pinned {
                    home.set_pinned(pinned, cx);
                }
            },
            cx,
        );
    }

    /// The same, if a sync ended with one of them.
    pub(super) fn pinned_finished(&mut self, finished: &Finished, cx: &mut Context<Self>) {
        let id = match finished {
            Finished::Saved(game) => (game.store, game.store_id.clone()),
            // They stay as they were.
            Finished::Incomplete(_) | Finished::LeftOut => return,
        };
        if self.is_pinned(&id) {
            self.read_pinned(cx);
        }
    }

    /// Pins the game that is open, which goes after the others.
    pub(super) fn pin(&mut self, detail: &Entity<DetailView>, cx: &mut Context<Self>) {
        self.change_pinned(detail, true, cx);
    }

    /// Takes out the game that is open.
    pub(super) fn unpin(&mut self, detail: &Entity<DetailView>, cx: &mut Context<Self>) {
        self.change_pinned(detail, false, cx);
    }

    fn change_pinned(&mut self, detail: &Entity<DetailView>, pins: bool, cx: &mut Context<Self>) {
        let (store, store_id) = detail.read(cx).id();
        let detail = detail.downgrade();
        self.in_library(
            move |folder| {
                let saved = data::save(folder, |library| {
                    if pins {
                        library.pin(store, &store_id)
                    } else {
                        library.unpin(store, &store_id)
                    }
                });
                (saved, data::read_pinned(folder))
            },
            move |home, (saved, pinned), cx| {
                if let Err(error) = &saved {
                    eprintln!("Could not save a pinned game: {error}");
                }
                if let Ok(pinned) = pinned {
                    home.set_pinned(pinned, cx);
                }
                if pins && saved.is_ok() {
                    home.menu_list.scroll_to_end();
                }
                // The person may have closed it.
                let _ = detail.update(cx, |detail, cx| detail.pin_ended(saved.is_err(), cx));
            },
            cx,
        );
    }

    /// Shows other games. The ones that were already there keep the focus, and the list stays where
    /// it was.
    pub(super) fn set_pinned(&mut self, pinned: Pinned, cx: &mut Context<Self>) {
        let before = mem::replace(&mut self.pinned, Rc::new(pinned));
        let now = self.pinned.clone();
        self.pinned_screen
            .update(cx, |screen, cx| screen.set(now, cx));
        let games = &self.pinned.games;
        cx.notify();
        if before.games.iter().map(id_of).eq(games.iter().map(id_of)) {
            return;
        }

        let MenuList { list, handles, .. } = &mut self.menu_list;
        let top = list.logical_scroll_top();
        let places: HashMap<GameId, usize> = games.iter().map(id_of).zip(0..).collect();
        let mut after = before.games.iter().skip(top.item_ix);
        let held = after.find_map(|game| places.get(&id_of(game)));

        let old = before.games.iter().map(id_of).zip(mem::take(handles));
        let mut old: HashMap<GameId, FocusHandle> = old.collect();
        *handles = games
            .iter()
            .map(|game| old.remove(&id_of(game)))
            .map(|handle| handle.unwrap_or_else(|| cx.focus_handle().tab_stop(true)))
            .collect();
        list.splice(0..before.games.len(), games.len());
        let rows = handles.iter().enumerate().map(|(index, handle)| {
            let is_last = index + 1 == handles.len();
            let after = if is_last { AFTER_LAST } else { 0. };
            (index, ROW + after, Some(handle.clone()))
        });
        rows::estimate(list, rows);
        list.scroll_to(ListOffset {
            item_ix: held.copied().unwrap_or(top.item_ix),
            ..top
        });
    }

    fn open_pinned(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.pinned.games.get(index) else {
            return;
        };
        if !self.is_open(&id_of(game), cx) {
            let game: ShelfGame = game.in_shelf();
            self.open_game(game, None, window, cx);
        }
    }

    /// Whether a game is the one that is open.
    pub(super) fn is_open(&self, id: &GameId, cx: &App) -> bool {
        matches!(&self.screen, Screen::Game(detail) if detail.read(cx).id() == *id)
    }

    /// Moves the focus with Tab from one game of the menu to the next one. It is `false` if it was
    /// somewhere else, and then it does nothing.
    pub(super) fn move_focus_in_menu(
        &self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let MenuList { handles, edges, .. } = &self.menu_list;
        if !handles.iter().any(|handle| handle.is_focused(window)) {
            return false;
        }
        let stops = handles.iter().map(|handle| rows::Stop {
            handle: handle.clone(),
            takes_focus: true,
        });
        let stops: Vec<_> = stops.collect();
        if let Some(now) = edges.move_focus(&stops, forward, window, cx) {
            self.menu_list.list.scroll_to_reveal_item(now);
        }
        cx.notify();
        true
    }

    /// The focus came to the list of the menu from somewhere else. The window only knows the games
    /// that are drawn, and it has to go through all of them.
    pub(super) fn enter_menu_list(
        &self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let MenuList { list, handles, .. } = &self.menu_list;
        if handles.iter().any(|handle| handle.is_focused(window)) {
            let first = if forward { 0 } else { handles.len() - 1 };
            window.focus(&handles[first], cx);
            list.scroll_to_reveal_item(first);
            cx.notify();
        }
    }

    /// Asks for the covers of the menu that are seen or are about to be.
    pub(super) fn show_images_of_menu(&self, window: &mut Window, cx: &mut Context<Self>) {
        let games = if menu::is_open(cx) {
            &self.pinned.games[..]
        } else {
            &[]
        };
        let near = rows::near(&self.menu_list.list, games, |_| ROW, window);
        let scale = window.scale_factor();
        let size = size(COVER.0, COVER.1).map(|side| (side * scale).round() as u32);
        let covers = near.into_iter().filter_map(cover_of);
        let wanted = covers.map(|picture| Wanted { picture, size }).collect();
        self.images.update(cx, |images, cx| {
            images.show(Place::Menu, wanted, window, cx);
        });
    }

    /// Takes the space that the rest of the menu leaves.
    pub(super) fn pinned_in_menu(&self, cx: &mut Context<Self>) -> Div {
        let title = self.texts.get(TextId::MenuPinnedGames);
        let title = div()
            .id("menu-pinned-games")
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(title.clone())
            .flex_none()
            .px(px(10.))
            .pt(px(22.))
            .pb(px(6.))
            .text_size(px(13.))
            .text_color(dark().muted)
            .font_weight(FontWeight::MEDIUM)
            .child(title);
        let games = div().flex_1().min_h_0();
        let games = if self.pinned.games.is_empty() {
            let empty = div()
                .px(px(10.))
                .text_size(px(14.))
                .text_color(dark().muted)
                .child(self.text(TextId::MenuPinnedEmpty));
            games.child(empty)
        } else {
            let MenuList {
                list: state,
                edges,
                grab,
                ..
            } = &self.menu_list;
            let rows = list(
                state.clone(),
                cx.processor(|home, index, _, cx| home.pinned_row(index, cx)),
            );
            games
                .mx(px(-AROUND))
                .relative()
                .child(div().track_focus(&edges.before))
                .child(rows.size_full())
                .child(div().track_focus(&edges.after))
                .child(scrollbar(state, grab, dark().line))
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(title)
            .child(games)
    }

    fn pinned_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(game) = self.pinned.games.get(index) else {
            return div().into_any_element();
        };
        let is_last = index + 1 == self.pinned.games.len();
        div()
            .px(px(AROUND))
            .when(is_last, |row| row.pb(px(AFTER_LAST)))
            .child(self.pinned_game(index, game, cx))
            .into_any_element()
    }

    fn pinned_game(
        &self,
        index: usize,
        game: &PinnedGame,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = Colors::of(cx);
        let is_open = self.is_open(&id_of(game), cx);
        let (name, count) = (game.name.clone(), game.count());
        let label = self.texts.get(TextId::MenuPinnedGame { name, count });
        let shown = cover_of(game).map(|cover| self.images.read(cx).get(&cover));
        let shown = shown.unwrap_or(Shown::Nothing);
        let cover = small_cover(shown, &game.store_id, game.has_left, dark().line);
        let id = SharedString::from(format!("menu-game-{}", game.store_id));
        let color = if is_open {
            colors.on_brand
        } else {
            dark().muted
        };
        let around = ring(menu_background(&colors), dark().text);
        div()
            .id(id.clone())
            .debug_selector(|| id.to_string())
            .role(Role::Button)
            .aria_label(label)
            .when_some(self.menu_list.handles.get(index), |row, handle| {
                row.track_focus(handle)
            })
            .flex()
            .items_center()
            .gap(px(11.))
            .h(px(ROW))
            .px(px(10.))
            .rounded(px(7.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .focus_visible(|row| row.shadow(around))
            .map(|row| {
                if is_open {
                    row.aria_selected(true)
                        .bg(colors.brand)
                        .text_color(colors.on_brand)
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    row.hover(|row| row.bg(dark().hover))
                }
            })
            .on_click(cx.listener(move |home, _, window, cx| home.open_pinned(index, window, cx)))
            .child(cover.w(px(COVER.0)).h(px(COVER.1)))
            .child(div().min_w_0().truncate().child(game.name.clone()))
            .child(
                div()
                    .flex_none()
                    .ml_auto()
                    .text_size(px(13.))
                    .text_color(color)
                    .font_weight(FontWeight::NORMAL)
                    .child(self.texts.number(count)),
            )
    }
}

pub fn cover_of(game: &PinnedGame) -> Option<Picture> {
    Some(Picture {
        kind: Kind::Cover,
        store: game.store,
        store_id: game.store_id.clone(),
        path: game.cover.clone()?,
    })
}
