//! The key and the profile that a person writes.

use std::fmt;

/// How many hexadecimal digits a key has.
const KEY_LENGTH: usize = 32;

/// The Steam Web API key of a person. Whoever has it can use Steam in their name, so it does not
/// show itself in a log or an error, and nothing but [`Key::reveal`] gives it.
pub struct Key(String);

impl Key {
    /// `None` if the text does not have the form of a key: 32 hexadecimal digits.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let is_key = text.len() == KEY_LENGTH && text.bytes().all(|byte| byte.is_ascii_hexdigit());
        is_key.then(|| Self(text.to_owned()))
    }

    /// The key itself. Only for the header of a call and for the password store of the system.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(hidden)")
    }
}

/// How a person says which account is theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Its SteamID64.
    Id(String),
    /// The name in its address, which Steam turns into a SteamID64.
    Name(String),
}

impl Profile {
    /// Reads the address of a profile, or only its SteamID64 or its name. `None` if it is neither.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let Some(path) = path_in_steam(text) else {
            // On its own, a number that is not a SteamID64 is more likely a mistake than a name.
            let only_digits = text.bytes().all(|byte| byte.is_ascii_digit());
            return if only_digits {
                Self::from_id(text)
            } else {
                Self::from_name(text)
            };
        };
        let mut parts = path.split(['/', '?', '#']);
        match (parts.next()?, parts.next()?) {
            ("profiles", id) => Self::from_id(id),
            ("id", name) => Self::from_name(name),
            _ => None,
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        is_steam_id(id).then(|| Self::Id(id.to_owned()))
    }

    fn from_name(name: &str) -> Option<Self> {
        let is_name = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte));
        // The name goes in an address, and someone can paste their key in the wrong field, twice or
        // next to something else.
        let has_a_key = name
            .as_bytes()
            .windows(KEY_LENGTH)
            .any(|part| part.iter().all(u8::is_ascii_hexdigit));
        (is_name && !has_a_key).then(|| Self::Name(name.to_owned()))
    }
}

/// Whether it has the form of a SteamID64: 17 digits.
pub(super) fn is_steam_id(id: &str) -> bool {
    id.len() == 17 && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// What comes after the domain in an address of the Steam community.
fn path_in_steam(text: &str) -> Option<&str> {
    let text = strip_prefix(text, "https://")
        .or_else(|| strip_prefix(text, "http://"))
        .unwrap_or(text);
    let text = strip_prefix(text, "www.").unwrap_or(text);
    strip_prefix(text, "steamcommunity.com/")
}

/// Upper and lower case are the same in a domain.
fn strip_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then_some(rest)
}
