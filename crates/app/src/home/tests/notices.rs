//! What the menu says after a sync, and where its button goes.

use completoad_core::{
    library::{self, Theme},
    steam,
};

use super::{
    super::{
        notice::{Stopped, Trouble},
        sync::Done,
    },
    closed_menu::SWITCH,
    *,
};

const TAGS: [&str; 2] = ["es", "en"];

/// Where the button of a notice goes.
#[derive(Clone, Copy)]
enum Goes {
    /// It has none.
    Nowhere,
    /// Brings the games that are left.
    Continue,
    /// Asks for everything again.
    Sync,
    /// The form of Settings with the new key.
    KeyForm,
    /// Settings, with how to make the profile public.
    Privacy,
    /// The screen that connects Steam, with the problem in the link.
    Profile,
}

/// Every text is in Spanish and in English.
struct Situation {
    happen: fn(&mut App),
    title: [&'static str; 2],
    detail: [&'static str; 2],
    button: [&'static str; 2],
    goes: Goes,
    settings: [&'static str; 2],
}

impl App {
    /// With a key and both games, in a language.
    pub(super) fn synced(language: &str, cx: &mut TestAppContext) -> Self {
        let mut app = Self::open_in(language, cx, Some(KEY), |_| {});
        app.click("menu-sync");
        app.steam.calls();
        app
    }

    /// Someone plays, and the sync that looks for what is new finds a problem.
    pub(super) fn sync_with(&mut self, break_steam: impl Fn(&FakeSteam)) {
        self.steam.plays();
        break_steam(&self.steam);
        self.click("menu-sync");
        self.steam.calls();
    }

    /// A sync that ended with an error that the fake Steam does not give.
    pub(super) fn stop_with(&mut self, error: steam::Error, has_list: bool) {
        self.home.update_in(&mut self.cx, |home, window, cx| {
            let library = home.library.take().unwrap();
            let done = Done {
                contents: Contents::read(&library).ok(),
                library,
                has_list,
                result: Err(error),
            };
            home.finish_sync(done, window, cx);
        });
    }

    /// Opens the app again with the same folder. What was only in memory is no longer there.
    pub(super) fn open_again(&mut self) {
        let language = (self.home).read_with(&self.cx, |home, _| home.texts.tag().to_owned());
        let folder = self.folder.path().to_owned();
        let library = data::open_library(Some(&folder));
        let steam = self.steam.clone();
        close(&mut self.cx);
        (self.home, self.cx) = open_in(&language, &mut self.cx, library, Some(folder), steam);
    }

    /// From now on, nothing that the person chooses is saved. It gives the folder that works.
    pub(super) fn cannot_save(&mut self) -> Option<PathBuf> {
        let nowhere = Some(PathBuf::from("a folder that is not there"));
        self.home.update(&mut self.cx, |home, _| {
            std::mem::replace(&mut home.folder, nowhere)
        })
    }

    fn unlist_the_second_game(&mut self) {
        self.home.update(&mut self.cx, |home, _| {
            let library = home.library.as_mut().unwrap();
            let mut games = listed(2);
            games[0].name = "Lily Pads".to_owned();
            library.start_sync(Store::Steam, ACCOUNT, &games).unwrap();
        });
    }
}

const SECOND: &str = "GetGameAchievements 2";

impl FakeSteam {
    /// The account has two games more, and each one after the first has a problem. With three in a
    /// row, it is not about a game.
    fn breaks_three(&self, break_call: impl Fn(&Self, &str)) {
        let games = [
            (1, "Lily Pads"),
            (2, "Pond Racer"),
            (3, "Reeds"),
            (4, "Newt"),
        ];
        self.owns(&games.map(|(id, name)| (id, name, 90)));
        for id in 2..=4 {
            break_call(self, &format!("GetGameAchievements {id}"));
        }
    }
}

fn situations() -> Vec<Situation> {
    const CONTINUE: [&str; 2] = ["Continuar", "Continue"];
    const RETRY: [&str; 2] = ["Reintentar", "Try again"];
    const ONE_LEFT: [&str; 2] = ["Falta 1 de 2 juegos", "1 of 2 games to go"];
    const DOWN: Situation = Situation {
        happen: |app| app.sync_with(|steam| steam.answer("GetOwnedGames", 500, None, "")),
        title: ["Steam no responde bien", "Steam is not responding"],
        detail: ["Lo guardado sigue aquí.", "What you saved is still here."],
        button: RETRY,
        goes: Goes::Sync,
        settings: [
            "Steam no está respondiendo bien. Inténtalo más tarde. Tu biblioteca sigue como estaba.",
            "Steam is not responding properly. Try again later. Your library is as it was.",
        ],
    };
    const DOWN_HALFWAY: Situation = Situation {
        happen: |app| {
            app.sync_with(|steam| {
                steam.breaks_three(|steam, call| steam.answer(call, 500, None, ""));
            });
        },
        title: ["Faltan 3 de 4 juegos", "3 of 4 games to go"],
        detail: [
            "Steam no está respondiendo bien.",
            "Steam is not responding properly.",
        ],
        button: CONTINUE,
        goes: Goes::Continue,
        settings: [
            "Steam no está respondiendo bien. Faltan 3 juegos; espera unos minutos y continúa.",
            "Steam is not responding properly. 3 games to go; wait a few minutes and continue.",
        ],
    };
    vec![
        Situation {
            happen: |app| app.start_syncing(6, 17),
            title: ["Trayendo tus juegos", "Bringing in your games"],
            detail: [
                "6 de 17. Puedes cerrar la app y seguir después.",
                "6 of 17. You can close the app and continue later.",
            ],
            button: [""; 2],
            goes: Goes::Nowhere,
            settings: ["Sincronizando", "Syncing"],
        },
        Situation {
            happen: |app| {
                app.start_syncing(11, 17);
                app.pause(30);
            },
            title: ["Faltan 6 de 17 juegos", "6 of 17 games to go"],
            detail: [
                "Steam pidió una pausa. Sigue sola en 0:30.",
                "Steam asked for a pause. It continues by itself in 0:30.",
            ],
            button: [""; 2],
            goes: Goes::Nowhere,
            settings: [
                "Steam pidió una pausa. Completoad continúa en 30 s.",
                "Steam asked for a pause. Completoad will continue in 30 s.",
            ],
        },
        Situation {
            happen: |app| app.sync_with(|steam| steam.fail(SECOND, Failure::Offline)),
            title: ONE_LEFT,
            detail: [
                "Se cortó la conexión con Steam.",
                "The connection to Steam was lost.",
            ],
            button: CONTINUE,
            goes: Goes::Continue,
            settings: [
                "No hay conexión con Steam. Falta 1 juego; revisa tu internet y continúa.",
                "There is no connection to Steam. 1 game to go; check your internet and continue.",
            ],
        },
        DOWN_HALFWAY,
        Situation {
            happen: |app| {
                app.sync_with(|steam| {
                    steam.breaks_three(|steam, call| steam.fail(call, Failure::NoAnswer));
                });
            },
            ..DOWN_HALFWAY
        },
        Situation {
            happen: |app| app.sync_with(|steam| steam.answer(SECOND, 200, Some(84), "")),
            title: ONE_LEFT,
            detail: [
                "Steam pidió esperar. Continúa en unos minutos.",
                "Steam asked to wait. Continue in a few minutes.",
            ],
            button: CONTINUE,
            goes: Goes::Continue,
            settings: [
                "Steam no deja pedir más por ahora. Falta 1 juego; espera unos minutos y \
                 continúa.",
                "Steam is not taking more requests for now. 1 game to go; wait a few minutes and \
                 continue.",
            ],
        },
        Situation {
            happen: |app| {
                app.sync_with(|steam| steam.fail(SECOND, Failure::Offline));
                app.open_again();
            },
            title: ONE_LEFT,
            detail: [
                "Quedaron pendientes la última vez.",
                "They were left from last time.",
            ],
            button: CONTINUE,
            goes: Goes::Continue,
            settings: [
                "Falta 1 juego. Los demás ya están guardados.",
                "1 game to go. The rest are already saved.",
            ],
        },
        Situation {
            happen: |app| app.sync_with(|steam| steam.fail("GetOwnedGames", Failure::Offline)),
            title: ["Sin internet", "No internet"],
            detail: DOWN.detail,
            button: [""; 2],
            goes: Goes::Nowhere,
            settings: [
                "No hay conexión con Steam. Revisa tu internet. Tu biblioteca sigue como estaba.",
                "There is no connection to Steam. Check your internet. Your library is as it was.",
            ],
        },
        DOWN,
        Situation {
            happen: |app| app.sync_with(|steam| steam.fail("GetOwnedGames", Failure::NoAnswer)),
            ..DOWN
        },
        Situation {
            happen: |app| app.sync_with(|steam| steam.answer("GetOwnedGames", 429, None, "")),
            ..DOWN
        },
        Situation {
            happen: |app| {
                app.sync_with(|steam| steam.answer("GetOwnedGames", 401, None, "<html></html>"));
            },
            title: ["Steam rechazó tu clave", "Steam rejected your key"],
            detail: [
                "Tus juegos siguen aquí, pero no se actualizan.",
                "Your games are still here, but they are not updated.",
            ],
            button: ["Cambiar la clave", "Change key"],
            goes: Goes::KeyForm,
            settings: [
                "Steam rechazó tu clave. Revísala o crea otra.",
                "Steam rejected your key. Check it or create another one.",
            ],
        },
        Situation {
            happen: |app| {
                app.home.update(&mut app.cx, |home, cx| {
                    let locked = std::io::Error::other("the store is locked");
                    home.found_key(Err(locked.into()), cx);
                });
            },
            title: ["No se pudo leer tu clave", "Your key could not be read"],
            detail: [
                "Pégala otra vez para actualizar tus juegos.",
                "Paste it again to update your games.",
            ],
            button: ["Pegar la clave", "Paste the key"],
            goes: Goes::KeyForm,
            settings: [
                "Completoad no pudo leer tu clave guardada. Pégala otra vez.",
                "Completoad could not read your saved key. Paste it again.",
            ],
        },
        Situation {
            happen: |app| {
                app.sync_with(|steam| {
                    steam.answer("GetOwnedGames", 200, None, r#"{"response":{}}"#)
                });
            },
            title: ["Tu perfil es privado", "Your profile is private"],
            detail: [
                "Steam no deja leer tus juegos.",
                "Steam does not let Completoad read your games.",
            ],
            button: ["Ver cómo cambiarlo", "See how to change it"],
            goes: Goes::Privacy,
            settings: [
                "Steam no deja ver tus juegos. En la privacidad de tu perfil, pon «Detalles de los \
                 juegos» en público.",
                "Steam does not let Completoad see your games. In your profile's privacy settings, \
                 set “Game details” to public.",
            ],
        },
        Situation {
            happen: |app| app.stop_with(steam::Error::ProfileNotFound, false),
            title: ["Perfil no encontrado", "Profile not found"],
            detail: [
                "Revisa el enlace que pegaste.",
                "Check the link you pasted.",
            ],
            button: ["Revisar el perfil", "Check the profile"],
            goes: Goes::Profile,
            settings: [
                "Steam no encuentra ese perfil. Revisa el enlace.",
                "Steam cannot find that profile. Check the link.",
            ],
        },
        Situation {
            happen: |app| app.stop_with(library::Error::OtherAccount.into(), false),
            title: ["Es otra cuenta de Steam", "It is another Steam account"],
            detail: [
                "Esta biblioteca es de otra cuenta. No se cambió nada.",
                "This library belongs to another account. Nothing changed.",
            ],
            button: ["Revisar la cuenta", "Check the account"],
            goes: Goes::Profile,
            settings: [
                "Esta biblioteca es de otra cuenta de Steam. Pega el enlace de esa cuenta.",
                "This library belongs to another Steam account. Paste the link to that account.",
            ],
        },
        Situation {
            happen: |app| app.stop_with(library::Error::AchievementsMissing.into(), false),
            title: ["No se pudo guardar", "Could not save"],
            detail: [
                "Revisa que haya espacio en el disco.",
                "Check that there is space on the disk.",
            ],
            button: RETRY,
            goes: Goes::Sync,
            settings: [
                "Completoad no pudo guardar en tu biblioteca. Revisa que haya espacio en el disco.",
                "Completoad could not save to your library. Check that there is space on the disk.",
            ],
        },
        Situation {
            happen: |app| {
                app.unlist_the_second_game();
                app.stop_with(library::Error::AchievementsMissing.into(), true);
            },
            title: ["No se pudo guardar", "Could not save"],
            detail: [
                "Revisa que haya espacio en el disco. Faltan 2 juegos.",
                "Check that there is space on the disk. 2 games to go.",
            ],
            button: CONTINUE,
            goes: Goes::Continue,
            settings: [
                "Completoad no pudo guardar en tu biblioteca. Revisa que haya espacio en el disco.",
                "Completoad could not save to your library. Check that there is space on the disk.",
            ],
        },
        Situation {
            happen: |app| {
                app.sync_with(|steam| steam.answer("GetPlayerAchievements 2", 200, None, ""));
            },
            title: ["1 juego incompleto", "1 incomplete game"],
            detail: [
                "Steam no entregó todos sus logros.",
                "Steam did not send all of their achievements.",
            ],
            button: RETRY,
            goes: Goes::Sync,
            settings: [
                "1 juego llegó incompleto y se quedó como estaba. Sincroniza otra vez para \
                 reintentar.",
                "1 game arrived incomplete and was left as it was. Sync again to retry it.",
            ],
        },
    ]
}

#[gpui::test]
fn each_situation_has_its_notice_and_a_way_out(cx: &mut TestAppContext) {
    for situation in situations() {
        for (language, tag) in TAGS.into_iter().enumerate() {
            let title = situation.title[language];
            println!("{tag}: {title}");
            let mut app = App::synced(tag, cx);
            (situation.happen)(&mut app);
            app.sees(&[title, situation.detail[language]]);
            let game = ["Pond Racer, 1 de 2", "Pond Racer, 1 of 2"][language];
            assert!(app.shown().iter().any(|text| text.starts_with(game)));

            app.click("menu-settings");
            app.sees(&[title, situation.settings[language]]);
            if matches!(situation.goes, Goes::Nowhere) {
                app.cx.run_until_parked_with_frame();
                assert_eq!(app.cx.debug_bounds("notice-button"), None);
                continue;
            }
            app.sees(&[situation.button[language]]);
            app.check_button(situation.goes, language, situation.settings[language]);
        }
    }
}

impl App {
    #[track_caller]
    fn check_button(&mut self, goes: Goes, language: usize, problem: &str) {
        self.click("menu-shelf");
        self.steam.calls();
        self.click("notice-button");
        let calls = self.steam.calls();
        let opened = |app: &App| app.cx.platform().opened_url();
        match goes {
            Goes::Nowhere => unreachable!(),
            Goes::Sync => assert_eq!(calls[0], "GetOwnedGames"),
            Goes::Continue => {
                assert!(!calls.is_empty());
                assert!(!calls.contains(&"GetOwnedGames".to_owned()), "{calls:?}");
            }
            Goes::KeyForm => {
                self.sees(&[["Clave nueva de Steam", "New Steam key"][language]]);
                self.cx.simulate_input("abc");
                assert_eq!(self.new_key(), "abc", "the cursor is in the field");
            }
            Goes::Privacy => {
                self.sees(&[[
                    "Cuando lo cambies, vuelve aquí y sincroniza.",
                    "Once you change it, come back here and sync.",
                ][language]]);
                self.click("open-privacy");
                let page = "https://steamcommunity.com/my/edit/settings";
                assert_eq!(opened(self).as_deref(), Some(page));
            }
            Goes::Profile => {
                self.sees(&[
                    ["Conecta tu Steam", "Connect your Steam"][language],
                    problem,
                ]);
                let link = format!("https://steamcommunity.com/profiles/{ACCOUNT}");
                assert_eq!(self.fields(), (String::new(), link));
            }
        }
    }
}

#[gpui::test]
fn a_notice_stays_until_the_next_sync(cx: &mut TestAppContext) {
    let rejected = "Steam rejected your key";
    let mut app = App::synced("en", cx);
    app.sync_with(|steam| steam.answer("GetOwnedGames", 401, None, "<html></html>"));
    app.sees(&[rejected]);
    for button in [
        "menu-settings",
        "change-key",
        "close-key-form",
        "menu-shelf",
    ] {
        app.click(button);
        app.sees(&[rejected]);
    }

    let games = FakeSteam::with_two_games();
    let answers = std::mem::take(&mut *games.answers.lock().unwrap());
    *app.steam.answers.lock().unwrap() = answers;
    app.click("menu-sync");
    app.does_not_see(&[rejected]);
    app.sees(&BOTH_GAMES);
}

#[gpui::test]
fn there_is_only_one_notice_and_the_error_goes_first(cx: &mut TestAppContext) {
    let incomplete = "1 incomplete game";
    let left = "1 of 2 games to go";
    let in_settings = "1 game arrived incomplete and was left as it was. Sync again to retry it.";
    let mut app = App::synced("en", cx);
    let one_incomplete = |steam: &FakeSteam| steam.answer("GetPlayerAchievements 2", 200, None, "");
    app.sync_with(one_incomplete);
    app.sees(&[incomplete, "Pond Racer, 1 of 2, Not updated"]);
    assert_eq!(
        app.buttons(),
        [
            CLOSE_MENU,
            "Search",
            "Shelf",
            "Pinned",
            "Try again",
            "Hide",
            "Sync",
            "Settings"
        ]
    );

    app.sync_with(|steam| steam.fail("GetOwnedGames", Failure::Offline));
    app.sees(&["No internet"]);
    app.does_not_see(&[incomplete, left]);

    app.sync_with(one_incomplete);
    app.sees(&[incomplete]);

    // It is hidden until there is another one. Settings still says it.
    app.click("notice-hide");
    app.does_not_see(&[incomplete]);
    app.click("menu-settings");
    app.does_not_see(&[incomplete]);
    app.sees(&[in_settings]);
    app.sync_with(one_incomplete);
    app.does_not_see(&[incomplete]);
    app.sees(&[in_settings]);
    app.open_again();
    app.does_not_see(&[incomplete]);

    let two_incomplete = |steam: &FakeSteam| steam.answer("GetPlayerAchievements 1", 200, None, "");
    app.sync_with(two_incomplete);
    app.sees(&["2 incomplete games"]);
}

/// A sync that nobody asked for leaves the notice where it was, with the games that it counted.
#[gpui::test]
fn hiding_the_incomplete_games_does_not_hide_the_ones_that_come_later(cx: &mut TestAppContext) {
    let (one, two) = ("1 incomplete game", "2 incomplete games");
    let mut app = App::alone(cx);
    app.sync_with(|steam| steam.answer("GetPlayerAchievements 2", 200, None, ""));
    app.sees(&[one]);

    app.steam.plays();
    app.steam.answer("GetPlayerAchievements 1", 200, None, "");
    app.meanwhile("GetGameAchievements 2", move |app| {
        // The first one is already incomplete too, and the shelf says so.
        app.sees(&[one, "Lily Pads, 2 of 2, Not updated"]);
        app.click("notice-hide");
        app.does_not_see(&[one, two]);
    });
    app.minutes_pass(30);
    app.it_happened();
    app.sees(&[two]);

    app.click("notice-hide");
    app.does_not_see(&[one, two]);
    app.open_again();
    app.does_not_see(&[one, two]);
}

/// What a sync reads from the library when it ends can arrive after the person hides the games, and
/// before that is saved.
#[gpui::test]
fn the_games_stay_hidden_when_a_sync_read_them_before(cx: &mut TestAppContext) {
    let (one, two) = ("1 incomplete game", "2 incomplete games");
    let fails = |game: &'static str| move |steam: &FakeSteam| steam.answer(game, 200, None, "");
    let (first, second) = ("GetPlayerAchievements 1", "GetPlayerAchievements 2");
    let read = |app: &mut App| {
        app.home.update(&mut app.cx, |home, _| {
            Contents::read(home.library.as_ref().unwrap()).unwrap()
        })
    };
    let arrives = |app: &mut App, contents: Contents| {
        app.home.update(&mut app.cx, |home, cx| {
            home.has(contents, cx);
            cx.notify();
        });
    };
    // Only the closed menu has a dot.
    let says_nothing = |app: &mut App| {
        app.does_not_see(&[one, two]);
        app.press(SWITCH);
        assert_eq!(app.dot(), None);
        app.press(SWITCH);
    };

    let mut app = App::synced("en", cx);
    app.sync_with(fails(second));
    app.sees(&[one]);
    let before = read(&mut app);
    app.click("notice-hide");
    arrives(&mut app, before);
    says_nothing(&mut app);

    // There is another one, which counts with the one before.
    app.sync_with(fails(first));
    app.sees(&[two]);
    let before = read(&mut app);
    app.click("notice-hide");
    arrives(&mut app, before);
    says_nothing(&mut app);

    // One of them arrives, and the other one is still hidden.
    app.sync_with(|steam| steam.works(second));
    says_nothing(&mut app);

    // It is a new one if it fails again.
    app.sync_with(fails(second));
    app.sees(&[two]);

    // And the same with one that could not be saved.
    app.cannot_save();
    app.click("notice-hide");
    app.sees(&NOT_SAVED);
    let now = read(&mut app);
    arrives(&mut app, now);
    app.sees(&[two]);
}

pub(super) const NOT_SAVED: [&str; 2] =
    ["Could not save", "Check that there is space on the disk."];

#[gpui::test]
fn hiding_says_when_it_is_not_saved(cx: &mut TestAppContext) {
    let incomplete = "1 incomplete game";
    let one_incomplete = |steam: &FakeSteam| steam.answer("GetPlayerAchievements 2", 200, None, "");
    let mut app = App::synced("en", cx);
    app.sync_with(one_incomplete);
    let folder = app.cannot_save();
    app.click("notice-hide");
    app.sees(&NOT_SAVED);
    app.does_not_see(&[incomplete]);
    let buttons = [
        CLOSE_MENU,
        "Search",
        "Shelf",
        "Pinned",
        "Try again",
        "Sync",
        "Settings",
    ];
    assert_eq!(app.buttons(), buttons);
    app.click("notice-button");
    app.sees(&NOT_SAVED);
    assert!(app.steam.calls().is_empty(), "it only tries to hide them");

    // What the library says now goes first, and there they are not hidden.
    app.sync_with(one_incomplete);
    app.sees(&[incomplete]);
    app.does_not_see(&NOT_SAVED);

    app.click("notice-hide");
    app.sees(&NOT_SAVED);
    app.home.update(&mut app.cx, |home, _| home.folder = folder);
    app.click("notice-button");
    app.does_not_see(&NOT_SAVED);
    app.does_not_see(&[incomplete]);
    app.open_again();
    app.does_not_see(&[incomplete]);
}

/// Something else is being saved, so hiding them takes longer than the next sync.
#[gpui::test]
fn trying_to_hide_again_hides_the_same_games(cx: &mut TestAppContext) {
    let (one, two) = ("1 incomplete game", "2 incomplete games");
    let mut app = App::synced("en", cx);
    app.sync_with(|steam| steam.answer("GetPlayerAchievements 2", 200, None, ""));
    app.sees(&[one]);
    let folder = app.cannot_save();
    app.home.update(&mut app.cx, |home, cx| {
        let before = cx.background_executor().timer(Duration::from_secs(30));
        home.saving = cx.spawn(async move |_, _| before.await);
    });
    app.click("notice-hide");
    app.sync_with(|steam| steam.answer("GetPlayerAchievements 1", 200, None, ""));
    app.sees(&[two]);

    app.cx.advance_clock(Duration::from_secs(30));
    app.sees(&NOT_SAVED);
    app.does_not_see(&[one, two]);
    app.home.update(&mut app.cx, |home, _| home.folder = folder);
    app.click("notice-button");
    // The person has not seen one of them yet.
    app.sees(&[two]);
    app.does_not_see(&NOT_SAVED);
    app.open_again();
    app.sees(&[two]);
    app.click("notice-hide");
    app.does_not_see(&[one, two]);
}

/// What stopped the last sync matters more.
#[gpui::test]
fn hiding_that_is_not_saved_does_not_cover_what_goes_first(cx: &mut TestAppContext) {
    let mut app = App::synced("en", cx);
    app.sync_with(|steam| steam.answer("GetPlayerAchievements 2", 200, None, ""));
    app.cannot_save();
    app.click("notice-hide");
    app.sees(&NOT_SAVED);
    app.home.update(&mut app.cx, |home, cx| {
        home.stopped = Some(Stopped {
            trouble: Trouble::Offline,
            left: 0,
            is_check: false,
        });
        cx.notify();
    });
    app.sees(&["No internet"]);
    app.does_not_see(&NOT_SAVED);
}

/// What the system has can also not be a key.
#[gpui::test]
fn a_key_that_cannot_be_read_does_not_look_like_no_key(cx: &mut TestAppContext) {
    let unreadable = "Your key could not be read";
    let mut app = App::open(cx, Some("not a key"), |library| {
        library
            .start_sync(Store::Steam, ACCOUNT, &listed(2))
            .unwrap();
    });
    // It goes before the games that are left, which cannot be brought without a key.
    app.sees(&[unreadable]);
    app.does_not_see(&[START, "2 of 2 games to go", "Connect a store"]);

    // The system can let the app read it later.
    app.click("menu-sync");
    app.sees(&[unreadable]);
    assert!(app.steam.calls().is_empty());
    app.cx
        .update(|_, cx| cx.write_credentials(CREDENTIAL, ACCOUNT, KEY.as_bytes()))
        .detach();
    app.click("menu-sync");
    app.sees(&BOTH_GAMES);
    app.does_not_see(&[unreadable]);

    // A library that never had an account has nothing to update.
    let mut app = App::open(cx, Some("not a key"), |_| {});
    app.sees(&[START, "Connect a store"]);
    app.does_not_see(&[unreadable]);
}

/// Everything in the menu, one after the other.
#[gpui::test]
fn the_keyboard_reaches_the_whole_menu(cx: &mut TestAppContext) {
    let mut app = App::synced("en", cx);
    app.sync_with(|steam| steam.answer("GetPlayerAchievements 2", 200, None, ""));

    // Close the menu, Search, Shelf, Pinned, Try again.
    app.cx.simulate_keystrokes("tab tab tab tab tab enter");
    assert_eq!(app.steam.calls()[0], "GetOwnedGames");
    // The one that started it is not there anymore, so it starts again: Close the
    // menu, Search, Shelf, Pinned, Try again, Hide, Sync, Settings.
    app.cx
        .simulate_keystrokes("tab tab tab tab tab tab tab tab enter");
    app.sees(&["Stores"]);
    // Light, Dark, Same as the system, Sync automatically, Check, Change key.
    app.cx.simulate_keystrokes("tab tab enter");
    assert_eq!(app.saved_theme(), Theme::Dark);
    app.cx.simulate_keystrokes("tab tab tab tab enter");
    app.sees(&["New Steam key"]);
    // Paste, Save, Cancel.
    app.cx.simulate_keystrokes("tab tab enter");
    app.does_not_see(&["New Steam key"]);
    // Close the menu, Search, Shelf, Pinned, Try again, Hide.
    app.cx
        .simulate_keystrokes("tab tab tab enter tab tab tab enter");
    app.does_not_see(&["Stores", "1 incomplete game"]);
    app.sees(&["Pond Racer, 1 of 2, Not updated"]);
}
