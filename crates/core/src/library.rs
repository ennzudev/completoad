//! The games, achievements and medals saved on this computer.

use std::{collections::HashMap, error, fmt, path::Path};

use rusqlite::{
    Connection, OptionalExtension, Params, Row, ToSql, Transaction, TransactionBehavior,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef},
};

/// Each one takes the library to its next version: the first one to version 1, and so on. Someone
/// may have already run the ones in `main`, so those are never edited.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_library.sql"),
    include_str!("../migrations/0002_steam.sql"),
    include_str!("../migrations/0003_shelf.sql"),
    include_str!("../migrations/0004_detail.sql"),
    include_str!("../migrations/0005_automatic_sync.sql"),
    include_str!("../migrations/0006_pinned_games.sql"),
];

/// The `application_id` of a library, which tells it apart from the database of another program.
/// It is "Toad" in ASCII, and the first migration writes it.
const APPLICATION_ID: i32 = 0x546F_6164;

/// How many seconds go by between one sync that asks about every game and the next one.
const BETWEEN_CHECKS: i64 = 24 * 60 * 60;

/// An enum saved as text. Any other text in the file is an error when it is read.
macro_rules! saved_as_text {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident => $text:literal,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$variant_doc])* $variant,)+
        }

        impl ToSql for $name {
            fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
                match self {
                    $(Self::$variant => $text,)+
                }
                .to_sql(target)
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                match value.as_str()? {
                    $($text => Ok(Self::$variant),)+
                    other => Err(FromSqlError::Other(
                        format!("`{other}` is not a known {}", stringify!($name)).into(),
                    )),
                }
            }
        }
    };
}

saved_as_text! {
    /// Where a game comes from.
    Store {
        Steam => "steam",
        Xbox => "xbox",
    }
}

saved_as_text! {
    /// Who gave the date of a medal.
    DateSource {
        /// The store, so it is exact.
        Store => "store",
        /// The app, because the store did not say when. It is approximate.
        App => "app",
        /// The person, who chose it or confirmed it.
        Person => "person",
    }
}

saved_as_text! {
    /// The colors that the person chose for the app.
    Theme {
        /// The ones of the system.
        System => "system",
        Light => "light",
        Dark => "dark",
    }
}

/// An instant, in seconds since 1970 in UTC. Time zones are up to whoever shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp(pub i64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GameId(i64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub id: GameId,
    pub store: Store,
    /// What the store calls it. Another store can use the same one for another game.
    pub store_id: String,
    pub name: String,
    /// Where its cover is in the store. `None` when the store does not say.
    pub cover: Option<String>,
    /// `None` when the store does not say.
    pub playtime_minutes: Option<u32>,
    /// Whether the store still lists it. If not, it keeps its achievements and its medal.
    pub in_library: bool,
    pub medal: Option<Medal>,
    /// How many achievements it has.
    pub achievements: u32,
    /// How many of them are unlocked.
    pub unlocked: u32,
    pub details: Details,
}

/// What the page of a game in its store says. Each thing is `None` when the store does not say it,
/// and then the library keeps the one it had.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// Where its large cover is in the store.
    pub large_cover: Option<String>,
    /// Who made it. If there are several, they are separated by commas.
    pub developers: Option<String>,
    pub released_at: Option<Timestamp>,
    pub reviews: Option<Reviews>,
}

/// What the people who play a game say about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reviews {
    /// How many of every 100 are positive.
    pub positive: u8,
    pub count: u32,
}

/// What a game gets when it is completed. It is never lost, even if the game adds achievements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medal {
    pub awarded_at: Timestamp,
    pub date_source: DateSource,
}

impl Medal {
    fn from_store(at: Timestamp) -> Self {
        Self {
            awarded_at: at,
            date_source: DateSource::Store,
        }
    }

    fn from_person(at: Timestamp) -> Self {
        Self {
            awarded_at: at,
            date_source: DateSource::Person,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Achievement {
    pub store_id: String,
    /// Empty when the store does not say. The library keeps the one it had, or uses the id.
    pub name: String,
    /// `None` when the store does not say. The library keeps the one it had.
    pub description: Option<String>,
    /// Where its icon is in the store. `None` when the store does not say. The library keeps the
    /// one it had.
    pub icon: Option<String>,
    /// Whether its description is a secret until it is unlocked. `None` until a sync says it.
    pub secret: Option<bool>,
    /// How many players have it, from 0 to 1000: in tenths of a percent. `None` when the store does
    /// not say. The library keeps the one it had.
    pub rarity: Option<u16>,
    pub progress: Progress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Pending,
    Unlocked {
        /// `None` when the store does not say when.
        at: Option<Timestamp>,
    },
}

/// A game that the store lists, before its achievements are known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedGame {
    pub store_id: String,
    /// Empty when the store does not say. The library keeps the one it had, or uses the id.
    pub name: String,
    /// Where its cover is in the store. `None` when the store does not say. The library keeps the
    /// one it had.
    pub cover: Option<String>,
    /// `None` when the store does not say. The library keeps the ones it had.
    pub playtime_minutes: Option<u32>,
    /// Whether it is a program and not a game. It only enters the library if it has achievements.
    pub program: bool,
    pub details: Details,
}

/// What the library knows about the sync of a store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncState {
    /// What the store calls the account that the games are from. `None` before the first sync.
    pub account: Option<String>,
    /// How many games the store listed. The ones left and the incomplete ones are among them.
    pub total: u32,
    /// How many games the sync has not asked about yet.
    pub left: u32,
    /// How many games stayed as they were because their achievements did not arrive complete. If the
    /// sync is going to ask about one again, it is also among the ones left.
    pub incomplete: u32,
    /// How many of the incomplete ones the person does not want to hear about again.
    pub hidden: u32,
    /// Whether the sync asks about every game and has not ended.
    pub checking: bool,
    /// When the last sync ended. `None` if nobody knows.
    pub synced_at: Option<Timestamp>,
    /// When the last sync that asked about every game ended. `None` if nobody knows.
    pub checked_at: Option<Timestamp>,
}

impl SyncState {
    /// Whether [`Library::start_update`] asks about every game: either the last time was a day ago,
    /// or the sync that did it has not ended.
    pub fn next_is_a_check(&self, now: Timestamp) -> bool {
        self.checking || self.is_time_to_check(now)
    }

    fn is_time_to_check(&self, now: Timestamp) -> bool {
        // A date in the future says nothing: the clock was wrong then.
        self.checked_at
            .is_none_or(|at| !(0..BETWEEN_CHECKS).contains(&now.0.saturating_sub(at.0)))
    }
}

/// Which games a new sync asks about.
enum About {
    EveryGame,
    /// The ones that may have something new.
    WhatChanged {
        now: Timestamp,
    },
}

/// When a sync asks about a game.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    First = 1,
    /// It failed once, and this is its last chance.
    Last,
    /// It was already incomplete, so the sync can end without it.
    Again,
}

impl ToSql for Turn {
    fn to_sql(&self, target: Assign) -> rusqlite::Result<()> {
        (*self as u8).to_sql(target)
    }
}

/// How the sync before left a game that it did not finish with.
struct Left {
    playtime_minutes: Option<u32>,
    incomplete: bool,
    failures: u32,
    hidden: bool,
}

#[derive(Debug)]
pub enum Error {
    /// The file is a database of another program. It was not changed.
    NotALibrary,
    /// A newer version of the app saved the library. The file was not changed.
    TooNew,
    /// The achievements of a game decide its medal, so nobody else can give it one.
    HasAchievements,
    HasMedal,
    NoMedal,
    /// The date of the medal is exact, so it cannot be changed.
    DateFromStore,
    /// The library already has the games of another account of the store.
    OtherAccount,
    /// The store lists no games, which would take every game out of the library.
    NoGames,
    /// The list of achievements is empty, but the game already has some.
    AchievementsMissing,
    /// SQLite could not do it, or the file has something this version does not understand.
    Sqlite(rusqlite::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotALibrary => f.write_str("the file is a database of another program"),
            Self::TooNew => f.write_str("the library is from a newer version of the app"),
            Self::HasAchievements => f.write_str("the game has achievements"),
            Self::HasMedal => f.write_str("the game already has a medal"),
            Self::NoMedal => f.write_str("the game does not have a medal"),
            Self::DateFromStore => f.write_str("the store gave the date of the medal"),
            Self::OtherAccount => f.write_str("the library belongs to another account"),
            Self::NoGames => f.write_str("the list of games is empty"),
            Self::AchievementsMissing => f.write_str("the list of achievements is empty"),
            Self::Sqlite(error) => error.fmt(f),
        }
    }
}

impl error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// An open library. Each change is saved in the file before its function returns.
#[derive(Debug)]
pub struct Library {
    connection: Connection,
}

impl Library {
    /// Opens the library in a file, and updates it if it is from an older version. If there is no
    /// file, or it is empty, creates the library. The folder must exist.
    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::open_with(path, MIGRATIONS)
    }

    fn open_with(path: &Path, migrations: &[&str]) -> Result<Self, Error> {
        let mut connection = Connection::open(path)?;
        // Every transaction here reads and then writes. If two windows did that at the same time,
        // one would fail, so each one waits for its turn before it reads.
        connection.set_transaction_behavior(TransactionBehavior::Immediate);
        migrate(&mut connection, migrations)?;
        Ok(Self { connection })
    }

    /// Adds a game, or changes its name if it is already there. An empty name changes nothing, and a
    /// new game takes its id instead.
    pub fn save_game(&mut self, store: Store, store_id: &str, name: &str) -> Result<GameId, Error> {
        Ok(save_game(&self.connection, store, store_id, name)?)
    }

    /// Saves the achievements of a game, and gives it its medal if they are all unlocked. If none is
    /// missing, the game is no longer pinned.
    ///
    /// `all` must be the complete list. A medal is never taken away, so if the pending ones are left
    /// out, the game stays completed forever.
    ///
    /// An achievement that is not in the list was removed by the store, and only counts if it was
    /// unlocked. It counts again if it comes back.
    ///
    /// What was known is never lost: an unlocked achievement does not go back to pending, and what
    /// the store said about it once, such as its date or its description, is not forgotten. If the
    /// game has achievements, an empty list is an error.
    pub fn save_achievements(
        &mut self,
        game: GameId,
        all: &[Achievement],
        now: Timestamp,
    ) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        save_achievements(&transaction, game, all, now)?;
        transaction.commit()?;
        Ok(())
    }

    /// Starts a sync that asks about every game that the store lists.
    ///
    /// The games that are not in the list are marked as out of the library. The ones that were
    /// incomplete stay that way until they arrive.
    pub fn start_sync(
        &mut self,
        store: Store,
        account: &str,
        listed: &[ListedGame],
    ) -> Result<(), Error> {
        self.start(store, account, listed, About::EveryGame)
    }

    /// Starts a sync that only asks about the games that may have something new: the ones that
    /// changed, the ones that the sync before had left and the incomplete ones. The rest is the same
    /// as in [`Library::start_sync`].
    ///
    /// Once a day it asks about every game. If the sync that does it has not ended, this one
    /// continues it: starting it again each time could mean that it never ends.
    pub fn start_update(
        &mut self,
        store: Store,
        account: &str,
        listed: &[ListedGame],
        now: Timestamp,
    ) -> Result<(), Error> {
        self.start(store, account, listed, About::WhatChanged { now })
    }

    fn start(
        &mut self,
        store: Store,
        account: &str,
        listed: &[ListedGame],
        about: About,
    ) -> Result<(), Error> {
        if listed.is_empty() {
            return Err(Error::NoGames);
        }
        let transaction = self.connection.transaction()?;
        let state = sync_state(&transaction, store)?;
        if state.account.as_ref().is_some_and(|saved| saved != account) {
            return Err(Error::OtherAccount);
        }
        let every_game = match about {
            About::EveryGame => true,
            About::WhatChanged { now } => !state.checking && state.is_time_to_check(now),
        };

        let left = left_by_the_sync_before(&transaction, store)?;
        let known = known_hours(&transaction, store)?;
        let is_new = |hours: Option<u32>, known: Option<u32>| hours.is_some() && hours != known;
        let mut queue: Vec<_> = listed
            .iter()
            .filter_map(|game| {
                let hours = game.playtime_minutes;
                let left = left.get(&game.store_id);
                // The hours are saved with the achievements, so they say whether those are missing.
                let changed = known
                    .get(&game.store_id)
                    .is_none_or(|known| is_new(hours, *known));
                // If it failed and nothing happened since then, it can fail again. In the first
                // place it could stop every sync before the others arrive.
                let failures = left
                    .filter(|left| !is_new(hours, left.playtime_minutes))
                    .map_or(0, |left| left.failures);
                let (turn, place) = match left {
                    _ if changed && failures == 0 => (Turn::First, 0),
                    Some(left) if left.incomplete => (Turn::Again, u8::from(!changed)),
                    Some(_) if failures > 0 => (Turn::Last, 0),
                    Some(_) => (Turn::First, 1),
                    None if every_game => (Turn::First, 1),
                    None => return None,
                };
                Some((turn, place, failures, left, game))
            })
            .collect();
        queue.sort_by_key(|(turn, place, ..)| (*turn, *place));

        transaction.execute("DELETE FROM sync_queue WHERE store = ?1", [store])?;
        for (turn, _, failures, left, game) in queue {
            let details = &game.details;
            transaction.execute(
                // The name is shown while the game arrives, so it is never empty here.
                "INSERT INTO sync_queue (store, store_id, name, cover, playtime_minutes, program,
                     large_cover, developers, released_at, positive_reviews, reviews,
                     turn, failures, incomplete, hidden)
                 VALUES (?1, ?2, coalesce(
                     nullif(?3, ''),
                     (SELECT name FROM games WHERE store = ?1 AND store_id = ?2),
                     ?2
                 ), ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                (
                    store,
                    &game.store_id,
                    &game.name,
                    &game.cover,
                    game.playtime_minutes,
                    game.program,
                    &details.large_cover,
                    &details.developers,
                    details.released_at.map(|at| at.0),
                    details.reviews.map(|reviews| reviews.positive),
                    details.reviews.map(|reviews| reviews.count),
                    turn,
                    failures,
                    left.is_some_and(|left| left.incomplete),
                    left.is_some_and(|left| left.hidden),
                ),
            )?;
        }

        transaction.execute("UPDATE games SET in_library = 0 WHERE store = ?1", [store])?;
        for game in listed {
            let details = &game.details;
            transaction.execute(
                // What its page says does not wait for its achievements. Its hours do, because they
                // are how the next sync knows that the achievements did not arrive.
                "UPDATE games SET in_library = 1,
                     cover = coalesce(?3, cover),
                     large_cover = coalesce(?4, large_cover),
                     developers = coalesce(?5, developers),
                     released_at = coalesce(?6, released_at),
                     positive_reviews = coalesce(?7, positive_reviews),
                     reviews = coalesce(?8, reviews)
                 WHERE store = ?1 AND store_id = ?2",
                (
                    store,
                    &game.store_id,
                    &game.cover,
                    &details.large_cover,
                    &details.developers,
                    details.released_at.map(|at| at.0),
                    details.reviews.map(|reviews| reviews.positive),
                    details.reviews.map(|reviews| reviews.count),
                ),
            )?;
        }
        transaction.execute(
            "INSERT INTO accounts (store, store_id, listed, checking) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (store) DO UPDATE SET
                 listed = excluded.listed,
                 checking = max(checking, excluded.checking)",
            (store, account, listed.len() as i64, every_game),
        )?;
        if let About::WhatChanged { now } = about {
            // Maybe nothing changed.
            end_if_nothing_is_left(&transaction, store, now)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The next game of the sync, or `None` if it has none left. One that failed waits until the
    /// others have been asked about, and an incomplete one waits for the next sync.
    pub fn next_to_sync(&self, store: Store) -> Result<Option<ListedGame>, Error> {
        Ok(self
            .connection
            .query_one(
                "SELECT * FROM sync_queue
                 WHERE store = ?1 AND turn IS NOT NULL ORDER BY turn, failures, id LIMIT 1",
                [store],
                listed_game,
            )
            .optional()?)
    }

    /// The games that stayed as they were because their achievements did not arrive complete. One
    /// that is new is only here.
    pub fn incomplete_games(&self) -> Result<Vec<(Store, ListedGame)>, Error> {
        let mut statement = self
            .connection
            .prepare("SELECT * FROM sync_queue WHERE incomplete ORDER BY id")?;
        let games = statement.query_map([], |row| Ok((row.get("store")?, listed_game(row)?)))?;
        Ok(games.collect::<Result<_, _>>()?)
    }

    /// A game that the sync has not finished with, and whether it is incomplete.
    pub fn game_in_sync(
        &self,
        store: Store,
        store_id: &str,
    ) -> Result<Option<(ListedGame, bool)>, Error> {
        Ok(self
            .connection
            .query_one(
                "SELECT * FROM sync_queue WHERE store = ?1 AND store_id = ?2",
                (store, store_id),
                |row| Ok((listed_game(row)?, row.get("incomplete")?)),
            )
            .optional()?)
    }

    /// Saves a game of the sync with its achievements, and takes it off the ones left.
    ///
    /// `all` must be the complete list, as in [`Library::save_achievements`]. A program without
    /// achievements does not enter the library, but it is not taken out if it was already there.
    ///
    /// If none is left, the sync ends at `now`.
    pub fn finish_game(
        &mut self,
        store: Store,
        game: &ListedGame,
        all: &[Achievement],
        now: Timestamp,
    ) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        if !all.is_empty() || !game.program || has_game(&transaction, store, &game.store_id)? {
            let id = save_game(&transaction, store, &game.store_id, &game.name)?;
            let details = &game.details;
            transaction.execute(
                "UPDATE games SET playtime_minutes = coalesce(?2, playtime_minutes),
                     cover = coalesce(?3, cover),
                     large_cover = coalesce(?4, large_cover),
                     developers = coalesce(?5, developers),
                     released_at = coalesce(?6, released_at),
                     positive_reviews = coalesce(?7, positive_reviews),
                     reviews = coalesce(?8, reviews)
                 WHERE id = ?1",
                (
                    id.0,
                    game.playtime_minutes,
                    &game.cover,
                    &details.large_cover,
                    &details.developers,
                    details.released_at.map(|at| at.0),
                    details.reviews.map(|reviews| reviews.positive),
                    details.reviews.map(|reviews| reviews.count),
                ),
            )?;
            save_achievements(&transaction, id, all, now)?;
            transaction.execute(
                "DELETE FROM left_out WHERE store = ?1 AND store_id = ?2",
                (store, &game.store_id),
            )?;
        } else {
            transaction.execute(
                "INSERT INTO left_out (store, store_id, playtime_minutes) VALUES (?1, ?2, ?3)
                 ON CONFLICT (store, store_id) DO UPDATE SET
                     playtime_minutes = coalesce(excluded.playtime_minutes, playtime_minutes)",
                (store, &game.store_id, game.playtime_minutes),
            )?;
        }
        transaction.execute(
            "DELETE FROM sync_queue WHERE store = ?1 AND store_id = ?2",
            (store, &game.store_id),
        )?;
        end_if_nothing_is_left(&transaction, store, now)?;
        transaction.commit()?;
        Ok(())
    }

    /// Leaves a game of the sync as it was, until the next sync. If none is left, the sync ends at
    /// `now`.
    pub fn leave_incomplete(
        &mut self,
        store: Store,
        store_id: &str,
        now: Timestamp,
    ) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        transaction.execute(
            "UPDATE sync_queue SET incomplete = 1, turn = NULL, failures = 0
             WHERE store = ?1 AND store_id = ?2",
            (store, store_id),
        )?;
        end_if_nothing_is_left(&transaction, store, now)?;
        transaction.commit()?;
        Ok(())
    }

    /// The store failed when it was asked about a game. The first time, the game waits until the
    /// sync has asked about the others. The second time it stays incomplete, as in
    /// [`Library::leave_incomplete`]. Returns whether it did.
    pub fn leave_failed(
        &mut self,
        store: Store,
        store_id: &str,
        now: Timestamp,
    ) -> Result<bool, Error> {
        let transaction = self.connection.transaction()?;
        let is_incomplete = transaction.query_one(
            "UPDATE sync_queue SET
                 failures = failures + 1,
                 incomplete = max(incomplete, turn <> ?3),
                 turn = iif(turn = ?3, ?4, NULL)
             WHERE store = ?1 AND store_id = ?2
             RETURNING turn IS NULL",
            (store, store_id, Turn::First, Turn::Last),
            |row| row.get(0),
        )?;
        end_if_nothing_is_left(&transaction, store, now)?;
        transaction.commit()?;
        Ok(is_incomplete)
    }

    /// Ends the sync at `now` if the only games that are left were already incomplete before it, and
    /// leaves them that way. Returns whether it did.
    pub fn end_without_the_incomplete(
        &mut self,
        store: Store,
        now: Timestamp,
    ) -> Result<bool, Error> {
        let transaction = self.connection.transaction()?;
        let has_others: bool = transaction.query_one(
            "SELECT EXISTS (SELECT 1 FROM sync_queue WHERE store = ?1 AND turn <> ?2)",
            (store, Turn::Again),
            |row| row.get(0),
        )?;
        if has_others {
            return Ok(false);
        }
        transaction.execute(
            "UPDATE sync_queue SET turn = NULL WHERE store = ?1",
            [store],
        )?;
        end_if_nothing_is_left(&transaction, store, now)?;
        transaction.commit()?;
        Ok(true)
    }

    /// The person does not want to hear again that these games are incomplete. One that arrives and
    /// is incomplete later counts as a new one.
    pub fn hide_incomplete(&mut self, store: Store, games: &[String]) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        for game in games {
            transaction.execute(
                "UPDATE sync_queue SET hidden = 1
                 WHERE store = ?1 AND store_id = ?2 AND incomplete",
                (store, game),
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn sync_state(&self, store: Store) -> Result<SyncState, Error> {
        Ok(sync_state(&self.connection, store)?)
    }

    /// Gives a medal to a game without achievements, on the date the person says.
    pub fn mark_completed(&mut self, game: GameId, at: Timestamp) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        if !achievements(&transaction, game)?.is_empty() {
            return Err(Error::HasAchievements);
        }
        if medal(&transaction, game)?.is_some() {
            return Err(Error::HasMedal);
        }
        save_medal(&transaction, game, Medal::from_person(at))?;
        transaction.commit()?;
        Ok(())
    }

    /// Changes the date of a medal to the one the person says, or confirms the one it has.
    pub fn set_medal_date(&mut self, game: GameId, at: Timestamp) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        match medal(&transaction, game)?.map(|medal| medal.date_source) {
            None => return Err(Error::NoMedal),
            Some(DateSource::Store) => return Err(Error::DateFromStore),
            Some(DateSource::App | DateSource::Person) => {}
        }
        save_medal(&transaction, game, Medal::from_person(at))?;
        transaction.commit()?;
        Ok(())
    }

    /// Every game, in the order they were added. Of the achievements that the store removed, it only
    /// counts the unlocked ones.
    pub fn games(&self) -> Result<Vec<Game>, Error> {
        Ok(games(&self.connection, "true", [])?)
    }

    /// One game, as in [`Library::games`].
    pub fn game(&self, store: Store, store_id: &str) -> Result<Option<Game>, Error> {
        let filter = "games.store = ?1 AND games.store_id = ?2";
        Ok(games(&self.connection, filter, (store, store_id))?.pop())
    }

    /// Pins a game after the others, if it has something missing. One that is already pinned stays in
    /// its place.
    pub fn pin(&mut self, store: Store, store_id: &str) -> Result<(), Error> {
        // A sync can complete the game while the person looks at it.
        self.connection.execute(
            "INSERT INTO pinned_games (game_id)
             SELECT id FROM games
             WHERE store = ?1 AND store_id = ?2 AND EXISTS (
                 SELECT 1 FROM achievements
                 WHERE game_id = games.id AND NOT unlocked AND NOT removed
             )
             ON CONFLICT (game_id) DO NOTHING",
            (store, store_id),
        )?;
        Ok(())
    }

    pub fn unpin(&mut self, store: Store, store_id: &str) -> Result<(), Error> {
        self.connection.execute(
            "DELETE FROM pinned_games WHERE game_id =
                 (SELECT id FROM games WHERE store = ?1 AND store_id = ?2)",
            (store, store_id),
        )?;
        Ok(())
    }

    /// The pinned games with their achievements, in the order in which they were pinned.
    pub(crate) fn pinned_games(&self) -> Result<Vec<(Game, Vec<Achievement>)>, Error> {
        self.at_one_moment(|library| {
            let connection = &library.connection;
            let pinned: Vec<i64> = connection
                .prepare("SELECT game_id FROM pinned_games ORDER BY place")?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let mut all = Vec::new();
            for id in pinned {
                for game in games(connection, "games.id = ?1", [id])? {
                    let achievements = achievements(connection, game.id)?;
                    all.push((game, achievements));
                }
            }
            Ok(all)
        })
    }

    /// The colors of the app. If this version does not know the ones that are saved, they are the
    /// ones of the system.
    pub fn theme(&self) -> Result<Theme, Error> {
        let saved: Option<Option<Theme>> = self
            .connection
            .query_one(
                "SELECT value FROM settings WHERE name = 'theme'",
                [],
                |row| Ok(Theme::column_result(row.get_ref("value")?).ok()),
            )
            .optional()?;
        Ok(saved.flatten().unwrap_or(Theme::System))
    }

    pub fn save_theme(&mut self, theme: Theme) -> Result<(), Error> {
        self.save_setting("theme", theme)
    }

    /// Whether the app syncs on its own. It does until the person says otherwise.
    pub fn syncs_on_its_own(&self) -> Result<bool, Error> {
        self.is_on("automatic sync")
    }

    pub fn save_syncs_on_its_own(&mut self, is_on: bool) -> Result<(), Error> {
        self.save_on("automatic sync", is_on)
    }

    /// Whether the app asks a store for anything. It does until the person says otherwise.
    pub fn uses(&self, store: Store) -> Result<bool, Error> {
        self.is_on(use_of(store))
    }

    pub fn save_uses(&mut self, store: Store, is_on: bool) -> Result<(), Error> {
        self.save_on(use_of(store), is_on)
    }

    /// Whether the menu is open, and not only a strip with its icons. It is until the person closes
    /// it.
    pub fn menu_is_open(&self) -> Result<bool, Error> {
        self.is_on("open menu")
    }

    pub fn save_menu_is_open(&mut self, is_open: bool) -> Result<(), Error> {
        self.save_on("open menu", is_open)
    }

    /// If this version does not know what is saved, it is on, as when nothing is.
    fn is_on(&self, name: &str) -> Result<bool, Error> {
        Ok(self.connection.query_one(
            "SELECT NOT EXISTS (SELECT 1 FROM settings WHERE name = ?1 AND value = 'off')",
            [name],
            |row| row.get(0),
        )?)
    }

    fn save_on(&mut self, name: &str, is_on: bool) -> Result<(), Error> {
        self.save_setting(name, if is_on { "on" } else { "off" })
    }

    fn save_setting(&mut self, name: &str, value: impl ToSql) -> Result<(), Error> {
        self.connection.execute(
            "INSERT INTO settings (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            (name, value),
        )?;
        Ok(())
    }

    /// The achievements of a game, in the order they were added. Of the ones that the store removed,
    /// it only has the unlocked ones.
    pub fn achievements(&self, game: GameId) -> Result<Vec<Achievement>, Error> {
        Ok(achievements(&self.connection, game)?)
    }

    /// The achievements of every game, as in [`Library::achievements`]. It is many times faster than
    /// asking for the ones of each game.
    pub(crate) fn all_achievements(&self) -> Result<Vec<(GameId, Achievement)>, Error> {
        let mut statement = self.connection.prepare(&select_achievements("true"))?;
        let all = statement.query_map([], |row| {
            Ok((GameId(row.get("game_id")?), achievement(row)?))
        })?;
        Ok(all.collect::<Result<_, _>>()?)
    }

    /// Reads several things as they are at the same moment, even if another connection saves
    /// something meanwhile. That one waits until this ends.
    pub(crate) fn at_one_moment<T>(
        &self,
        read: impl FnOnce(&Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        // It is not like the others, which wait for their turn to write.
        let deferred = TransactionBehavior::Deferred;
        let _transaction = Transaction::new_unchecked(&self.connection, deferred)?;
        read(self)
    }
}

/// Runs the migrations a library is missing. If one fails, the library stays in the version before
/// it.
fn migrate(connection: &mut Connection, migrations: &[&str]) -> Result<(), Error> {
    let current = version(&connection.transaction_with_behavior(TransactionBehavior::Deferred)?)?;
    for (next, migration) in (1..).zip(migrations).skip(current as usize) {
        let transaction = connection.transaction()?;
        // Another window may have run it while this one waited for its turn.
        if version(&transaction)? < next {
            transaction.execute_batch(migration)?;
            transaction.pragma_update(None, "user_version", next)?;
            transaction.commit()?;
        }
    }

    // It is read again because that window may also be a newer version of the app.
    let current = version(&connection.transaction_with_behavior(TransactionBehavior::Deferred)?)?;
    if current as usize > migrations.len() {
        return Err(Error::TooNew);
    }
    Ok(())
}

/// The version of a library, which is 0 if the file has nothing yet.
///
/// It needs a transaction so that everything it reads is from the same moment. Otherwise, a library
/// that another window is creating could look like the database of another program.
fn version(transaction: &Transaction<'_>) -> Result<u32, Error> {
    let mark: i32 = transaction.pragma_query_one(None, "application_id")?;
    if mark == APPLICATION_ID {
        return Ok(transaction.pragma_query_one(None, "user_version")?);
    }

    let version: i32 = transaction.pragma_query_one(None, "user_version")?;
    let has_nothing: bool = transaction.query_one(
        "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema)",
        [],
        |row| row.get(0),
    )?;
    if mark == 0 && version == 0 && has_nothing {
        Ok(0)
    } else {
        Err(Error::NotALibrary)
    }
}

/// The medal to save after the achievements of a game change, or `None` to leave it as it is.
fn earned_medal(
    current: Option<Medal>,
    achievements: &[Achievement],
    now: Timestamp,
) -> Option<Medal> {
    let unlocked: Vec<Option<Timestamp>> = achievements
        .iter()
        .filter_map(|achievement| match achievement.progress {
            Progress::Pending => None,
            Progress::Unlocked { at } => Some(at),
        })
        .collect();
    // `None` if one of them has no date.
    let dates: Option<Vec<Timestamp>> = unlocked.iter().copied().collect();

    match (current, dates) {
        (None, _) if unlocked.len() < achievements.len() => None,
        // A game without achievements has no latest date, so it gets no medal here.
        (None, Some(dates)) => dates.into_iter().max().map(Medal::from_store),
        (None, None) => Some(Medal {
            awarded_at: now,
            date_source: DateSource::App,
        }),
        // The dates arrived after the achievements did. Whatever was unlocked after the medal was
        // not needed for it.
        (Some(medal), Some(dates)) if medal.date_source == DateSource::App => dates
            .into_iter()
            .filter(|date| *date <= medal.awarded_at)
            .max()
            .map(Medal::from_store),
        (Some(_), _) => None,
    }
}

fn use_of(store: Store) -> &'static str {
    match store {
        Store::Steam => "use steam",
        Store::Xbox => "use xbox",
    }
}

fn sync_state(connection: &Connection, store: Store) -> rusqlite::Result<SyncState> {
    let account = connection
        .query_one("SELECT * FROM accounts WHERE store = ?1", [store], |row| {
            let time =
                |name| Ok::<_, rusqlite::Error>(row.get::<_, Option<_>>(name)?.map(Timestamp));
            Ok(SyncState {
                account: row.get("store_id")?,
                total: row.get("listed")?,
                checking: row.get("checking")?,
                synced_at: time("synced_at")?,
                checked_at: time("checked_at")?,
                ..SyncState::default()
            })
        })
        .optional()?;
    connection.query_one(
        "SELECT count(turn) AS left_to_sync,
             count(*) FILTER (WHERE incomplete) AS incomplete,
             count(*) FILTER (WHERE incomplete AND hidden) AS hidden
         FROM sync_queue WHERE store = ?1",
        [store],
        |row| {
            Ok(SyncState {
                left: row.get("left_to_sync")?,
                incomplete: row.get("incomplete")?,
                hidden: row.get("hidden")?,
                ..account.unwrap_or_default()
            })
        },
    )
}

/// The games of the sync before, by the id of each one.
fn left_by_the_sync_before(
    connection: &Connection,
    store: Store,
) -> rusqlite::Result<HashMap<String, Left>> {
    connection
        .prepare(
            "SELECT store_id, playtime_minutes, incomplete, failures, hidden
             FROM sync_queue WHERE store = ?1",
        )?
        .query_map([store], |row| {
            let left = Left {
                playtime_minutes: row.get("playtime_minutes")?,
                incomplete: row.get("incomplete")?,
                failures: row.get("failures")?,
                hidden: row.get("hidden")?,
            };
            Ok((row.get("store_id")?, left))
        })?
        .collect()
}

/// The hours that each game had the last time that its achievements arrived. One that left the store
/// is not here, so it counts as new if it comes back.
fn known_hours(
    connection: &Connection,
    store: Store,
) -> rusqlite::Result<HashMap<String, Option<u32>>> {
    connection
        .prepare(
            "SELECT store_id, playtime_minutes FROM games WHERE store = ?1 AND in_library
             UNION ALL
             SELECT store_id, playtime_minutes FROM left_out WHERE store = ?1",
        )?
        .query_map([store], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// Remembers when a sync ends. It goes with what takes the last game off the ones left, so nobody
/// finds a sync that has nothing left and did not end.
fn end_if_nothing_is_left(
    transaction: &Transaction<'_>,
    store: Store,
    now: Timestamp,
) -> rusqlite::Result<()> {
    transaction.execute(
        "UPDATE accounts SET
             synced_at = ?2, checked_at = iif(checking, ?2, checked_at), checking = 0
         WHERE store = ?1
             AND NOT EXISTS (SELECT 1 FROM sync_queue WHERE store = ?1 AND turn IS NOT NULL)",
        (store, now.0),
    )?;
    Ok(())
}

/// The games that meet a condition, in the order they were added.
fn games(
    connection: &Connection,
    condition: &str,
    values: impl Params,
) -> rusqlite::Result<Vec<Game>> {
    connection
        .prepare(&format!(
            "SELECT games.*, medals.awarded_at, medals.date_source,
                 count(achievements.id) AS achievements,
                 count(achievements.id) FILTER (WHERE achievements.unlocked) AS unlocked
             FROM games
             LEFT JOIN medals ON medals.game_id = games.id
             LEFT JOIN achievements ON achievements.game_id = games.id
                 AND (achievements.unlocked OR NOT achievements.removed)
             WHERE {condition}
             GROUP BY games.id
             ORDER BY games.id"
        ))?
        .query_map(values, |row| {
            Ok(Game {
                id: GameId(row.get("id")?),
                store: row.get("store")?,
                store_id: row.get("store_id")?,
                name: row.get("name")?,
                cover: row.get("cover")?,
                playtime_minutes: row.get("playtime_minutes")?,
                in_library: row.get("in_library")?,
                medal: match row.get("awarded_at")? {
                    Some(at) => Some(Medal {
                        awarded_at: Timestamp(at),
                        date_source: row.get("date_source")?,
                    }),
                    None => None,
                },
                achievements: row.get("achievements")?,
                unlocked: row.get("unlocked")?,
                details: details(row)?,
            })
        })?
        .collect()
}

/// What the page of a game says, from a row of `games` or of `sync_queue`.
fn details(row: &Row<'_>) -> rusqlite::Result<Details> {
    let positive: Option<u8> = row.get("positive_reviews")?;
    let count: Option<u32> = row.get("reviews")?;
    Ok(Details {
        large_cover: row.get("large_cover")?,
        developers: row.get("developers")?,
        released_at: row.get::<_, Option<_>>("released_at")?.map(Timestamp),
        reviews: positive
            .zip(count)
            .map(|(positive, count)| Reviews { positive, count }),
    })
}

fn listed_game(row: &Row<'_>) -> rusqlite::Result<ListedGame> {
    Ok(ListedGame {
        store_id: row.get("store_id")?,
        name: row.get("name")?,
        cover: row.get("cover")?,
        playtime_minutes: row.get("playtime_minutes")?,
        program: row.get("program")?,
        details: details(row)?,
    })
}

fn has_game(connection: &Connection, store: Store, store_id: &str) -> rusqlite::Result<bool> {
    connection.query_one(
        "SELECT EXISTS (SELECT 1 FROM games WHERE store = ?1 AND store_id = ?2)",
        (store, store_id),
        |row| row.get(0),
    )
}

fn save_game(
    connection: &Connection,
    store: Store,
    store_id: &str,
    name: &str,
) -> rusqlite::Result<GameId> {
    // Not `query_row`: it stops at the first row and ignores an error that comes after it, such as
    // a full disk.
    let id = connection.query_one(
        "INSERT INTO games (store, store_id, name) VALUES (?1, ?2, coalesce(nullif(?3, ''), ?2))
         ON CONFLICT (store, store_id) DO UPDATE SET name = coalesce(nullif(?3, ''), name)
         RETURNING id",
        (store, store_id, name),
        |row| row.get(0),
    )?;
    Ok(GameId(id))
}

/// It takes a transaction because, if it fails halfway, what it did must be undone.
fn save_achievements(
    transaction: &Transaction<'_>,
    game: GameId,
    all: &[Achievement],
    now: Timestamp,
) -> Result<(), Error> {
    // The ones in the list lose the mark below.
    let known = transaction.execute(
        "UPDATE achievements SET removed = 1 WHERE game_id = ?1",
        [game.0],
    )?;
    if all.is_empty() && known > 0 {
        return Err(Error::AchievementsMissing);
    }
    for achievement in all {
        let (unlocked, at) = match achievement.progress {
            Progress::Pending => (false, None),
            Progress::Unlocked { at } => (true, at),
        };
        transaction.execute(
            "INSERT INTO achievements (game_id, store_id, name, description, unlocked, unlocked_at,
                 icon, secret, rarity)
             VALUES (?1, ?2, coalesce(nullif(?3, ''), ?2), ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (game_id, store_id) DO UPDATE SET
                 name = coalesce(nullif(?3, ''), name),
                 description = coalesce(excluded.description, description),
                 icon = coalesce(excluded.icon, icon),
                 secret = coalesce(excluded.secret, secret),
                 rarity = coalesce(excluded.rarity, rarity),
                 unlocked = max(unlocked, excluded.unlocked),
                 unlocked_at = coalesce(excluded.unlocked_at, unlocked_at),
                 removed = 0",
            (
                game.0,
                &achievement.store_id,
                &achievement.name,
                &achievement.description,
                unlocked,
                at.map(|at| at.0),
                &achievement.icon,
                achievement.secret,
                achievement.rarity,
            ),
        )?;
    }
    let saved = achievements(transaction, game)?;
    if let Some(medal) = earned_medal(medal(transaction, game)?, &saved, now) {
        save_medal(transaction, game, medal)?;
    }
    // Not the medal: one that the person already had does not say that nothing is missing now.
    if !saved.iter().any(|one| one.progress == Progress::Pending) {
        transaction.execute("DELETE FROM pinned_games WHERE game_id = ?1", [game.0])?;
    }
    Ok(())
}

fn achievements(connection: &Connection, game: GameId) -> rusqlite::Result<Vec<Achievement>> {
    connection
        .prepare(&select_achievements("game_id = ?1"))?
        .query_map([game.0], achievement)?
        .collect()
}

/// Of the ones that the store removed, it only has the unlocked ones.
fn select_achievements(condition: &str) -> String {
    format!(
        "SELECT game_id, store_id, name, description, icon, secret, rarity, unlocked, unlocked_at
         FROM achievements
         WHERE {condition} AND (unlocked OR NOT removed) ORDER BY id"
    )
}

fn achievement(row: &Row<'_>) -> rusqlite::Result<Achievement> {
    Ok(Achievement {
        store_id: row.get("store_id")?,
        name: row.get("name")?,
        description: row.get("description")?,
        icon: row.get("icon")?,
        secret: row.get("secret")?,
        rarity: row.get("rarity")?,
        progress: if row.get("unlocked")? {
            Progress::Unlocked {
                at: row.get::<_, Option<_>>("unlocked_at")?.map(Timestamp),
            }
        } else {
            Progress::Pending
        },
    })
}

fn medal(connection: &Connection, game: GameId) -> rusqlite::Result<Option<Medal>> {
    connection
        .query_one(
            "SELECT awarded_at, date_source FROM medals WHERE game_id = ?1",
            [game.0],
            |row| {
                Ok(Medal {
                    awarded_at: Timestamp(row.get("awarded_at")?),
                    date_source: row.get("date_source")?,
                })
            },
        )
        .optional()
}

fn save_medal(connection: &Connection, game: GameId, medal: Medal) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO medals (game_id, awarded_at, date_source) VALUES (?1, ?2, ?3)
         ON CONFLICT (game_id) DO UPDATE SET
             awarded_at = excluded.awarded_at,
             date_source = excluded.date_source",
        (game.0, medal.awarded_at.0, medal.date_source),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::mpsc, thread, time::Duration};

    use tempfile::TempDir;

    use super::*;

    // These tests add a migration to the real ones, so they keep working when there are more.

    /// A library of the current version with a medal in it, and what it has.
    fn library(folder: &TempDir) -> (PathBuf, Vec<Game>) {
        let file = folder.path().join("library.db");
        let mut library = Library::open(&file).unwrap();
        let game = library.save_game(Store::Steam, "10", "Pond").unwrap();
        library
            .mark_completed(game, Timestamp(1_700_000_000))
            .unwrap();
        let games = library.games().unwrap();
        (file, games)
    }

    fn version(library: &Library) -> usize {
        let version: u32 = library
            .connection
            .pragma_query_one(None, "user_version")
            .unwrap();
        version as usize
    }

    #[test]
    fn a_library_keeps_its_mark() {
        let folder = tempfile::tempdir().unwrap();
        let (file, _) = library(&folder);

        // Without going through `Library`, which would not open a file without the mark.
        let mark = || -> i32 {
            Connection::open(&file)
                .unwrap()
                .pragma_query_one(None, "application_id")
                .unwrap()
        };
        assert_eq!(mark(), APPLICATION_ID);
        Library::open(&file).unwrap();
        assert_eq!(mark(), APPLICATION_ID);
    }

    #[test]
    fn an_older_library_is_updated_and_keeps_its_data() {
        let folder = tempfile::tempdir().unwrap();
        let (file, games) = library(&folder);
        let migrations = [MIGRATIONS, &["ALTER TABLE games ADD COLUMN test TEXT;"]].concat();

        // The second time there is nothing left to run.
        for _ in 0..2 {
            let library = Library::open_with(&file, &migrations).unwrap();
            assert_eq!(version(&library), MIGRATIONS.len() + 1);
            assert_eq!(library.games().unwrap(), games);
            library
                .connection
                .execute("UPDATE games SET test = 'new'", [])
                .expect("the column was added");
        }
    }

    #[test]
    fn an_update_that_fails_halfway_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let (file, games) = library(&folder);
        let fails_at_the_end =
            "ALTER TABLE games ADD COLUMN test TEXT; DELETE FROM medals; DELETE FROM nowhere;";
        let migrations = [MIGRATIONS, &[fails_at_the_end]].concat();

        let error = Library::open_with(&file, &migrations).expect_err("the last migration fails");
        assert!(error.to_string().contains("nowhere"), "{error}");

        let library = Library::open(&file).unwrap();
        assert_eq!(version(&library), MIGRATIONS.len());
        assert_eq!(library.games().unwrap(), games);
        library
            .connection
            .execute("UPDATE games SET test = 'new'", [])
            .expect_err("the column was not added");
    }

    #[test]
    fn what_is_read_at_one_moment_does_not_change() {
        let folder = tempfile::tempdir().unwrap();
        let (file, before) = library(&folder);
        let library = Library::open(&file).unwrap();
        let mut other = Library::open(&file).unwrap();

        let (saved, wait) = mpsc::channel();
        let mut saving = None;
        let (first, second) = library
            .at_one_moment(|library| {
                let first = library.games()?;
                saving = Some(thread::spawn(move || {
                    other.save_game(Store::Steam, "20", "Lake").unwrap();
                    // Nobody listens if it had to wait.
                    let _ = saved.send(());
                }));
                // It is enough to save a game when nothing stops it.
                let _ = wait.recv_timeout(Duration::from_millis(300));
                Ok((first, library.games()?))
            })
            .unwrap();
        assert_eq!((&first, &second), (&before, &before));

        // It only had to wait.
        saving.unwrap().join().unwrap();
        assert_eq!(library.games().unwrap().len(), 2);
    }
}
