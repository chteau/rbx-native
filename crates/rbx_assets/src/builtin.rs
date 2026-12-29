//! Files the program carries itself, under a folder of `rbxasset://` no
//! Studio has. Like [`crate::sealed`], one switch under every caller rather
//! than a store passed through each.

use std::sync::OnceLock;

type Source = fn(&str) -> Option<Vec<u8>>;

static SOURCE: OnceLock<Source> = OnceLock::new();

/// From now on `source` answers first for any `rbxasset://` path, given
/// without the scheme.
pub fn serve(source: Source) {
    let _ = SOURCE.set(source);
}

pub(crate) fn file(path: &str) -> Option<Vec<u8>> {
    SOURCE.get()?(path)
}
