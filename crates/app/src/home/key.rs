//! The key of Steam. The system keeps it, and a new one only takes the place of the one before
//! after Steam accepts it.

use std::sync::Arc;

use completoad_core::{
    i18n::TextId,
    library::Library,
    steam::{Key, Profile, Steam, Wait},
};
use gpui::{Context, Focusable, Window, prelude::*};

use super::{Action, Cut, Home, Screen, connect::Connect, notice::Trouble};

/// The key that the password store of the system has.
pub enum SavedKey {
    /// The system has not said yet whether there is one.
    Reading,
    Missing,
    /// There is something, but the app cannot use it.
    Unreadable,
    Ready(Saved),
}

/// A key, and whose it is.
#[derive(Clone)]
pub struct Saved {
    pub account: String,
    pub key: Arc<Key>,
}

/// The form of Settings to change the key.
#[derive(Default)]
pub struct KeyForm {
    pub checking: bool,
    pub problem: Option<TextId>,
}

/// Why a new key was not saved.
#[derive(Clone, Copy)]
pub enum Refused {
    BySteam(Trouble),
    /// The password store of the system did not take it.
    BySystem,
}

impl Refused {
    pub fn text(self) -> TextId {
        match self {
            Self::BySteam(trouble) => trouble.text(0),
            Self::BySystem => TextId::ProblemKeyNotSaved,
        }
    }
}

impl Home {
    /// Asks the system for the key, and then starts to sync: what the person asked for, or what the
    /// app does each time that it opens.
    pub(super) fn read_key(
        &mut self,
        asked: Option<Action>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let reading = cx.read_credentials(&self.connection.credential);
        self.work = cx.spawn_in(window, async move |home, cx| {
            let found = reading.await;
            let _ = home.update_in(cx, |home, window, cx| {
                home.found_key(found, cx);
                match asked {
                    // It would read the key again.
                    Some(_) if !matches!(home.key, SavedKey::Ready(_)) => {}
                    Some(action) => home.sync(action, window, cx),
                    None if home.syncs_on_its_own.is_on => home.sync_on_its_own(window, cx),
                    None => {}
                }
            });
        });
    }

    pub(super) fn found_key(
        &mut self,
        found: gpui::Result<Option<(String, Vec<u8>)>>,
        cx: &mut Context<Self>,
    ) {
        let key = |key: Vec<u8>| Key::parse(str::from_utf8(&key).ok()?);
        self.key = match found.map(|found| found.map(|(account, saved)| (account, key(saved)))) {
            Ok(None) => SavedKey::Missing,
            Ok(Some((account, Some(key)))) => SavedKey::Ready(Saved {
                account,
                key: Arc::new(key),
            }),
            Ok(Some((_, None))) => {
                eprintln!("What the system has is not a key of Steam");
                SavedKey::Unreadable
            }
            Err(error) => {
                eprintln!("Could not read the key from the system: {error:#}");
                SavedKey::Unreadable
            }
        };
        // A library that never had an account has nothing to update.
        if matches!(self.key, SavedKey::Unreadable) && self.last_sync.account.is_none() {
            self.key = SavedKey::Missing;
        }
        cx.notify();
    }

    /// The account of the key, or the one of the library if there is no key.
    pub(super) fn account(&self) -> Option<&str> {
        match &self.key {
            SavedKey::Ready(saved) => Some(&saved.account),
            _ => self.last_sync.account.as_deref(),
        }
    }

    /// Opens the form in Settings. Without an account, it asks for both things.
    pub(super) fn open_key_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.account().is_none() {
            return self.open_connect(None, window, cx);
        }
        self.show(Screen::Settings, window, cx);
        if self.key_form.as_ref().is_some_and(|form| form.checking) {
            return;
        }
        self.new_key_field
            .update(cx, |field, cx| field.set_text("", cx));
        self.show_key_form(KeyForm::default(), window, cx);
    }

    pub(super) fn close_key_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.key_form = None;
        self.new_key_field
            .update(cx, |field, cx| field.set_text("", cx));
        self.focus(self.focus_handle.clone(), window, cx);
        cx.notify();
    }

    fn show_key_form(&mut self, form: KeyForm, window: &mut Window, cx: &mut Context<Self>) {
        self.new_key_field.update(cx, |field, cx| {
            field.set_enabled(!form.checking, cx);
            field.set_invalid(form.problem.is_some(), cx);
        });
        // The person can be somewhere else when Steam answers.
        if matches!(self.screen, Screen::Settings) {
            let focus = if form.checking {
                self.focus_handle.clone()
            } else {
                self.new_key_field.focus_handle(cx)
            };
            self.focus(focus, window, cx);
        }
        self.key_form = Some(form);
        cx.notify();
    }

    /// Checks the key of the form for the same account.
    pub(super) fn change_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyForm {
            checking: false, ..
        }) = self.key_form
        else {
            return;
        };
        let Some(key) = Key::parse(self.new_key_field.read(cx).text()) else {
            let form = KeyForm {
                checking: false,
                problem: Some(TextId::ProblemKeyMalformed),
            };
            return self.show_key_form(form, window, cx);
        };
        let profile = self.account().map(profile_link);
        let Some(profile) = profile.and_then(|link| Profile::parse(&link)) else {
            return;
        };
        if !self.can_have_library() {
            return;
        }
        let form = KeyForm {
            checking: true,
            problem: None,
        };
        self.show_key_form(form, window, cx);
        self.check_key(key, profile, window, cx);
    }

    /// Asks Steam for the account of a profile with a new key, saves the key and starts to bring
    /// the games. If it fails before it saves the key, everything stays as it was.
    ///
    /// A sync that has the library ends first. The new one brings what it did not.
    pub(super) fn check_key(
        &mut self,
        key: Key,
        profile: Profile,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(library) = self.library.take() else {
            self.key_to_check = Some((key, profile));
            self.cut_sync();
            return;
        };
        let key = Arc::new(key);
        let connection = self.connection.clone();
        let credential = connection.credential.clone();
        let tag = self.texts.tag();
        let find = cx.background_spawn({
            let key = key.clone();
            async move {
                let wait = |wait: Wait| (connection.sleep)(&Cut::default(), wait.duration());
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
                        eprintln!("Could not connect Steam: {error}");
                        home.library = Some(library);
                        home.refuse_key(Refused::BySteam((&error).into()), window, cx);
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

    pub(super) fn finish_saving(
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
            self.refuse_key(Refused::BySystem, window, cx);
            return;
        }
        self.key = SavedKey::Ready(saved);
        self.key_form = None;
        for field in [&self.key_field, &self.profile_field, &self.new_key_field] {
            field.update(cx, |field, cx| field.set_text("", cx));
        }
        if matches!(self.screen, Screen::Connect(_)) {
            self.show(Screen::Shelf, window, cx);
        }
        // Whatever it was, it was with the other key.
        self.stopped = None;
        self.syncs_next = false;
        self.sync(Action::Sync, window, cx);
    }

    /// Says what happened where the person wrote the key.
    fn refuse_key(&mut self, refused: Refused, window: &mut Window, cx: &mut Context<Self>) {
        if let Screen::Connect(connect) = &self.screen {
            let connect = Connect::refused(refused, connect.back);
            self.show(Screen::Connect(connect), window, cx);
        } else {
            let form = KeyForm {
                checking: false,
                problem: Some(refused.text()),
            };
            self.show_key_form(form, window, cx);
        }
        self.go_on(window, cx);
    }
}

pub fn profile_link(account: &str) -> String {
    format!("https://steamcommunity.com/profiles/{account}")
}
