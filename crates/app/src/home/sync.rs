//! A sync, which works while the person does something else.

use std::{
    mem,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::Duration,
};

use completoad_core::{
    library::{Library, Timestamp},
    moment::{Ago, When},
    shelf::Shelf,
    steam::{self, Failure, Progress, Request, Response, Steam, Transport, Wait},
};
use futures::{StreamExt, channel::mpsc};
use gpui::{Context, Task, Window, prelude::*};

use super::{
    Action, Home, SavedKey,
    notice::{Stopped, Trouble},
};
use crate::{covers::CoverImages, data::Contents};

/// How many seconds the app waits after a sync to start another one on its own.
const BETWEEN_SYNCS: i64 = 30 * 60;
/// The same when there was no connection, so that it does not take long to notice that it is back.
const WITHOUT_CONNECTION: i64 = 5 * 60;

const MINUTE: Duration = Duration::from_secs(60);

/// How the one that is working goes.
#[derive(Default)]
pub struct Syncing {
    /// How many games are done, and how many there are. `None` until Steam gives the list.
    pub progress: Option<(u32, u32)>,
    pub pause: Option<Pause>,
    /// Whether it asks about every game.
    pub is_check: bool,
    /// Whether nobody asked for it. It does not touch what the person is doing, and it gives the
    /// library to whoever needs it.
    pub is_on_its_own: bool,
    pub cut: Arc<Cut>,
}

/// Ends a sync before its time. The call that is already on its way ends, and there are no others.
#[derive(Default)]
pub struct Cut {
    is_cut: Mutex<bool>,
    changed: Condvar,
}

impl Cut {
    fn cut(&self) {
        *self.lock() = true;
        self.changed.notify_all();
    }

    pub fn is_cut(&self) -> bool {
        *self.lock()
    }

    /// Blocks the thread that calls it until some time passes, or until there is nothing to wait
    /// for.
    pub fn sleep(&self, time: Duration) {
        let waiting = self.lock();
        drop(
            self.changed
                .wait_timeout_while(waiting, time, |is_cut| !*is_cut),
        );
    }

    fn lock(&self) -> MutexGuard<'_, bool> {
        self.is_cut
            .lock()
            .expect("nobody panics while they have it")
    }
}

/// Every call of a sync goes through here, until it is cut.
struct UntilCut {
    transport: Arc<dyn Transport>,
    cut: Arc<Cut>,
}

impl Transport for UntilCut {
    fn send(&self, request: &Request<'_>) -> Result<Response, Failure> {
        if self.cut.is_cut() {
            // For the sync, it is as if the connection was lost. It leaves the rest for later.
            return Err(Failure::Offline);
        }
        self.transport.send(request)
    }
}

/// How the last sync of this window ended.
#[derive(Clone, Copy)]
pub struct Ended {
    at: Timestamp,
    without_connection: bool,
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
    /// Brings the games because the person asked for it. `action` says which ones.
    pub(super) fn sync(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        // The system may let the app read it now.
        if matches!(self.key, SavedKey::Unreadable) && self.uses_steam.is_on {
            return self.read_key(Some(action), window, cx);
        }
        if self.start(action, false, window, cx) {
            self.stopped = None;
            // The button that started it is not there anymore.
            self.recover_focus(window, cx);
        }
    }

    /// Brings what is new although nobody asked for it. What the person is doing, where the focus
    /// is and what the menu says stay as they are.
    pub(super) fn sync_on_its_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start(Action::Sync, true, window, cx);
    }

    /// Whether it could start.
    fn start(
        &mut self,
        action: Action,
        is_on_its_own: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let SavedKey::Ready(saved) = &self.key else {
            return false;
        };
        if !self.uses_steam.is_on {
            return false;
        }
        let Some(mut library) = self.library.take() else {
            return false;
        };
        let saved = saved.clone();
        let cut = Arc::new(Cut::default());
        self.syncing = Some(Syncing {
            is_check: match action {
                Action::Check => true,
                Action::Continue => self.last_sync.checking,
                _ => self.last_sync.next_is_a_check((self.connection.now)()),
            },
            is_on_its_own,
            cut: cut.clone(),
            ..Syncing::default()
        });
        self.images.update(cx, CoverImages::try_again);
        cx.notify();

        let connection = self.connection.clone();
        let tag = self.texts.tag();
        let (events, mut received) = mpsc::unbounded();
        let transport = UntilCut {
            transport: connection.transport.clone(),
            cut: cut.clone(),
        };
        let work = cx.background_spawn(async move {
            // If nobody listens, the window is closed and the app is about to end.
            let send = |event| drop(events.unbounded_send(event));
            let wait = |wait: Wait| {
                if let Wait::Pause(pause) = wait {
                    send(Event::Pause(pause));
                }
                (connection.sleep)(&cut, wait.duration());
            };
            let now = connection.now;
            let steam = Steam::new(&transport, &saved.key, tag, &wait);
            let mut has_list = action == Action::Continue;
            let mut bring = || {
                if !has_list {
                    if action == Action::Check {
                        steam.start_sync(&mut library, &saved.account)?;
                    } else {
                        steam.start_update(&mut library, &saved.account, &now)?;
                    }
                    has_list = true;
                    send(Event::Listed(Shelf::read(&library)?));
                }
                steam.resume_sync(&mut library, &now, &mut |progress| {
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
            let _ = home.update_in(cx, |home, window, cx| home.finish_sync(done, window, cx));
        });
        true
    }

    pub(super) fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        let Some(syncing) = &mut self.syncing else {
            return;
        };
        match event {
            Event::Listed(shelf) => {
                self.shelf.update(cx, |view, cx| view.set(shelf, cx));
                self.read_game_again(cx);
                self.read_pinned(cx);
            }
            Event::Progress(progress) => {
                syncing.progress = Some((progress.done, progress.total));
                syncing.pause = None;
                self.game_finished(&progress, cx);
                if let Some(finished) = progress.finished {
                    self.pinned_finished(&finished, cx);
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

    pub(super) fn finish_sync(&mut self, done: Done, window: &mut Window, cx: &mut Context<Self>) {
        self.library = Some(done.library);
        let syncing = self.syncing.take().unwrap_or_default();
        let was_cut = syncing.cut.is_cut() && done.result.is_err();
        if let Some(contents) = done.contents {
            self.has(contents, cx);
        }
        self.read_game_again(cx);
        self.read_pinned(cx);
        // One that was cut did not find any problem. What it left arrives with the next one.
        self.brings_the_rest = was_cut;
        if !was_cut {
            // What the person asks for forgets what stopped before it. One that nobody asked for
            // does not.
            let before = self.stopped.is_some_and(|stopped| stopped.is_check);
            self.stopped = done.result.err().map(|error| {
                eprintln!("Could not bring the games: {error}");
                Stopped {
                    trouble: (&error).into(),
                    left: if done.has_list {
                        self.last_sync.left
                    } else {
                        0
                    },
                    is_check: !done.has_list && (syncing.is_check || before),
                }
            });
            self.ended = Some(Ended {
                at: (self.connection.now)(),
                without_connection: matches!(
                    self.stopped,
                    Some(Stopped {
                        trouble: Trouble::Offline,
                        ..
                    })
                ),
            });
            self.start_clock(window, cx);
        }
        cx.notify();
        self.go_on(window, cx);
    }

    /// Ends the sync that is working, if there is one. It gives the library back with the games
    /// that it did not reach still left.
    pub(super) fn cut_sync(&self) {
        if let Some(syncing) = &self.syncing {
            syncing.cut.cut();
        }
    }

    /// Whether nobody has the library, or the only one that does is a sync that nobody asked for.
    pub(super) fn can_have_library(&self) -> bool {
        let gives_it = |syncing: &Syncing| syncing.is_on_its_own && !syncing.cut.is_cut();
        self.library.is_some() || self.syncing.as_ref().is_some_and(gives_it)
    }

    /// The library is free again, and something may have been waiting for it.
    pub(super) fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((key, profile)) = self.key_to_check.take() {
            self.check_key(key, profile, window, cx);
        } else if mem::take(&mut self.syncs_next) {
            self.sync_on_its_own(window, cx);
        }
    }

    /// Looks at the clock every minute from now on.
    pub(super) fn start_clock(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.clock = cx.spawn_in(window, async move |home, cx| {
            loop {
                cx.background_executor().timer(MINUTE).await;
                let minute = home.update_in(cx, |home, window, cx| {
                    home.tell_the_time(cx);
                    home.sync_if_it_is_time(window, cx);
                });
                if minute.is_err() {
                    break;
                }
            }
        });
    }

    /// Says again how long ago everything was, if that changed.
    fn tell_the_time(&mut self, cx: &mut Context<Self>) {
        let before = (self.last_synced(), self.last_check());
        self.now = (self.connection.now)();
        if before != (self.last_synced(), self.last_check()) {
            cx.notify();
        }
    }

    pub(super) fn last_synced(&self) -> Option<Ago> {
        let at = self.last_sync.synced_at?;
        Some(Ago::new(at, self.now))
    }

    pub(super) fn last_check(&self) -> Option<When> {
        When::new(
            self.last_sync.checked_at?,
            self.now,
            &(self.connection.zone)(),
        )
    }

    /// Syncs if the last one was long ago and the person lets the app do it.
    pub(super) fn sync_if_it_is_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What a cut one left does not wait for so long.
        let is_time = self.brings_the_rest || self.is_time_to_sync();
        if self.syncs_on_its_own.is_on && is_time {
            self.sync_on_its_own(window, cx);
        }
    }

    /// It compares dates instead of counting, because the computer may have been asleep.
    fn is_time_to_sync(&self) -> bool {
        let before = self.last_sync.synced_at.map(|at| Ended {
            at,
            without_connection: false,
        });
        self.ended.or(before).is_none_or(|ended| {
            let wait = if ended.without_connection {
                WITHOUT_CONNECTION
            } else {
                BETWEEN_SYNCS
            };
            // A date in the future says nothing: the clock was wrong then.
            !(0..wait).contains(&((self.connection.now)().0 - ended.at.0))
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Instant};

    use super::*;

    #[test]
    fn a_pause_ends_when_the_sync_is_cut() {
        let cut = Arc::new(Cut::default());
        let start = Instant::now();
        let waiting = thread::spawn({
            let cut = cut.clone();
            move || cut.sleep(Duration::from_secs(120))
        });
        cut.cut();
        waiting.join().unwrap();
        // And the next one does not even begin.
        cut.sleep(Duration::from_secs(120));
        assert!(start.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn a_pause_that_nobody_cuts_lasts_what_steam_asked() {
        let start = Instant::now();
        let pause = Duration::from_millis(50);
        Cut::default().sleep(pause);
        assert!(start.elapsed() >= pause);
    }
}
