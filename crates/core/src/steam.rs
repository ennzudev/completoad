//! What Steam knows about a person: their games, hours and achievements.
//!
//! The key of the person only leaves this computer in a header of the calls that need it. No error
//! says more than the name of the call and the status of the answer.

mod identity;
mod language;
mod sync;
mod transport;

use std::{
    collections::{HashMap, HashSet},
    error, fmt,
    time::Duration,
};

use serde::{
    Deserialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Value, json};

use crate::library::{
    self, Achievement, Details, Library, ListedGame, Progress as State, Reviews, Store, Timestamp,
};

pub use identity::{Key, Profile};
pub use language::steam_language;
pub use sync::{Finished, Progress};
pub use transport::{Failure, Http, Request, Response, Transport};

/// How long each pause lasts when Steam asks for one and does not say how long.
const PAUSES: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(45),
];

/// If Steam asks for more than this, it is better to leave the rest for later.
const LONGEST_PAUSE: Duration = Duration::from_secs(120);

const RETRY_AFTER: Duration = Duration::from_secs(5);

/// How many games fit in one call to the page of each one.
const PAGES_IN_A_CALL: usize = 200;

/// The `type` of a program that is not a game, such as Wallpaper Engine.
const PROGRAM: u32 = 6;

/// The result of `GetGameAchievements` when there is a list.
const HAS_ACHIEVEMENTS: u32 = 1;

/// The result of `GetGameAchievements` when the game has no achievements.
const NO_ACHIEVEMENTS: u32 = 42;

/// Why it needs to wait before it continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Steam asked for a pause.
    Pause(Duration),
    /// Steam failed, and it will try again.
    Retry(Duration),
}

impl Wait {
    pub fn duration(self) -> Duration {
        match self {
            Self::Pause(duration) | Self::Retry(duration) => duration,
        }
    }
}

/// Why it stopped. What was saved until then stays saved.
#[derive(Debug)]
pub enum Error {
    KeyRejected {
        call: &'static str,
        status: u16,
    },
    /// The profile does not let anyone see its games.
    ProfilePrivate,
    ProfileNotFound,
    /// There is no connection.
    Offline {
        call: &'static str,
    },
    /// Steam does not take more calls for now.
    Busy {
        call: &'static str,
    },
    /// The answer is an error of Steam, or something this version does not understand.
    Unexpected {
        call: &'static str,
        status: u16,
    },
    /// The answer did not arrive, or not in time.
    NoAnswer {
        call: &'static str,
    },
    Library(library::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyRejected { call, status } | Self::Unexpected { call, status } => {
                write!(f, "{call} answered {status}")
            }
            Self::ProfilePrivate => f.write_str("the profile does not show its games"),
            Self::ProfileNotFound => f.write_str("the profile does not exist"),
            Self::Offline { call } => write!(f, "{call} could not reach Steam"),
            Self::Busy { call } => write!(f, "{call} has to wait"),
            Self::NoAnswer { call } => write!(f, "{call} did not answer"),
            Self::Library(error) => error.fmt(f),
        }
    }
}

impl error::Error for Error {}

impl Error {
    /// Whether it can be only about the game that it was asked about, and another one can work.
    fn is_about_a_game(&self) -> bool {
        match self {
            Self::ProfilePrivate | Self::Unexpected { .. } | Self::NoAnswer { .. } => true,
            Self::KeyRejected { .. }
            | Self::ProfileNotFound
            | Self::Offline { .. }
            | Self::Busy { .. }
            | Self::Library(_) => false,
        }
    }
}

impl From<library::Error> for Error {
    fn from(error: library::Error) -> Self {
        Self::Library(error)
    }
}

/// Talks to Steam with the key of a person. It makes one call at a time.
pub struct Steam<'a> {
    transport: &'a dyn Transport,
    key: &'a Key,
    language: &'static str,
    wait: &'a dyn Fn(Wait),
}

impl<'a> Steam<'a> {
    /// The names arrive in the language of the tag, such as `es`. `wait` must not return until the
    /// time it is given has passed.
    pub fn new(
        transport: &'a dyn Transport,
        key: &'a Key,
        tag: &str,
        wait: &'a dyn Fn(Wait),
    ) -> Self {
        Self {
            transport,
            key,
            language: steam_language(tag),
            wait,
        }
    }

    /// The SteamID64 of a profile. It fails if the library already has the games of another account.
    /// It changes nothing, so it also serves to check the key.
    pub fn find_account(&self, library: &Library, profile: &Profile) -> Result<String, Error> {
        let account = match profile {
            Profile::Id(id) => self.existing_account(id)?,
            Profile::Name(name) => self.named_account(name)?,
        };
        match library.sync_state(Store::Steam)?.account {
            Some(saved) if saved != account => Err(library::Error::OtherAccount.into()),
            _ => Ok(account),
        }
    }

    fn named_account(&self, name: &str) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Found {
            success: u32,
            steamid: Option<String>,
        }

        let call = Call::private("ISteamUser/ResolveVanityURL/v1");
        let response = self.send(call, vec![("vanityurl", name.to_owned())])?;
        let Envelope::<Found> { response: found } = call.read(&response)?;
        match (found.success, found.steamid) {
            (1, Some(id)) if identity::is_steam_id(&id) => Ok(id),
            (42, _) => Err(Error::ProfileNotFound),
            _ => Err(call.unexpected(&response)),
        }
    }

    fn existing_account(&self, id: &str) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Found {
            players: Vec<IgnoredAny>,
        }

        let call = Call::private("ISteamUser/GetPlayerSummaries/v2");
        let response = self.send(call, vec![("steamids", id.to_owned())])?;
        let Envelope::<Found> { response: found } = call.read(&response)?;
        if found.players.is_empty() {
            return Err(Error::ProfileNotFound);
        }
        Ok(id.to_owned())
    }

    /// Every game of an account, including the free ones that were played.
    fn games(&self, account: &str) -> Result<Vec<ListedGame>, Error> {
        #[derive(Deserialize)]
        struct Owned {
            #[serde(default)]
            game_count: usize,
            #[serde(default)]
            games: Vec<Game>,
        }
        #[derive(Deserialize)]
        struct Game {
            appid: u32,
            name: Option<String>,
            playtime_forever: Option<u32>,
        }

        let call = Call::private("IPlayerService/GetOwnedGames/v1");
        let response = self.send(
            call,
            vec![
                ("steamid", account.to_owned()),
                ("include_appinfo", "1".to_owned()),
                ("include_played_free_games", "1".to_owned()),
                // Without this, it leaves out the games that Steam has not reviewed yet.
                ("skip_unvetted_apps", "0".to_owned()),
                ("language", self.language.to_owned()),
            ],
        )?;
        let Envelope::<Owned> { response: owned } = call.read(&response)?;
        if owned.game_count == 0 && owned.games.is_empty() {
            return Err(Error::ProfilePrivate);
        }
        // A game that is missing here would leave the library.
        let ids: HashSet<u32> = owned.games.iter().map(|game| game.appid).collect();
        if ids.len() != owned.game_count || owned.games.len() != owned.game_count {
            return Err(call.unexpected(&response));
        }

        let mut pages = self.pages(&owned.games.iter().map(|g| g.appid).collect::<Vec<_>>())?;
        let games = owned.games.into_iter().map(|game| {
            let page = pages.remove(&game.appid).unwrap_or_default();
            ListedGame {
                store_id: game.appid.to_string(),
                name: game.name.unwrap_or_default(),
                cover: page.cover,
                playtime_minutes: game.playtime_forever,
                program: page.program,
                details: page.details,
            }
        });
        Ok(games.collect())
    }

    /// What the store page of each game says. One that Steam no longer sells, or hides, does not say
    /// anything, and counts as a game about which nothing is known.
    fn pages(&self, ids: &[u32]) -> Result<HashMap<u32, Page>, Error> {
        #[derive(Deserialize)]
        struct Items {
            store_items: Vec<Item>,
        }
        #[derive(Deserialize)]
        struct Item {
            appid: Option<u32>,
            r#type: Option<u32>,
            // None of the rest is worth stopping the sync, so anything fits here.
            #[serde(default)]
            assets: Value,
            #[serde(default)]
            basic_info: Value,
            #[serde(default)]
            release: Value,
            #[serde(default)]
            reviews: Value,
        }

        let call = Call::public("IStoreBrowseService/GetItems/v1");
        let mut pages = HashMap::new();
        for batch in ids.chunks(PAGES_IN_A_CALL) {
            let ids: Vec<_> = batch.iter().map(|id| json!({ "appid": id })).collect();
            let input = json!({
                "ids": ids,
                "context": { "language": self.language, "country_code": "US" },
                "data_request": {
                    "include_assets": true,
                    "include_basic_info": true,
                    "include_release": true,
                    "include_reviews": true,
                },
            });
            let response = self.send(call, vec![("input_json", input.to_string())])?;
            let Envelope::<Items> { response: items } = call.read(&response)?;
            pages.extend(items.store_items.into_iter().filter_map(|item| {
                let page = Page {
                    program: item.r#type == Some(PROGRAM),
                    cover: image(&item.assets, "library_capsule"),
                    details: Details {
                        large_cover: image(&item.assets, "library_capsule_2x"),
                        developers: developers(&item.basic_info),
                        released_at: released_at(&item.release),
                        reviews: reviews(&item.reviews),
                    },
                };
                Some((item.appid?, page))
            }));
        }
        Ok(pages)
    }

    /// Every achievement of a game, or `None` if there is no way to know that they are all there.
    ///
    /// One call has the names and another one has which ones the person unlocked. Both must have the
    /// same achievements, and as many as Steam says that there are. If it does not say how many, it
    /// is enough that both have the same ones.
    fn achievements(&self, account: &str, game: &str) -> Result<Option<Vec<Achievement>>, Error> {
        #[derive(Deserialize)]
        struct List {
            #[serde(default)]
            achievements: Vec<Listed>,
        }
        #[derive(Deserialize)]
        struct Listed {
            internal_name: String,
            localized_name: Option<String>,
            localized_desc: Option<String>,
            // A game does not stay incomplete because of these, so anything fits here.
            #[serde(default)]
            icon: Value,
            #[serde(default)]
            hidden: Value,
            #[serde(default)]
            player_percent_unlocked: Value,
        }
        #[derive(Deserialize)]
        struct Totals {
            groups: Vec<Group>,
        }
        #[derive(Deserialize)]
        struct Group {
            total_achievements: u32,
        }
        #[derive(Deserialize)]
        struct Answer {
            playerstats: Player,
        }
        #[derive(Deserialize)]
        struct Player {
            success: bool,
            #[serde(default)]
            achievements: Vec<Unlock>,
        }
        #[derive(Deserialize)]
        struct Unlock {
            apiname: String,
            achieved: u8,
            #[serde(default)]
            unlocktime: i64,
        }

        let call = Call::public("IPlayerService/GetGameAchievements/v1");
        let response = self.send(
            call,
            vec![
                ("appid", game.to_owned()),
                ("language", self.language.to_owned()),
            ],
        )?;
        match response.result {
            Some(NO_ACHIEVEMENTS) => return Ok(Some(Vec::new())),
            Some(HAS_ACHIEVEMENTS) => {}
            _ => return Ok(None),
        }
        let Ok(Envelope::<List> { response: list }) = call.read(&response) else {
            return Ok(None);
        };
        // How many achievements Steam says that there are, if it says it in a way that this version
        // understands.
        let total: Option<u64> = match call.read(&response) {
            Ok(Envelope::<Totals> { response }) if !response.groups.is_empty() => {
                let groups = response.groups.iter();
                Some(
                    groups
                        .map(|group| u64::from(group.total_achievements))
                        .sum(),
                )
            }
            _ => None,
        };
        let has_them_all = match total {
            Some(total) => list.achievements.len() as u64 == total,
            // Some games without achievements, such as Dota 2 (570), answer with an empty list
            // instead of NO_ACHIEVEMENTS. Without a total, it could also be one that was cut short.
            None => !list.achievements.is_empty(),
        };
        if !has_them_all {
            return Ok(None);
        }

        let call = Call::private("ISteamUserStats/GetPlayerAchievements/v1");
        let response = self.send(
            call,
            vec![("steamid", account.to_owned()), ("appid", game.to_owned())],
        )?;
        let Ok(Answer { playerstats }) = call.read(&response) else {
            return Ok(None);
        };
        if !playerstats.success || playerstats.achievements.len() != list.achievements.len() {
            return Ok(None);
        }
        let mut unlocks: HashMap<String, State> = playerstats
            .achievements
            .into_iter()
            .map(|unlock| {
                // Steam writes 0 when it does not know the date.
                let at = Some(unlock.unlocktime).filter(|at| *at > 0).map(Timestamp);
                let progress = match unlock.achieved {
                    0 => State::Pending,
                    _ => State::Unlocked { at },
                };
                (unlock.apiname, progress)
            })
            .collect();

        // Each one is taken out, so one that is repeated is not found the second time.
        let achievements = list.achievements.into_iter().map(|listed| {
            Some(Achievement {
                progress: unlocks.remove(&listed.internal_name)?,
                name: listed.localized_name.unwrap_or_default(),
                description: listed.localized_desc.filter(|text| !text.is_empty()),
                icon: icon(game, &listed.icon),
                // If Steam does not say it, nobody finds out a secret by accident.
                secret: Some(listed.hidden.as_bool().unwrap_or(true)),
                rarity: rarity(&listed.player_percent_unlocked),
                store_id: listed.internal_name,
            })
        });
        Ok(achievements.collect())
    }

    /// Makes a call, and waits and repeats it if Steam asks for a pause or fails.
    fn send(&self, call: Call, parameters: Vec<(&'static str, String)>) -> Result<Response, Error> {
        let request = Request {
            path: call.path,
            parameters,
            key: call.private.then_some(self.key),
        };
        let name = call.name();
        let mut pauses = PAUSES.into_iter();
        let mut retried = false;
        loop {
            let error = match self.transport.send(&request) {
                Ok(response) if response.is_busy() => {
                    let pause = pauses
                        .next()
                        .map(|usual| response.retry_after.unwrap_or(usual))
                        .filter(|pause| *pause <= LONGEST_PAUSE)
                        .ok_or(Error::Busy { call: name })?;
                    (self.wait)(Wait::Pause(pause));
                    continue;
                }
                Ok(response) if response.status >= 500 => call.unexpected(&response),
                Ok(response) => return call.with_permission(response),
                Err(Failure::Offline) => return Err(Error::Offline { call: name }),
                Err(Failure::NoAnswer) => Error::NoAnswer { call: name },
            };
            if retried {
                return Err(error);
            }
            retried = true;
            (self.wait)(Wait::Retry(RETRY_AFTER));
        }
    }
}

/// What the store page of a game says.
#[derive(Default)]
struct Page {
    program: bool,
    cover: Option<String>,
    details: Details,
}

/// The path of an image of a game in the server of images, or `None` if it does not say it as this
/// version understands.
fn image(assets: &Value, name: &str) -> Option<String> {
    let text = |name| assets.get(name).and_then(Value::as_str);
    let (format, file) = (text("asset_url_format")?, text(name)?);
    let path = format.replace("${FILENAME}", file);
    (!file.is_empty() && path != format && is_safe(&path)).then_some(path)
}

/// The path of the icon of an achievement in the server of images, or `None` if it does not say it
/// as this version understands.
pub(crate) fn icon(game: &str, file: &Value) -> Option<String> {
    let file = file.as_str()?;
    let path = format!("images/apps/{game}/{file}");
    (!file.is_empty() && !file.contains('/') && is_safe(&path)).then_some(path)
}

/// A path goes in an address and names a file, so it only has what the ones of Steam have.
fn is_safe(path: &str) -> bool {
    let is_safe = |byte: u8| byte.is_ascii_alphanumeric() || b"/_-.?=&".contains(&byte);
    path.bytes().all(is_safe) && !path.contains("..") && !path.starts_with('/')
}

/// The names of who made a game, separated by commas.
fn developers(basic_info: &Value) -> Option<String> {
    let names: Vec<_> = basic_info["developers"]
        .as_array()?
        .iter()
        .filter_map(|developer| developer["name"].as_str())
        .filter(|name| !name.is_empty())
        .collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// Steam writes 0 when it does not know the date.
fn released_at(release: &Value) -> Option<Timestamp> {
    let at = release["steam_release_date"].as_i64();
    at.filter(|at| *at > 0).map(Timestamp)
}

fn reviews(reviews: &Value) -> Option<Reviews> {
    let summary = &reviews["summary_filtered"];
    let number = |name: &str| u32::try_from(summary[name].as_u64()?).ok();
    let positive = number("percent_positive").filter(|positive| *positive <= 100)?;
    Some(Reviews {
        positive: positive as u8,
        count: number("review_count").filter(|count| *count > 0)?,
    })
}

/// How many players have an achievement, in tenths of a percent. Steam writes it as text: `60.4`.
fn rarity(percent: &Value) -> Option<u16> {
    let percent: f64 = percent.as_str()?.parse().ok()?;
    (0.0..=100.0)
        .contains(&percent)
        .then(|| (percent * 10.0).round() as u16)
}

/// What most answers of Steam are inside of.
#[derive(Deserialize)]
struct Envelope<T> {
    response: T,
}

/// One of the calls of Steam.
#[derive(Clone, Copy)]
struct Call {
    path: &'static str,
    /// Whether it needs the key.
    private: bool,
}

impl Call {
    fn public(path: &'static str) -> Self {
        Self {
            path,
            private: false,
        }
    }

    fn private(path: &'static str) -> Self {
        Self {
            path,
            private: true,
        }
    }

    /// Its name without the interface or the version, such as `GetOwnedGames`.
    fn name(self) -> &'static str {
        self.path.split('/').nth(1).unwrap_or(self.path)
    }

    /// Steam uses the same status for a key that is no good and for a profile that is private, but
    /// only the second one arrives as JSON.
    fn with_permission(self, response: Response) -> Result<Response, Error> {
        match response.status {
            403 if self.private && serde_json::from_slice::<IgnoredAny>(&response.body).is_ok() => {
                Err(Error::ProfilePrivate)
            }
            401 | 403 if self.private => Err(Error::KeyRejected {
                call: self.name(),
                status: response.status,
            }),
            _ => Ok(response),
        }
    }

    fn read<T: DeserializeOwned>(self, response: &Response) -> Result<T, Error> {
        Some(response)
            .filter(|response| response.status == 200)
            .and_then(|response| serde_json::from_slice(&response.body).ok())
            .ok_or_else(|| self.unexpected(response))
    }

    fn unexpected(self, response: &Response) -> Error {
        Error::Unexpected {
            call: self.name(),
            status: response.status,
        }
    }
}
