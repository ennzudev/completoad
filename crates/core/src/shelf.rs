//! The games of the library, arranged by how much each one is missing.

use std::cmp::Reverse;

use crate::{
    library::{Error, Game, GameId, Library, ListedGame, Store},
    steam::Finished,
};

/// Every game that can be shown.
#[derive(Clone, Debug, Default)]
pub struct Shelf {
    games: Vec<Game>,
    /// The ones whose achievements did not arrive complete. Some of them are also in `games`.
    incomplete: Vec<(Store, ListedGame)>,
}

/// A part of the shelf. It always has some game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub kind: SectionKind,
    pub games: Vec<ShelfGame>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionKind {
    /// Some achievements are missing, and the person already played.
    ToFinish,
    /// It has every achievement.
    Completed,
    /// The person has not played, and has no achievements.
    NotStarted,
    NoAchievements,
}

/// What the shelf says about a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfGame {
    pub store: Store,
    pub store_id: String,
    pub name: String,
    pub cover: Option<String>,
    /// How many achievements are unlocked, and how many there are. `None` if there are none, or if
    /// nobody knows yet.
    pub progress: Option<(u32, u32)>,
    pub note: Option<Note>,
}

/// Something to know about a game besides its progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// The store no longer lists it.
    LeftLibrary,
    /// Its achievements arrived incomplete, so it is as it was.
    NotUpdated,
    /// Its achievements arrived incomplete, and it is new.
    NotBroughtIn,
}

impl Note {
    /// What to know about a game that is in the library.
    pub(crate) fn about(game: &Game, is_incomplete: bool) -> Option<Self> {
        if !game.in_library {
            Some(Self::LeftLibrary)
        } else {
            is_incomplete.then_some(Self::NotUpdated)
        }
    }
}

impl Shelf {
    pub fn read(library: &Library) -> Result<Self, Error> {
        Ok(Self {
            games: library.games()?,
            incomplete: library.incomplete_games()?,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty() && self.incomplete.is_empty()
    }

    /// Leaves the shelf as it is in the library after a sync finishes with a game.
    pub fn update(&mut self, finished: Finished) {
        match finished {
            Finished::Saved(game) => {
                self.incomplete
                    .retain(|(store, other)| !is(&game, *store, &other.store_id));
                let saved = self
                    .games
                    .iter_mut()
                    .find(|saved| is(saved, game.store, &game.store_id));
                match saved {
                    Some(saved) => *saved = game,
                    None => self.games.push(game),
                }
            }
            Finished::Incomplete(game) => {
                let store = Store::Steam;
                let mut incomplete = self.incomplete.iter_mut();
                let before = incomplete
                    .find(|(other, before)| *other == store && before.store_id == game.store_id);
                match before {
                    Some((_, before)) => *before = game,
                    None => self.incomplete.push((store, game)),
                }
            }
            Finished::LeftOut => {}
        }
    }

    /// The sections that have games, in the order they are shown.
    pub fn sections(&self) -> Vec<Section> {
        let in_section = |kind| self.games.iter().filter(move |game| kind == section(game));
        let name = |game: &&Game| game.name.to_lowercase();

        let mut to_finish: Vec<_> = in_section(SectionKind::ToFinish).collect();
        // If two are missing the same, the one with more achievements has the higher percentage.
        to_finish.sort_by_cached_key(|game| {
            let missing = game.achievements - game.unlocked;
            (missing, Reverse(game.achievements), name(game))
        });
        let mut completed: Vec<_> = in_section(SectionKind::Completed).collect();
        completed.sort_by_cached_key(|game| {
            (
                Reverse(game.medal.map(|medal| medal.awarded_at)),
                name(game),
            )
        });
        let mut not_started: Vec<_> = in_section(SectionKind::NotStarted).collect();
        not_started.sort_by_cached_key(name);
        let mut no_achievements: Vec<_> = in_section(SectionKind::NoAchievements).collect();
        no_achievements.sort_by_cached_key(name);

        let sections = [
            (SectionKind::ToFinish, to_finish),
            (SectionKind::Completed, completed),
            (SectionKind::NotStarted, not_started),
            (SectionKind::NoAchievements, no_achievements),
        ];
        sections
            .into_iter()
            .map(|(kind, games)| Section {
                kind,
                games: games
                    .into_iter()
                    .map(|game| self.saved(game))
                    .chain(self.not_brought_in(kind))
                    .collect(),
            })
            .filter(|section| !section.games.is_empty())
            .collect()
    }

    /// Every game once, with its id if it is saved.
    pub(crate) fn games(&self) -> impl Iterator<Item = (Option<GameId>, ShelfGame)> {
        let saved = self.games.iter();
        let saved = saved.map(|game| (Some(game.id), self.saved(game)));
        let kinds = [SectionKind::ToFinish, SectionKind::NotStarted];
        let new = kinds.into_iter().flat_map(|kind| self.not_brought_in(kind));
        saved.chain(new.map(|game| (None, game)))
    }

    fn saved(&self, game: &Game) -> ShelfGame {
        let is_incomplete = || {
            let mut incomplete = self.incomplete.iter();
            incomplete.any(|(store, other)| is(game, *store, &other.store_id))
        };
        ShelfGame {
            store: game.store,
            store_id: game.store_id.clone(),
            name: game.name.clone(),
            cover: game.cover.clone(),
            progress: (game.achievements > 0).then_some((game.unlocked, game.achievements)),
            note: Note::about(game, is_incomplete()),
        }
    }

    /// The incomplete games that are new, which go after the others.
    fn not_brought_in(&self, kind: SectionKind) -> Vec<ShelfGame> {
        let mut games: Vec<_> = self
            .incomplete
            .iter()
            .filter(|(store, game)| {
                let section = match game.playtime_minutes {
                    Some(1..) => SectionKind::ToFinish,
                    _ => SectionKind::NotStarted,
                };
                let mut saved = self.games.iter();
                section == kind && !saved.any(|saved| is(saved, *store, &game.store_id))
            })
            .map(|(store, game)| ShelfGame {
                store: *store,
                store_id: game.store_id.clone(),
                name: game.name.clone(),
                cover: game.cover.clone(),
                progress: None,
                note: Some(Note::NotBroughtIn),
            })
            .collect();
        games.sort_by_cached_key(|game| game.name.to_lowercase());
        games
    }
}

fn is(game: &Game, store: Store, store_id: &str) -> bool {
    game.store == store && game.store_id == store_id
}

fn section(game: &Game) -> SectionKind {
    let was_played = game.unlocked > 0 || game.playtime_minutes > Some(0);
    if game.achievements == 0 {
        SectionKind::NoAchievements
    } else if game.unlocked == game.achievements {
        SectionKind::Completed
    } else if was_played {
        SectionKind::ToFinish
    } else {
        SectionKind::NotStarted
    }
}
