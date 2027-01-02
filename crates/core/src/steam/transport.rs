//! How a call reaches Steam. The tests have their own, which does not use the network.

use std::{str::FromStr, time::Duration};

use ureq::{
    Agent,
    config::ConfigBuilder,
    http::{HeaderMap, HeaderValue},
    typestate::AgentScope,
};

use super::Key;
use crate::{covers::Downloaded, library::Timestamp};

const SERVER: &str = "https://api.steampowered.com";

const TIMEOUT: Duration = Duration::from_secs(30);

/// The list of games of the largest libraries takes a few megabytes.
const LARGEST_BODY: u64 = 64 * 1024 * 1024;

#[derive(Debug)]
pub struct Request<'a> {
    /// The interface, the call and its version, such as `IPlayerService/GetOwnedGames/v1`.
    pub path: &'static str,
    pub parameters: Vec<(&'static str, String)>,
    /// `None` if the call does not need it. It never goes in the address, which ends up in errors
    /// and logs.
    pub key: Option<&'a Key>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// The `x-eresult` header, where some calls say how it went.
    pub result: Option<u32>,
    /// How long Steam asks to wait before the next call.
    pub retry_after: Option<Duration>,
    pub body: Vec<u8>,
}

impl Response {
    /// Whether Steam did not take the call because there were too many.
    pub(super) fn is_busy(&self) -> bool {
        self.status == 429 || matches!(self.result, Some(25 | 84))
    }
}

/// Why there is no response. It keeps no details, because they can have the address of the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// There is no connection to Steam.
    Offline,
    /// The answer did not arrive in time, or was cut short.
    NoAnswer,
}

pub trait Transport: Send + Sync {
    fn send(&self, request: &Request<'_>) -> Result<Response, Failure>;
}

/// The one that uses the network.
pub struct Http {
    agent: Agent,
}

impl Http {
    pub fn new() -> Self {
        Self::with(config())
    }

    fn with(config: ConfigBuilder<AgentScope>) -> Self {
        Self {
            agent: config.build().new_agent(),
        }
    }

    /// For the tests. Nothing reaches the network.
    #[cfg(test)]
    pub(crate) fn answered_by(instead_of_the_network: impl ureq::middleware::Middleware) -> Self {
        Self::with(config().middleware(instead_of_the_network))
    }

    /// Asks for a file that anyone can download, or only for one that changed after a date. One
    /// that is larger than `limit` does not arrive. It goes without the key.
    pub(crate) fn file(&self, address: &str, since: Option<Timestamp>, limit: u64) -> Downloaded {
        let mut call = self.agent.get(address);
        if let Some(since) = since.and_then(http_date) {
            call = call.header("if-modified-since", since);
        }
        let Ok(mut response) = call.call() else {
            return Downloaded::Nothing;
        };
        match response.status().as_u16() {
            200 => {
                let body = response.body_mut().with_config();
                let file = body.limit(limit).read_to_vec();
                file.map_or(Downloaded::Nothing, Downloaded::Image)
            }
            304 if since.is_some() => Downloaded::NotChanged,
            _ => Downloaded::Nothing,
        }
    }
}

fn config() -> ConfigBuilder<AgentScope> {
    Agent::config_builder()
        .https_only(true)
        // It would take the key to wherever the redirect says.
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Http {
    fn send(&self, request: &Request<'_>) -> Result<Response, Failure> {
        let mut call = self
            .agent
            .get(format!("{SERVER}/{}/", request.path))
            .query_pairs(
                request
                    .parameters
                    .iter()
                    .map(|(name, value)| (*name, value.as_str())),
            );
        if let Some(key) = request.key {
            let mut value = HeaderValue::from_str(key.reveal()).expect("a key is only digits");
            value.set_sensitive(true);
            call = call.header("x-webapi-key", value);
        }
        let mut response = call.call().map_err(failure)?;
        let body = response
            .body_mut()
            .with_config()
            .limit(LARGEST_BODY)
            .read_to_vec()
            .map_err(|_| Failure::NoAnswer)?;
        let headers = response.headers();
        Ok(Response {
            status: response.status().as_u16(),
            result: number(headers, "x-eresult"),
            // It can also be a date, but then the usual pauses serve.
            retry_after: number(headers, "retry-after").map(Duration::from_secs),
            body,
        })
    }
}

/// A date as a header says it, such as `Sun, 06 Nov 1994 08:49:37 GMT`.
fn http_date(at: Timestamp) -> Option<String> {
    let at = jiff::Timestamp::from_second(at.0).ok()?;
    let printer = jiff::fmt::rfc2822::DateTimePrinter::new();
    printer.timestamp_to_rfc9110_string(&at).ok()
}

fn number<T: FromStr>(headers: &HeaderMap, name: &str) -> Option<T> {
    headers.get(name)?.to_str().ok()?.trim().parse().ok()
}

fn failure(error: ureq::Error) -> Failure {
    match error {
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Io(_)
        | ureq::Error::Tls(_)
        | ureq::Error::Rustls(_) => Failure::Offline,
        _ => Failure::NoAnswer,
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use ureq::{
        Body, SendBody,
        http::{Request as Sent, Response as Received},
        middleware::MiddlewareNext,
    };

    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    type Answer = Result<Received<Body>, ureq::Error>;

    /// Sends a request that something else answers, so it does not reach the network.
    fn send(
        key: Option<&Key>,
        answer: impl Fn(Sent<SendBody<'_>>) -> Answer + Send + Sync + 'static,
    ) -> Result<Response, Failure> {
        let instead_of_the_network =
            move |sent: Sent<SendBody<'_>>, _: MiddlewareNext<'_>| answer(sent);
        Http::answered_by(instead_of_the_network).send(&Request {
            path: "IPlayerService/GetOwnedGames/v1",
            parameters: vec![("input", "{\"a\": 1}&b=2".to_owned())],
            key,
        })
    }

    fn body(text: &str) -> Body {
        Body::builder().data(text)
    }

    #[test]
    fn the_key_goes_in_a_header_and_not_in_the_address() {
        let key = Key::parse(KEY).unwrap();
        send(Some(&key), |sent| {
            let address = sent.uri().to_string();
            assert!(
                address.starts_with(
                    "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?input=%7B"
                ),
                "{address}"
            );
            assert!(address.contains("%26b%3D2"), "{address}");
            assert!(!address.contains(KEY), "{address}");
            let header = &sent.headers()["x-webapi-key"];
            assert_eq!(header, KEY);
            assert!(!format!("{header:?}").contains(KEY));
            Ok(Received::new(body("")))
        })
        .unwrap();

        send(None, |sent| {
            assert!(!sent.headers().contains_key("x-webapi-key"));
            Ok(Received::new(body("")))
        })
        .unwrap();
    }

    #[test]
    fn an_error_of_steam_is_also_a_response() {
        let answer = |wait: &'static str| {
            send(None, move |_| {
                Ok(Received::builder()
                    .status(429)
                    .header("x-eresult", "84")
                    .header("retry-after", wait)
                    .body(body("Too many"))?)
            })
            .unwrap()
        };
        let expected = Response {
            status: 429,
            result: Some(84),
            retry_after: Some(Duration::from_secs(7)),
            body: b"Too many".to_vec(),
        };
        assert_eq!(answer("7"), expected);
        assert_eq!(
            answer("Wed, 21 Oct 2015 07:28:00 GMT").retry_after,
            None,
            "a date"
        );
    }

    #[test]
    fn a_failure_says_if_there_is_a_connection() {
        let failure = |error: fn() -> ureq::Error| send(None, move |_| Err(error()));
        assert_eq!(failure(|| ureq::Error::HostNotFound), Err(Failure::Offline));
        assert_eq!(
            failure(|| io::Error::from(io::ErrorKind::ConnectionRefused).into()),
            Err(Failure::Offline)
        );
        assert_eq!(
            failure(|| ureq::Error::Timeout(ureq::Timeout::Global)),
            Err(Failure::NoAnswer)
        );
    }

    #[test]
    fn it_does_not_follow_a_redirect_or_leave_https() {
        let http = Http::new();
        let config = http.agent.config();
        assert!(config.https_only());
        assert_eq!(config.max_redirects(), 0);
    }
}
