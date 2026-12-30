//! The window: it connects Steam, brings the games and says how they are.
//!
//! The network and the library are only used outside of the thread of the window. The library has
//! one owner at a time: the window, or the work that is using it.

mod closed;
mod view;

#[cfg(test)]
pub mod tests;

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use completoad_core::{
    i18n::{TextId, Texts},
    library::{self, Library, Store, Timestamp},
    steam::{self, Key, Profile, Progress, Steam, Transport, Wait},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    Context, Entity, FocusHandle, Focusable, KeyBinding, Task, Window, actions, prelude::*,
};

use closed::Closed;

use crate::{
    colors::Colors,
    data::Problem as LibraryProblem,
    text_field::{self, TextField},
};

actions!(home, [FocusNext, FocusPrevious]);

pub fn key_bindings() -> impl IntoIterator<Item = KeyBinding> {
    [
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
    ]
}

/// How the window reaches Steam.
#[derive(Clone)]
pub struct Connection {
    pub transport: Arc<dyn Transport>,
    /// Blocks the thread that calls it.
    pub sleep: fn(Duration),
    /// The name of the key in the password store of the system.
    pub credential: String,
}

/// What the library has.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overview {
    games: u32,
    completed: u32,
    achievements: u32,
    /// How many games the last sync did not reach.
    left: u32,
    /// How many games arrived incomplete.
    incomplete: u32,
}

impl Overview {
    pub fn read(library: &Library) -> Result<Self, library::Error> {
        let sync = library.sync_state(Store::Steam)?;
        let mut overview = Self {
            left: sync.left,
            incomplete: sync.incomplete,
            ..Self::default()
        };
        for game in library.games()? {
            overview.games += 1;
            overview.completed += u32::from(game.medal.is_some());
            overview.achievements += game.unlocked;
        }
        Ok(overview)
    }
}

pub struct Home {
    texts: Texts,
    /// Where the app keeps its data. `None` if the system does not say.
    folder: Option<PathBuf>,
    connection: Connection,
    /// `None` while some work has it, or if it did not open.
    library: Option<Library>,
    overview: Overview,
    saved: Option<Saved>,
    screen: Screen,
    key_field: Entity<TextField>,
    profile_field: Entity<TextField>,
    focus_handle: FocusHandle,
    /// What [`Action::Retry`] repeats.
    again: Action,
    work: Task<()>,
}

/// The key that the password store of the system has, and whose it is.
#[derive(Clone)]
struct Saved {
    account: String,
    key: Arc<Key>,
}

enum Screen {
    /// The library did not open.
    Closed(Closed),
    /// The system has not said yet whether there is a key.
    Opening,
    Connect(Connect),
    Importing(Importing),
    /// If there was no problem, it can still say that some games are left or arrived incomplete.
    Ready(Option<Notice>),
}

#[derive(Default)]
struct Connect {
    checking: bool,
    key_problem: Option<TextId>,
    profile_problem: Option<TextId>,
    problem: Option<Notice>,
}

#[derive(Default)]
struct Importing {
    progress: Option<Progress>,
    pause: Option<Pause>,
}

/// Steam asked to wait.
struct Pause {
    seconds: u32,
    _countdown: Task<()>,
}

/// Something to tell, and what can be done about it.
#[derive(Clone, Copy)]
struct Notice {
    kind: Kind,
    text: TextId,
    action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Error,
    Warning,
    Wait,
}

/// What each button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    OpenPage,
    Connect,
    ChangeKey,
    Cancel,
    /// Asks Steam for everything again.
    Sync,
    /// Brings the games that the last sync did not reach.
    Continue,
    Retry,
    /// Tries to open the library again.
    OpenAgain,
    OpenFolder,
    Download,
    Quit,
}

/// What a sync says while it works.
enum Event {
    Progress(Progress),
    Pause(Duration),
}

/// What a sync gives back when it ends.
struct Done {
    library: Library,
    /// `None` if the library does not say.
    overview: Option<Overview>,
    /// What to do to try again.
    again: Action,
    result: Result<(), steam::Error>,
}

/// Where the window says that something went wrong.
enum Problem {
    Profile(TextId),
    Notice(Notice),
}

impl Problem {
    fn new(error: &steam::Error, left: u32) -> Self {
        let error_with = |text, action| {
            Self::Notice(Notice {
                kind: Kind::Error,
                text,
                action,
            })
        };
        match error {
            steam::Error::ProfileNotFound => Self::Profile(TextId::ProblemProfileNotFound),
            steam::Error::Library(library::Error::OtherAccount) => {
                Self::Profile(TextId::ProblemOtherAccount)
            }
            steam::Error::Library(_) => error_with(TextId::ProblemLibraryNotSaved, Action::Retry),
            steam::Error::KeyRejected { .. } => {
                error_with(TextId::ProblemKeyRejected, Action::ChangeKey)
            }
            steam::Error::ProfilePrivate => {
                error_with(TextId::ProblemProfilePrivate, Action::Retry)
            }
            steam::Error::Offline { .. } if left > 0 => {
                error_with(TextId::ProblemOfflineLeft { count: left }, Action::Continue)
            }
            steam::Error::Offline { .. } => error_with(TextId::ProblemOffline, Action::Retry),
            steam::Error::Unexpected { .. } | steam::Error::NoAnswer { .. } if left > 0 => {
                error_with(
                    TextId::ProblemSteamDownLeft { count: left },
                    Action::Continue,
                )
            }
            steam::Error::Busy { .. } if left > 0 => Self::Notice(Notice {
                kind: Kind::Warning,
                text: TextId::ProblemBusy { count: left },
                action: Action::Continue,
            }),
            steam::Error::Busy { .. }
            | steam::Error::Unexpected { .. }
            | steam::Error::NoAnswer { .. } => error_with(TextId::ProblemSteamDown, Action::Retry),
        }
    }
}

impl Home {
    pub fn new(
        texts: Texts,
        library: Result<(Library, Overview), LibraryProblem>,
        folder: Option<PathBuf>,
        connection: Connection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.set_global(Colors::for_appearance(window.appearance()));
        cx.observe_window_appearance(window, |_, window, cx| {
            cx.set_global(Colors::for_appearance(window.appearance()));
            cx.notify();
        })
        .detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let key_field = cx.new(|cx| TextField::secret(texts.get(TextId::ConnectKey), cx));
        let profile_field = cx.new(|cx| TextField::new(texts.get(TextId::ConnectProfile), cx));
        for field in [&key_field, &profile_field] {
            cx.subscribe(field, |home, field, _: &text_field::Edited, cx| {
                home.forget_problems(&field, cx);
            })
            .detach();
        }

        let mut home = Self {
            texts,
            folder,
            connection,
            library: None,
            overview: Overview::default(),
            saved: None,
            screen: Screen::Opening,
            key_field,
            profile_field,
            focus_handle,
            again: Action::Sync,
            work: Task::ready(()),
        };
        home.opened(library, window, cx);
        home
    }

    /// Continues with the library, or says why it did not open.
    fn opened(
        &mut self,
        library: Result<(Library, Overview), LibraryProblem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match library {
            Ok((library, overview)) => {
                self.library = Some(library);
                self.overview = overview;
                self.work = Self::read_key(&self.connection, window, cx);
                self.show(Screen::Opening, window, cx);
            }
            Err(problem) => {
                let closed = Closed {
                    problem,
                    opening: false,
                };
                self.show(Screen::Closed(closed), window, cx);
            }
        }
    }

    /// Asks the system for the key, and shows a screen or another depending on whether it is there.
    fn read_key(connection: &Connection, window: &Window, cx: &mut Context<Self>) -> Task<()> {
        let reading = cx.read_credentials(&connection.credential);
        cx.spawn_in(window, async move |home, cx| {
            let saved = reading.await.unwrap_or_else(|error| {
                eprintln!("Could not read the key from the system: {error:#}");
                None
            });
            let saved = saved.and_then(|(account, key)| {
                let key = Arc::new(Key::parse(str::from_utf8(&key).ok()?)?);
                Some(Saved { account, key })
            });
            let _ = home.update_in(cx, |home, window, cx| {
                home.saved = saved;
                let screen = match home.saved {
                    Some(_) => Screen::Ready(None),
                    None => Screen::Connect(Connect::default()),
                };
                home.show(screen, window, cx);
            });
        })
    }

    /// Changes the screen, and moves the focus to where the person has something to do.
    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = screen;
        let mut focus = self.focus_handle.clone();
        if let Screen::Connect(connect) = &self.screen {
            self.key_field.update(cx, |field, cx| {
                field.set_enabled(!connect.checking, cx);
                field.set_invalid(connect.key_problem.is_some(), cx);
            });
            self.profile_field.update(cx, |field, cx| {
                field.set_enabled(!connect.checking, cx);
                field.set_invalid(connect.profile_problem.is_some(), cx);
            });
            if !connect.checking {
                let only_profile =
                    connect.key_problem.is_none() && connect.profile_problem.is_some();
                let field = if only_profile {
                    &self.profile_field
                } else {
                    &self.key_field
                };
                focus = field.focus_handle(cx);
            }
        }
        window.focus(&focus, cx);
        cx.notify();
    }

    /// A field that changes is no longer the one that had a problem.
    fn forget_problems(&mut self, field: &Entity<TextField>, cx: &mut Context<Self>) {
        let Screen::Connect(connect) = &mut self.screen else {
            return;
        };
        connect.problem = None;
        if *field == self.key_field {
            connect.key_problem = None;
        } else {
            connect.profile_problem = None;
        }
        field.update(cx, |field, cx| field.set_invalid(false, cx));
        cx.notify();
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::OpenPage => cx.open_url(view::KEY_PAGE),
            Action::Connect => self.connect(window, cx),
            Action::ChangeKey => self.change_key(window, cx),
            Action::Cancel => self.show(Screen::Ready(None), window, cx),
            Action::Sync | Action::Continue => self.sync(action, window, cx),
            Action::Retry => self.run(self.again, window, cx),
            Action::OpenAgain => self.open_again(window, cx),
            Action::OpenFolder => self.open_folder(cx),
            Action::Download => cx.open_url(closed::NEW_VERSION),
            Action::Quit => cx.quit(),
        }
    }

    fn change_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.key_field
            .update(cx, |field, cx| field.set_text("", cx));
        if let Some(saved) = &self.saved {
            let profile = format!("https://steamcommunity.com/profiles/{}", saved.account);
            self.profile_field
                .update(cx, |field, cx| field.set_text(profile, cx));
        }
        self.show(Screen::Connect(Connect::default()), window, cx);
    }

    /// Checks the key and the profile, saves the key and starts to bring the games. If it fails
    /// before it saves the key, everything stays as it was.
    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Connect(Connect {
            checking: false, ..
        }) = self.screen
        else {
            return;
        };
        let key = Key::parse(self.key_field.read(cx).text());
        let profile = Profile::parse(self.profile_field.read(cx).text());
        let (key, profile) = match (key, profile) {
            (Some(key), Some(profile)) => (Arc::new(key), profile),
            (key, profile) => {
                let problems = Connect {
                    key_problem: key.is_none().then_some(TextId::ProblemKeyMalformed),
                    profile_problem: profile
                        .is_none()
                        .then_some(TextId::ProblemProfileUnrecognized),
                    ..Connect::default()
                };
                self.show(Screen::Connect(problems), window, cx);
                return;
            }
        };
        let Some(library) = self.library.take() else {
            return;
        };

        let checking = Connect {
            checking: true,
            ..Connect::default()
        };
        self.show(Screen::Connect(checking), window, cx);

        let connection = self.connection.clone();
        let credential = connection.credential.clone();
        let tag = self.texts.tag();
        let find = cx.background_spawn({
            let key = key.clone();
            async move {
                let wait = |wait: Wait| (connection.sleep)(wait.duration());
                let steam = Steam::new(&*connection.transport, &key, tag, &wait);
                let account = steam.find_account(&library, &profile);
                (library, account)
            }
        });
        self.work = cx.spawn_in(window, async move |home, cx| {
            let (library, account) = find.await;
            let account = match account {
                Ok(account) => account,
                Err(error) => {
                    let _ = home.update_in(cx, |home, window, cx| {
                        home.library = Some(library);
                        home.finish_checking(&error, window, cx);
                    });
                    return;
                }
            };
            let password = key.reveal().as_bytes();
            let Ok(saving) =
                cx.update(|_, cx| cx.write_credentials(&credential, &account, password))
            else {
                return;
            };
            let result = saving.await;
            let _ = home.update_in(cx, |home, window, cx| {
                home.finish_saving(library, Saved { account, key }, result, window, cx);
            });
        });
    }

    fn finish_checking(
        &mut self,
        error: &steam::Error,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        eprintln!("Could not connect Steam: {error}");
        self.again = Action::Connect;
        let mut connect = Connect::default();
        match Problem::new(error, 0) {
            Problem::Profile(text) => connect.profile_problem = Some(text),
            Problem::Notice(notice) => connect.problem = Some(notice),
        }
        self.show(Screen::Connect(connect), window, cx);
    }

    fn finish_saving(
        &mut self,
        library: Library,
        saved: Saved,
        result: gpui::Result<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.library = Some(library);
        if let Err(error) = result {
            eprintln!("Could not save the key in the system: {error:#}");
            self.again = Action::Connect;
            let connect = Connect {
                problem: Some(Notice {
                    kind: Kind::Error,
                    text: TextId::ProblemKeyNotSaved,
                    action: Action::Retry,
                }),
                ..Connect::default()
            };
            self.show(Screen::Connect(connect), window, cx);
            return;
        }
        self.saved = Some(saved);
        for field in [&self.key_field, &self.profile_field] {
            field.update(cx, |field, cx| field.set_text("", cx));
        }
        self.sync(Action::Sync, window, cx);
    }

    /// Brings the games. `action` says whether it asks for all of them or continues.
    fn sync(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saved) = self.saved.clone() else {
            return;
        };
        let Some(mut library) = self.library.take() else {
            return;
        };
        self.show(Screen::Importing(Importing::default()), window, cx);

        let connection = self.connection.clone();
        let tag = self.texts.tag();
        let (events, mut received) = mpsc::unbounded();
        let work = cx.background_spawn(async move {
            // If nobody listens, the window is closed and the app is about to end.
            let send = |event| drop(events.unbounded_send(event));
            let wait = |wait: Wait| {
                if let Wait::Pause(pause) = wait {
                    send(Event::Pause(pause));
                }
                (connection.sleep)(wait.duration());
            };
            let steam = Steam::new(&*connection.transport, &saved.key, tag, &wait);
            let mut again = action;
            let mut bring = || {
                if action == Action::Sync {
                    steam.start_sync(&mut library, &saved.account)?;
                    again = Action::Continue;
                }
                steam.resume_sync(&mut library, now(), &mut |progress| {
                    send(Event::Progress(progress));
                })
            };
            let result = bring();
            let (overview, result) = match Overview::read(&library) {
                Ok(overview) => (Some(overview), result),
                Err(error) => (None, result.and(Err(error.into()))),
            };
            Done {
                library,
                overview,
                again,
                result,
            }
        });
        self.work = cx.spawn_in(window, async move |home, cx| {
            // It ends when the work does, because it has the other side.
            while let Some(event) = received.next().await {
                let _ = home.update(cx, |home, cx| home.receive(event, cx));
            }
            let done = work.await;
            let _ = home.update_in(cx, |home, window, cx| home.finish_sync(done, window, cx));
        });
    }

    fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        let Screen::Importing(importing) = &mut self.screen else {
            return;
        };
        match event {
            Event::Progress(progress) => {
                *importing = Importing {
                    progress: Some(progress),
                    pause: None,
                };
            }
            Event::Pause(pause) => {
                let seconds = u32::try_from(pause.as_secs()).unwrap_or(u32::MAX);
                importing.pause = (seconds > 0).then(|| Pause {
                    seconds,
                    _countdown: Self::count_down(cx),
                });
            }
        }
        cx.notify();
    }

    fn count_down(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |home, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let still_waiting = home.update(cx, |home, cx| home.one_second_less(cx));
                if !still_waiting.unwrap_or(false) {
                    break;
                }
            }
        })
    }

    /// Whether the pause continues.
    fn one_second_less(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        let Screen::Importing(Importing { pause, .. }) = &mut self.screen else {
            return false;
        };
        match pause {
            Some(Pause { seconds, .. }) if *seconds > 1 => {
                *seconds -= 1;
                true
            }
            _ => {
                *pause = None;
                false
            }
        }
    }

    fn finish_sync(&mut self, done: Done, window: &mut Window, cx: &mut Context<Self>) {
        self.library = Some(done.library);
        self.again = done.again;
        if let Some(overview) = done.overview {
            self.overview = overview;
        }
        let problem = done.result.err().map(|error| {
            eprintln!("Could not bring the games: {error}");
            // Before it has the new list, the games that are left are from an earlier sync, and
            // continuing with them would not bring what has changed since then.
            let left = match done.again {
                Action::Continue => self.overview.left,
                _ => 0,
            };
            Problem::new(&error, left)
        });
        match problem {
            Some(Problem::Profile(text)) => {
                self.change_key(window, cx);
                let connect = Connect {
                    profile_problem: Some(text),
                    ..Connect::default()
                };
                self.show(Screen::Connect(connect), window, cx);
            }
            Some(Problem::Notice(notice)) => self.show(Screen::Ready(Some(notice)), window, cx),
            None => self.show(Screen::Ready(None), window, cx),
        }
    }

    /// What the summary has to say besides its numbers.
    fn notice(&self, problem: Option<Notice>) -> Option<Notice> {
        let Overview {
            left, incomplete, ..
        } = self.overview;
        let warning = |text, action| Notice {
            kind: Kind::Warning,
            text,
            action,
        };
        problem
            .or_else(|| {
                (left > 0).then(|| warning(TextId::GamesLeft { count: left }, Action::Continue))
            })
            .or_else(|| {
                let text = TextId::GamesIncomplete { count: incomplete };
                (incomplete > 0).then(|| warning(text, Action::Sync))
            })
    }
}

fn now() -> Timestamp {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Timestamp(now.map_or(0, |now| now.as_secs().cast_signed()))
}
