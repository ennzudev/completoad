//! The window: the menu, the shelf and Settings, and what goes in their place while Steam is not
//! connected or the library does not open.
//!
//! The network and the library are only used outside of the thread of the window. The library has
//! one owner at a time: the window, or the work that is using it.

mod check;
mod closed;
mod connect;
mod game;
mod key;
mod menu;
mod notice;
mod pinned;
mod search;
mod settings;
mod strip;
mod sync;
mod view;

#[cfg(test)]
pub mod tests;

use std::{collections::HashSet, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

use completoad_core::{
    covers::Download,
    i18n::{TextId, Texts},
    library::{Library, SyncState, Theme, Timestamp},
    moment::TimeZone,
    pinned::Pinned,
    steam::{Key, Profile, Transport},
};
use gpui::{
    Context, Entity, FocusHandle, Focusable, KeyBinding, Task, Window, WindowAppearance, actions,
    prelude::*,
};

pub use menu::menu_width;
pub use sync::Cut;
pub use view::{
    Style, accessible, around, button, cup, empty_button, keep_focus, not_saved, ring,
    section_title,
};

use closed::Closed;
use connect::{Back, Connect};
use key::{KeyForm, SavedKey};
use notice::Stopped;
use pinned::MenuList;
use search::Searching;
use settings::Switch;
use strip::Strip;
use sync::{Ended, Syncing};

use crate::{
    colors::Colors,
    covers::{CoverImages, Place},
    data::{Contents, Opened, Problem},
    detail::{DetailView, Revealed},
    pinned::{Asked, PinnedView},
    rows::{self, Move},
    shelf::{self, ShelfView},
    text_field::{self, TextField, shortcut},
};

/// Where Steam gives a person their key.
const KEY_PAGE: &str = "https://steamcommunity.com/dev/apikey";

actions!(
    home,
    [
        FocusNext,
        FocusPrevious,
        CloseGame,
        CloseNotice,
        OpenSearch,
        SwitchMenu
    ]
);

/// Moves the list of the screen with the keyboard.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = home, no_json)]
pub struct Scroll(pub Move);

/// Goes to the achievement at one side: the next one, or the one before.
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = home, no_json)]
pub struct ChooseBeside(pub bool);

pub fn key_bindings() -> impl IntoIterator<Item = KeyBinding> {
    let scroll = |key, to| KeyBinding::new(key, Scroll(to), Some("Shelf || Pinned || Game"));
    [
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new(shortcut!("k"), OpenSearch, None),
        KeyBinding::new(shortcut!("b"), SwitchMenu, None),
        scroll("up", Move::Up),
        scroll("down", Move::Down),
        scroll("pageup", Move::PageUp),
        scroll("pagedown", Move::PageDown),
        scroll("home", Move::Start),
        scroll("end", Move::End),
        KeyBinding::new("left", ChooseBeside(false), Some("Game")),
        KeyBinding::new("right", ChooseBeside(true), Some("Game")),
        KeyBinding::new("escape", CloseGame, Some("Game")),
        // After the one of the game, so that it goes first.
        KeyBinding::new("escape", CloseNotice, Some("Notice")),
    ]
}

/// How the window reaches Steam.
#[derive(Clone)]
pub struct Connection {
    pub transport: Arc<dyn Transport>,
    /// Where the images are. It does not need the key.
    pub covers: Arc<dyn Download>,
    /// Blocks the thread that calls it, unless the sync is cut.
    pub sleep: fn(&Cut, Duration),
    /// What the clock of the system says.
    pub now: fn() -> Timestamp,
    /// Where the person is.
    pub zone: fn() -> TimeZone,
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
    /// The ids of the incomplete games that the notice counts. The shelf can already have more.
    incomplete: Vec<String>,
    /// The ones that the person hid since the window opened. What a sync read from the library before
    /// they were saved does not say it.
    hidden: HashSet<String>,
    /// The ones that the person wanted to hide, if that could not be saved.
    not_hidden: Option<Vec<String>>,
    images: Entity<CoverImages>,
    shelf: Entity<ShelfView>,
    /// The games that the person pinned, which everything that shows them reads from here.
    pinned: Rc<Pinned>,
    menu_list: MenuList,
    strip: Strip,
    pinned_screen: Entity<PinnedView>,
    /// The last one that was open.
    last_games: Games,
    /// The secrets that the person asked to see, for when they open the same game again.
    revealed: Revealed,
    key: SavedKey,
    screen: Screen,
    searching: Option<Searching>,
    syncing: Option<Syncing>,
    stopped: Option<Stopped>,
    /// Whether the app is going to bring the games that are left without anyone asking, so there is
    /// no need to talk about them.
    brings_the_rest: bool,
    /// `None` until the first one ends.
    ended: Option<Ended>,
    /// The key that the person wrote while a sync had the library.
    key_to_check: Option<(Key, Profile)>,
    /// Whether to sync as soon as the library is free.
    syncs_next: bool,
    clock: Task<()>,
    /// The time for everything that says how long ago something was.
    now: Timestamp,
    /// Whether the app syncs without anyone asking.
    syncs_on_its_own: Switch,
    /// Whether the app asks Steam for anything.
    uses_steam: Switch,
    key_form: Option<KeyForm>,
    theme: Theme,
    /// Whether the theme is only for now, because the library did not take it.
    theme_not_saved: bool,
    /// What the person chose, on its way to the library.
    saving: Task<()>,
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
    Pinned,
    Settings,
    Connect(Connect),
    Game(Entity<DetailView>),
}

/// A screen with games, where someone goes back from one of them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Games {
    Shelf,
    Pinned,
}

impl Games {
    fn screen(self) -> Screen {
        match self {
            Self::Shelf => Screen::Shelf,
            Self::Pinned => Screen::Pinned,
        }
    }

    fn name(self) -> TextId {
        match self {
            Self::Shelf => TextId::MenuShelf,
            Self::Pinned => TextId::MenuPinned,
        }
    }
}

/// What each button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Search,
    ShowShelf,
    ShowPinned,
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
    /// Turns on or off that the app syncs on its own.
    SwitchAutoSync,
    SwitchSteam,
    GetKey,
    OpenPrivacy,
    /// Asks Steam for what changed.
    Sync,
    /// Asks about every game, also the ones that did not change.
    Check,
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
            Self::Search => ("menu-search", TextId::SearchField),
            Self::ShowShelf => ("menu-shelf", TextId::MenuShelf),
            Self::ShowPinned => ("menu-pinned", TextId::MenuPinned),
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
            Self::SwitchAutoSync => ("auto-sync", TextId::SettingsAutoSync),
            Self::SwitchSteam => ("use-steam", TextId::StoreSteam),
            Self::GetKey => ("get-key", TextId::ButtonGetKey),
            Self::OpenPrivacy => ("open-privacy", TextId::ButtonOpenPrivacy),
            Self::Sync => ("sync", TextId::ButtonSync),
            Self::Check => ("check", TextId::ButtonCheck),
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
        let now = (connection.now)();
        cx.observe_window_appearance(window, |home, window, cx| {
            home.follow(window.appearance(), cx);
        })
        .detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // It is called while the window is drawn, which cannot ask to be drawn again until it ends.
        cx.on_focus_lost(window, |_, window, cx| {
            cx.defer_in(window, |home, window, cx| match &home.searching {
                Some(searching) => window.focus(&searching.search.focus_handle(cx), cx),
                None => home.recover_focus(window, cx),
            });
        })
        .detach();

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
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let shelf = cx.new(|cx| ShelfView::new(texts.clone(), images.clone(), cx));
        cx.subscribe_in(&shelf, window, |home, _, shelf::Open(game), window, cx| {
            home.open_game(game.clone(), None, window, cx);
        })
        .detach();
        let revealed = Revealed::default();
        let pinned_screen =
            cx.new(|cx| PinnedView::new(texts.clone(), images.clone(), revealed.clone(), cx));
        cx.subscribe_in(
            &pinned_screen,
            window,
            |home, _, asked, window, cx| match asked {
                Asked::Open(game) => home.open_game(game.clone(), None, window, cx),
                Asked::ShowShelf => home.show(Screen::Shelf, window, cx),
            },
        )
        .detach();
        let mut home = Self {
            shelf,
            pinned: Rc::default(),
            menu_list: MenuList::new(cx),
            strip: Strip::new(cx),
            pinned_screen,
            last_games: Games::Shelf,
            revealed,
            images,
            texts,
            folder,
            connection,
            library: None,
            last_sync: SyncState::default(),
            incomplete: Vec::new(),
            hidden: HashSet::new(),
            not_hidden: None,
            key: SavedKey::Reading,
            screen: Screen::Shelf,
            searching: None,
            syncing: None,
            stopped: None,
            brings_the_rest: false,
            ended: None,
            key_to_check: None,
            syncs_next: false,
            clock: Task::ready(()),
            now,
            syncs_on_its_own: Switch::new(true),
            uses_steam: Switch::new(true),
            key_form: None,
            theme: Theme::System,
            theme_not_saved: false,
            saving: Task::ready(()),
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
                pinned,
                syncs_on_its_own,
                uses_steam,
                menu_is_open,
                covers,
                ..
            }) => {
                menu::set_open(menu_is_open, cx);
                self.library = Some(library);
                self.syncs_on_its_own = Switch::new(syncs_on_its_own);
                self.uses_steam = Switch::new(uses_steam);
                self.brings_the_rest = syncs_on_its_own;
                self.images.update(cx, |images, cx| {
                    images.use_server(uses_steam, cx);
                    images.open(covers);
                });
                self.has(contents, cx);
                self.set_pinned(pinned, cx);
                self.show(Screen::Shelf, window, cx);
                self.start_clock(window, cx);
                self.read_key(None, window, cx);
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
        self.incomplete = contents.incomplete;
        self.not_hidden = None;
        // One that arrived is a new one if it fails again.
        self.hidden.retain(|game| self.incomplete.contains(game));
        self.leave_hidden();
        self.now = (self.connection.now)();
        self.shelf
            .update(cx, |view, cx| view.set(contents.shelf, cx));
    }

    /// Changes the screen, and moves the focus to where the person has something to do.
    fn show(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(screen, window, cx);
        self.focus(self.focus_handle.clone(), window, cx);
        if let Screen::Connect(connect) = &self.screen {
            self.prepare_fields(connect, window, cx);
        }
    }

    /// Changes the screen from the menu, whose buttons keep the focus.
    fn go_to(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.screen, Screen::Game(_)) {
            self.forget_images_of(Place::Detail, window, cx);
        }
        // Someone who comes back from a game finds them there.
        if !matches!(screen, Screen::Pinned | Screen::Game(_)) {
            self.forget_images_of(Place::Pinned, window, cx);
        }
        match screen {
            Screen::Shelf => self.last_games = Games::Shelf,
            Screen::Pinned => self.last_games = Games::Pinned,
            _ => {}
        }
        self.screen = screen;
        self.close_notice(window, cx);
        cx.notify();
    }

    fn has_menu(&self) -> bool {
        matches!(
            self.screen,
            Screen::Shelf | Screen::Pinned | Screen::Settings | Screen::Game(_)
        )
    }

    /// What had the focus is not there anymore, and the keyboard does nothing until something has it.
    fn recover_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip_keeps_focus(window, cx) {
            return;
        }
        let handle = match &self.screen {
            Screen::Game(detail) => Some(detail.focus_handle(cx)),
            Screen::Pinned => {
                (self.pinned_screen).update(cx, |pinned, _| pinned.next_focus(window))
            }
            _ => None,
        };
        let handle = handle.unwrap_or_else(|| self.focus_handle.clone());
        self.focus(handle, window, cx);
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
        let is_checking = self.key_form.as_ref().is_some_and(|form| form.checking);
        match action {
            Action::Sync | Action::Check | Action::Continue => {
                self.uses_steam.is_on
                    && self.library.is_some()
                    && matches!(self.key, SavedKey::Ready(_) | SavedKey::Unreadable)
            }
            Action::OpenConnect | Action::CheckProfile | Action::ChangeKey | Action::SaveKey => {
                self.can_have_library() && !is_checking
            }
            Action::CloseKeyForm => !is_checking,
            Action::OpenAgain => {
                matches!(&self.screen, Screen::Closed(closed) if !closed.opening)
            }
            _ => true,
        }
    }

    /// Whether a button that stops working keeps the focus. Otherwise it goes to the way back, but
    /// only what the person asks for can move it.
    fn keeps_focus(&self) -> bool {
        self.syncing
            .as_ref()
            .is_some_and(|syncing| syncing.is_on_its_own)
    }

    /// Moves the focus with Tab. A screen with a list knows what goes next even if it is not drawn.
    fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.searching.is_some() {
            return;
        }
        if self.move_focus_in_menu(forward, window, cx) {
            return;
        }
        match &self.screen {
            Screen::Shelf => self
                .shelf
                .update(cx, |shelf, cx| shelf.move_focus(forward, window, cx)),
            Screen::Pinned => {
                (self.pinned_screen).update(cx, |pinned, cx| pinned.move_focus(forward, window, cx))
            }
            Screen::Game(detail) => {
                detail.update(cx, |detail, cx| detail.move_focus(forward, window, cx));
            }
            _ => rows::focus_next(forward, window, cx),
        }
        self.enter_menu_list(forward, window, cx);
    }

    /// The person pressed Enter in a field.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Connect(_) => self.connect(window, cx),
            Screen::Settings => self.change_key(window, cx),
            Screen::Shelf | Screen::Pinned | Screen::Closed(_) | Screen::Game(_) => {}
        }
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Search => self.open_search(window, cx),
            Action::ShowShelf => self.go_to(Screen::Shelf, window, cx),
            Action::ShowPinned => self.go_to(Screen::Pinned, window, cx),
            Action::ShowSettings => self.go_to(Screen::Settings, window, cx),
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
                    _ => self.last_games.screen(),
                };
                self.show(screen, window, cx);
            }
            Action::ChangeKey => self.open_key_form(window, cx),
            Action::SaveKey => self.change_key(window, cx),
            Action::CloseKeyForm => self.close_key_form(window, cx),
            Action::ChooseTheme(theme) => self.choose_theme(theme, cx),
            Action::SwitchAutoSync => {
                self.sync_alone(!self.syncs_on_its_own.is_on, window, cx);
            }
            Action::SwitchSteam => self.use_steam(!self.uses_steam.is_on, window, cx),
            Action::OpenPrivacy => cx.open_url(settings::PRIVACY_PAGE),
            Action::Sync | Action::Check | Action::Continue => self.sync(action, window, cx),
            Action::Hide => {
                self.hide_incomplete(cx);
                self.recover_focus(window, cx);
            }
            Action::OpenAgain => self.open_again(window, cx),
            Action::OpenFolder => self.open_folder(cx),
            Action::Download => cx.open_url(closed::NEW_VERSION),
            Action::Quit => cx.quit(),
        }
    }
}
