//! The window: the menu, the shelf and Settings, and what goes in their place while Steam is not
//! connected or the library does not open.
//!
//! The network and the library are only used outside of the thread of the window. The library has
//! one owner at a time: the window, or the work that is using it.

mod closed;
mod connect;
mod key;
mod menu;
mod notice;
mod settings;
mod sync;
mod view;

#[cfg(test)]
pub mod tests;

use std::{path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use completoad_core::{
    covers::Download,
    i18n::{TextId, Texts},
    library::{Library, SyncState, Theme},
    steam::Transport,
};
use gpui::{
    Context, Entity, FocusHandle, KeyBinding, Task, Window, WindowAppearance, actions, prelude::*,
};

pub use menu::MENU_WIDTH;
pub use view::ring;

use closed::Closed;
use connect::{Back, Connect};
use key::{KeyForm, SavedKey};
use notice::Stopped;
use sync::Syncing;

use crate::{
    colors::Colors,
    covers::CoverImages,
    data::{Contents, Opened, Problem},
    shelf::{Move, ShelfView},
    text_field::{self, TextField},
};

/// Where Steam gives a person their key.
const KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";

actions!(home, [FocusNext, FocusPrevious]);

/// Moves the shelf with the keyboard.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = home, no_json)]
pub struct MoveShelf(pub Move);

pub fn key_bindings() -> impl IntoIterator<Item = KeyBinding> {
    let shelf = |key, to| KeyBinding::new(key, MoveShelf(to), Some("Shelf"));
    [
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        shelf("up", Move::Up),
        shelf("down", Move::Down),
        shelf("pageup", Move::PageUp),
        shelf("pagedown", Move::PageDown),
        shelf("home", Move::Start),
        shelf("end", Move::End),
    ]
}

/// How the window reaches Steam.
#[derive(Clone)]
pub struct Connection {
    pub transport: Arc<dyn Transport>,
    /// Where the images are. It does not need the key.
    pub covers: Arc<dyn Download>,
    /// Blocks the thread that calls it.
    pub sleep: fn(Duration),
    /// The name of the key in the password store of the system.
    pub credential: String,
}

pub struct Home {
    texts: Rc<Texts>,
    /// Where the app keeps its data. `None` if the system does not say.
    folder: Option<PathBuf>,
    connection: Connection,
    /// `None` while some work has it, or if it did not open.
    library: Option<Library>,
    /// What the library says about the last sync.
    last_sync: SyncState,
    images: Entity<CoverImages>,
    shelf: Entity<ShelfView>,
    key: SavedKey,
    screen: Screen,
    syncing: Option<Syncing>,
    stopped: Option<Stopped>,
    /// Whether the person does not want to see that some games are incomplete.
    incomplete_hidden: bool,
    key_form: Option<KeyForm>,
    theme: Theme,
    /// Whether the theme is only for now, because the library did not take it.
    theme_not_saved: bool,
    saving_theme: Task<()>,
    key_field: Entity<TextField>,
    profile_field: Entity<TextField>,
    /// The one of the form of Settings.
    new_key_field: Entity<TextField>,
    focus_handle: FocusHandle,
    work: Task<()>,
}

enum Screen {
    /// The library did not open.
    Closed(Closed),
    Shelf,
    Settings,
    Connect(Connect),
}

/// What each button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    ShowShelf,
    ShowSettings,
    /// Opens the screen that connects Steam, from the shelf.
    ConnectSteam,
    /// The same, from Settings.
    OpenConnect,
    /// The same, to correct the profile.
    CheckProfile,
    OpenKeyPage,
    Connect,
    ConnectAgain,
    /// Lets the person write another key to connect.
    ClearKey,
    /// Goes back from the screen that connects Steam.
    Cancel,
    /// Opens the form to change the key.
    ChangeKey,
    SaveKey,
    CloseKeyForm,
    ChooseTheme(Theme),
    GetKey,
    OpenPrivacy,
    /// Asks Steam for everything again.
    Sync,
    /// Brings the games that the last sync did not reach.
    Continue,
    /// Stops saying that some games are incomplete.
    Hide,
    /// Tries to open the library again.
    OpenAgain,
    OpenFolder,
    Download,
    Quit,
}

impl Action {
    /// The id of its button and what it says, except in a notice.
    fn button(self) -> (&'static str, TextId) {
        match self {
            Self::ShowShelf => ("menu-shelf", TextId::MenuShelf),
            Self::ShowSettings => ("menu-settings", TextId::MenuSettings),
            Self::ConnectSteam => ("connect-steam", TextId::ButtonConnectSteam),
            Self::OpenConnect => ("open-connect", TextId::ButtonConnect),
            Self::CheckProfile => ("check-profile", TextId::ButtonCheckProfile),
            Self::OpenKeyPage => ("open-page", TextId::ConnectOpenPage),
            Self::Connect => ("connect", TextId::ConnectSubmit),
            Self::ConnectAgain => ("retry", TextId::ButtonRetry),
            Self::ClearKey => ("clear-key", TextId::ButtonChangeKey),
            Self::Cancel => ("cancel", TextId::ButtonCancel),
            Self::ChangeKey => ("change-key", TextId::ButtonChangeKey),
            Self::SaveKey => ("save-key", TextId::ButtonSave),
            Self::CloseKeyForm => ("close-key-form", TextId::ButtonCancel),
            Self::ChooseTheme(Theme::Light) => ("theme-light", TextId::ThemeLight),
            Self::ChooseTheme(Theme::Dark) => ("theme-dark", TextId::ThemeDark),
            Self::ChooseTheme(Theme::System) => ("theme-system", TextId::ThemeSystem),
            Self::GetKey => ("get-key", TextId::ButtonGetKey),
            Self::OpenPrivacy => ("open-privacy", TextId::ButtonOpenPrivacy),
            Self::Sync => ("sync", TextId::ButtonSync),
            Self::Continue => ("continue", TextId::ButtonContinue),
            Self::Hide => ("hide", TextId::ButtonHide),
            Self::OpenAgain => ("open-again", TextId::ButtonOpenAgain),
            Self::OpenFolder => ("open-folder", TextId::ButtonOpenFolder),
            Self::Download => ("download", TextId::ButtonDownload),
            Self::Quit => ("quit", TextId::ButtonClose),
        }
    }
}

impl Home {
    pub fn new(
        texts: Texts,
        library: Result<Opened, Problem>,
        folder: Option<PathBuf>,
        connection: Connection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let texts = Rc::new(texts);
        cx.observe_window_appearance(window, |home, window, cx| {
            home.follow(window.appearance(), cx);
        })
        .detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let key_field = cx.new(|cx| TextField::secret(texts.get(TextId::ConnectKey), cx));
        let profile_field = cx.new(|cx| TextField::new(texts.get(TextId::ConnectProfile), cx));
        let new_key_field = cx.new(|cx| {
            let field = TextField::secret(texts.get(TextId::SettingsNewKey), cx);
            field.in_settings(texts.get(TextId::SettingsKeyHint))
        });
        for field in [&key_field, &profile_field, &new_key_field] {
            cx.subscribe(field, |home, field, _: &text_field::Edited, cx| {
                home.forget_problems(&field, cx);
            })
            .detach();
        }

        let images = cx.new(|_| CoverImages::new(connection.covers.clone()));
        let mut home = Self {
            shelf: cx.new(|cx| ShelfView::new(texts.clone(), images.clone(), cx)),
            images,
            texts,
            folder,
            connection,
            library: None,
            last_sync: SyncState::default(),
            key: SavedKey::Reading,
            screen: Screen::Shelf,
            syncing: None,
            stopped: None,
            incomplete_hidden: false,
            key_form: None,
            theme: Theme::System,
            theme_not_saved: false,
            saving_theme: Task::ready(()),
            key_field,
            profile_field,
            new_key_field,
            focus_handle,
            work: Task::ready(()),
        };
        home.opened(library, window, cx);
        home
    }

    /// Continues with the library, or says why it did not open.
    fn opened(
        &mut self,
        library: Result<Opened, Problem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Ok(opened) = &library {
            self.theme = opened.theme;
        }
        Colors::use_theme(self.theme, cx);
        match library {
            Ok(Opened {
                library,
                contents,
                covers,
                ..
            }) => {
                self.library = Some(library);
                self.images.update(cx, |images, _| images.open(covers));
                self.has(contents, cx);
                self.show(Screen::Shelf, window, cx);
                self.read_key(false, window, cx);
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

    /// The colors of the system changed.
    fn follow(&self, system: WindowAppearance, cx: &mut Context<Self>) {
        Colors::follow(self.theme, system, cx);
    }

    /// Shows what the library has.
    fn has(&mut self, contents: Contents, cx: &mut Context<Self>) {
        self.last_sync = contents.last_sync;
        self.shelf
            .update(cx, |view, cx| view.set(contents.shelf, cx));
    }

    /// Changes the screen, and moves the focus to where the person has something to do.
    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = screen;
        window.focus(&self.focus_handle, cx);
        if let Screen::Connect(connect) = &self.screen {
            self.prepare_fields(connect, window, cx);
        }
        cx.notify();
    }

    /// Changes the screen from the menu, whose buttons keep the focus.
    fn go_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.screen = screen;
        cx.notify();
    }

    /// A field that changes is no longer the one that had a problem.
    fn forget_problems(&mut self, field: &Entity<TextField>, cx: &mut Context<Self>) {
        if *field == self.new_key_field {
            if let Some(form) = &mut self.key_form {
                form.problem = None;
            }
        } else if let Screen::Connect(connect) = &mut self.screen {
            connect.problem = None;
            if *field == self.key_field {
                connect.key_problem = None;
            } else {
                connect.profile_problem = None;
            }
        } else {
            return;
        }
        field.update(cx, |field, cx| field.set_invalid(false, cx));
        cx.notify();
    }

    /// Whether a button does something now. Some have to wait for the work that has the library.
    fn can_run(&self, action: Action) -> bool {
        let is_free = self.library.is_some();
        match action {
            Action::Sync | Action::Continue => {
                is_free && matches!(self.key, SavedKey::Ready(_) | SavedKey::Unreadable)
            }
            Action::OpenConnect | Action::CheckProfile | Action::ChangeKey | Action::SaveKey => {
                is_free
            }
            Action::CloseKeyForm => !self.key_form.as_ref().is_some_and(|form| form.checking),
            Action::OpenAgain => {
                matches!(&self.screen, Screen::Closed(closed) if !closed.opening)
            }
            _ => true,
        }
    }

    /// The person pressed Enter in a field.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Connect(_) => self.connect(window, cx),
            Screen::Settings => self.change_key(window, cx),
            Screen::Shelf | Screen::Closed(_) => {}
        }
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::ShowShelf => self.go_to(Screen::Shelf, cx),
            Action::ShowSettings => self.go_to(Screen::Settings, cx),
            Action::ConnectSteam | Action::OpenConnect | Action::ClearKey => {
                self.open_connect(None, window, cx);
            }
            Action::CheckProfile => {
                let problem = self.stopped.map(|stopped| stopped.trouble.text(0));
                self.open_connect(problem, window, cx);
            }
            Action::OpenKeyPage | Action::GetKey => cx.open_url(KEY_PAGE),
            Action::Connect | Action::ConnectAgain => self.connect(window, cx),
            Action::Cancel => {
                let screen = match &self.screen {
                    Screen::Connect(connect) if connect.back == Back::Settings => Screen::Settings,
                    _ => Screen::Shelf,
                };
                self.show(screen, window, cx);
            }
            Action::ChangeKey => self.open_key_form(window, cx),
            Action::SaveKey => self.change_key(window, cx),
            Action::CloseKeyForm => self.close_key_form(window, cx),
            Action::ChooseTheme(theme) => self.choose_theme(theme, cx),
            Action::OpenPrivacy => cx.open_url(settings::PRIVACY_PAGE),
            Action::Sync | Action::Continue => self.sync(action, window, cx),
            Action::Hide => {
                self.incomplete_hidden = true;
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            Action::OpenAgain => self.open_again(window, cx),
            Action::OpenFolder => self.open_folder(cx),
            Action::Download => cx.open_url(closed::NEW_VERSION),
            Action::Quit => cx.quit(),
        }
    }
}
