//! `rbxlua test`'s test files on disk: `*.test.luau` files found under the
//! folders named and the files named as they are, each put into the place
//! as a ModuleScript in `ServerStorage.RbxNativeTests` and run as an
//! integration spec. Reports name them by their path, not the module's.

use std::path::{Path, PathBuf};

use rbx_dom::{Variant, WeakDom};
use rbx_lua::test_runner::{Report, SpecFile};

const SUFFIX: &str = ".test.luau";
const FOLDER: &str = "RbxNativeTests";

/// The test files under `paths`: a folder's `*.test.luau` files, sorted,
/// at any depth; a file as named.
pub fn find(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    for path in paths {
        if path.is_dir() {
            walk(path, &mut found)?;
        } else if path.is_file() {
            found.push(path.clone());
        } else {
            return Err(format!("no test file or folder at '{}'", path.display()));
        }
    }
    Ok(found)
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let read = std::fs::read_dir(dir)
        .map_err(|err| format!("failed to read '{}': {err}", dir.display()))?;
    let mut entries: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, found)?;
        } else if path.to_string_lossy().ends_with(SUFFIX) {
            found.push(path);
        }
    }
    Ok(())
}

/// Puts each file into `dom` as a ModuleScript, returning the spec files
/// in the files' order with each one's path.
pub fn add(dom: &mut WeakDom, files: &[PathBuf]) -> Result<Vec<(SpecFile, PathBuf)>, String> {
    let storage = match dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "ServerStorage"))
    {
        Some(storage) => storage,
        None => dom.new_instance("ServerStorage", "ServerStorage", None),
    };
    let storage_name = dom.get(storage).map(|i| i.name().to_string());
    let storage_name = storage_name.unwrap_or_default();
    let folder = dom.new_instance("Folder", FOLDER, Some(storage));
    files
        .iter()
        .map(|path| {
            let source = std::fs::read_to_string(path)
                .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
            let file_name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = file_name.strip_suffix(".luau").unwrap_or(&file_name);
            let module = dom.new_instance("ModuleScript", name, Some(folder));
            dom.set_property(module, "Source", Variant::String(source))
                .map_err(|err| err.to_string())?;
            let full = format!("{storage_name}.{FOLDER}.{name}");
            Ok((SpecFile { module, name: full }, path.clone()))
        })
        .collect()
}

/// Names each file in `report` by its path, in its heading, locations,
/// messages and stacks.
pub fn rename(report: &mut Report, files: &[(SpecFile, PathBuf)]) {
    for file in &mut report.files {
        let Some((spec, path)) = files.iter().find(|(s, _)| s.module == file.file.module) else {
            continue;
        };
        // `/` on every OS, so reports read the same in CI everywhere.
        let path = path.display().to_string().replace('\\', "/");
        file.file.name = path.clone();
        for result in &mut file.results {
            for text in [&mut result.message, &mut result.stack]
                .into_iter()
                .flatten()
            {
                *text = text.replace(&spec.name, &path);
            }
            if let Some(at) = result.location.as_mut().filter(|at| at.name == spec.name) {
                at.name = path.clone();
            }
        }
    }
}
