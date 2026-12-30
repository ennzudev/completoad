//! Brings the games of an account to the library. It can stop at any moment and continue later.

use crate::library::{self, Game, Library, ListedGame, Store, Timestamp};

use super::{Error, Steam};

/// How far a sync is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// How many games it does not need to ask about anymore, now or before it was continued.
    pub done: u32,
    /// How many games the store listed.
    pub total: u32,
    /// The game that it just finished with. `None` before the first one.
    pub finished: Option<Finished>,
}

/// How a sync left a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finished {
    /// The library has it, and this is how it is there.
    Saved(Game),
    /// Its achievements arrived incomplete, so it stayed as it was.
    Incomplete(ListedGame),
    /// It is a program without achievements, which does not enter the library.
    LeftOut,
}

impl Steam<'_> {
    /// Asks for the games of an account and leaves them in the library as the ones to sync. If it
    /// fails, the library stays as it was.
    pub fn start_sync(&self, library: &mut Library, account: &str) -> Result<(), Error> {
        let games = self.games(account)?;
        library.start_sync(Store::Steam, account, &games)?;
        Ok(())
    }

    /// Saves the games that are left, one by one. If it fails, the ones that it did not reach are
    /// still left. It says how far it is at the beginning and after each game.
    pub fn resume_sync(
        &self,
        library: &mut Library,
        now: Timestamp,
        on_progress: &mut dyn FnMut(Progress),
    ) -> Result<(), Error> {
        let state = library.sync_state(Store::Steam)?;
        let Some(account) = state.account else {
            return Ok(());
        };
        let mut progress = Progress {
            done: state.total.saturating_sub(state.left),
            total: state.total,
            finished: None,
        };
        on_progress(progress.clone());
        while let Some(game) = library.next_to_sync(Store::Steam)? {
            let saved = match self.achievements(&account, &game.store_id)? {
                Some(all) => library.finish_game(Store::Steam, &game, &all, now),
                None => Err(library::Error::AchievementsMissing),
            };
            let finished = match saved {
                // A game does not lose all of its achievements, so this is not its complete list.
                Err(library::Error::AchievementsMissing) => {
                    library.leave_incomplete(Store::Steam, &game.store_id)?;
                    Finished::Incomplete(game)
                }
                saved => {
                    saved?;
                    library
                        .game(Store::Steam, &game.store_id)?
                        .map_or(Finished::LeftOut, Finished::Saved)
                }
            };
            progress.done += 1;
            progress.finished = Some(finished);
            on_progress(progress.clone());
        }
        Ok(())
    }
}
