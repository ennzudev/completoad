//! A sync, which works while the person does something else.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use completoad_core::{
    library::{Library, Timestamp},
    shelf::Shelf,
    steam::{self, Progress, Steam, Wait},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{Context, Task, Window, prelude::*};

use super::{Action, Home, SavedKey, notice::Stopped};
use crate::{covers::CoverImages, data::Contents};

/// How the one that is working goes.
#[derive(Default)]
pub struct Syncing {
    /// How many games are done, and how many there are. `None` until Steam gives the list.
    pub progress: Option<(u32, u32)>,
    pub pause: Option<Pause>,
}

/// Steam asked to wait.
pub struct Pause {
    pub seconds: u32,
    _countdown: Task<()>,
}

/// What a sync says while it works.
pub enum Event {
    /// The new list is in the library.
    Listed(Shelf),
    Progress(Progress),
    Pause(Duration),
}

/// What a sync gives back when it ends.
pub struct Done {
    pub library: Library,
    /// `None` if the library does not say.
    pub contents: Option<Contents>,
    /// Whether the games that are left are the ones of this sync.
    pub has_list: bool,
    pub result: Result<(), steam::Error>,
}

impl Home {
    /// Brings the games. `action` says whether it asks for all of them or continues.
    pub(super) fn sync(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let saved = match &self.key {
            SavedKey::Ready(saved) => saved.clone(),
            // The system may let the app read it now.
            SavedKey::Unreadable => return self.read_key(true, window, cx),
            SavedKey::Reading | SavedKey::Missing => return,
        };
        let Some(mut library) = self.library.take() else {
            return;
        };
        self.syncing = Some(Syncing::default());
        self.stopped = None;
        self.incomplete_hidden = false;
        self.images.update(cx, CoverImages::try_again);
        // The button that started it is not there anymore.
        window.focus(&self.focus_handle, cx);
        cx.notify();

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
            let mut has_list = action == Action::Continue;
            let mut bring = || {
                if !has_list {
                    steam.start_sync(&mut library, &saved.account)?;
                    has_list = true;
                    send(Event::Listed(Shelf::read(&library)?));
                }
                steam.resume_sync(&mut library, now(), &mut |progress| {
                    send(Event::Progress(progress));
                })
            };
            let result = bring();
            let (contents, result) = match Contents::read(&library) {
                Ok(contents) => (Some(contents), result),
                Err(error) => (None, result.and(Err(error.into()))),
            };
            Done {
                library,
                contents,
                has_list,
                result,
            }
        });
        self.work = cx.spawn_in(window, async move |home, cx| {
            // It ends when the work does, because it has the other side.
            while let Some(event) = received.next().await {
                let _ = home.update(cx, |home, cx| home.receive(event, cx));
            }
            let done = work.await;
            let _ = home.update(cx, |home, cx| home.finish_sync(done, cx));
        });
    }

    pub(super) fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        let Some(syncing) = &mut self.syncing else {
            return;
        };
        match event {
            Event::Listed(shelf) => {
                self.shelf.update(cx, |view, cx| view.set(shelf, cx));
                self.read_game_again(cx);
            }
            Event::Progress(progress) => {
                *syncing = Syncing {
                    progress: Some((progress.done, progress.total)),
                    pause: None,
                };
                self.game_finished(&progress, cx);
                if let Some(finished) = progress.finished {
                    self.shelf.update(cx, |view, cx| view.update(finished, cx));
                }
            }
            Event::Pause(pause) => {
                let seconds = u32::try_from(pause.as_secs()).unwrap_or(u32::MAX);
                syncing.pause = (seconds > 0).then(|| Pause {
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
        let Some(Syncing { pause, .. }) = &mut self.syncing else {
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

    pub(super) fn finish_sync(&mut self, done: Done, cx: &mut Context<Self>) {
        self.library = Some(done.library);
        self.syncing = None;
        if let Some(contents) = done.contents {
            self.has(contents, cx);
        }
        self.read_game_again(cx);
        self.stopped = done.result.err().map(|error| {
            eprintln!("Could not bring the games: {error}");
            Stopped {
                trouble: (&error).into(),
                left: if done.has_list {
                    self.last_sync.left
                } else {
                    0
                },
            }
        });
        cx.notify();
    }
}

fn now() -> Timestamp {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Timestamp(now.map_or(0, |now| now.as_secs().cast_signed()))
}
