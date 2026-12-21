//! Compile-time embedded copy of the Roblox API dump.

use std::sync::{Mutex, OnceLock};

use crate::database::ReflectionDatabase;
use crate::overlay::MergeReport;

// Keyed off the manifest dir, not the current working directory, so the lookup
// works identically under `cargo run`, `cargo test`, and once a binary using it
// is copied elsewhere.
const API_DUMP_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/API-Dump.json"
));
const DEFAULTS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/reflection-defaults.json"
));

impl ReflectionDatabase {
    /// A copy of [`Self::shared`]: copying the parsed tables costs a
    /// fraction of parsing the 4 MB dump again.
    pub fn embedded() -> Self {
        Self::shared().clone()
    }

    /// The API dump baked into this crate at compile time, with the class
    /// defaults beside it (see [`Self::with_defaults`]), parsed once per
    /// process, for a caller with no database of its own to hand, such as
    /// a place file being read.
    ///
    /// Panics only if an embedded asset is malformed, which is a build-time
    /// invariant rather than a runtime condition a caller could recover from.
    ///
    /// A newer dump handed to [`Self::install_overlay`] before this first
    /// runs is merged over the bundled one (see `overlay`).
    pub fn shared() -> &'static Self {
        DATABASE.get_or_init(|| {
            let mut database = Self::from_json_str(API_DUMP_JSON)
                .and_then(|database| database.with_defaults(DEFAULTS_JSON))
                .expect("bundled API-Dump.json and reflection-defaults.json must parse");
            let overlay = {
                let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
                pending.sealed = true;
                pending.overlay.take()
            };
            let active = match overlay {
                None => ActiveDump::Bundled,
                Some((json, version)) => match Self::from_json_str(&json)
                    .map_err(|error| error.to_string())
                    .and_then(|newer| database.merge_newer(newer))
                {
                    Ok(added) => {
                        eprintln!("rbx_reflection: Roblox API {version} applied over the bundled dump, adding {added}");
                        ActiveDump::Fetched { version, added }
                    }
                    Err(error) => {
                        eprintln!("rbx_reflection: ignored the Roblox API {version} dump: {error}");
                        ActiveDump::Bundled
                    }
                },
            };
            let _ = ACTIVE.set(active);
            rbx_dom::twin::set_twin_rule(|class, name| Self::shared().twin_of(class, name));
            database
        })
    }

    /// Hands [`Self::shared`] a newer API dump (`version` is Roblox's
    /// `version-…` name for it) to merge over the bundled one. Only before
    /// the database is first built: a running session never sees its
    /// classes change under it. `false` once that is too late.
    pub fn install_overlay(json: String, version: String) -> bool {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if pending.sealed {
            return false;
        }
        pending.overlay = Some((json, version));
        true
    }

    /// Which dump [`Self::shared`] answers from, building it if nothing
    /// has yet.
    pub fn active_dump() -> &'static ActiveDump {
        Self::shared();
        ACTIVE.get().unwrap_or(&ActiveDump::Bundled)
    }
}

/// See [`ReflectionDatabase::active_dump`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveDump {
    /// Only the dump this build was compiled with.
    Bundled,
    /// A dump downloaded from Roblox, merged over the bundled one.
    Fetched { version: String, added: MergeReport },
}

#[derive(Default)]
struct Pending {
    overlay: Option<(String, String)>,
    /// The database is built; an overlay comes too late.
    sealed: bool,
}

static DATABASE: OnceLock<ReflectionDatabase> = OnceLock::new();
static PENDING: Mutex<Pending> = Mutex::new(Pending {
    overlay: None,
    sealed: false,
});
static ACTIVE: OnceLock<ActiveDump> = OnceLock::new();
