//! How the search opens and closes, and what happens with the focus meanwhile.

use completoad_core::shelf::ShelfGame;
use gpui::{App, Context, Entity, FocusHandle, Focusable, Window, prelude::*};

use super::{Home, Screen};
use crate::{
    covers::Place,
    search::{Asked, SearchBox},
};

/// The search, while it is on top of the screen.
pub struct Searching {
    pub search: Entity<SearchBox>,
    /// What gets the focus when it closes.
    back_to: Option<FocusHandle>,
}

impl Home {
    /// Whether there is something to look for, and a menu to do it from.
    pub(super) fn can_search(&self, cx: &App) -> bool {
        let has_menu = matches!(
            self.screen,
            Screen::Shelf | Screen::Pinned | Screen::Settings | Screen::Game(_)
        );
        has_menu && !self.shelf.read(cx).is_empty()
    }

    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching.is_some() || !self.can_search(cx) {
            return;
        }
        let (texts, images) = (self.texts.clone(), self.images.clone());
        let folder = self.folder.clone();
        let search = cx.new(|cx| SearchBox::new(texts, images, folder, window, cx));
        cx.subscribe_in(&search, window, |home, _, asked, window, cx| match asked {
            Asked::Close => home.close_search(window, cx),
            Asked::Open { game, achievement } => {
                home.open_found(game, achievement.clone(), window, cx);
            }
        })
        .detach();
        let back_to = window.focused(cx);
        window.focus(&search.focus_handle(cx), cx);
        self.searching = Some(Searching { search, back_to });
        cx.notify();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(searching) = self.searching.take() else {
            return;
        };
        self.images.update(cx, |images, cx| {
            images.show(Place::Search, Vec::new(), window, cx);
        });
        match searching.back_to {
            Some(handle) => window.focus(&handle, cx),
            None => self.recover_focus(window, cx),
        }
        cx.notify();
    }

    fn open_found(
        &mut self,
        game: &ShelfGame,
        achievement: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_search(window, cx);
        let is_open = self.is_open(&(game.store, game.store_id.clone()), cx);
        match &self.screen {
            Screen::Game(detail) if is_open => {
                detail.update(cx, |detail, cx| detail.show_achievement(achievement, cx));
            }
            _ => self.open_game(game.clone(), achievement, window, cx),
        }
    }

    /// Gives the focus to something of the screen. While the search is open it does not take it
    /// from there, and waits until it closes.
    pub(super) fn focus(
        &mut self,
        handle: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &mut self.searching {
            Some(searching) => searching.back_to = Some(handle),
            None => window.focus(&handle, cx),
        }
    }
}
