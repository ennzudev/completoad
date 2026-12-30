//! The languages of the app and the texts written in them.

use fluent_bundle::{FluentBundle, FluentResource};

/// A language the app can be shown in.
pub struct Language {
    /// Its language tag, such as `es` or `pt-BR`.
    pub tag: &'static str,
    /// Its name, written in the language itself.
    pub name: &'static str,
    /// Whether it must have every text. A text missing from any other language is shown in English.
    pub complete: bool,
    source: &'static str,
}

macro_rules! languages {
    ($($tag:literal, $name:literal, complete: $complete:literal;)+) => {
        /// Every language of the app. The first one is English, which the others fall back to.
        pub const LANGUAGES: &[Language] = &[$(Language {
            tag: $tag,
            name: $name,
            complete: $complete,
            source: include_str!(concat!("../../../locales/", $tag, ".ftl")),
        },)+];
    };
}

// To add a language, create `locales/<tag>.ftl` and add its line here.
languages! {
    "en", "English", complete: true;
    "es", "Español", complete: true;
}

macro_rules! text_ids {
    ($($id:ident => $key:literal,)+) => {
        /// A text of the app. Each one is a message in the files of `locales/`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum TextId {
            $($id,)+
        }

        impl TextId {
            #[cfg(test)]
            const ALL: &[TextId] = &[$(TextId::$id,)+];

            fn key(self) -> &'static str {
                match self {
                    $(TextId::$id => $key,)+
                }
            }
        }
    };
}

text_ids! {
    AppName => "app-name",
    LibraryEmpty => "library-empty",
    LibraryTooNew => "library-too-new",
    LibraryUnavailable => "library-unavailable",
}

/// The texts of the app in one language.
pub struct Texts {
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
            bundles: [chosen, english]
                .map(|language| load(language).unwrap_or_else(|error| panic!("{error}"))),
        }
    }

    pub fn get(&self, id: TextId) -> String {
        self.bundles
            .iter()
            .find_map(|bundle| {
                let pattern = bundle.get_message(id.key())?.value()?;
                let mut errors = Vec::new();
                let text = bundle.format_pattern(pattern, None, &mut errors);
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
    bundle
        .add_resource(parse(language)?)
        .map_err(|errors| format!("locales/{}.ftl: {errors:?}", language.tag))?;
    Ok(bundle)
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
        let expected: BTreeSet<_> = TextId::ALL.iter().map(|id| id.key()).collect();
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
            for id in TextId::ALL {
                assert!(!texts.get(*id).is_empty(), "{id:?} in {}", language.tag);
            }
        }
    }
}
