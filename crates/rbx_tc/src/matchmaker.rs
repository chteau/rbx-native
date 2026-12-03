//! `POST gamejoin.roblox.com/v1/team-create`: starts (or finds) the place's
//! CloudEdit server and returns its join script. This changes server state.
//! gamejoin answers `500` to unknown User-Agents, so we send Studio's.

use crate::Result;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const URL: &str = "https://gamejoin.roblox.com/v1/team-create";
const STUDIO_UA: &str =
    "RobloxStudio/WinInet RobloxApp/0.749.0.7491024 (GlobalDist; RobloxDirectDownload)";

/// The join script (the reply's `settings`, as JSON text) once the server is
/// ready (`status` 2); polls while it starts.
pub fn join(cookie: &str, place_id: u64, attempt_id: &str, timeout: Duration) -> Result<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(STUDIO_UA)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let cookie = format!(".ROBLOSECURITY={cookie}");
    let body = json!({ "placeId": place_id, "gameJoinAttemptId": attempt_id });
    let (mut csrf, start) = (String::new(), Instant::now());
    loop {
        let mut req = agent.post(URL).header("Cookie", &cookie);
        if !csrf.is_empty() {
            req = req.header("x-csrf-token", &csrf);
        }
        let mut res = req.send_json(&body).map_err(|e| format!("gamejoin: {e}"))?;
        let status = res.status().as_u16();
        let fresh = res
            .headers()
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let text = res.body_mut().read_to_string().unwrap_or_default();
        if status == 403 && csrf.is_empty() {
            if let Some(t) = fresh {
                csrf = t;
                continue;
            }
        }
        if status != 200 {
            return Err(format!(
                "gamejoin HTTP {status}: {}",
                text.chars().take(200).collect::<String>()
            ));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("gamejoin reply: {e}"))?;
        match v["status"].as_i64() {
            Some(2) => {
                return Ok(match &v["settings"] {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
            }
            Some(0 | 1) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(500))
            }
            s => {
                return Err(format!(
                    "gamejoin status {s:?}: {}",
                    v["message"].as_str().unwrap_or("")
                ))
            }
        }
    }
}
