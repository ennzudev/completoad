//! Finds games and achievements by their name.

use std::{collections::HashMap, sync::Arc};

use icu_normalizer::DecomposingNormalizerBorrowed;

use crate::{
    detail::{Description, Missing},
    library::{Achievement, Error, Library, Progress},
    shelf::{Shelf, ShelfGame},
};

/// How many games are shown at most.
const GAMES: usize = 8;
/// How many achievements are shown at most.
const ACHIEVEMENTS: usize = 12;

/// Everything that can be found, as it was in the library when it was read.
#[derive(Clone, Debug, Default)]
pub struct Search {
    games: Vec<Named<Arc<ShelfGame>>>,
    achievements: Vec<Named<FoundAchievement>>,
}

/// Something, and its name as it is compared.
#[derive(Clone, Debug)]
struct Named<T> {
    name: String,
    it: T,
}

/// What has the text that someone wrote in its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub games: Group<Arc<ShelfGame>>,
    pub achievements: Group<FoundAchievement>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group<T> {
    /// The first ones.
    pub shown: Vec<T>,
    /// How many there are, with the ones that are not shown.
    pub total: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundAchievement {
    pub game: Arc<ShelfGame>,
    pub store_id: String,
    pub name: String,
    pub icon: Option<String>,
    pub unlocked: bool,
    pub text: Text,
}

/// What is said about an achievement besides its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    /// The store does not give its description, or nobody knows whether it is a secret.
    Nothing,
    Visible(String),
    /// The person does not have it. Its description is not even here.
    Secret,
}

impl<T> Default for Group<T> {
    fn default() -> Self {
        Self {
            shown: Vec::new(),
            total: 0,
        }
    }
}

impl Search {
    /// Reads every game of the shelf and its achievements.
    pub fn read(library: &Library) -> Result<Self, Error> {
        // A sync can take an incomplete game to the library at any time. If it did between two of
        // these, the game would seem to be in neither.
        let (shelf, achievements) = library
            .at_one_moment(|library| Ok((Shelf::read(library)?, library.all_achievements()?)))?;

        let mut games: Vec<_> = shelf.games().collect();
        games.sort_by_cached_key(|(_, game)| comparable(&game.name));
        let places = games.iter().enumerate();
        let places: HashMap<_, _> = places
            .filter_map(|(place, (id, _))| Some(((*id)?, place)))
            .collect();
        let games: Vec<_> = games
            .into_iter()
            .map(|(_, game)| Named {
                name: comparable(&game.name),
                it: Arc::new(game),
            })
            .collect();

        let mut achievements: Vec<_> = achievements
            .into_iter()
            .filter_map(|(id, achievement)| {
                let place = *places.get(&id)?;
                let game = games[place].it.clone();
                let named = Named {
                    name: comparable(&achievement.name),
                    it: FoundAchievement::new(game, achievement),
                };
                Some((place, named))
            })
            .collect();
        // The ones that are the same stay in the order of the store.
        achievements.sort_by(|(place, one), (other_place, other)| {
            (&one.name, place).cmp(&(&other.name, other_place))
        });
        Ok(Self {
            games,
            achievements: achievements.into_iter().map(|(_, named)| named).collect(),
        })
    }

    /// What has this text in its name. No text finds nothing.
    pub fn find(&self, written: &str) -> Found {
        let written = comparable(written);
        if written.is_empty() {
            return Found::default();
        }
        Found {
            games: Group::with(&self.games, &written, GAMES),
            achievements: Group::with(&self.achievements, &written, ACHIEVEMENTS),
        }
    }
}

impl<T: Clone> Group<T> {
    /// The ones that start with the text, and then the others that have it.
    fn with(all: &[Named<T>], written: &str, most: usize) -> Self {
        let (mut first, mut others) = (Vec::new(), Vec::new());
        let mut total = 0;
        for one in all {
            let Some(place) = one.name.find(written) else {
                continue;
            };
            total += 1;
            let found = if place == 0 { &mut first } else { &mut others };
            if found.len() < most {
                found.push(&one.it);
            }
        }
        let shown = first.into_iter().chain(others).take(most);
        Self {
            shown: shown.cloned().collect(),
            total,
        }
    }
}

impl FoundAchievement {
    fn new(game: Arc<ShelfGame>, achievement: Achievement) -> Self {
        if let Progress::Unlocked { .. } = achievement.progress {
            return Self {
                game,
                store_id: achievement.store_id,
                name: achievement.name,
                icon: achievement.icon,
                unlocked: true,
                text: achievement.description.map_or(Text::Nothing, Text::Visible),
            };
        }
        let missing = Missing::from(achievement);
        Self {
            game,
            store_id: missing.store_id,
            name: missing.name,
            icon: missing.icon,
            unlocked: false,
            text: match missing.description {
                Description::Visible(text) => Text::Visible(text),
                Description::Secret(_) => Text::Secret,
                Description::Nothing | Description::Unknown => Text::Nothing,
            },
        }
    }
}

/// A name without what does not matter to find it: its accents, its capital letters and the spaces
/// around it.
fn comparable(name: &str) -> String {
    let apart = DecomposingNormalizerBorrowed::new_nfd().normalize(name);
    // Only the accents of these. Without the marks of other languages, a letter would be another.
    let letters = apart
        .chars()
        .filter(|one| !matches!(one, '\u{300}'..='\u{36F}'));
    // Letter by letter, because the end of a word changes some, and the text may not be whole.
    let letters: String = letters.flat_map(char::to_lowercase).collect();
    letters.trim().to_owned()
}
