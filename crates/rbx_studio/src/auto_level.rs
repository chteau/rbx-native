//! The level Automatic quality settled on, kept across launches. It used to
//! open on the top one every time, so a small GPU spent the first seconds
//! of every session drawing frames it can't keep up with, on the way down to
//! a level it had already found the day before.
//!
//! In a file of its own and not in the settings: it's what the machine can
//! do, not something the user picked.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use rbx_viewer::QualityLevel;

/// Where a view on Automatic opens.
static LEVEL: AtomicU8 = AtomicU8::new(QualityLevel::MAX);

fn path() -> Option<PathBuf> {
    crate::settings::default_config_dir().map(|dir| dir.join("automatic-level"))
}

pub(crate) fn get() -> u8 {
    LEVEL.load(Ordering::Relaxed)
}

/// Automatic moved to `level`. Only noted: the render thread calls this
/// between two frames.
pub(crate) fn note(level: u8) {
    LEVEL.store(level, Ordering::Relaxed);
}

pub(crate) fn load() {
    if let Some(level) = path().and_then(|path| read(&path)) {
        note(level);
    }
}

/// Written on quit. Lost if it can't be: the next launch finds the level
/// again on its own.
pub(crate) fn save() {
    if let Some(path) = path() {
        write(&path, get());
    }
}

fn read(path: &Path) -> Option<u8> {
    let level = std::fs::read_to_string(path).ok()?.trim().parse().ok()?;
    (QualityLevel::MIN..=QualityLevel::MAX)
        .contains(&level)
        .then_some(level)
}

fn write(path: &Path, level: u8) {
    if read(path).unwrap_or(QualityLevel::MAX) != level {
        let _ = std::fs::write(path, level.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::{read, write};

    #[test]
    fn the_level_comes_back_and_nonsense_does_not() {
        let path = std::env::temp_dir().join(format!("rbx-auto-level-{}", std::process::id()));
        write(&path, 21);
        assert!(!path.exists(), "the top level is where it opens anyway");
        write(&path, 5);
        assert_eq!(read(&path), Some(5));
        write(&path, 21);
        assert_eq!(read(&path), Some(21));
        for nonsense in ["", "0", "22", "300", "top"] {
            std::fs::write(&path, nonsense).unwrap();
            assert_eq!(read(&path), None, "{nonsense:?}");
        }
        let _ = std::fs::remove_file(&path);
    }
}
