//! `POST gamejoin.roblox.com/v1/team-create`: starts (or finds) the place's
//! CloudEdit server and returns its join script. This changes server state.
//! The request itself is `rbx_cloud`'s, signed by its session layer.

use crate::Result;
use rbx_cloud::heartbeats::SessionCookie;
use std::time::{Duration, Instant};

/// The join script once the server is ready; polls while it starts.
pub fn join(
    cookie: &SessionCookie,
    place_id: u64,
    attempt_id: &str,
    timeout: Duration,
) -> Result<String> {
    let client = rbx_cloud::Client::with_session(cookie.clone());
    let start = Instant::now();
    loop {
        let join = client
            .team_create_join(place_id, attempt_id)
            .map_err(|e| format!("gamejoin: {e}"))?;
        match (join.status, join.settings) {
            (Some(2), Some(settings)) => return Ok(settings),
            (Some(0 | 1), _) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(500))
            }
            (status, _) => return Err(format!("gamejoin status {status:?}: {}", join.message)),
        }
    }
}
