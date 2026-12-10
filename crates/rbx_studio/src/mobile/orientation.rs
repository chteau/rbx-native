//! Which way up the app runs. Landscape by default, either side of it (the
//! sensor picks, so a phone held either way round is right side up),
//! Portrait for whoever prefers it, or Auto, the system's own rotation. The
//! choice lives in `layout::Prefs` and the host makes it so
//! (`platform::request_orientation`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
    Auto,
}

impl Orientation {
    pub(crate) const ALL: [Orientation; 3] = [
        Orientation::Landscape,
        Orientation::Portrait,
        Orientation::Auto,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Orientation::Landscape => t!("mobileui-orientation-landscape"),
            Orientation::Portrait => t!("mobileui-orientation-portrait"),
            Orientation::Auto => t!("mobileui-orientation-auto"),
        }
    }

    /// Android's `ActivityInfo.SCREEN_ORIENTATION_*` for it: sensor
    /// landscape and sensor portrait (both sides of each), and full user,
    /// which turns all four ways unless the system's rotation lock is on.
    pub fn android_request(self) -> i32 {
        match self {
            Orientation::Landscape => 6,
            Orientation::Portrait => 7,
            Orientation::Auto => 13,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Orientation;

    #[test]
    fn landscape_is_the_default_and_each_choice_has_its_own_android_request() {
        assert_eq!(Orientation::default(), Orientation::Landscape);
        let requests: Vec<i32> = Orientation::ALL
            .iter()
            .map(|o| o.android_request())
            .collect();
        assert_eq!(requests, [6, 7, 13]);
    }

    #[test]
    fn the_choice_is_written_by_name() {
        assert_eq!(
            serde_json::to_string(&Orientation::Auto).unwrap(),
            "\"auto\""
        );
        let read: Orientation = serde_json::from_str("\"portrait\"").unwrap();
        assert_eq!(read, Orientation::Portrait);
    }
}
