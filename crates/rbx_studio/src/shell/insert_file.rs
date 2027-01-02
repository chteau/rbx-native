//! Inserting `.rbxm`/`.rbxmx` model files, dropped on the window or picked
//! with Insert from File…. A file's roots go in as they are, read the way a
//! downloaded Toolbox model is and placed the way a Toolbox insert is, with
//! nothing uploaded, so it works offline.
//!
//! `RBX_STUDIO_INSERT_FILE=<path>` skips Insert from File…'s chooser: a
//! debugging aid for driving it where no chooser portal may answer.

use std::path::{Path, PathBuf};

use gpui_kit::{Context, PathPromptOptions};
use rbx_dom::{Ref, WeakDom};

use super::layout::Panel;
use super::Shell;
use crate::command_bar::Feedback;

const PICK_VARIABLE: &str = "RBX_STUDIO_INSERT_FILE";

/// Whether `path` names a model file, binary or XML. GPUI's file chooser has
/// no extension filter, so a pick is checked here too.
pub(super) fn is_model_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rbxm") || ext.eq_ignore_ascii_case("rbxmx"))
}

/// The instances the model file at `path` holds, as roots.
fn read(path: &Path) -> Result<WeakDom, String> {
    if !is_model_file(path) {
        return Err(t!("misc5-insert-not-model", path = path.display()));
    }
    let bytes = std::fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    crate::mcp::read_model(&bytes, path)
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Model".into(), |s| s.to_string_lossy().into_owned())
}

impl Shell {
    /// Files dropped on the window: a repro opens its window, a model file
    /// is inserted, a place opens as File › Open does, and anything else
    /// goes to Import.
    pub(super) fn drop_files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut models = Vec::new();
        let mut imports = Vec::new();
        let mut place = None;
        for path in paths.iter().cloned() {
            if crate::playtests::repro::is_repro(&path)
                || crate::playtests::repro::is_run_recording(&path)
            {
                self.open_repro_window(path, cx);
            } else if is_model_file(&path) {
                models.push(path);
            } else if super::open_place::is_place_file(&path)
                || crate::home::untitled::is_archive(&path)
            {
                place.get_or_insert(path);
            } else {
                imports.push(path);
            }
        }
        if !models.is_empty() {
            self.insert_model_files(models, None, cx);
        }
        if !imports.is_empty() {
            self.import_files(imports, cx);
        }
        if let Some(place) = place {
            self.request_open(place, cx);
        }
    }

    /// Insert from File…: asks for model files, then inserts them under
    /// `parent` (see [`Shell::insert_model_files`]).
    pub(crate) fn insert_from_file(&mut self, parent: Option<Ref>, cx: &mut Context<Self>) {
        if let Some(path) = std::env::var_os(PICK_VARIABLE) {
            return self.insert_model_files(vec![PathBuf::from(path)], parent, cx);
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("misc5-insert-prompt").into()),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(picked) = prompt.await else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| match picked {
                Ok(Some(paths)) => shell.insert_model_files(paths, parent, cx),
                Ok(None) => {}
                Err(err) => shell
                    .insert_failed(t!("misc5-insert-no-dialog", error = format!("{err:#}")), cx),
            });
        })
        .detach();
    }

    /// Inserts every readable file of `paths` as one undo step: under
    /// `parent` when it still exists, otherwise where a Toolbox insert
    /// lands. A file that can't be read is named in Output, the rest still
    /// go in.
    pub(super) fn insert_model_files(
        &mut self,
        paths: Vec<PathBuf>,
        parent: Option<Ref>,
        cx: &mut Context<Self>,
    ) {
        let mut contents = Vec::new();
        let mut names = Vec::new();
        for path in &paths {
            match read(path) {
                Ok(dom) => {
                    contents.push(dom);
                    names.push(stem(path));
                }
                Err(err) => self.insert_failed(err, cx),
            }
        }
        let name = match names.as_slice() {
            [] => return,
            [only] => only.clone(),
            _ => names.join(", "),
        };
        let parent = parent.filter(|&parent| self.dom.get(parent).is_some());
        let contents: Vec<&WeakDom> = contents.iter().collect();
        match self.insert_contents(&contents, &name, parent, true, cx) {
            Ok(_) => self.output.push(
                t!("misc5-insert-source"),
                Feedback::Output(t!("misc5-insert-done", name = name)),
            ),
            Err(err) => self.insert_failed(err, cx),
        }
    }

    fn insert_failed(&mut self, message: String, cx: &mut Context<Self>) {
        self.output
            .push(t!("misc5-insert-source"), Feedback::Error(message));
        self.reveal_output(cx);
    }

    /// Brings the Output dock forward, so an error from a drop or a picker
    /// is seen even in a layout that had Output shut.
    pub(super) fn reveal_output(&mut self, cx: &mut Context<Self>) {
        if !self.is_panel_showing(Panel::Output) {
            self.set_panel_open(Panel::Output, true, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "insert_file/tests.rs"]
mod tests;
