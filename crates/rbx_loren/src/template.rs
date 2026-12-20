//! The project template the Loren CLI ships (`cli/project` upstream) and
//! Loren's spec runner, built into the binary from `vendor/loren` and
//! unpacked on first use, so every command can work on plain paths exactly as
//! the Node CLI does on its package folder, and a copied binary never reaches
//! back into the source tree it was built from.

use std::fs;
use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/template_files.rs"));

/// Overrides the built-in template, as `LOREN_TEMPLATE_DIR` does upstream.
pub const TEMPLATE_DIR_VARIABLE: &str = "LOREN_TEMPLATE_DIR";

/// The template folder: `LOREN_TEMPLATE_DIR` when set, else the built-in copy
/// unpacked under the system temp folder (one folder per template content,
/// so two builds never share a stale copy).
pub fn template_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os(TEMPLATE_DIR_VARIABLE) {
        return std::path::absolute(dir).map_err(|err| err.to_string());
    }
    Ok(vendor_dir()?.join("project"))
}

/// The built-in `vendor/loren` copy (`project/` and `test/`), unpacked under
/// the system temp folder.
pub(crate) fn vendor_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("rbx-native-loren-{HASH}"));
    if dir.join(".complete").is_file() {
        return Ok(dir);
    }
    // Unpacked into a folder of its own, then renamed into place: another
    // process unpacking at the same time (a second editor, tests run side
    // by side) never reads a half-written file.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let own = dir.with_extension(format!("part-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&own);
    unpack(&own)
        .and_then(|()| fs::write(own.join(".complete"), HASH))
        .map_err(|err| format!("could not unpack Loren into {}: {err}", own.display()))?;
    if fs::rename(&own, &dir).is_err() {
        if !dir.join(".complete").is_file() {
            // Left half-written by a run from before unpacking was atomic.
            let _ = fs::remove_dir_all(&dir);
            if fs::rename(&own, &dir).is_ok() {
                return Ok(dir);
            }
        }
        let _ = fs::remove_dir_all(&own);
    }
    if dir.join(".complete").is_file() {
        Ok(dir)
    } else {
        Err(format!("could not unpack Loren into {}", dir.display()))
    }
}

fn unpack(dir: &Path) -> std::io::Result<()> {
    for (rel, bytes) in FILES {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_unpacked_copy_holds_the_spec_runner_and_the_template() {
        let dir = super::vendor_dir().unwrap();
        assert!(!dir.starts_with(env!("CARGO_MANIFEST_DIR")));
        assert!(dir.join("test/runner/LorenTest.luau").is_file());
        assert!(dir.join("test/specs/unit").is_dir());
        assert!(dir.join("project/loren/shared").is_dir());
    }
}
