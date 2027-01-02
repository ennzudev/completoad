//! One game: what is missing in it, and what the person already has.

use std::{cmp::Reverse, fmt};

use crate::{
    i18n::{Decimal, TextId},
    library::{Achievement, DateSource, Details, Error, Library, Progress, Store, Timestamp},
    moment::{Moment, TimeZone},
    shelf::Note,
};

/// Everything there is to say about a game.
#[derive(Clone, Debug)]
pub struct Detail {
    pub store: Store,
    pub store_id: String,
    pub name: String,
    pub cover: Option<String>,
    /// `None` when the store does not say.
    pub playtime_minutes: Option<u32>,
    pub details: Details,
    pub note: Option<Note>,
    /// `None` if it was never completed.
    pub completed: Option<Completed>,
    /// From the most common to the rarest. The ones whose rarity nobody knows go last.
    pub missing: Vec<Missing>,
    /// From the newest to the oldest. The ones without a date go last.
    pub unlocked: Vec<Unlocked>,
    /// Whether a sync would say which descriptions are secret.
    pub needs_sync: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Completed {
    pub at: Timestamp,
    /// Whether the store did not say when, so it is when the app found out.
    pub is_approximate: bool,
    /// How many achievements the game has added since then.
    pub new: u32,
}

/// An achievement that the person does not have.
#[derive(Clone, Debug)]
pub struct Missing {
    pub store_id: String,
    pub name: String,
    pub icon: Option<String>,
    /// How many players have it, in tenths of a percent.
    pub rarity: Option<u16>,
    pub description: Description,
}

/// An achievement that the person has.
#[derive(Clone, Debug)]
pub struct Unlocked {
    pub store_id: String,
    pub name: String,
    pub icon: Option<String>,
    /// `None` when the store does not give it. It is never a secret, because the person has it.
    pub description: Option<String>,
    /// `None` when the store does not say when.
    pub at: Option<Timestamp>,
}

/// What can be said about how to get an achievement.
#[derive(Clone, Debug)]
pub enum Description {
    /// The store does not give it.
    Nothing,
    Visible(String),
    Secret(Secret),
    /// The library is from before it kept which ones are secret, and has not been synced since.
    Unknown,
}

/// A description that is only shown to whoever asks for it.
#[derive(Clone)]
pub struct Secret(Option<String>);

impl Secret {
    /// The description, or `None` if the store does not give it. Only for when the person asks.
    pub fn reveal(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl Detail {
    /// One game, or `None` if it is not in the library and no sync has it left.
    pub fn read(library: &Library, store: Store, store_id: &str) -> Result<Option<Self>, Error> {
        // This goes first. A sync can take a new game from here to the library at any time, and in
        // the other order it would seem to be in neither.
        let in_sync = library.game_in_sync(store, store_id)?;
        let Some(game) = library.game(store, store_id)? else {
            return Ok(in_sync.map(|(game, _)| Self {
                store,
                store_id: game.store_id,
                name: game.name,
                cover: game.cover,
                playtime_minutes: game.playtime_minutes,
                details: game.details,
                note: Some(Note::NotBroughtIn),
                completed: None,
                missing: Vec::new(),
                unlocked: Vec::new(),
                needs_sync: false,
            }));
        };

        let (missing, unlocked) = split(library.achievements(game.id)?);
        let is_unknown = |one: &Missing| matches!(one.description, Description::Unknown);
        Ok(Some(Self {
            needs_sync: game.in_library && missing.iter().any(is_unknown),
            completed: game.medal.map(|medal| Completed {
                at: medal.awarded_at,
                is_approximate: medal.date_source == DateSource::App,
                new: missing.len() as u32,
            }),
            note: Note::about(&game, in_sync.is_some_and(|(_, incomplete)| incomplete)),
            store: game.store,
            store_id: game.store_id,
            name: game.name,
            cover: game.cover,
            playtime_minutes: game.playtime_minutes,
            details: game.details,
            missing,
            unlocked,
        }))
    }

    /// How many achievements are unlocked, and how many there are. `None` if there are none, or if
    /// nobody knows yet.
    pub fn progress(&self) -> Option<(u32, u32)> {
        let unlocked = self.unlocked.len() as u32;
        let total = unlocked + self.missing.len() as u32;
        (total > 0).then_some((unlocked, total))
    }

    /// When the game came out. It is the date that the store says, wherever the person is.
    pub fn released(&self) -> Option<TextId> {
        let at = Moment::new(self.details.released_at?, &TimeZone::UTC)?;
        Some(TextId::Date { at })
    }

    pub fn reviews(&self) -> Option<TextId> {
        self.details.reviews.map(|reviews| TextId::DetailReviews {
            stars: Decimal::divide(reviews.positive.into(), 20),
            count: reviews.count,
        })
    }

    /// How long the person has played it, or `None` if they have not.
    pub fn playtime(&self) -> Option<TextId> {
        match self.playtime_minutes? {
            0 => None,
            minutes @ 1..60 => Some(TextId::DetailMinutes { minutes }),
            minutes => Some(TextId::DetailHours {
                hours: Decimal::divide(minutes, 60),
            }),
        }
    }
}

impl Completed {
    pub fn text(self, zone: &TimeZone) -> Option<TextId> {
        let at = Moment::new(self.at, zone)?;
        Some(match (self.is_approximate, self.new) {
            (false, 0) => TextId::DetailCompleted { at },
            (true, 0) => TextId::DetailCompletedApprox { at },
            (false, count) => TextId::DetailCompletedNew { at, count },
            (true, count) => TextId::DetailCompletedApproxNew { at, count },
        })
    }
}

impl Missing {
    /// How many players have it, if the store says it.
    pub fn rarity_text(&self) -> Option<TextId> {
        let percent = Decimal::divide(self.rarity?.into(), 10);
        Some(TextId::AchievementRarity { percent })
    }
}

/// What is missing and what the person has, each one in the order in which it is shown.
pub(crate) fn split(achievements: Vec<Achievement>) -> (Vec<Missing>, Vec<Unlocked>) {
    let mut missing = Vec::new();
    let mut unlocked = Vec::new();
    for achievement in achievements {
        match achievement.progress {
            Progress::Pending => missing.push(Missing::from(achievement)),
            Progress::Unlocked { at } => unlocked.push(Unlocked {
                store_id: achievement.store_id,
                name: achievement.name,
                icon: achievement.icon,
                description: achievement.description,
                at,
            }),
        }
    }
    // The ones that are the same stay in the order of the store. `None` is less than anything.
    missing.sort_by_key(|missing| Reverse(missing.rarity));
    unlocked.sort_by_key(|unlocked| Reverse(unlocked.at));
    (missing, unlocked)
}

impl From<Achievement> for Missing {
    fn from(achievement: Achievement) -> Self {
        Self {
            description: match (achievement.secret, achievement.description) {
                (None, _) => Description::Unknown,
                (Some(true), text) => Description::Secret(Secret(text)),
                (Some(false), Some(text)) => Description::Visible(text),
                (Some(false), None) => Description::Nothing,
            },
            store_id: achievement.store_id,
            name: achievement.name,
            icon: achievement.icon,
            rarity: achievement.rarity,
        }
    }
}
