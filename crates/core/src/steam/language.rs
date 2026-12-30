//! The name that Steam gives each language.

/// The tag of each language and its name in Steam, from its list of languages:
/// <https://partner.steamgames.com/doc/store/localization/languages>.
///
/// It also has the other tags that some of them are known by, which are not in that list.
pub const STEAM_LANGUAGES: &[(&str, &str)] = &[
    ("ar", "arabic"),
    ("bg", "bulgarian"),
    ("cs", "czech"),
    ("da", "danish"),
    ("de", "german"),
    ("el", "greek"),
    ("en", "english"),
    // Many games only have the Spanish of Spain, and Steam would show them in English in the other.
    ("es", "spanish"),
    ("es-419", "latam"),
    ("fi", "finnish"),
    ("fr", "french"),
    ("hu", "hungarian"),
    ("id", "indonesian"),
    ("it", "italian"),
    ("ja", "japanese"),
    ("ko", "koreana"),
    ("ms", "malay"),
    ("nb", "norwegian"),
    ("nl", "dutch"),
    ("nn", "norwegian"),
    ("no", "norwegian"),
    ("pl", "polish"),
    ("pt", "portuguese"),
    ("pt-BR", "brazilian"),
    ("ro", "romanian"),
    ("ru", "russian"),
    ("sv", "swedish"),
    ("th", "thai"),
    ("tr", "turkish"),
    ("uk", "ukrainian"),
    ("vi", "vietnamese"),
    ("zh", "schinese"),
    ("zh-CN", "schinese"),
    ("zh-Hans", "schinese"),
    ("zh-Hant", "tchinese"),
    ("zh-TW", "tchinese"),
];

/// The name in Steam of the language of a tag, or of its base language. If Steam does not have it,
/// `english`.
pub fn steam_language(tag: &str) -> &'static str {
    let find = |tag: &str| {
        STEAM_LANGUAGES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(tag))
            .map(|(_, name)| *name)
    };
    let base = tag.split('-').next().unwrap_or_default();
    find(tag).or_else(|| find(base)).unwrap_or("english")
}
