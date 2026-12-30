//! The games, achievements and medals saved on this computer.

use std::{error, fmt, path::Path};

use rusqlite::{
    Connection, OptionalExtension, ToSql, Transaction, TransactionBehavior,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, ValueRef},
};

/// Each one takes the library to its next version: the first one to version 1, and so on. Someone
/// may have already run the ones in `main`, so those are never edited.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_library.sql")];

/// The `application_id` of a library, which tells it apart from the database of another program.
/// It is "Toad" in ASCII, and the first migration writes it.
const APPLICATION_ID: i32 = 0x546F_6164;

/// An enum saved as text. Any other text in the file is an error when it is read.
macro_rules! saved_as_text {
    ($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident => $text:literal,)+ }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub medal: Option<Medal>,
    /// How many achievements it has.
    pub achievements: u32,
    /// How many of them are unlocked.
    pub unlocked: u32,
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
    pub name: String,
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

    /// Adds a game, or changes its name if it is already there.
    pub fn save_game(&mut self, store: Store, store_id: &str, name: &str) -> Result<GameId, Error> {
        // Not `query_row`: it stops at the first row and ignores an error that comes after it, such
        // as a full disk.
        let id = self.connection.query_one(
            "INSERT INTO games (store, store_id, name) VALUES (?1, ?2, ?3)
             ON CONFLICT (store, store_id) DO UPDATE SET name = excluded.name
             RETURNING id",
            (store, store_id, name),
            |row| row.get(0),
        )?;
        Ok(GameId(id))
    }

    /// Saves the achievements of a game, and gives it its medal if they are all unlocked.
    ///
    /// `all` must be the complete list. A medal is never taken away, so if the pending ones are left
    /// out the first time, the game stays completed forever.
    ///
    /// What was known is never lost: an unlocked achievement does not go back to pending, a date is
    /// not forgotten, and an achievement that is not in the list stays as it was.
    pub fn save_achievements(
        &mut self,
        game: GameId,
        all: &[Achievement],
        now: Timestamp,
    ) -> Result<(), Error> {
        let transaction = self.connection.transaction()?;
        for achievement in all {
            let (unlocked, at) = match achievement.progress {
                Progress::Pending => (false, None),
                Progress::Unlocked { at } => (true, at),
            };
            transaction.execute(
                "INSERT INTO achievements (game_id, store_id, name, unlocked, unlocked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (game_id, store_id) DO UPDATE SET
                     name = excluded.name,
                     unlocked = max(unlocked, excluded.unlocked),
                     unlocked_at = coalesce(excluded.unlocked_at, unlocked_at)",
                (
                    game.0,
                    &achievement.store_id,
                    &achievement.name,
                    unlocked,
                    at.map(|at| at.0),
                ),
            )?;
        }
        let saved = achievements(&transaction, game)?;
        if let Some(medal) = earned_medal(medal(&transaction, game)?, &saved, now) {
            save_medal(&transaction, game, medal)?;
        }
        transaction.commit()?;
        Ok(())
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

    /// Every game, in the order they were added.
    pub fn games(&self) -> Result<Vec<Game>, Error> {
        let mut statement = self.connection.prepare(
            "SELECT games.id, games.store, games.store_id, games.name,
                 medals.awarded_at, medals.date_source,
                 count(achievements.id) AS achievements,
                 count(achievements.id) FILTER (WHERE achievements.unlocked) AS unlocked
             FROM games
             LEFT JOIN medals ON medals.game_id = games.id
             LEFT JOIN achievements ON achievements.game_id = games.id
             GROUP BY games.id
             ORDER BY games.id",
        )?;
        let games = statement.query_map([], |row| {
            Ok(Game {
                id: GameId(row.get("id")?),
                store: row.get("store")?,
                store_id: row.get("store_id")?,
                name: row.get("name")?,
                medal: match row.get("awarded_at")? {
                    Some(at) => Some(Medal {
                        awarded_at: Timestamp(at),
                        date_source: row.get("date_source")?,
                    }),
                    None => None,
                },
                achievements: row.get("achievements")?,
                unlocked: row.get("unlocked")?,
            })
        })?;
        Ok(games.collect::<Result<_, _>>()?)
    }

    /// The achievements of a game, in the order they were added.
    pub fn achievements(&self, game: GameId) -> Result<Vec<Achievement>, Error> {
        Ok(achievements(&self.connection, game)?)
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

fn achievements(connection: &Connection, game: GameId) -> rusqlite::Result<Vec<Achievement>> {
    connection
        .prepare(
            "SELECT store_id, name, unlocked, unlocked_at FROM achievements
             WHERE game_id = ?1 ORDER BY id",
        )?
        .query_map([game.0], |row| {
            Ok(Achievement {
                store_id: row.get("store_id")?,
                name: row.get("name")?,
                progress: if row.get("unlocked")? {
                    Progress::Unlocked {
                        at: row.get::<_, Option<_>>("unlocked_at")?.map(Timestamp),
                    }
                } else {
                    Progress::Pending
                },
            })
        })?
        .collect()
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
    use std::path::PathBuf;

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
}
