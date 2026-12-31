//! No test uses the network. Steam is a fake one, and its account, games and key are made up.

use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use completoad_core::{
    library::{
        self, Achievement, DateSource, Details, Game, Library, Medal, Progress as State, Reviews,
        Store, Timestamp,
    },
    steam::{
        self, Error, Failure, Finished, Key, Profile, Progress, Request, Response, Steam,
        Transport, Wait, steam_language,
    },
};
use serde_json::{Value, json};
use tempfile::TempDir;

const KEY: &str = "0123456789ABCDEF0123456789abcdef";
const ACCOUNT: &str = "70000000000000001";
const EARLIER: Timestamp = Timestamp(1_600_000_000);
const LAST: Timestamp = Timestamp(1_700_000_000);
const NOW: Timestamp = Timestamp(1_800_000_000);

/// A request that the fake Steam received.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Received {
    call: String,
    parameters: BTreeMap<String, String>,
    has_key: bool,
}

/// What it answers instead of what it would.
type Answer = Result<Response, Failure>;

type MakeAnswer = fn() -> Answer;

/// Takes the call, the game if there is one, and how many times that was asked before.
type Instead = Box<dyn Fn(&str, &str, usize) -> Option<Answer> + Send + Sync>;

/// One achievement: its id, whether the person has it, and since when.
type Unlock = (&'static str, bool, i64);

struct FakeGame {
    id: u32,
    kind: Option<u8>,
    /// What the store says about its images, if it is asked.
    assets: Value,
    /// The other parts of its page, each with its name. The store says the ones it is asked for.
    page: Value,
    achievements: Vec<Unlock>,
}

#[derive(Default)]
struct FakeSteam {
    games: Vec<FakeGame>,
    instead: Option<Instead>,
    received: Mutex<Vec<Received>>,
    waits: Mutex<Vec<Wait>>,
}

impl FakeSteam {
    fn new(games: impl IntoIterator<Item = FakeGame>) -> Self {
        Self {
            games: games.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Answers something else every time that one call is made about one game. An empty game stands
    /// for the calls that are about no game.
    fn with(self, call: &'static str, game: &'static str, answer: MakeAnswer) -> Self {
        self.with_attempts(call, game, move |_| Some(answer()))
    }

    fn with_attempts(
        mut self,
        call: &'static str,
        game: &'static str,
        answer: impl Fn(usize) -> Option<Answer> + Send + Sync + 'static,
    ) -> Self {
        let before = self.instead.take();
        self.instead = Some(Box::new(move |asked, about, attempt| {
            (asked == call && about == game)
                .then(|| answer(attempt))
                .flatten()
                .or_else(|| before.as_ref()?(asked, about, attempt))
        }));
        self
    }

    /// Does not say the hours of any game. It sends something else instead of every name and every
    /// description, or leaves them out.
    fn without_texts(mut self, instead: Option<Value>) -> Self {
        let one = |mut one: Value, texts: &[&str]| {
            for text in texts {
                if let Some(instead) = &instead {
                    one[*text] = instead.clone();
                }
            }
            one
        };
        let games: Vec<_> = self
            .games
            .iter()
            .map(|game| one(json!({"appid": game.id}), &["name"]))
            .collect();
        let owned = json!({"response": {"game_count": games.len(), "games": games}});
        let lists: BTreeMap<_, _> = self
            .games
            .iter()
            .filter(|game| !game.achievements.is_empty())
            .map(|game| {
                let texts = ["localized_name", "localized_desc"];
                let ids = game.achievements.iter().map(|(id, ..)| id);
                let all: Vec<_> = ids
                    .map(|id| one(json!({"internal_name": id, "hidden": false}), &texts))
                    .collect();
                let list = json!({"response": {"achievements": all}});
                (game.id.to_string(), list)
            })
            .collect();
        self.instead = Some(Box::new(move |call, about, _| match call {
            "GetOwnedGames" => Some(Ok(ok(owned.clone()))),
            "GetGameAchievements" => lists.get(about).map(|list| Ok(ok(list.clone()))),
            _ => None,
        }));
        self
    }

    /// The list of its only game also says how many achievements there are in each group.
    fn with_groups(mut self, groups: Value) -> Self {
        let ids = self.games[0].achievements.iter().map(|(id, ..)| id);
        let list: Vec<_> = ids.map(|id| json!({"internal_name": id})).collect();
        let body = json!({"response": {"groups": groups, "achievements": list}});
        self.instead = Some(Box::new(move |call, _, _| {
            (call == "GetGameAchievements").then(|| Ok(ok(body.clone())))
        }));
        self
    }

    /// Answers about every game as Steam does about some that have no achievements: it says that
    /// there is a list, and the list is not there.
    fn with_empty_lists(mut self, groups: Value, player: Value) -> Self {
        self.instead = Some(Box::new(move |call, _, _| match call {
            "GetGameAchievements" => Some(Ok(ok(json!({"response": {"groups": groups}})))),
            "GetPlayerAchievements" => {
                let body = json!({"playerstats": player});
                Some(Ok(response(200, None, body.to_string())))
            }
            _ => None,
        }));
        self
    }

    fn received(&self) -> MutexGuard<'_, Vec<Received>> {
        self.received.lock().unwrap()
    }

    /// How many times it received a call.
    fn count(&self, call: &str) -> usize {
        let received = self.received();
        received.iter().filter(|one| one.call == call).count()
    }

    fn waits(&self) -> Vec<Wait> {
        self.waits.lock().unwrap().clone()
    }

    fn usual(&self, call: &str, about: &str, parameters: &BTreeMap<String, String>) -> Response {
        let game = self.games.iter().find(|game| game.id.to_string() == about);
        let achievements = |write: fn(&Unlock) -> Value| -> Vec<Value> {
            let all = &game.expect("the game exists").achievements;
            all.iter().map(write).collect()
        };
        match call {
            "ResolveVanityURL" if parameters["vanityurl"] == "example-toad" => {
                ok(json!({"response": {"steamid": ACCOUNT, "success": 1}}))
            }
            "ResolveVanityURL" => ok(json!({"response": {"success": 42, "message": "No match"}})),
            "GetPlayerSummaries" if parameters["steamids"] == ACCOUNT => {
                ok(json!({"response": {"players": [{"steamid": ACCOUNT}]}}))
            }
            "GetPlayerSummaries" => ok(json!({"response": {"players": []}})),
            "GetOwnedGames" => {
                let games: Vec<_> = self.games.iter().map(owned).collect();
                ok(json!({"response": {"game_count": games.len(), "games": games}}))
            }
            "GetItems" => {
                let input: Value = serde_json::from_str(&parameters["input_json"]).unwrap();
                let is_asked =
                    |part: &str| input["data_request"][format!("include_{part}")] == json!(true);
                let items: Vec<_> = input["ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|asked| {
                        let id = asked["appid"].as_u64().unwrap();
                        let game = self.games.iter().find(|game| u64::from(game.id) == id);
                        let game = game.unwrap();
                        let Some(kind) = game.kind else {
                            return json!({"id": id, "success": 15});
                        };
                        let mut item = json!({"appid": id, "success": 1, "type": kind});
                        if is_asked("assets") && !game.assets.is_null() {
                            item["assets"] = game.assets.clone();
                        }
                        for (part, content) in game.page.as_object().into_iter().flatten() {
                            if is_asked(part) {
                                item[part] = content.clone();
                            }
                        }
                        item
                    })
                    .collect();
                ok(json!({"response": {"store_items": items}}))
            }
            "GetGameAchievements" if achievements(|_| Value::Null).is_empty() => {
                with_result(42, json!({"response": {}}))
            }
            "GetGameAchievements" => {
                let language = &parameters["language"];
                let mut all = achievements(|(id, ..)| json!({"internal_name": id}));
                for one in &mut all {
                    let id = one["internal_name"].as_str().unwrap().to_owned();
                    one["localized_name"] = json!(format!("{id} in {language}"));
                    one["localized_desc"] = json!(format!("How to get {id} in {language}"));
                    one["hidden"] = json!(false);
                    one["player_percent_unlocked"] = json!("50.0");
                }
                ok(json!({"response": {"achievements": all}}))
            }
            "GetPlayerAchievements" => player(achievements(unlock)),
            _ => panic!("{call} is not a call of Steam"),
        }
    }
}

impl Transport for FakeSteam {
    fn send(&self, request: &Request<'_>) -> Answer {
        let call = request.path.split('/').nth(1).unwrap().to_owned();
        let parameters: BTreeMap<_, _> = request
            .parameters
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        let about = parameters.get("appid").cloned().unwrap_or_default();
        let received = Received {
            call: call.clone(),
            parameters: parameters.clone(),
            has_key: request.key.is_some(),
        };

        // The key only goes where the transport puts it in a header.
        let visible = format!("{} {received:?} {request:?}", request.path);
        assert!(!shows_the_key(&visible), "{visible}");
        assert!(request.key.is_none_or(|key| key.reveal() == KEY));

        let mut all = self.received();
        let before = all
            .iter()
            .filter(|one| one.call == call && one.parameters == parameters)
            .count();
        all.push(received);
        drop(all);
        self.instead
            .as_ref()
            .and_then(|instead| instead(&call, &about, before))
            .unwrap_or_else(|| Ok(self.usual(&call, &about, &parameters)))
    }
}

fn shows_the_key(text: &str) -> bool {
    text.to_lowercase().contains(&KEY.to_lowercase())
}

fn game(id: u32, achievements: &[Unlock]) -> FakeGame {
    FakeGame {
        id,
        kind: Some(0),
        assets: Value::Null,
        page: Value::Null,
        achievements: achievements.to_vec(),
    }
}

/// What the store says about the images of a game.
fn assets(id: u32, cover: &str) -> Value {
    json!({
        "asset_url_format": format!("steam/apps/{id}/${{FILENAME}}?t=1700000000"),
        "library_capsule": cover,
        "library_hero": "hero.jpg",
    })
}

/// What the store says about a game besides its images.
fn page(developers: &[&str]) -> Value {
    let developers: Vec<_> = developers
        .iter()
        .map(|name| json!({"name": name}))
        .collect();
    json!({
        "basic_info": {"short_description": "A pond.", "developers": developers},
        "release": {"steam_release_date": 1_303_186_800},
        "reviews": {
            "summary_filtered": {
                "review_count": 23_429, "percent_positive": 95, "review_score": 9,
            },
            "counts_all_purchases": true,
        },
    })
}

fn owned(game: &FakeGame) -> Value {
    json!({"appid": game.id, "name": format!("Game {}", game.id), "playtime_forever": game.id * 6})
}

fn unlock((id, achieved, at): &Unlock) -> Value {
    json!({"apiname": id, "achieved": u8::from(*achieved), "unlocktime": at})
}

fn response(status: u16, result: Option<u32>, body: impl Into<Vec<u8>>) -> Response {
    Response {
        status,
        result,
        retry_after: None,
        body: body.into(),
    }
}

fn with_result(result: u32, body: Value) -> Response {
    response(200, Some(result), body.to_string())
}

fn ok(body: Value) -> Response {
    with_result(1, body)
}

/// This call does not have the header with the result.
fn player(achievements: Vec<Value>) -> Response {
    let body = json!({"playerstats": {"success": true, "achievements": achievements}});
    response(200, None, body.to_string())
}

fn status(status: u16) -> Answer {
    Ok(response(status, None, "<html>Something else</html>"))
}

fn too_many(retry_after: Option<u64>) -> Answer {
    Ok(Response {
        retry_after: retry_after.map(Duration::from_secs),
        ..response(429, None, "")
    })
}

/// A folder with a library, and what happened in it.
struct Folder {
    folder: TempDir,
    key: Key,
    language: &'static str,
}

impl Folder {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().expect("a temporary folder can be created"),
            key: Key::parse(KEY).expect("the key has the right form"),
            language: "en",
        }
    }

    fn file(&self) -> PathBuf {
        self.folder.path().join("library.db")
    }

    fn library(&self) -> Library {
        Library::open(&self.file()).expect("the library opens")
    }

    fn games(&self) -> Vec<Game> {
        self.library().games().unwrap()
    }

    /// Every game with its achievements.
    fn contents(&self) -> Vec<(Game, Vec<Achievement>)> {
        let library = self.library();
        let games = library.games().unwrap();
        games
            .into_iter()
            .map(|game| {
                let achievements = library.achievements(game.id).unwrap();
                (game, achievements)
            })
            .collect()
    }

    /// How many games are left, and how many are incomplete.
    fn left(&self) -> (u32, u32) {
        let state = self.library().sync_state(Store::Steam).unwrap();
        (state.left, state.incomplete)
    }

    /// Runs something against a library that was just opened, and closes it.
    fn run<T>(
        &self,
        steam: &FakeSteam,
        work: impl FnOnce(&Steam<'_>, &mut Library) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let wait = |wait| steam.waits.lock().unwrap().push(wait);
        let client = Steam::new(steam, &self.key, self.language, &wait);
        let result = work(&client, &mut self.library());

        let bytes = fs::read(self.file()).unwrap();
        assert!(
            !shows_the_key(&String::from_utf8_lossy(&bytes)),
            "the key is in the library"
        );
        if let Err(error) = &result {
            let shown = format!("{error} {error:?}");
            assert!(!shows_the_key(&shown), "{shown}");
            assert!(!shown.contains(ACCOUNT), "{shown}");
        }
        result
    }

    fn sync(&self, steam: &FakeSteam) -> Result<(), Error> {
        self.run(steam, |client, library| {
            client.start_sync(library, ACCOUNT)?;
            client.resume_sync(library, NOW, &mut |_| {})
        })
    }

    fn resume(&self, steam: &FakeSteam) -> Result<(), Error> {
        self.run(steam, |client, library| {
            client.resume_sync(library, NOW, &mut |_| {})
        })
    }
}

fn achievement(id: &str, progress: State) -> Achievement {
    Achievement {
        store_id: id.to_owned(),
        name: format!("{id} in english"),
        description: Some(format!("How to get {id} in english")),
        icon: None,
        secret: Some(false),
        rarity: Some(500),
        progress,
    }
}

fn unlocked(id: &str, at: Option<Timestamp>) -> Achievement {
    achievement(id, State::Unlocked { at })
}

fn medal(date_source: DateSource, awarded_at: Timestamp) -> Option<Medal> {
    Some(Medal {
        awarded_at,
        date_source,
    })
}

/// One halfway, one completed and one without achievements.
fn three_games() -> [FakeGame; 3] {
    [
        game(10, &[("a", true, LAST.0), ("b", false, 0)]),
        game(20, &[("a", true, LAST.0), ("b", true, EARLIER.0)]),
        game(30, &[]),
    ]
}

#[test]
fn the_games_arrive_with_their_hours_achievements_and_medals() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();

    let contents = folder.contents();
    let games: Vec<_> = contents
        .iter()
        .map(|(game, _)| {
            assert!(game.in_library);
            (&*game.name, game.playtime_minutes, game.medal)
        })
        .collect();
    assert_eq!(
        games,
        [
            ("Game 10", Some(60), None),
            ("Game 20", Some(120), medal(DateSource::Store, LAST)),
            ("Game 30", Some(180), None),
        ]
    );
    assert_eq!(
        contents[0].1,
        [unlocked("a", Some(LAST)), achievement("b", State::Pending)]
    );
    assert_eq!(
        contents[1].1,
        [unlocked("a", Some(LAST)), unlocked("b", Some(EARLIER))]
    );
    assert_eq!(contents[2].1, []);
    assert_eq!(folder.left(), (0, 0));
}

#[test]
fn syncing_again_changes_nothing() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    folder.sync(&FakeSteam::new(three_games())).unwrap();
    assert_eq!(folder.contents(), before);
}

/// The ways in which a text can be missing.
fn missing_texts() -> [Option<Value>; 3] {
    [None, Some(Value::Null), Some(json!(""))]
}

#[test]
fn what_steam_does_not_say_stays_as_it_was() {
    for text in missing_texts() {
        let folder = Folder::new();
        folder.sync(&FakeSteam::new(three_games())).unwrap();
        let before = folder.contents();

        let steam = FakeSteam::new(three_games()).without_texts(text.clone());
        folder.sync(&steam).unwrap();
        assert_eq!(folder.contents(), before, "{text:?}");
        assert_eq!(folder.left(), (0, 0), "{text:?}");
    }
}

#[test]
fn what_steam_does_not_say_stays_as_it_was_if_the_sync_continues_later() {
    for text in missing_texts() {
        let folder = Folder::new();
        folder.sync(&FakeSteam::new(three_games())).unwrap();
        let before = folder.contents();

        let silent = || FakeSteam::new(three_games()).without_texts(text.clone());
        let steam = silent().with("GetPlayerAchievements", "20", || too_many(None));
        let error = folder.sync(&steam).expect_err("the sync stops");
        assert_eq!(reason(&error), "busy");
        assert_eq!(folder.left(), (2, 0), "{text:?}");

        // `Folder` opens and closes the library each time.
        let mut names = Vec::new();
        folder
            .run(&silent(), |client, library| {
                client.resume_sync(library, NOW, &mut |progress| {
                    if let Some(Finished::Saved(game)) = progress.finished {
                        names.push(game.name);
                    }
                })
            })
            .unwrap();
        assert_eq!(names, ["Game 20", "Game 30"], "{text:?}");
        assert_eq!(folder.contents(), before, "{text:?}");
        assert_eq!(folder.left(), (0, 0), "{text:?}");
    }
}

#[test]
fn the_id_is_the_name_until_there_is_another() {
    for text in missing_texts() {
        let folder = Folder::new();
        let games = || [game(10, &[("a", true, LAST.0)])];
        let steam = FakeSteam::new(games()).without_texts(text.clone());
        folder.sync(&steam).unwrap();
        let (saved, achievements) = folder.contents().remove(0);
        assert_eq!((&*saved.name, saved.playtime_minutes), ("10", None));
        assert_eq!(achievements[0].name, "a", "{text:?}");
        assert_eq!(achievements[0].description, None, "{text:?}");

        folder.sync(&FakeSteam::new(games())).unwrap();
        let (saved, achievements) = folder.contents().remove(0);
        assert_eq!(
            (&*saved.name, saved.playtime_minutes),
            ("Game 10", Some(60))
        );
        assert_eq!(achievements, [unlocked("a", Some(LAST))], "{text:?}");
    }
}

#[test]
fn an_achievement_without_a_date_is_not_from_1970() {
    let folder = Folder::new();
    let steam = FakeSteam::new([game(10, &[("a", true, 0), ("b", true, LAST.0)])]);
    folder.sync(&steam).unwrap();

    let (game, achievements) = folder.contents().remove(0);
    assert_eq!(
        achievements,
        [unlocked("a", None), unlocked("b", Some(LAST))]
    );
    assert_eq!(game.medal, medal(DateSource::App, NOW));
}

/// Every way in which the achievements of the game 10, which are a and b, can arrive incomplete.
fn incomplete_answers() -> Vec<(&'static str, &'static str, MakeAnswer)> {
    const LIST: &str = "GetGameAchievements";
    const PLAYER: &str = "GetPlayerAchievements";
    fn list(ids: &[&str]) -> Value {
        let all: Vec<_> = ids
            .iter()
            .map(|id| json!({"internal_name": id, "localized_name": id}))
            .collect();
        json!({"response": {"achievements": all}})
    }
    fn has(ids: &[&'static str]) -> Answer {
        Ok(player(
            ids.iter().map(|id| unlock(&(*id, true, 9))).collect(),
        ))
    }
    vec![
        ("one more", PLAYER, || has(&["a", "b", "c"])),
        ("one less", PLAYER, || has(&["a"])),
        ("another one", PLAYER, || has(&["a", "c"])),
        ("repeated", PLAYER, || has(&["a", "b", "b"])),
        ("repeated instead of another", PLAYER, || has(&["a", "a"])),
        ("none", PLAYER, || has(&[])),
        ("cut short", PLAYER, || {
            let mut answer = has(&["a", "b"])?;
            answer.body.truncate(60);
            Ok(answer)
        }),
        ("without success", PLAYER, || {
            let body = json!({"playerstats": {"success": false, "error": "No stats"}});
            Ok(response(400, None, body.to_string()))
        }),
        ("without success and with a list", PLAYER, || {
            let all = [unlock(&("a", true, 9)), unlock(&("b", true, 9))];
            let body = json!({"playerstats": {"success": false, "achievements": all}});
            Ok(response(200, None, body.to_string()))
        }),
        ("a list with a repeated one", LIST, || {
            Ok(ok(list(&["a", "b", "b"])))
        }),
        ("a list with less", LIST, || Ok(ok(list(&["a"])))),
        ("an empty list", LIST, || Ok(ok(list(&[])))),
        ("a list that is not there", LIST, || {
            Ok(ok(json!({"response": {}})))
        }),
        ("a list cut short", LIST, || {
            Ok(response(200, Some(1), "{\"response\": {\"achi"))
        }),
        ("another result", LIST, || {
            Ok(with_result(8, list(&["a", "b"])))
        }),
        ("no result", LIST, || {
            Ok(response(200, None, list(&["a", "b"]).to_string()))
        }),
    ]
}

#[test]
fn an_incomplete_list_is_not_saved() {
    for (what, call, answer) in incomplete_answers() {
        let games = || {
            [
                game(10, &[("a", true, LAST.0), ("b", false, 0)]),
                game(20, &[]),
            ]
        };
        let folder = Folder::new();
        folder
            .sync(&FakeSteam::new(games()).with(call, "10", answer))
            .unwrap();
        let names = |folder: &Folder| -> Vec<_> {
            folder.games().into_iter().map(|game| game.name).collect()
        };
        assert_eq!(names(&folder), ["Game 20"], "{what}, the first time");
        assert_eq!(folder.left(), (0, 1), "{what}, the first time");

        folder.sync(&FakeSteam::new(games())).unwrap();
        let before = folder.contents();
        assert_eq!(folder.left(), (0, 0), "{what}");
        folder
            .sync(&FakeSteam::new(games()).with(call, "10", answer))
            .unwrap();
        assert_eq!(folder.contents(), before, "{what}");
        assert_eq!(folder.left(), (0, 1), "{what}");
    }
}

#[test]
fn two_empty_lists_do_not_say_that_a_game_has_no_achievements() {
    let folder = Folder::new();
    // The one of the person is also empty, because the game has none here.
    let steam = FakeSteam::new([game(10, &[])]).with("GetGameAchievements", "10", || {
        Ok(ok(json!({"response": {"achievements": []}})))
    });
    folder.sync(&steam).unwrap();
    assert_eq!(folder.games(), []);
    assert_eq!(folder.left(), (0, 1));
}

#[test]
fn an_empty_list_with_a_total_of_zero_is_a_game_without_achievements() {
    let zero = || json!({"groupid": 0, "localized_name": "", "total_achievements": 0});
    for groups in [json!([zero()]), json!([zero(), zero(), zero()])] {
        for player in [
            json!({"success": true}),
            json!({"success": true, "achievements": []}),
        ] {
            let what = format!("{groups} and {player}");
            let program = FakeGame {
                kind: Some(6),
                ..game(20, &[])
            };
            let folder = Folder::new();
            let steam =
                FakeSteam::new([game(10, &[]), program]).with_empty_lists(groups.clone(), player);
            folder.sync(&steam).unwrap();

            let games = folder.games();
            let names: Vec<_> = games.iter().map(|game| game.name.as_str()).collect();
            assert_eq!(names, ["Game 10"], "{what}: the program does not enter");
            assert_eq!((games[0].achievements, games[0].medal), (0, None), "{what}");
            assert_eq!(folder.left(), (0, 0), "{what}");
        }
    }
}

#[test]
fn an_empty_list_is_incomplete_if_anything_says_that_there_are_achievements() {
    let nothing = json!({"success": true});
    let zero = json!([{"total_achievements": 0}]);
    let one = json!({"apiname": "a", "achieved": 0, "unlocktime": 0});
    for (groups, player) in [
        (json!([{"total_achievements": 2}]), nothing.clone()),
        (
            json!([{"total_achievements": 0}, {"total_achievements": 2}]),
            nothing.clone(),
        ),
        (
            json!([{"total_achievements": 0}, {"groupid": 1}]),
            nothing.clone(),
        ),
        (json!([{"groupid": 0}]), nothing.clone()),
        (json!([]), nothing),
        (
            zero.clone(),
            json!({"success": true, "achievements": [one]}),
        ),
        (zero.clone(), json!({"success": false})),
        (zero, json!({})),
    ] {
        let what = format!("{groups} and {player}");
        let folder = Folder::new();
        let steam = FakeSteam::new([game(10, &[])]).with_empty_lists(groups, player);
        folder.sync(&steam).unwrap();
        assert_eq!(folder.games(), [], "{what}");
        assert_eq!(folder.left(), (0, 1), "{what}");
    }
}

#[test]
fn an_empty_list_does_not_take_the_achievements_of_a_game() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    let steam = FakeSteam::new(three_games())
        .with_empty_lists(json!([{"total_achievements": 0}]), json!({"success": true}));
    folder.sync(&steam).unwrap();
    assert_eq!(folder.contents(), before);
    assert_eq!(folder.left(), (0, 2), "the third one never had any");
}

#[test]
fn two_lists_that_are_cut_short_in_the_same_way_give_no_medal() {
    let cut = |total: u32| {
        FakeSteam::new([game(10, &[("a", true, LAST.0)])])
            .with_groups(json!([{"total_achievements": total}]))
    };
    let folder = Folder::new();
    folder.sync(&cut(10)).unwrap();
    assert_eq!(folder.games(), []);
    assert_eq!(folder.left(), (0, 1));

    let folder = Folder::new();
    let whole = [game(10, &[("a", true, LAST.0), ("b", false, 0)])];
    folder.sync(&FakeSteam::new(whole)).unwrap();
    let before = folder.contents();
    folder.sync(&cut(2)).unwrap();
    assert_eq!(folder.contents(), before);
    assert_eq!(folder.left(), (0, 1));
}

#[test]
fn a_list_is_complete_if_it_has_the_total_of_its_groups() {
    let all = [
        ("a", true, LAST.0),
        ("b", true, EARLIER.0),
        ("c", true, EARLIER.0),
    ];
    let total = |total: u32| json!({"total_achievements": total});
    for (groups, complete) in [
        (json!([total(3)]), true),
        (json!([total(1), total(2)]), true),
        (json!([total(3), total(0)]), true),
        (json!([total(1), total(1)]), false),
        (json!([total(2), total(2)]), false),
        (json!([total(0)]), false),
        // Without a total that it understands, it is enough that the two lists are the same.
        (json!([total(1), {"groupid": 1}]), true),
        (json!([total(1), {"total_achievements": null}]), true),
        (json!([]), true),
        (json!(null), true),
    ] {
        let folder = Folder::new();
        let steam = FakeSteam::new([game(10, &all)]).with_groups(groups.clone());
        folder.sync(&steam).unwrap();
        let medals: Vec<_> = folder.games().iter().map(|game| game.medal).collect();
        if complete {
            assert_eq!(medals, [medal(DateSource::Store, LAST)], "{groups}");
            assert_eq!(folder.left(), (0, 0), "{groups}");
        } else {
            assert_eq!(medals, [], "{groups}");
            assert_eq!(folder.left(), (0, 1), "{groups}");
        }
    }
}

#[test]
fn a_strange_group_does_not_matter_if_there_is_a_list() {
    let folder = Folder::new();
    let steam = FakeSteam::new([game(10, &[("a", true, LAST.0)])]).with(
        "GetGameAchievements",
        "10",
        || {
            Ok(ok(json!({"response": {
                "groups": [{"total_achievements": "one"}],
                "achievements": [{"internal_name": "a"}],
            }})))
        },
    );
    folder.sync(&steam).unwrap();
    assert_eq!(folder.games()[0].medal, medal(DateSource::Store, LAST));
    assert_eq!(folder.left(), (0, 0));
}

#[test]
fn a_game_does_not_lose_all_of_its_achievements() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    let steam = FakeSteam::new([game(10, &[]), game(20, &[]), game(30, &[])]);
    folder.sync(&steam).unwrap();
    assert_eq!(folder.contents(), before);
    assert_eq!(folder.left(), (0, 2));
}

#[test]
fn the_last_pending_achievement_can_be_removed_by_steam() {
    let folder = Folder::new();
    let with_b = [game(10, &[("a", true, LAST.0), ("b", false, 0)])];
    folder.sync(&FakeSteam::new(with_b)).unwrap();
    assert_eq!(folder.games()[0].medal, None);

    let without_b = [game(10, &[("a", true, LAST.0)])];
    folder.sync(&FakeSteam::new(without_b)).unwrap();
    let saved = folder.games().remove(0);
    assert_eq!((saved.achievements, saved.unlocked), (1, 1));
    assert_eq!(saved.medal, medal(DateSource::Store, LAST));
}

#[test]
fn a_game_that_steam_no_longer_lists_is_marked_and_comes_back() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    let [first, _, third] = three_games();
    folder.sync(&FakeSteam::new([first, third])).unwrap();
    let mut expected = before.clone();
    expected[1].0.in_library = false;
    assert_eq!(folder.contents(), expected);

    folder.sync(&FakeSteam::new(three_games())).unwrap();
    assert_eq!(folder.contents(), before);
}

#[test]
fn a_bad_list_of_games_takes_none_out_of_the_library() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    let answers: [(&str, MakeAnswer); 10] = [
        ("private", || Ok(ok(json!({"response": {}})))),
        ("private", || Ok(ok(json!({"response": {"game_count": 0}})))),
        ("private", || {
            Ok(response(403, None, json!({"response": {}}).to_string()))
        }),
        ("rejected", || status(401)),
        ("rejected", || status(403)),
        ("unexpected", || status(500)),
        ("unexpected", || status(200)),
        ("unexpected", || status(302)),
        ("unexpected", || {
            let games = [owned(&game(10, &[]))];
            Ok(ok(json!({"response": {"game_count": 2, "games": games}})))
        }),
        ("unexpected", || {
            let games = [owned(&game(10, &[])), owned(&game(10, &[]))];
            Ok(ok(json!({"response": {"game_count": 2, "games": games}})))
        }),
    ];
    for (index, (expected, answer)) in answers.into_iter().enumerate() {
        let steam = FakeSteam::new(three_games()).with("GetOwnedGames", "", answer);
        let error = folder.sync(&steam).expect_err("the sync stops");
        assert_eq!(reason(&error), expected, "answer {index}: {error:?}");
        assert_eq!(folder.contents(), before, "answer {index}");
        assert_eq!(folder.left(), (0, 0), "answer {index}");
    }
}

fn reason(error: &Error) -> &'static str {
    match error {
        Error::KeyRejected { .. } => "rejected",
        Error::ProfilePrivate => "private",
        Error::ProfileNotFound => "not found",
        Error::Offline { .. } => "offline",
        Error::Busy { .. } => "busy",
        Error::Unexpected { .. } | Error::NoAnswer { .. } => "unexpected",
        Error::Library(_) => "library",
    }
}

fn five_games() -> impl Iterator<Item = FakeGame> {
    [10, 20, 30, 40, 50]
        .into_iter()
        .map(|id| game(id, &[("a", true, LAST.0)]))
}

fn pauses(seconds: &[u64]) -> Vec<Wait> {
    let pause = |seconds: &u64| Wait::Pause(Duration::from_secs(*seconds));
    seconds.iter().map(pause).collect()
}

const RETRY: Wait = Wait::Retry(Duration::from_secs(5));

#[test]
fn a_sync_that_steam_stops_continues_where_it_was() {
    let folder = Folder::new();
    let steam = FakeSteam::new(five_games()).with("GetPlayerAchievements", "30", || too_many(None));
    let error = folder.sync(&steam).expect_err("the sync stops");
    assert_eq!(reason(&error), "busy");
    assert_eq!(steam.waits(), pauses(&[5, 15, 45]));
    assert_eq!(folder.games().len(), 2);
    assert_eq!(folder.left(), (3, 0));

    // `Folder` opens and closes the library each time.
    let steam = FakeSteam::new(five_games());
    folder.resume(&steam).unwrap();
    assert_eq!(folder.games().len(), 5);
    assert_eq!(folder.left(), (0, 0));
    assert_eq!(steam.count("GetGameAchievements"), 3);
    assert_eq!(steam.count("GetPlayerAchievements"), 3);
    assert_eq!(steam.received().len(), 6, "it asks for nothing else");
}

#[test]
fn a_pause_lasts_what_steam_says() {
    fn busy_result() -> Answer {
        Ok(with_result(84, json!({"response": {}})))
    }
    fn no_more() -> Answer {
        Ok(with_result(25, json!({"response": {}})))
    }
    type Case = (MakeAnswer, &'static [u64]);
    let cases: [Case; 6] = [
        (|| too_many(Some(7)), &[7, 7, 7]),
        (|| too_many(Some(120)), &[120, 120, 120]),
        (|| too_many(None), &[5, 15, 45]),
        (|| too_many(Some(600)), &[]),
        (busy_result, &[5, 15, 45]),
        (no_more, &[5, 15, 45]),
    ];
    for (index, (answer, expected)) in cases.into_iter().enumerate() {
        let folder = Folder::new();
        let steam = FakeSteam::new(five_games()).with("GetGameAchievements", "10", answer);
        let error = folder.sync(&steam).expect_err("the sync stops");
        assert_eq!(reason(&error), "busy", "case {index}");
        assert_eq!(steam.waits(), pauses(expected), "case {index}");
        assert_eq!(folder.left(), (5, 0), "case {index}");
    }

    let folder = Folder::new();
    let steam = FakeSteam::new(five_games()).with_attempts("GetOwnedGames", "", |attempt| {
        (attempt < 2).then(|| too_many(None))
    });
    folder.sync(&steam).unwrap();
    assert_eq!(steam.waits(), pauses(&[5, 15]));
    assert_eq!(folder.games().len(), 5);
}

#[test]
fn a_bad_moment_of_steam_is_tried_again_once() {
    let failures: [(MakeAnswer, &str, &str); 3] = [
        (
            || status(500),
            "unexpected",
            "GetGameAchievements answered 500",
        ),
        (
            || status(503),
            "unexpected",
            "GetGameAchievements answered 503",
        ),
        (
            || Err(Failure::NoAnswer),
            "unexpected",
            "GetGameAchievements did not answer",
        ),
    ];
    for (answer, expected, text) in failures {
        let folder = Folder::new();
        let once = FakeSteam::new(five_games()).with_attempts(
            "GetGameAchievements",
            "20",
            move |attempt| (attempt == 0).then(answer),
        );
        folder.sync(&once).unwrap();
        assert_eq!(once.waits(), [RETRY]);
        assert_eq!(folder.games().len(), 5);

        let folder = Folder::new();
        let always = FakeSteam::new(five_games()).with("GetGameAchievements", "20", answer);
        let error = folder.sync(&always).expect_err("the sync stops");
        assert_eq!(reason(&error), expected);
        assert_eq!(error.to_string(), text);
        assert_eq!(always.waits(), [RETRY]);
        assert_eq!(folder.left(), (4, 0));
    }
}

#[test]
fn without_a_connection_it_stops_at_once() {
    let folder = Folder::new();
    let steam =
        FakeSteam::new(five_games()).with("GetPlayerAchievements", "20", || Err(Failure::Offline));
    let error = folder.sync(&steam).expect_err("the sync stops");
    assert_eq!(reason(&error), "offline");
    assert_eq!(steam.waits(), []);
    assert_eq!(folder.left(), (4, 0));
}

#[test]
fn a_rejected_key_is_not_a_private_profile() {
    let private = || {
        let body = json!({"playerstats": {"error": "Profile is not public", "success": false}});
        Ok(response(403, None, body.to_string()))
    };
    let cases: [(MakeAnswer, &str); 3] = [
        (|| status(401), "rejected"),
        (|| status(403), "rejected"),
        (private, "private"),
    ];
    for (answer, expected) in cases {
        let folder = Folder::new();
        let steam = FakeSteam::new(five_games()).with("GetPlayerAchievements", "20", answer);
        let error = folder.sync(&steam).expect_err("the sync stops");
        assert_eq!(reason(&error), expected);
        assert_eq!(steam.waits(), []);
        assert_eq!(folder.left(), (4, 0));

        for call in ["ResolveVanityURL", "GetPlayerSummaries"] {
            let steam = FakeSteam::new([]).with(call, "", answer);
            let profile = match call {
                "ResolveVanityURL" => "example-toad",
                _ => ACCOUNT,
            };
            let error = find(&Folder::new(), &steam, profile).expect_err("the key is no good");
            assert_eq!(reason(&error), expected, "{call}");
        }
    }
}

#[test]
fn a_program_enters_with_achievements_and_a_game_always_does() {
    let kind = |id, kind, achievements: &[Unlock]| FakeGame {
        kind,
        ..game(id, achievements)
    };
    let folder = Folder::new();
    let steam = FakeSteam::new([
        kind(10, Some(6), &[("a", false, 0)]),
        kind(20, Some(6), &[]),
        kind(30, None, &[]),
        kind(40, Some(4), &[]),
    ]);
    folder.sync(&steam).unwrap();
    let ids: Vec<_> = folder
        .games()
        .into_iter()
        .map(|game| game.store_id)
        .collect();
    assert_eq!(ids, ["10", "30", "40"]);
    assert_eq!(folder.left(), (0, 0));
}

#[test]
fn the_kinds_are_asked_in_batches() {
    let folder = Folder::new();
    let steam = FakeSteam::new((1..=450).map(|id| game(id, &[])));
    folder
        .run(&steam, |client, library| {
            client.start_sync(library, ACCOUNT)
        })
        .unwrap();
    assert_eq!(steam.count("GetItems"), 3);
    assert_eq!(folder.left(), (450, 0));
}

#[test]
fn a_bad_answer_about_the_kinds_does_not_start_the_sync() {
    let folder = Folder::new();
    let steam =
        FakeSteam::new(three_games()).with("GetItems", "", || Ok(ok(json!({"response": {}}))));
    let error = folder.sync(&steam).expect_err("the sync stops");
    assert_eq!(reason(&error), "unexpected");
    assert_eq!(folder.left(), (0, 0));
    assert_eq!(folder.games(), []);
}

fn find(folder: &Folder, steam: &FakeSteam, profile: &str) -> Result<String, Error> {
    let profile = Profile::parse(profile).expect("the profile is recognized");
    folder.run(steam, |client, library| {
        client.find_account(library, &profile)
    })
}

#[test]
fn the_account_is_found_by_its_name_or_its_number() {
    let steam = FakeSteam::new([]);
    let folder = Folder::new();
    for profile in ["example-toad", ACCOUNT] {
        assert_eq!(find(&folder, &steam, profile).unwrap(), ACCOUNT);
    }
    for profile in ["nobody", "70000000000000009"] {
        let error = find(&folder, &steam, profile).expect_err("the profile does not exist");
        assert_eq!(reason(&error), "not found");
    }

    let odd: [MakeAnswer; 2] = [
        || Ok(ok(json!({"response": {"success": 7}}))),
        || Ok(ok(json!({"response": {"success": 1, "steamid": "me"}}))),
    ];
    for answer in odd {
        let steam = FakeSteam::new([]).with("ResolveVanityURL", "", answer);
        let error = find(&folder, &steam, "example-toad").expect_err("it is not an answer");
        assert_eq!(reason(&error), "unexpected");
    }
}

#[test]
fn a_library_only_has_the_games_of_one_account() {
    let folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    let other = || {
        FakeSteam::new([game(40, &[])]).with("GetPlayerSummaries", "", || {
            Ok(ok(
                json!({"response": {"players": [{"steamid": "70000000000000002"}]}}),
            ))
        })
    };
    let is_other = |error: Error| matches!(error, Error::Library(library::Error::OtherAccount));
    let error = find(&folder, &other(), "70000000000000002").expect_err("it is another account");
    assert!(is_other(error));
    let error = folder
        .run(&other(), |client, library| {
            client.start_sync(library, "70000000000000002")
        })
        .expect_err("it is another account");
    assert!(is_other(error));
    assert_eq!(folder.contents(), before);
    assert_eq!(folder.left(), (0, 0));

    // The key is not part of the account, so the same one can come with another key.
    assert_eq!(
        find(&folder, &FakeSteam::new([]), ACCOUNT).unwrap(),
        ACCOUNT
    );
}

#[test]
fn a_profile_is_recognized_in_every_form() {
    let parse = |text: &str| Profile::parse(text);
    for text in [
        "https://steamcommunity.com/profiles/70000000000000001",
        "http://steamcommunity.com/profiles/70000000000000001/",
        "https://www.steamcommunity.com/profiles/70000000000000001/games/?tab=all",
        "steamcommunity.com/profiles/70000000000000001#here",
        "www.steamcommunity.com/profiles/70000000000000001?l=spanish",
        "  70000000000000001\n",
    ] {
        assert_eq!(parse(text), Some(Profile::Id(ACCOUNT.to_owned())), "{text}");
    }
    for text in [
        "https://steamcommunity.com/id/example-toad",
        "HTTPS://SteamCommunity.com/id/example-toad/",
        "steamcommunity.com/id/example-toad/games?tab=all",
        "www.steamcommunity.com/id/example-toad",
        "example-toad",
    ] {
        let name = Profile::Name("example-toad".to_owned());
        assert_eq!(parse(text), Some(name), "{text}");
    }
    assert_eq!(
        parse("steamcommunity.com/id/12345"),
        Some(Profile::Name("12345".to_owned())),
        "a name can be a number"
    );

    for text in [
        "",
        "   ",
        "https://s.team/p/x",
        "s.team/p/x",
        "https://example.com/id/example-toad",
        "https://steamcommunity.com.example.com/id/example-toad",
        "https://example.com/steamcommunity.com/id/example-toad",
        "https://steamcommunity.com@example.com/id/example-toad",
        "steamcommunity.com",
        "steamcommunity.com/id/",
        "steamcommunity.com/app/10",
        "steamcommunity.com/profiles/example-toad",
        "steamcommunity.com/profiles/7000000000000000",
        "7000000000000000",
        "700000000000000011",
        "two words",
        "español",
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
}

/// The name of a profile goes in an address, and a key must not.
#[test]
fn a_key_is_not_the_name_of_a_profile() {
    let digits = "1".repeat(32);
    for key in [
        KEY,
        &KEY.to_lowercase(),
        &KEY.to_uppercase(),
        &format!("  {KEY}\n"),
        &digits,
    ] {
        assert!(Key::parse(key).is_some(), "{key}");
        assert_eq!(Profile::parse(key), None, "{key}");
        let key = key.trim();
        for link in [
            format!("https://steamcommunity.com/id/{key}"),
            format!("steamcommunity.com/id/{key}/games?tab=all"),
        ] {
            assert_eq!(Profile::parse(&link), None, "{link}");
        }
    }

    // Nor if there is something else next to it.
    for text in [
        format!("{KEY}{KEY}"),
        format!("frog{KEY}"),
        format!("{KEY}-frog"),
        format!("{KEY}_frog"),
    ] {
        assert_eq!(Profile::parse(&text), None, "{text}");
        let link = format!("https://steamcommunity.com/id/{text}");
        assert_eq!(Profile::parse(&link), None, "{link}");
    }

    let shorter = &KEY[1..];
    let in_two_parts = format!("{}-{}", &KEY[..20], &KEY[..20]);
    for text in [shorter, &in_two_parts] {
        let name = Profile::Name(text.to_owned());
        assert_eq!(Profile::parse(text), Some(name.clone()));
        let link = format!("https://steamcommunity.com/id/{text}");
        assert_eq!(Profile::parse(&link), Some(name));
    }
}

#[test]
fn a_key_is_32_hexadecimal_digits_and_does_not_show_itself() {
    let key = Key::parse(&format!("  {KEY}\n")).unwrap();
    assert_eq!(key.reveal(), KEY);
    assert!(!shows_the_key(&format!("{key:?}")));

    for text in [
        "",
        &KEY[1..],
        &format!("{KEY}0"),
        "0123456789ABCDEF 0123456789abcde",
        "0123456789ABCDEFG123456789abcdef",
        "０123456789ABCDEF0123456789abc",
    ] {
        assert!(Key::parse(text).is_none(), "{text}");
    }
}

#[test]
fn only_the_calls_that_need_the_key_have_it() {
    let folder = Folder::new();
    let steam = FakeSteam::new(three_games());
    find(&folder, &steam, ACCOUNT).unwrap();
    find(&folder, &steam, "example-toad").unwrap();
    folder.sync(&steam).unwrap();

    for received in steam.received().iter() {
        let public = ["GetItems", "GetGameAchievements"].contains(&&*received.call);
        assert_eq!(received.has_key, !public, "{received:?}");
    }
}

/// What a sync says while it works, from the beginning or from where it was.
fn progress(folder: &Folder, steam: &FakeSteam, starts: bool) -> (Vec<Progress>, bool) {
    let mut seen = Vec::new();
    let result = folder.run(steam, |client, library| {
        if starts {
            client.start_sync(library, ACCOUNT)?;
        }
        client.resume_sync(library, NOW, &mut |progress| {
            // What it says is already saved.
            if let Some(Finished::Saved(game)) = &progress.finished {
                assert!(folder.games().contains(game), "{game:?}");
            }
            seen.push(progress);
        })
    });
    assert!(!shows_the_key(&format!("{seen:?}")));
    (seen, result.is_ok())
}

/// How many are done, of how many, and which game it finished with.
fn steps(seen: &[Progress]) -> Vec<(u32, u32, Option<String>)> {
    seen.iter()
        .map(|progress| {
            let finished = progress.finished.as_ref().map(|finished| match finished {
                Finished::Saved(game) => format!("saved {}", game.store_id),
                Finished::Incomplete(game) => format!("incomplete {}", game.store_id),
                Finished::LeftOut => "left out".to_owned(),
            });
            (progress.done, progress.total, finished)
        })
        .collect()
}

#[test]
fn the_progress_says_the_game_and_how_many_are_done() {
    let folder = Folder::new();
    let steam = FakeSteam::new(three_games());
    let (seen, complete) = progress(&folder, &steam, true);
    assert!(complete);
    let step = |done, finished: &str| (done, 3, Some(finished.to_owned()));
    assert_eq!(
        steps(&seen),
        [
            (0, 3, None),
            step(1, "saved 10"),
            step(2, "saved 20"),
            step(3, "saved 30"),
        ]
    );
    let saved: Vec<_> = seen
        .into_iter()
        .filter_map(|progress| match progress.finished? {
            Finished::Saved(game) => Some(game),
            _ => None,
        })
        .collect();
    assert_eq!(saved, folder.games());
}

#[test]
fn the_progress_counts_the_whole_library_after_continuing() {
    let folder = Folder::new();
    let busy =
        FakeSteam::new(three_games()).with("GetGameAchievements", "20", || Err(Failure::Offline));
    let (seen, complete) = progress(&folder, &busy, true);
    assert!(!complete);
    assert_eq!(steps(&seen).last().unwrap().0, 1);

    let steam = FakeSteam::new(three_games()).with("GetGameAchievements", "20", || {
        Ok(with_result(2, json!({})))
    });
    let (seen, complete) = progress(&folder, &steam, false);
    assert!(complete);
    assert_eq!(
        steps(&seen),
        [
            (1, 3, None),
            (2, 3, Some("incomplete 20".to_owned())),
            (3, 3, Some("saved 30".to_owned())),
        ],
        "the incomplete one also counts as done"
    );
}

#[test]
fn a_program_that_does_not_enter_is_also_done() {
    let folder = Folder::new();
    let steam = FakeSteam::new([
        FakeGame {
            kind: Some(6),
            ..game(10, &[])
        },
        game(20, &[]),
    ]);
    let (seen, _) = progress(&folder, &steam, true);
    assert_eq!(
        steps(&seen)[1..],
        [
            (1, 2, Some("left out".to_owned())),
            (2, 2, Some("saved 20".to_owned())),
        ]
    );
}

/// The path of the cover of each game.
fn covers(folder: &Folder) -> Vec<Option<String>> {
    folder.games().into_iter().map(|game| game.cover).collect()
}

#[test]
fn the_store_says_what_a_game_is_and_where_its_cover_is() {
    let folder = Folder::new();
    let kind = |id, kind, cover| FakeGame {
        kind: Some(kind),
        assets: assets(id, cover),
        ..game(id, &[])
    };
    let steam = FakeSteam::new([
        kind(10, 0, "library_600x900.jpg"),
        kind(20, 6, "library_600x900.jpg"),
        kind(30, 0, "0123abcd/library_capsule.jpg"),
        kind(40, 0, "portrait.png"),
    ]);
    folder.sync(&steam).unwrap();
    assert_eq!(steam.count("GetItems"), 1, "one call says both");
    let path = |path: &str| Some(format!("steam/apps/{path}?t=1700000000"));
    assert_eq!(
        covers(&folder),
        [
            path("10/library_600x900.jpg"),
            path("30/0123abcd/library_capsule.jpg"),
            path("40/portrait.png"),
        ],
        "the second one is a program"
    );
}

#[test]
fn a_game_without_a_good_cover_is_synced_like_the_others() {
    let with = |change: fn(&mut Value)| {
        let mut assets = assets(10, "library_600x900.jpg");
        change(&mut assets);
        assets
    };
    let bad = [
        ("nothing about images", Value::Null),
        ("no assets", json!({})),
        ("another type", json!("steam/apps/10/library_600x900.jpg")),
        ("no cover", with(|a| a["library_capsule"] = Value::Null)),
        ("an empty cover", with(|a| a["library_capsule"] = json!(""))),
        ("a number", with(|a| a["library_capsule"] = json!(10))),
        ("no format", with(|a| a["asset_url_format"] = Value::Null)),
        (
            "nowhere to put it",
            with(|a| a["asset_url_format"] = json!("steam/apps/10/")),
        ),
        (
            "a folder above",
            with(|a| a["library_capsule"] = json!("../../10.jpg")),
        ),
        ("a space", with(|a| a["library_capsule"] = json!("a b.jpg"))),
        (
            "another server",
            with(|a| a["library_capsule"] = json!("@example.com:80")),
        ),
        (
            "a letter with an accent",
            with(|a| a["library_capsule"] = json!("á.jpg")),
        ),
        (
            "a backslash",
            with(|a| a["library_capsule"] = json!("a\\b.jpg")),
        ),
        (
            "the root of the server",
            with(|a| a["asset_url_format"] = json!("/steam/${FILENAME}")),
        ),
    ];
    for (reason, assets) in bad {
        let folder = Folder::new();
        let steam = FakeSteam::new([
            FakeGame {
                assets,
                ..game(10, &[("a", true, LAST.0)])
            },
            game(20, &[]),
        ]);
        folder
            .sync(&steam)
            .unwrap_or_else(|error| panic!("{reason}: {error}"));
        assert_eq!(covers(&folder), [None, None], "{reason}");
        assert_eq!(folder.left(), (0, 0), "{reason}");
    }
}

#[test]
fn the_new_cover_of_a_saved_game_does_not_wait_for_its_achievements() {
    let folder = Folder::new();
    let sync = |cover: Option<&str>, starts_only: bool| {
        let steam = FakeSteam::new([FakeGame {
            assets: cover.map_or(Value::Null, |cover| assets(10, cover)),
            ..game(10, &[])
        }]);
        folder
            .run(&steam, |client, library| {
                client.start_sync(library, ACCOUNT)?;
                match starts_only {
                    true => Ok(()),
                    false => client.resume_sync(library, NOW, &mut |_| {}),
                }
            })
            .unwrap();
        covers(&folder).remove(0).unwrap()
    };
    let path = |name: &str| format!("steam/apps/10/{name}?t=1700000000");
    assert_eq!(sync(Some("old.jpg"), false), path("old.jpg"));
    assert_eq!(sync(None, false), path("old.jpg"));
    assert_eq!(sync(Some("new.jpg"), true), path("new.jpg"));
}

/// What the library has about the page of each game.
fn details(folder: &Folder) -> Vec<Details> {
    let games = folder.games().into_iter();
    games.map(|game| game.details).collect()
}

/// What [`page`] says, with the large cover of [`large`].
fn all_details() -> Details {
    Details {
        large_cover: Some("steam/apps/10/large_2x.jpg?t=1700000000".to_owned()),
        developers: Some("Studio".to_owned()),
        released_at: Some(Timestamp(1_303_186_800)),
        reviews: Some(Reviews {
            positive: 95,
            count: 23_429,
        }),
    }
}

/// The images of a game that also has a large cover.
fn large(file: &str) -> Value {
    let mut assets = assets(10, "small.jpg");
    assets["library_capsule_2x"] = json!(file);
    assets
}

#[test]
fn the_page_of_a_game_says_who_made_it_when_and_what_people_think() {
    let folder = Folder::new();
    let steam = FakeSteam::new([
        FakeGame {
            assets: large("large_2x.jpg"),
            page: page(&["Studio"]),
            ..game(10, &[])
        },
        FakeGame {
            page: page(&["Orteil", "DashNet"]),
            ..game(20, &[])
        },
    ]);
    folder.sync(&steam).unwrap();
    assert_eq!(steam.count("GetItems"), 1, "one call says it all");
    let small = Some("steam/apps/10/small.jpg?t=1700000000".to_owned());
    assert_eq!(covers(&folder), [small, None]);
    assert_eq!(
        details(&folder),
        [
            all_details(),
            Details {
                large_cover: None,
                developers: Some("Orteil, DashNet".to_owned()),
                ..all_details()
            }
        ]
    );
}

#[test]
fn something_missing_or_strange_in_a_page_does_not_take_the_rest_with_it() {
    let studio = Details {
        developers: None,
        ..all_details()
    };
    let release = Details {
        released_at: None,
        ..all_details()
    };
    let reviews = Details {
        reviews: None,
        ..all_details()
    };
    let cover = Details {
        large_cover: None,
        ..all_details()
    };
    type Change = fn(&mut FakeGame);
    let cases: Vec<(&str, Change, &Details)> = vec![
        (
            "no basic_info",
            |game| game.page["basic_info"] = Value::Null,
            &studio,
        ),
        (
            "no developers",
            |game| game.page["basic_info"]["developers"] = json!([]),
            &studio,
        ),
        (
            "a developer without a name",
            |game| game.page["basic_info"]["developers"] = json!([{"name": ""}, {}, 7]),
            &studio,
        ),
        (
            "no release",
            |game| game.page["release"] = Value::Null,
            &release,
        ),
        (
            "a date of 0",
            |game| game.page["release"]["steam_release_date"] = json!(0),
            &release,
        ),
        (
            "a date as text",
            |game| game.page["release"]["steam_release_date"] = json!("Soon"),
            &release,
        ),
        (
            "no reviews yet",
            |game| game.page["reviews"]["summary_filtered"]["review_count"] = json!(0),
            &reviews,
        ),
        (
            "more than 100 %",
            |game| game.page["reviews"]["summary_filtered"]["percent_positive"] = json!(101),
            &reviews,
        ),
        (
            "reviews with another form",
            |game| game.page["reviews"] = json!([true]),
            &reviews,
        ),
        (
            "a folder above",
            |game| game.assets = large("../large_2x.jpg"),
            &cover,
        ),
        (
            "no large cover",
            |game| game.assets = assets(10, "small.jpg"),
            &cover,
        ),
    ];
    for (reason, change, expected) in cases {
        let folder = Folder::new();
        let mut changed = FakeGame {
            assets: large("large_2x.jpg"),
            page: page(&["Studio"]),
            ..game(10, &[("a", true, LAST.0)])
        };
        change(&mut changed);
        folder
            .sync(&FakeSteam::new([changed]))
            .unwrap_or_else(|error| panic!("{reason}: {error}"));
        assert_eq!(details(&folder), std::slice::from_ref(expected), "{reason}");
        assert_eq!(folder.left(), (0, 0), "{reason}");
        assert!(covers(&folder)[0].is_some(), "{reason}");
    }
}

#[test]
fn each_achievement_has_its_icon_its_rarity_and_whether_it_is_secret() {
    /// What Steam says about one achievement, and what stays in the library.
    type Case = (Value, (Option<&'static str>, Option<bool>, Option<u16>));
    let cases: Vec<Case> = vec![
        (
            json!({"hidden": false, "icon": "0a1b.jpg", "player_percent_unlocked": "73.9"}),
            (Some("0a1b.jpg"), Some(false), Some(739)),
        ),
        (
            json!({"hidden": true, "icon": "", "player_percent_unlocked": "0.0"}),
            (None, Some(true), Some(0)),
        ),
        (
            json!({"icon": "../a.jpg", "player_percent_unlocked": "abc"}),
            (None, Some(true), None),
        ),
        (
            json!({"hidden": "no", "icon": "a/b.jpg", "player_percent_unlocked": "120"}),
            (None, Some(true), None),
        ),
        (json!({"icon": 7}), (None, Some(true), None)),
        (
            json!({"icon": "a..jpg", "player_percent_unlocked": 12.5}),
            (None, Some(true), None),
        ),
        (
            json!({"hidden": false, "player_percent_unlocked": "100"}),
            (None, Some(false), Some(1000)),
        ),
        (
            json!({"hidden": false, "player_percent_unlocked": "NaN"}),
            (None, Some(false), None),
        ),
    ];
    const IDS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let (said, expected): (Vec<_>, Vec<_>) = cases.into_iter().unzip();
    let list: Vec<_> = said
        .into_iter()
        .zip(IDS)
        .map(|(mut one, id)| {
            one["internal_name"] = json!(id);
            one
        })
        .collect();
    let mut steam = FakeSteam::new([game(10, &IDS.map(|id| (id, false, 0)))]);
    steam.instead = Some(Box::new(move |call, _, _| {
        let body = json!({"response": {"achievements": list}});
        (call == "GetGameAchievements").then(|| Ok(ok(body)))
    }));

    let folder = Folder::new();
    folder.sync(&steam).unwrap();
    let achievements = folder.contents().remove(0).1;
    let saved: Vec<_> = achievements
        .iter()
        .map(|one| (one.icon.as_deref(), one.secret, one.rarity))
        .collect();
    let path = |file| format!("steamcommunity/public/images/apps/10/{file}");
    let expected: Vec<_> = expected
        .into_iter()
        .map(|(icon, secret, rarity)| (icon.map(path), secret, rarity))
        .collect();
    let expected: Vec<_> = expected
        .iter()
        .map(|(icon, secret, rarity)| (icon.as_deref(), *secret, *rarity))
        .collect();
    assert_eq!(saved, expected);
}

#[test]
fn the_languages_have_the_name_that_steam_gives_them() {
    for (tag, expected) in [
        ("en", "english"),
        ("es", "spanish"),
        ("es-MX", "spanish"),
        ("es-419", "latam"),
        ("pt-BR", "brazilian"),
        ("PT-br", "brazilian"),
        ("pt", "portuguese"),
        ("pt-PT", "portuguese"),
        ("ko", "koreana"),
        ("zh-Hant", "tchinese"),
        ("zh", "schinese"),
        ("qaa", "english"),
        ("", "english"),
    ] {
        assert_eq!(steam_language(tag), expected, "{tag}");
    }
}

#[test]
fn another_language_changes_the_texts_and_nothing_else() {
    let mut folder = Folder::new();
    folder.sync(&FakeSteam::new(three_games())).unwrap();
    let before = folder.contents();

    folder.language = "es";
    let steam = FakeSteam::new(three_games());
    folder.sync(&steam).unwrap();
    let asked = steam.received().iter().any(|received| {
        received.call == "GetOwnedGames" && received.parameters["language"] == "spanish"
    });
    assert!(
        asked,
        "the names of the games are asked in the same language"
    );

    let mut after = folder.contents();
    assert_ne!(after, before);
    for (_, achievements) in &mut after {
        for one in achievements {
            assert!(one.name.ends_with(" in spanish"), "{one:?}");
            one.name = one.name.replace("spanish", "english");
            one.description = one
                .description
                .take()
                .map(|text| text.replace("spanish", "english"));
        }
    }
    assert_eq!(after, before);
}

#[test]
fn every_error_says_the_call_and_not_what_was_in_it() {
    let folder = Folder::new();
    let cases: [(MakeAnswer, &str); 5] = [
        (|| status(500), "GetOwnedGames answered 500"),
        (|| status(401), "GetOwnedGames answered 401"),
        (|| Err(Failure::NoAnswer), "GetOwnedGames did not answer"),
        (
            || Err(Failure::Offline),
            "GetOwnedGames could not reach Steam",
        ),
        (|| too_many(None), "GetOwnedGames has to wait"),
    ];
    for (answer, expected) in cases {
        let steam = FakeSteam::new([]).with("GetOwnedGames", "", answer);
        // `Folder::run` checks that none of them shows the key.
        let error: steam::Error = folder.sync(&steam).expect_err("the sync stops");
        assert_eq!(error.to_string(), expected);
    }
}
