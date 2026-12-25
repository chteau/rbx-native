//! The faces a script measures before anything on screen is drawn in them:
//! a menu sized to its words calls `GetTextSize` first and makes its labels
//! after. They come through the same cache as the ones on screen.

use std::collections::HashSet;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use crate::fonts::{Face, Family, Library};

/// Each face is asked for once in a run.
static ASKED: LazyLock<Mutex<HashSet<Face>>> = LazyLock::new(Mutex::default);

/// Long enough to read a cached file, short enough not to hold a game up
/// for a download: that one is measured in another face until it lands.
const PATIENCE: Duration = Duration::from_millis(250);

pub(super) fn ask(face: &Face) {
    let new = ASKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(face.clone());
    if !new {
        return;
    }
    let (done, waiting) = channel();
    let face = face.clone();
    let started = std::thread::Builder::new()
        .name("measured font".into())
        .spawn(move || {
            if let Some(library) = fetch(&face) {
                super::share_faces(&library, std::slice::from_ref(&face));
            }
            let _ = done.send(());
        });
    if started.is_ok() {
        let _: Result<(), RecvTimeoutError> = waiting.recv_timeout(PATIENCE);
    }
}

/// The family and the file of its closest face that can be had.
fn fetch(face: &Face) -> Option<Library> {
    let resolver = crate::assets::resolver().ok()?;
    let mut family = Family::parse(&resolver.resolve(&face.family).ok()?.bytes)?;
    loop {
        let file = family.closest(face.weight, face.italic)?.asset.clone();
        match resolver.resolve(&file) {
            Ok(found) => {
                let mut library = Library::default();
                library.families.insert(face.family.clone(), family);
                library.faces.insert(file, Arc::new(found.bytes));
                return Some(library);
            }
            Err(_) => family.faces.retain(|entry| entry.asset != file),
        }
    }
}
