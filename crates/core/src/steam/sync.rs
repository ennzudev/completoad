//! Brings the games of an account to the library. It can stop at any moment and continue later.

use std::collections::HashSet;

use crate::library::{self, Game, Library, ListedGame, Store, Timestamp};

use super::{Error, Steam};

/// After this many games in a row, it is Steam that fails and not each game.
const FAILURES_IN_A_ROW: usize = 3;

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
    /// Its achievements did not arrive complete, so it stayed as it was.
    Incomplete(ListedGame),
    /// It is a program without achievements, which does not enter the library.
    LeftOut,
}

impl Steam<'_> {
    /// Asks for the games of an account and leaves all of them in the library as the ones to sync. If
    /// it fails, the library stays as it was.
    pub fn start_sync(&self, library: &mut Library, account: &str) -> Result<(), Error> {
        let games = self.games(account)?;
        library.start_sync(Store::Steam, account, &games)?;
        Ok(())
    }

    /// The same, but only with the games that may have something new, or with all of them if it is
    /// time to, as [`Library::start_update`] says.
    pub fn start_update(
        &self,
        library: &mut Library,
        account: &str,
        now: &dyn Fn() -> Timestamp,
    ) -> Result<(), Error> {
        let games = self.games(account)?;
        library.start_update(Store::Steam, account, &games, now())?;
        Ok(())
    }

    /// Saves the games that are left, one by one. If it fails, the ones that it did not reach are
    /// still left. It says how far it is at the beginning and after each game.
    ///
    /// When Steam only fails about a game, it continues with the others and tries that one again at
    /// the end.
    pub fn resume_sync(
        &self,
        library: &mut Library,
        now: &dyn Fn() -> Timestamp,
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
        // The same game can fail twice in a row, and it is still only one.
        let mut failed = HashSet::new();
        while let Some(game) = library.next_to_sync(Store::Steam)? {
            let finished = match self.bring(library, &account, &game, now) {
                Ok(finished) => {
                    failed.clear();
                    Some(finished)
                }
                Err(error) if error.is_about_a_game() => {
                    failed.insert(game.store_id.clone());
                    let id = &game.store_id;
                    let is_incomplete = library.leave_failed(Store::Steam, id, now())?;
                    if failed.len() == FAILURES_IN_A_ROW
                        && !library.end_without_the_incomplete(Store::Steam, now())?
                    {
                        return Err(error);
                    }
                    is_incomplete.then_some(Finished::Incomplete(game))
                }
                Err(error) => return Err(error),
            };
            if finished.is_some() {
                progress.done += 1;
                progress.finished = finished;
                on_progress(progress.clone());
            }
        }
        Ok(())
    }

    /// Asks for the achievements of a game and saves them.
    fn bring(
        &self,
        library: &mut Library,
        account: &str,
        game: &ListedGame,
        now: &dyn Fn() -> Timestamp,
    ) -> Result<Finished, Error> {
        let saved = match self.achievements(account, &game.store_id)? {
            Some(all) => library.finish_game(Store::Steam, game, &all, now()),
            None => Err(library::Error::AchievementsMissing),
        };
        match saved {
            // A game does not lose all of its achievements, so this is not its complete list.
            Err(library::Error::AchievementsMissing) => {
                library.leave_incomplete(Store::Steam, &game.store_id, now())?;
                Ok(Finished::Incomplete(game.clone()))
            }
            saved => {
                saved?;
                let saved = library.game(Store::Steam, &game.store_id)?;
                Ok(saved.map_or(Finished::LeftOut, Finished::Saved))
            }
        }
    }
}
