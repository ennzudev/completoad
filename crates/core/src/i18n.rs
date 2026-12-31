//! The languages of the app and the texts written in them.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};

/// A language the app can be shown in.
pub struct Language {
    /// Its language tag, such as `es` or `pt-BR`.
    pub tag: &'static str,
    /// Its name, written in the language itself.
    pub name: &'static str,
    /// Whether it must have every text. A text missing from any other language is shown in English.
    pub complete: bool,
    source: &'static str,
    /// What it writes between the thousands of a number.
    thousands: char,
    /// Sets that separator in its texts. Fluent takes a function that cannot keep a value, so there
    /// is one for each separator.
    group_thousands: fn(&mut FluentBundle<FluentResource>),
}

macro_rules! languages {
    ($($tag:literal, $name:literal, thousands: $thousands:literal, complete: $complete:literal;)+) => {
        /// Every language of the app. The first one is English, which the others fall back to.
        pub const LANGUAGES: &[Language] = &[$(Language {
            tag: $tag,
            name: $name,
            complete: $complete,
            source: include_str!(concat!("../../../locales/", $tag, ".ftl")),
            thousands: $thousands,
            group_thousands: group_thousands::<$thousands>,
        },)+];
    };
}

// To add a language, create `locales/<tag>.ftl` and add its line here.
languages! {
    "en", "English", thousands: ',', complete: true;
    "es", "Español", thousands: ',', complete: true;
}

macro_rules! text_ids {
    ($($id:ident $({ $($variable:ident $(: $type:ident)?),+ })? => $key:literal,)+) => {
        /// A text of the app. Each one is a message in the files of `locales/`, and its fields are
        /// the variables that the message can use. They are numbers, except for the ones that say
        /// something else.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum TextId {
            $($id $({ $($variable: text_ids!(@type $($type)?)),+ })?,)+
        }

        impl TextId {
            /// Every text, with the same number in all of its variables.
            #[cfg(test)]
            fn all(number: u32) -> Vec<TextId> {
                vec![$(TextId::$id $({ $($variable: number.into()),+ })?,)+]
            }

            fn key(self) -> &'static str {
                match self {
                    $(TextId::$id $({ $($variable: _),+ })? => $key,)+
                }
            }

            fn variables(self) -> Vec<(&'static str, FluentValue<'static>)> {
                match self {
                    $(TextId::$id $({ $($variable),+ })? => {
                        vec![$($((stringify!($variable), $variable.into())),+)?]
                    })+
                }
            }
        }
    };
    (@type) => { u32 };
    (@type $type:ident) => { $type };
}

/// How long something takes, in seconds. A text shows it in minutes and seconds, such as `0:30`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time(pub u32);

impl From<u32> for Time {
    fn from(seconds: u32) -> Self {
        Self(seconds)
    }
}

impl From<Time> for FluentValue<'_> {
    fn from(Time(seconds): Time) -> Self {
        format!("{}:{:02}", seconds / 60, seconds % 60).into()
    }
}

text_ids! {
    AppName => "app-name",
    LibraryEmpty => "library-empty",

    LibraryTooNew => "library-too-new",
    LibraryTooNewDetail => "library-too-new-detail",
    LibraryUnavailable => "library-unavailable",
    LibraryUnavailableDetail => "library-unavailable-detail",

    ConnectTitle => "connect-title",
    ConnectIntro => "connect-intro",
    ConnectNoteKey => "connect-note-key",
    ConnectNoteData => "connect-note-data",
    ConnectStepOpen => "connect-step-open",
    ConnectOpenPage => "connect-open-page",
    ConnectStepRegister => "connect-step-register",
    ConnectKey => "connect-key",
    ConnectProfile => "connect-profile",
    ConnectProfileHelp => "connect-profile-help",
    ConnectSubmit => "connect-submit",
    ConnectChecking => "connect-checking",

    MenuShelf => "menu-shelf",
    MenuSettings => "menu-settings",
    MenuSyncing => "menu-syncing",
    MenuConnectStore => "menu-connect-store",

    ShelfToFinish => "shelf-to-finish",
    ShelfCompleted => "shelf-completed",
    ShelfNotStarted => "shelf-not-started",
    ShelfNoAchievements => "shelf-no-achievements",
    GameProgress { unlocked, total } => "game-progress",
    GameLeftLibrary => "game-left-library",
    GameNotUpdated => "game-not-updated",
    GameNoAchievementsYet => "game-no-achievements-yet",
    EmptyConnectTitle => "empty-connect-title",
    EmptyConnect => "empty-connect",

    ImportTitle => "import-title",
    NoticeImporting { done, total } => "notice-importing",
    NoticeLeftTitle { left, total } => "notice-left-title",
    NoticePause { time: Time } => "notice-pause",
    NoticeConnectionLost => "notice-connection-lost",
    NoticeSteamDown => "notice-steam-down",
    NoticeSteamDownTitle => "notice-steam-down-title",
    NoticeBusy => "notice-busy",
    NoticeLeftReopen => "notice-left-reopen",
    NoticeOfflineTitle => "notice-offline-title",
    NoticeOffline => "notice-offline",
    NoticeKeyRejectedTitle => "notice-key-rejected-title",
    NoticeKeyRejected => "notice-key-rejected",
    NoticeKeyUnreadableTitle => "notice-key-unreadable-title",
    NoticeKeyUnreadable => "notice-key-unreadable",
    NoticePrivateTitle => "notice-private-title",
    NoticePrivate => "notice-private",
    NoticeProfileTitle => "notice-profile-title",
    NoticeProfile => "notice-profile",
    NoticeOtherAccountTitle => "notice-other-account-title",
    NoticeOtherAccount => "notice-other-account",
    NoticeNotSavedTitle => "notice-not-saved-title",
    NoticeNotSaved => "notice-not-saved",
    NoticeNotSavedLeft { count } => "notice-not-saved-left",
    NoticeIncompleteTitle { count } => "notice-incomplete-title",
    NoticeIncomplete => "notice-incomplete",

    SettingsAppearance => "settings-appearance",
    SettingsTheme => "settings-theme",
    ThemeLight => "theme-light",
    ThemeDark => "theme-dark",
    ThemeSystem => "theme-system",
    SettingsStores => "settings-stores",
    StoreSteam => "store-steam",
    StoreConnected => "store-connected",
    StoreNotConnected => "store-not-connected",
    SettingsNewKey => "settings-new-key",
    SettingsKeyHint => "settings-key-hint",
    SettingsPrivateNext => "settings-private-next",

    ImportPause { seconds } => "import-pause",
    GamesLeft { count } => "games-left",
    GamesIncomplete { count } => "games-incomplete",

    ButtonCancel => "button-cancel",
    ButtonSync => "button-sync",
    ButtonChangeKey => "button-change-key",
    ButtonRetry => "button-retry",
    ButtonContinue => "button-continue",
    ButtonConnectSteam => "button-connect-steam",
    ButtonConnect => "button-connect",
    ButtonPasteKey => "button-paste-key",
    ButtonSeeHow => "button-see-how",
    ButtonCheckProfile => "button-check-profile",
    ButtonCheckAccount => "button-check-account",
    ButtonHide => "button-hide",
    ButtonSave => "button-save",
    ButtonGetKey => "button-get-key",
    ButtonOpenPrivacy => "button-open-privacy",
    ButtonOpenAgain => "button-open-again",
    ButtonOpenFolder => "button-open-folder",
    ButtonDownload => "button-download",
    ButtonClose => "button-close",

    WindowMinimize => "window-minimize",
    WindowMaximize => "window-maximize",
    WindowRestore => "window-restore",

    NoticeError => "notice-error",
    NoticeWait => "notice-wait",

    ProblemKeyMalformed => "problem-key-malformed",
    ProblemProfileUnrecognized => "problem-profile-unrecognized",
    ProblemProfileNotFound => "problem-profile-not-found",
    ProblemOtherAccount => "problem-other-account",
    ProblemKeyRejected => "problem-key-rejected",
    ProblemKeyUnreadable => "problem-key-unreadable",
    ProblemProfilePrivate => "problem-profile-private",
    ProblemOffline => "problem-offline",
    ProblemOfflineLeft { count } => "problem-offline-left",
    ProblemSteamDown => "problem-steam-down",
    ProblemSteamDownLeft { count } => "problem-steam-down-left",
    ProblemKeyNotSaved => "problem-key-not-saved",
    ProblemLibraryNotSaved => "problem-library-not-saved",
    ProblemBusy { count } => "problem-busy",
}

/// The texts of the app in one language.
pub struct Texts {
    tag: &'static str,
    thousands: char,
    /// The chosen language, then English.
    bundles: [FluentBundle<FluentResource>; 2],
}

impl Texts {
    /// Picks the language for a tag such as `es-MX`: that exact language, then its base language,
    /// then English.
    pub fn for_tag(tag: &str) -> Self {
        Self::from_languages(LANGUAGES, tag)
    }

    fn from_languages(languages: &[Language], tag: &str) -> Self {
        let find = |tag: &str| {
            languages
                .iter()
                .find(|language| language.tag.eq_ignore_ascii_case(tag))
        };
        let english = &languages[0];
        let base = tag.split('-').next().unwrap_or_default();
        let chosen = find(tag).or_else(|| find(base)).unwrap_or(english);

        // The files are part of the binary and a test loads each one, so this only fails while
        // someone is editing a file.
        Self {
            tag: chosen.tag,
            thousands: chosen.thousands,
            bundles: [chosen, english]
                .map(|language| load(language).unwrap_or_else(|error| panic!("{error}"))),
        }
    }

    /// The tag of the chosen language, such as `es`. It may be shorter than the one asked for.
    pub fn tag(&self) -> &'static str {
        self.tag
    }

    /// A number on its own, such as `8,204`.
    pub fn number(&self, number: u32) -> String {
        with_thousands(&number.to_string(), self.thousands)
    }

    pub fn get(&self, id: TextId) -> String {
        let variables: FluentArgs = id.variables().into_iter().collect();
        self.bundles
            .iter()
            .find_map(|bundle| {
                let pattern = bundle.get_message(id.key())?.value()?;
                let mut errors = Vec::new();
                let text = bundle.format_pattern(pattern, Some(&variables), &mut errors);
                debug_assert!(
                    errors.is_empty(),
                    "locales/{}.ftl: `{}`: {errors:?}",
                    bundle.locales[0],
                    id.key()
                );
                Some(text.into_owned())
            })
            .unwrap_or_else(|| panic!("locales/en.ftl is missing `{}`", id.key()))
    }
}

fn load(language: &Language) -> Result<FluentBundle<FluentResource>, String> {
    let tag = language
        .tag
        .parse()
        .map_err(|error| format!("`{}` is not a language tag: {error}", language.tag))?;
    let mut bundle = FluentBundle::new(vec![tag]);
    // The variables are all numbers and times, so they need no marks to keep them apart from text
    // that is written in the other direction.
    bundle.set_use_isolating(false);
    (language.group_thousands)(&mut bundle);
    bundle
        .add_resource(parse(language)?)
        .map_err(|errors| format!("locales/{}.ftl: {errors:?}", language.tag))?;
    Ok(bundle)
}

fn group_thousands<const SEPARATOR: char>(bundle: &mut FluentBundle<FluentResource>) {
    bundle.set_formatter(Some(|value, _| match value {
        FluentValue::Number(number) => Some(with_thousands(&number.as_string(), SEPARATOR)),
        _ => None,
    }));
}

/// Puts the separator between each three digits of a whole number.
fn with_thousands(digits: &str, separator: char) -> String {
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(separator);
        }
        text.push(digit);
    }
    text
}

fn parse(language: &Language) -> Result<FluentResource, String> {
    FluentResource::try_new(language.source.to_owned()).map_err(|(_, errors)| {
        errors
            .iter()
            .map(|error| {
                let line = language.source[..error.pos.start].matches('\n').count() + 1;
                format!("locales/{}.ftl:{line}: {error}", language.tag)
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_syntax::ast::Entry;

    use super::*;

    // Correcting a text or adding a language must not break these tests, so they never repeat the
    // wording of a file or expect that a real language is missing.

    /// A text in one of the registered languages.
    fn library_empty(tag: &str) -> String {
        Texts::for_tag(tag).get(TextId::LibraryEmpty)
    }

    fn language(tag: &'static str, source: &'static str) -> Language {
        Language {
            tag,
            name: tag,
            complete: false,
            source,
            thousands: '.',
            group_thousands: group_thousands::<'.'>,
        }
    }

    /// The registered languages plus others that only exist in the test. Their tags start with
    /// `qaa`, a code reserved for private use, so they never clash with a real language.
    fn languages_with(extra: impl IntoIterator<Item = Language>) -> Vec<Language> {
        LANGUAGES
            .iter()
            .map(|registered| Language { ..*registered })
            .chain(extra)
            .collect()
    }

    #[test]
    fn a_tag_uses_its_language() {
        assert_ne!(library_empty("es"), library_empty("en"));
    }

    #[test]
    fn tags_ignore_case() {
        let languages = languages_with([language("qaa-BR", "library-empty = regional")]);
        let texts = Texts::from_languages(&languages, "QAA-br");
        assert_eq!(texts.get(TextId::LibraryEmpty), "regional");
    }

    #[test]
    fn an_exact_tag_wins_over_its_base_language() {
        let languages = languages_with([
            language("qaa", "library-empty = base"),
            language("qaa-BR", "library-empty = regional"),
        ]);

        let texts = Texts::from_languages(&languages, "qaa-BR");
        assert_eq!(texts.get(TextId::LibraryEmpty), "regional");

        let texts = Texts::from_languages(&languages, "qaa-PT");
        assert_eq!(texts.get(TextId::LibraryEmpty), "base");
    }

    #[test]
    fn an_unknown_tag_uses_english() {
        for tag in [
            "qaa",
            "qaa-MX",
            "",
            "-",
            "---",
            "not a tag",
            "🐸",
            "e",
            "español",
        ] {
            assert_eq!(library_empty(tag), library_empty("en"), "{tag:?}");
        }
    }

    #[test]
    fn a_missing_text_is_shown_in_english() {
        let languages = languages_with([language("qaa", "app-name = Translated")]);
        let texts = Texts::from_languages(&languages, "qaa");

        assert_eq!(texts.get(TextId::AppName), "Translated");
        assert_eq!(texts.get(TextId::LibraryEmpty), library_empty("en"));
    }

    #[test]
    fn the_tag_is_the_one_of_the_chosen_language() {
        for (asked, chosen) in [
            ("es-MX", "es"),
            ("ES", "es"),
            ("en-GB", "en"),
            ("qaa", "en"),
        ] {
            assert_eq!(Texts::for_tag(asked).tag(), chosen, "{asked}");
        }
    }

    #[test]
    fn numbers_have_the_separator_of_their_language() {
        for tag in ["en", "es"] {
            let texts = Texts::for_tag(tag);
            for (number, expected) in [
                (0, "0"),
                (999, "999"),
                (8_204, "8,204"),
                (1_234_567, "1,234,567"),
            ] {
                assert_eq!(texts.number(number), expected);
                let text = texts.get(TextId::GamesLeft { count: number });
                assert!(
                    text.split(' ').any(|word| word == expected),
                    "{expected}: {text}"
                );
            }
        }

        let languages = languages_with([language("qaa", "games-left = { $count }")]);
        let texts = Texts::from_languages(&languages, "qaa");
        assert_eq!(texts.get(TextId::GamesLeft { count: 8_204 }), "8.204");
        assert_eq!(texts.number(8_204), "8.204");
    }

    #[test]
    fn one_uses_the_singular() {
        for tag in ["en", "es"] {
            let texts = Texts::for_tag(tag);
            let differs = |text: fn(u32) -> TextId| {
                let one = texts.get(text(1));
                assert_ne!(one, texts.get(text(2)).replace('2', "1"), "{tag}");
            };
            differs(|count| TextId::GamesLeft { count });
            differs(|count| TextId::ProblemBusy { count });
            differs(|count| TextId::ProblemOfflineLeft { count });
            differs(|count| TextId::ProblemSteamDownLeft { count });
            differs(|count| TextId::GamesIncomplete { count });
            differs(|count| TextId::NoticeNotSavedLeft { count });
            differs(|count| TextId::NoticeIncompleteTitle { count });
            differs(|count| TextId::NoticeLeftTitle {
                left: count,
                total: count,
            });
        }
    }

    #[test]
    fn a_time_is_in_minutes_and_seconds() {
        for tag in ["en", "es"] {
            let texts = Texts::for_tag(tag);
            for (seconds, expected) in [(5, "0:05"), (30, "0:30"), (60, "1:00"), (605, "10:05")] {
                let time = Time(seconds);
                let text = texts.get(TextId::NoticePause { time });
                assert!(text.contains(expected), "{expected}: {text}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "locales/qaa.ftl: `games-left`")]
    fn a_variable_that_the_text_does_not_have_is_an_error() {
        let languages = languages_with([language("qaa", "games-left = { $cuont }")]);
        Texts::from_languages(&languages, "qaa").get(TextId::GamesLeft { count: 1 });
    }

    #[test]
    fn a_malformed_file_is_reported_by_name() {
        let error = load(&language("qaa", "app-name = Completoad\nlibrary-empty\n"))
            .err()
            .expect("the file is malformed");
        assert!(error.contains("locales/qaa.ftl:2"), "{error}");

        let error = load(&language("qaa", "app-name = One\napp-name = Two\n"))
            .err()
            .expect("the file repeats a text");
        assert!(error.contains("locales/qaa.ftl"), "{error}");
    }

    #[test]
    fn every_file_is_registered() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales");
        let problems: Vec<_> = std::fs::read_dir(folder)
            .expect("the folder can be read")
            .map(|entry| entry.expect("the folder can be read").file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| {
                name.strip_suffix(".ftl")
                    .is_some_and(|tag| LANGUAGES.iter().all(|language| language.tag != tag))
            })
            .map(|name| format!("locales/{name} has no line in `languages!`"))
            .collect();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn every_file_is_well_formed() {
        let errors: Vec<_> = LANGUAGES.iter().filter_map(|l| load(l).err()).collect();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    fn every_file_has_the_texts_of_the_app() {
        let expected: BTreeSet<_> = TextId::all(1).into_iter().map(TextId::key).collect();
        let mut problems = Vec::new();

        for language in LANGUAGES {
            let resource = parse(language).unwrap_or_else(|error| panic!("{error}"));
            let mut found = BTreeSet::new();
            let mut with_value = BTreeSet::new();
            for entry in resource.entries() {
                if let Entry::Message(message) = entry {
                    found.insert(message.id.name);
                    // The app only shows the value, so a text with nothing but attributes is
                    // missing.
                    if message.value.is_some() {
                        with_value.insert(message.id.name);
                    }
                }
            }

            if language.complete {
                for key in expected.difference(&with_value) {
                    problems.push(format!("locales/{}.ftl is missing `{key}`", language.tag));
                }
            }
            for key in found.difference(&expected) {
                problems.push(format!(
                    "locales/{}.ftl has `{key}`, which the app does not use",
                    language.tag
                ));
            }
        }

        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    #[test]
    fn every_text_can_be_shown_in_every_language() {
        for language in LANGUAGES {
            let texts = Texts::for_tag(language.tag);
            for number in [0, 1, 2, 5, 1_000_000] {
                for id in TextId::all(number) {
                    assert!(!texts.get(id).is_empty(), "{id:?} in {}", language.tag);
                }
            }
        }
    }
}
