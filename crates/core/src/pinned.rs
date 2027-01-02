//! The games that the person pinned, with what is missing in them.

use crate::{
    detail::{Missing, split},
    library::{Error, Library, Store},
    shelf::{Note, ShelfGame},
};

/// Every pinned game, in the order in which they were pinned.
#[derive(Clone, Debug, Default)]
pub struct Pinned {
    pub games: Vec<PinnedGame>,
}

#[derive(Clone, Debug)]
pub struct PinnedGame {
    pub store: Store,
    pub store_id: String,
    pub name: String,
    pub cover: Option<String>,
    /// Whether the store no longer lists it.
    pub has_left: bool,
    /// Whether what is missing came out after the person completed the game.
    pub is_new: bool,
    /// How many achievements the person has.
    pub unlocked: u32,
    /// In the same order as in [`crate::detail::Detail`]. There is always one.
    pub missing: Vec<Missing>,
}

impl Pinned {
    pub fn read(library: &Library) -> Result<Self, Error> {
        let games = library.pinned_games()?.into_iter();
        let games = games.map(|(game, achievements)| {
            let (missing, unlocked) = split(achievements);
            PinnedGame {
                store: game.store,
                store_id: game.store_id,
                name: game.name,
                cover: game.cover,
                has_left: !game.in_library,
                is_new: game.medal.is_some(),
                unlocked: unlocked.len() as u32,
                missing,
            }
        });
        Ok(Self {
            games: games.collect(),
        })
    }

    /// How many achievements are missing in all of them.
    pub fn missing(&self) -> u32 {
        self.games.iter().map(PinnedGame::count).sum()
    }
}

impl PinnedGame {
    /// How many achievements are missing.
    pub fn count(&self) -> u32 {
        self.missing.len() as u32
    }

    /// The same game, as the shelf has it.
    pub fn in_shelf(&self) -> ShelfGame {
        ShelfGame {
            store: self.store,
            store_id: self.store_id.clone(),
            name: self.name.clone(),
            cover: self.cover.clone(),
            progress: Some((self.unlocked, self.unlocked + self.count())),
            note: self.has_left.then_some(Note::LeftLibrary),
        }
    }
}
