//! The screen of a game, and the way back from it.

use completoad_core::{
    library::Store,
    shelf::ShelfGame,
    steam::{Finished, Progress},
};
use gpui::{Context, Focusable, Window, prelude::*};

use super::{Action, Games, Home, Screen};
use crate::{
    covers::Place,
    detail::{Asked, DetailView},
};

impl Home {
    /// Opens a game, in one of its achievements if the person looked for it.
    pub(super) fn open_game(
        &mut self,
        game: ShelfGame,
        achievement: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let detail = cx.new(|cx| {
            DetailView::new(
                self.texts.clone(),
                (self.connection.zone)(),
                self.images.clone(),
                self.folder.clone(),
                game,
                self.revealed.clone(),
                cx,
            )
        });
        cx.subscribe_in(
            &detail,
            window,
            |home, detail, asked, window, cx| match asked {
                Asked::Back => home.close_game(window, cx),
                // What has the focus in the menu keeps it.
                Asked::Leave => home.go_to(home.last_games.screen(), window, cx),
                Asked::Pin => home.pin(detail, cx),
                Asked::Unpin => home.unpin(detail, cx),
                Asked::Sync => home.run(Action::Sync, window, cx),
            },
        )
        .detach();
        detail.update(cx, |detail, cx| detail.show_achievement(achievement, cx));
        window.focus(&detail.focus_handle(cx), cx);
        self.go_to(Screen::Game(detail), window, cx);
    }

    /// Goes back to the last screen with games, where this one has the focus if it is there.
    pub(super) fn close_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Game(detail) = &self.screen else {
            return;
        };
        let (store, store_id) = detail.read(cx).id();
        self.show(self.last_games.screen(), window, cx);
        match self.last_games {
            Games::Shelf => self
                .shelf
                .update(cx, |shelf, cx| shelf.focus(store, &store_id, window, cx)),
            Games::Pinned => self
                .pinned_screen
                .update(cx, |pinned, cx| pinned.focus((store, store_id), window, cx)),
        }
    }

    /// Lets go of the images of a screen that is not seen anymore.
    pub(super) fn forget_images_of(
        &self,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.images
            .update(cx, |images, cx| images.show(place, Vec::new(), window, cx));
    }

    /// The library has something new about the game that is open.
    pub(super) fn read_game_again(&self, cx: &mut Context<Self>) {
        if let Screen::Game(detail) = &self.screen {
            detail.update(cx, |detail, cx| detail.read(cx));
        }
    }

    /// The same, when a sync ends with a game.
    pub(super) fn game_finished(&self, progress: &Progress, cx: &mut Context<Self>) {
        let id = match &progress.finished {
            Some(Finished::Saved(game)) => Some((game.store, game.store_id.clone())),
            Some(Finished::Incomplete(game)) => Some((Store::Steam, game.store_id.clone())),
            // It does not say which one, and it can be the one that is open.
            Some(Finished::LeftOut) => None,
            None => return,
        };
        if let Screen::Game(detail) = &self.screen
            && id.is_none_or(|id| detail.read(cx).id() == id)
        {
            self.read_game_again(cx);
        }
    }
}
