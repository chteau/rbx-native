//! Team presence's persisted choices (see `shell::team_presence`).

/// On by default from 0.3.0: real-time collaboration ships enabled, so
/// opening a place that already has a presence room joins it and shares the
/// selection, camera and open script. A place with no room (secret) sends
/// nothing, and the dock's toggle turns it off. Live co-editing (actually
/// writing each other's edits) stays behind its own Beta Features switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TeamPresenceSettings {
    pub(crate) enabled: bool,
    /// The relay's base URL; empty until set. Anyone can run their own.
    pub(crate) relay_url: String,
}

impl Default for TeamPresenceSettings {
    fn default() -> Self {
        TeamPresenceSettings {
            enabled: true,
            relay_url: String::new(),
        }
    }
}

impl TeamPresenceSettings {
    pub(super) fn read(value: &serde_json::Value) -> Self {
        let Some(saved) = value.get("team_presence") else {
            return Self::default();
        };
        TeamPresenceSettings {
            enabled: saved
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            relay_url: saved
                .get("relay_url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned(),
        }
    }

    pub(super) fn json(&self) -> serde_json::Value {
        serde_json::json!({ "enabled": self.enabled, "relay_url": self.relay_url })
    }
}
