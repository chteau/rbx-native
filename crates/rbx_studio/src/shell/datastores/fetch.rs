//! The window's network glue, blocking and run off the UI thread.
//!
//! `RBX_STUDIO_DATASTORE_MOCK=fixture[,live][,off][,throttle=<n>][,name=<text>]`
//! serves a fake universe from a local mock of Studio's data store routes
//! (`rbx_cloud::datastore_mock`), started once per process; nothing
//! touches the network. `live` badges the universe as live, `off` makes
//! the mock answer as if Studio access to API services were off,
//! `throttle=` answers every n-th request with a 429, and `name=` sets the
//! experience name.

use std::sync::OnceLock;

use rbx_cloud::datastore_mock::{self, MockOptions, MOCK_UNIVERSE_ID};
use rbx_cloud::heartbeats::SessionCookie;
use rbx_cloud::{Client, CloudError};

use super::state::{Problem, Universe, UniverseSource};

const MOCK_VARIABLE: &str = "RBX_STUDIO_DATASTORE_MOCK";

struct MockSpec {
    options: MockOptions,
    live: bool,
    name: Option<String>,
}

/// `None` unless the first item is `fixture`; unknown items are ignored.
fn parse_mock(spec: &str) -> Option<MockSpec> {
    let mut items = spec.split(',').map(str::trim);
    if items.next() != Some("fixture") {
        return None;
    }
    let mut parsed = MockSpec {
        options: MockOptions::default(),
        live: false,
        name: None,
    };
    for item in items {
        if item == "live" {
            parsed.live = true;
        } else if item == "off" {
            parsed.options.api_access_off = true;
        } else if let Some(n) = item.strip_prefix("throttle=") {
            parsed.options.throttle_every = n.parse().ok();
        } else if let Some(name) = item.strip_prefix("name=") {
            parsed.name = Some(name.to_string());
        }
    }
    Some(parsed)
}

fn mock_spec() -> Option<MockSpec> {
    parse_mock(&std::env::var(MOCK_VARIABLE).ok()?)
}

/// A client for the mock, or the signed-in one: data stores go through the
/// sign-in, on the routes Studio uses.
pub(super) fn client() -> Result<Client, Problem> {
    static ROOT: OnceLock<String> = OnceLock::new();
    if let Some(spec) = mock_spec() {
        let root = ROOT.get_or_init(|| datastore_mock::start(spec.options));
        return Ok(Client::with_session(SessionCookie::mock())
            .with_apis_root(root.clone())
            .with_web_root(root.clone()));
    }
    let client = Client::signed_in();
    if client.is_signed_in() {
        Ok(client)
    } else {
        Err(Problem::SignedOut)
    }
}

/// Turns Studio access to API services on for `universe` (Game Settings >
/// Security), as the signed-in account.
pub(super) fn allow_api_access(universe: u64) -> Result<(), Problem> {
    if mock_spec().is_some() {
        return Ok(());
    }
    let session = client()?.session().ok_or(Problem::SignedOut)?;
    rbx_cloud::set_studio_api_access(&session, universe, true).map_err(|e| problem(&e))
}

pub(super) fn mock_universe() -> Option<Universe> {
    let spec = mock_spec()?;
    Some(Universe {
        id: MOCK_UNIVERSE_ID,
        name: Some(
            spec.name
                .unwrap_or_else(|| "Pebble Kart (mock)".to_string()),
        ),
        source: UniverseSource::Mock,
        live: spec.live,
    })
}

pub(super) fn problem(err: &CloudError) -> Problem {
    match err {
        CloudError::ApiAccessOff => Problem::ApiAccessOff,
        CloudError::Conflict { message } => Problem::Conflict(message.clone()),
        CloudError::RateLimited { .. } => Problem::RateLimited,
        CloudError::Refused {
            status: 404,
            message,
        } => Problem::NotFound(message.clone()),
        CloudError::Http { status: 404, .. } => {
            Problem::NotFound(t!("datastores-not-found").to_string())
        }
        CloudError::NotSignedIn
        | CloudError::Refused { status: 401, .. }
        | CloudError::Http { status: 401, .. } => Problem::SignedOut,
        _ => Problem::Other(err.to_string()),
    }
}

pub(super) fn describe(problem: &Problem) -> String {
    match problem {
        Problem::SignedOut => t!("datastores-signed-out").to_string(),
        Problem::ApiAccessOff => t!("datastores-api-access-off").to_string(),
        Problem::RateLimited => t!("datastores-rate-limited").to_string(),
        Problem::Conflict(message) => t!("datastores-changed-detail", message = message),
        Problem::NotFound(message) | Problem::Other(message) => message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mock_needs_fixture_first() {
        assert!(parse_mock("live").is_none());
        assert!(parse_mock("").is_none());
        let plain = parse_mock("fixture").unwrap();
        assert!(!plain.live && plain.name.is_none());
        assert!(!plain.options.api_access_off);
    }

    #[test]
    fn parse_mock_reads_every_option() {
        let spec = parse_mock("fixture,live,off,throttle=3,name=My Game").unwrap();
        assert!(spec.live);
        assert!(spec.options.api_access_off);
        assert_eq!(spec.options.throttle_every, Some(3));
        assert_eq!(spec.name.as_deref(), Some("My Game"));
    }

    #[test]
    fn problem_sorts_errors() {
        assert_eq!(problem(&CloudError::ApiAccessOff), Problem::ApiAccessOff);
        assert_eq!(problem(&CloudError::NotSignedIn), Problem::SignedOut);
        let conflict = CloudError::Conflict {
            message: "m".into(),
        };
        assert_eq!(problem(&conflict), Problem::Conflict("m".into()));
        let missing = CloudError::Refused {
            status: 404,
            message: "gone".into(),
        };
        assert_eq!(problem(&missing), Problem::NotFound("gone".into()));
    }

    #[test]
    fn describe_is_one_sentence_per_problem() {
        assert!(describe(&Problem::ApiAccessOff).contains("Studio access to API services"));
        assert!(describe(&Problem::SignedOut).starts_with("Not signed in"));
        assert!(describe(&Problem::RateLimited).contains("rate limiting"));
        assert_eq!(
            describe(&Problem::Conflict("Retry.".into())),
            "It changed since it was read. Retry."
        );
        assert_eq!(describe(&Problem::Other("boom".into())), "boom");
    }
}
