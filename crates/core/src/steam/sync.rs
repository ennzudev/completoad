//! Brings the games of an account to the library. It can stop at any moment and continue later.

use crate::library::{self, Library, Store, Timestamp};

use super::{Error, Steam};

/// How far a sync is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    /// The name of the game it is asking about.
    pub game: String,
    /// How many it has finished with since it started or continued.
    pub done: u32,
    /// How many it had left when it started or continued.
    pub total: u32,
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
    /// still left.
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
        let mut done = 0;
        while let Some(game) = library.next_to_sync(Store::Steam)? {
            on_progress(Progress {
                game: game.name.clone(),
                done,
                total: state.left,
            });
            let saved = match self.achievements(&account, &game.store_id)? {
                Some(all) => library.finish_game(Store::Steam, &game, &all, now),
                None => Err(library::Error::AchievementsMissing),
            };
            match saved {
                // A game does not lose all of its achievements, so this is not its complete list.
                Err(library::Error::AchievementsMissing) => {
                    library.leave_incomplete(Store::Steam, &game.store_id)?;
                }
                saved => saved?,
            }
            done += 1;
        }
        Ok(())
    }
}
