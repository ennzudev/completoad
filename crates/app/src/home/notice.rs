//! What a sync has to tell. The menu says it in a few words, and Settings says the rest.

use completoad_core::{
    i18n::{TextId, Time},
    library::{self, SyncState},
    steam,
};

use super::{Action, Home, SavedKey, sync::Syncing};
use crate::brand::Icon;

/// Why something with Steam did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Offline,
    SteamDown,
    /// Steam does not take more calls for now.
    Busy,
    KeyRejected,
    ProfilePrivate,
    ProfileNotFound,
    OtherAccount,
    /// The library could not be read or written.
    NotSaved,
}

impl From<&steam::Error> for Trouble {
    fn from(error: &steam::Error) -> Self {
        match error {
            steam::Error::KeyRejected { .. } => Self::KeyRejected,
            steam::Error::ProfilePrivate => Self::ProfilePrivate,
            steam::Error::ProfileNotFound => Self::ProfileNotFound,
            steam::Error::Offline { .. } => Self::Offline,
            steam::Error::Busy { .. } => Self::Busy,
            steam::Error::Unexpected { .. } | steam::Error::NoAnswer { .. } => Self::SteamDown,
            steam::Error::Library(library::Error::OtherAccount) => Self::OtherAccount,
            steam::Error::Library(_) => Self::NotSaved,
        }
    }
}

impl Trouble {
    /// What to say where there is room for it. `left` is how many games can be continued with.
    pub fn text(self, left: u32) -> TextId {
        match self {
            Self::Offline if left > 0 => TextId::ProblemOfflineLeft { count: left },
            Self::Offline => TextId::ProblemOffline,
            Self::SteamDown if left > 0 => TextId::ProblemSteamDownLeft { count: left },
            Self::Busy if left > 0 => TextId::ProblemBusy { count: left },
            Self::SteamDown | Self::Busy => TextId::ProblemSteamDown,
            Self::KeyRejected => TextId::ProblemKeyRejected,
            Self::ProfilePrivate => TextId::ProblemProfilePrivate,
            Self::ProfileNotFound => TextId::ProblemProfileNotFound,
            Self::OtherAccount => TextId::ProblemOtherAccount,
            Self::NotSaved => TextId::ProblemLibraryNotSaved,
        }
    }
}

/// A sync that ended before it should.
#[derive(Clone, Copy)]
pub struct Stopped {
    pub trouble: Trouble,
    /// How many games are left of the list that this sync has. It is 0 if the new list did not
    /// arrive: the ones that are left are from an earlier sync, and continuing with them would not
    /// bring what has changed since then.
    pub left: u32,
    /// Whether a check of the whole library did not get its list. Trying again has to check it,
    /// unless there is one halfway: that one continues.
    pub is_check: bool,
}

/// What the menu says above its last buttons.
pub struct Notice {
    pub icon: Icon,
    /// Whether it needs the person to do something.
    pub is_error: bool,
    pub title: TextId,
    pub detail: Option<TextId>,
    /// How much of the sync is done, from 0 to 1.
    pub done: Option<f32>,
    pub button: Option<(TextId, Action)>,
    pub can_hide: bool,
}

impl Notice {
    fn new(icon: Icon, title: TextId, detail: TextId) -> Self {
        Self {
            icon,
            is_error: false,
            title,
            detail: Some(detail),
            done: None,
            button: None,
            can_hide: false,
        }
    }

    fn error(title: TextId, detail: TextId) -> Self {
        Self {
            is_error: true,
            ..Self::new(Icon::Alert, title, detail)
        }
    }

    fn with_button(self, label: TextId, action: Action) -> Self {
        Self {
            button: Some((label, action)),
            ..self
        }
    }

    fn syncing(syncing: &Syncing) -> Self {
        let title = TextId::ImportTitle;
        // Until Steam gives the list, nobody knows how many there are.
        let (done, total) = syncing.progress.unwrap_or_default();
        if let Some(pause) = &syncing.pause {
            let time = Time(pause.seconds);
            let title = match total - done {
                // Steam asked for a pause before it gave the list.
                0 => title,
                left => TextId::NoticeLeftTitle { left, total },
            };
            return Self::new(Icon::Pause, title, TextId::NoticePause { time });
        }
        let notice = Self::new(Icon::Sync, title, TextId::NoticeImporting { done, total });
        Self {
            detail: notice.detail.filter(|_| syncing.progress.is_some()),
            done: Some(done as f32 / total.max(1) as f32),
            ..notice
        }
    }

    /// `tries_alone` is whether the app is going to sync again without anyone asking.
    fn stopped(stopped: Stopped, last_sync: &SyncState, tries_alone: bool) -> Self {
        let Stopped {
            trouble,
            left,
            is_check,
        } = stopped;
        let total = last_sync.total;
        // Not when it stopped but now, because one that was cut later also leaves it halfway.
        let again = if is_check && !last_sync.checking {
            Action::Check
        } else {
            Action::Sync
        };
        let games_left = |detail| {
            let title = TextId::NoticeLeftTitle { left, total };
            Self::new(Icon::Pause, title, detail)
                .with_button(TextId::ButtonContinue, Action::Continue)
        };
        match trouble {
            Trouble::Offline if left > 0 => games_left(TextId::NoticeConnectionLost),
            Trouble::SteamDown if left > 0 => games_left(TextId::NoticeSteamDown),
            Trouble::Busy if left > 0 => games_left(TextId::NoticeBusy),
            Trouble::Offline => Self::new(
                Icon::Offline,
                TextId::NoticeOfflineTitle,
                if tries_alone {
                    TextId::NoticeOfflineAuto
                } else {
                    TextId::NoticeOffline
                },
            ),
            Trouble::SteamDown | Trouble::Busy => Self::new(
                Icon::Pause,
                TextId::NoticeSteamDownTitle,
                TextId::NoticeOffline,
            )
            .with_button(TextId::ButtonRetry, again),
            Trouble::KeyRejected => {
                Self::error(TextId::NoticeKeyRejectedTitle, TextId::NoticeKeyRejected)
                    .with_button(TextId::ButtonChangeKey, Action::ChangeKey)
            }
            Trouble::ProfilePrivate => {
                Self::error(TextId::NoticePrivateTitle, TextId::NoticePrivate)
                    .with_button(TextId::ButtonSeeHow, Action::ShowSettings)
            }
            Trouble::ProfileNotFound => {
                Self::error(TextId::NoticeProfileTitle, TextId::NoticeProfile)
                    .with_button(TextId::ButtonCheckProfile, Action::CheckProfile)
            }
            Trouble::OtherAccount => {
                Self::error(TextId::NoticeOtherAccountTitle, TextId::NoticeOtherAccount)
                    .with_button(TextId::ButtonCheckAccount, Action::CheckProfile)
            }
            Trouble::NotSaved if left > 0 => Self::error(
                TextId::NoticeNotSavedTitle,
                TextId::NoticeNotSavedLeft { count: left },
            )
            .with_button(TextId::ButtonContinue, Action::Continue),
            Trouble::NotSaved => Self::error(TextId::NoticeNotSavedTitle, TextId::NoticeNotSaved)
                .with_button(TextId::ButtonRetry, again),
        }
    }
}

impl Home {
    /// The most important thing to tell, if there is any.
    pub(super) fn notice(&self) -> Option<Notice> {
        let first = self.first_sync().map(Notice::syncing);
        first.or_else(|| self.news())
    }

    /// The sync that is bringing everything for the first time, which the menu follows.
    fn first_sync(&self) -> Option<&Syncing> {
        let syncing = self.syncing.as_ref().filter(|_| self.uses_steam.is_on)?;
        // Until there is a list, what stopped the one before still counts.
        let has_news = self.stopped.is_none() || syncing.progress.is_some();
        (self.last_sync.checked_at.is_none() && has_news).then_some(syncing)
    }

    /// The same as the notice, except how far a sync is.
    pub(super) fn news(&self) -> Option<Notice> {
        if !self.uses_steam.is_on || self.first_sync().is_some() {
            return None;
        }
        // One that nobody asked for leaves what the menu says until it ends.
        if (self.syncing.as_ref()).is_some_and(|syncing| !syncing.is_on_its_own) {
            return None;
        }
        match self.key {
            // The buttons of the others need a key.
            SavedKey::Reading | SavedKey::Missing => return None,
            SavedKey::Unreadable => {
                let notice = Notice::error(
                    TextId::NoticeKeyUnreadableTitle,
                    TextId::NoticeKeyUnreadable,
                );
                return Some(notice.with_button(TextId::ButtonPasteKey, Action::ChangeKey));
            }
            SavedKey::Ready(_) => {}
        }
        if let Some(stopped) = self.stopped {
            let tries_alone = self.syncs_on_its_own.is_on;
            return Some(Notice::stopped(stopped, &self.last_sync, tries_alone));
        }
        let SyncState { left, total, .. } = self.last_sync;
        if left > 0 {
            let is_about_to = self.syncs_on_its_own.is_on || self.library.is_none();
            if self.brings_the_rest && is_about_to {
                return None;
            }
            let title = TextId::NoticeLeftTitle { left, total };
            let notice = Notice::new(Icon::Pause, title, TextId::NoticeLeftReopen);
            return Some(notice.with_button(TextId::ButtonContinue, Action::Continue));
        }
        if self.not_hidden.is_some() {
            let notice = Notice::error(TextId::NoticeNotSavedTitle, TextId::NoticeNotSaved);
            return Some(notice.with_button(TextId::ButtonRetry, Action::Hide));
        }
        let count = self.last_sync.incomplete;
        if count > self.last_sync.hidden {
            let title = TextId::NoticeIncompleteTitle { count };
            let notice = Notice::new(Icon::Pause, title, TextId::NoticeIncomplete);
            return Some(Notice {
                can_hide: true,
                ..notice.with_button(TextId::ButtonRetry, Action::Sync)
            });
        }
        None
    }

    /// What Settings says about Steam.
    pub(super) fn about_steam(&self) -> TextId {
        if !self.uses_steam.is_on && !matches!(self.key, SavedKey::Missing) {
            return TextId::StoreOff;
        }
        if let Some(syncing) = &self.syncing {
            return match &syncing.pause {
                Some(pause) => TextId::ImportPause {
                    seconds: pause.seconds,
                },
                None => TextId::MenuSyncing,
            };
        }
        match self.key {
            SavedKey::Missing => return TextId::StoreNotConnected,
            SavedKey::Unreadable => return TextId::ProblemKeyUnreadable,
            SavedKey::Reading | SavedKey::Ready(_) => {}
        }
        if let Some(Stopped { trouble, left, .. }) = self.stopped {
            return trouble.text(left);
        }
        match (self.last_sync.left, self.last_sync.incomplete) {
            (0, 0) => match self.last_synced() {
                Some(ago) => TextId::StoreLastSync { ago },
                // The app that synced did not save when.
                None => TextId::StoreConnected,
            },
            (0, count) => TextId::GamesIncomplete { count },
            (count, _) => TextId::GamesLeft { count },
        }
    }
}
