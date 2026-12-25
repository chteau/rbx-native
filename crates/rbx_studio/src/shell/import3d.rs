//! Model › Import 3D Model… / Import Image…, and a file dropped on the
//! window: a local `.fbx`/`.obj`/`.gltf`/`.glb` becomes a real Roblox asset
//! through Open Cloud (a mesh cannot be referenced in-game any other way, as
//! in Studio's own Importer) and lands in `Workspace` as the `Model` of
//! `MeshPart`s Roblox's importer made of it. A mesh over Roblox's triangle
//! budget is decimated to it first, as Studio's importer does (see
//! `rbx_import`); only an ASCII FBX over it is still refused.
//!
//! `RBX_STUDIO_IMPORT_MOCK=<model file>` stands in for the upload with a
//! local `.rbxm`/`.rbxmx`, for screenshots and tests without a key (an image
//! upload then just reports asset 0). `RBX_STUDIO_IMPORT_KIND=mesh` makes the
//! launch import behave as Insert Mesh….
//! `RBX_STUDIO_IMPORT_KEEP=<directory>` keeps a copy of each real upload
//! (`<asset id>.<ext>`) and of the model Roblox made of it
//! (`<asset id>.rbxm`) there, to check what the importer did.
//!
//! Open Cloud refuses a new `Mesh` upload, so Edit › Insert Mesh… uploads
//! the file as a model like the rest and then places only the `MeshPart`s
//! Roblox made of it, with no `Model` around a lone one.
//!
//! An avatar import (`ImportKind::Avatar`) is checked against the item
//! limits before the upload and again, in studs, in the validator window once placed.

use std::path::{Path, PathBuf};

use gpui_kit::*;
use rbx_cloud::{FileContent, ModelFile};
use rbx_dom::{Ref, Variant, Vector3Data, WeakDom};
use rbx_import::Format;
use rbx_reflection::ReflectionDatabase;

use crate::command_bar::Feedback;
use crate::explorer;

use super::freeze::{authorize, describe, fetch_asset, read_model};
use super::{clipboard, Shell};

const SOURCE: &str = key!("import3d-source");
pub(super) const MOCK_VARIABLE: &str = "RBX_STUDIO_IMPORT_MOCK";
/// With the mock, the asset id the "upload" answers with.
pub(super) const MOCK_ID_VARIABLE: &str = "RBX_STUDIO_IMPORT_MOCK_ID";
/// Fails the upload with this message, for a scripted capture of the error.
pub(super) const MOCK_ERROR_VARIABLE: &str = "RBX_STUDIO_IMPORT_MOCK_ERROR";
const KEEP_VARIABLE: &str = "RBX_STUDIO_IMPORT_KEEP";
const IMAGE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "bmp"];

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// What a file menu item imports: a model, only its meshes, or an image.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImportKind {
    Model,
    Mesh,
    Image,
    /// An `.mp4` or `.mov`, behind the Video Uploads beta.
    Video,
    /// A model checked as this avatar item before it is uploaded.
    Avatar(super::ugc::ItemKind),
}

/// What a finished model upload brings back.
pub(crate) struct Imported {
    pub(crate) dom: WeakDom,
    pub(crate) asset_id: u64,
    /// A caveat to show beside the success (a triangle count that could not
    /// be taken).
    pub(crate) note: Option<String>,
}

impl Shell {
    /// The file picker behind both Import menu items.
    pub(crate) fn choose_import(&mut self, kind: ImportKind, cx: &mut Context<Self>) {
        if self.import_offline(cx) {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(
                match kind {
                    ImportKind::Image => t!("import3d-prompt-image"),
                    ImportKind::Video => t!("import3d-prompt-video"),
                    _ => t!("import3d-prompt-model"),
                }
                .into(),
            ),
        });
        cx.spawn(async move |shell, cx| {
            let Ok(Ok(Some(paths))) = prompt.await else {
                return;
            };
            let _ = shell.update(cx, |shell, cx| shell.import_as(paths, kind, cx));
        })
        .detach();
    }

    /// Imports each file by what it is: an image as a `Decal` asset, a 3D
    /// file as a model.
    pub(crate) fn import_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.import_as(paths, ImportKind::Model, cx);
    }

    pub(crate) fn import_as(
        &mut self,
        paths: Vec<PathBuf>,
        kind: ImportKind,
        cx: &mut Context<Self>,
    ) {
        if self.import_offline(cx) {
            return;
        }
        for path in paths {
            if is_image(&path) {
                self.import_image(path, cx);
            } else if super::video_upload::is_video(&path) && super::video_upload::enabled() {
                self.import_video(path, cx);
            } else if Format::of(&path).is_some() {
                let avatar = match kind {
                    ImportKind::Avatar(item) => Some(item),
                    _ => None,
                };
                self.import_model(path, kind == ImportKind::Mesh, avatar, cx);
            } else {
                self.import_report(
                    Err(t!("import3d-unsupported-file", path = path.display())),
                    cx,
                );
            }
        }
    }

    /// Every import is an upload, so none starts offline (unless the
    /// upload is mocked).
    fn import_offline(&mut self, cx: &mut Context<Self>) -> bool {
        let refused = std::env::var_os(MOCK_VARIABLE).is_none()
            && self.offline_refuses(t!("import3d-source"), cx);
        if refused {
            self.reveal_output(cx);
        }
        refused
    }

    fn import_model(
        &mut self,
        path: PathBuf,
        mesh: bool,
        avatar: Option<super::ugc::ItemKind>,
        cx: &mut Context<Self>,
    ) {
        let name = stem(&path);
        self.command_bar
            .set_feedback(Feedback::Output(t!("import3d-importing", name = name)));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let file = path.clone();
            let result = cx
                .background_spawn(async move { upload_model(&file, &stem(&file), avatar) })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.finish_model(&path, name, mesh, avatar, result, cx)
            });
        })
        .detach();
    }

    fn finish_model(
        &mut self,
        path: &Path,
        name: String,
        mesh: bool,
        avatar: Option<super::ugc::ItemKind>,
        result: Result<Imported, String>,
        cx: &mut Context<Self>,
    ) {
        let imported = match result {
            Ok(imported) => imported,
            Err(err) => return self.import_report(Err(err), cx),
        };
        let Some(workspace) = explorer::find_by_name(&self.dom, "Workspace") else {
            return self.import_report(Err(t!("import3d-no-workspace").into()), cx);
        };
        self.push_history();
        let root = if mesh {
            place_meshes(&mut self.dom, &imported.dom, &name, workspace)
        } else {
            place_model(&mut self.dom, &imported.dom, &name, workspace)
        };
        if let Some(root) = root.filter(|_| !mesh && super::reimport::enabled()) {
            self.stamp_import(root, path);
        }
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        if let Some(root) = root {
            self.reselect(vec![root], cx);
        }
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        if let Some(note) = imported.note {
            self.output
                .push(crate::i18n::text(SOURCE), Feedback::Warning(note));
        }
        let outcome = match root {
            Some(_) => Ok(t!("import3d-imported", name = name, id = imported.asset_id)),
            None => Err(t!("import3d-nothing-to-place", name = name)),
        };
        self.import_report(outcome, cx);
        if let (Some(kind), Some(root)) = (avatar, root) {
            let placed = self
                .dom
                .get(root)
                .map(|i| (i.name().to_string(), i.class().to_string()));
            if let Some((name, class)) = placed {
                let source = super::ugc::ItemSource::Instance { root, name, class };
                self.open_ugc_validator(Some(source), Some(kind), cx);
            }
        }
    }

    fn import_image(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let name = stem(&path);
        self.command_bar
            .set_feedback(Feedback::Output(t!("import3d-uploading", name = name)));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { upload_image(&path) })
                .await;
            let _ = this.update(cx, |shell, cx| shell.finish_image(name, result, cx));
        })
        .detach();
    }

    /// The image becomes a `Decal` on the selected part, or on a new
    /// anchored `Part` in `Workspace` when no part is selected.
    fn finish_image(&mut self, name: String, result: Result<u64, String>, cx: &mut Context<Self>) {
        let id = match result {
            Ok(id) => id,
            Err(err) => return self.import_report(Err(err), cx),
        };
        let selected = self
            .selected()
            .filter(|&r| is_base_part(&self.dom, &self.database, r));
        let Some(workspace) = explorer::find_by_name(&self.dom, "Workspace") else {
            return self.import_report(Err(t!("import3d-no-workspace").into()), cx);
        };
        self.push_history();
        let target = selected.unwrap_or_else(|| {
            let part = self.dom.new_instance("Part", &name, Some(workspace));
            if let Some(instance) = self.dom.get_mut(part) {
                let properties = instance.properties_mut();
                properties.insert("Anchored".into(), Variant::Bool(true));
                properties.insert(
                    "Size".into(),
                    Variant::Vector3(Vector3Data {
                        x: 4.0,
                        y: 4.0,
                        z: 0.2,
                    }),
                );
            }
            part
        });
        let decal = self.dom.new_instance("Decal", &name, Some(target));
        let _ = crate::properties::edit::commit(
            &mut self.dom,
            &self.database,
            decal,
            "Texture",
            &format!("rbxassetid://{id}"),
        );
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(vec![decal], cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        self.import_report(Ok(t!("import3d-added-decal", name = name, id = id)), cx);
    }

    fn import_report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let feedback = match result {
            Ok(message) => Feedback::Output(message),
            Err(message) => Feedback::Error(message),
        };
        let failed = matches!(feedback, Feedback::Error(_));
        self.output
            .push(crate::i18n::text(SOURCE), feedback.clone());
        self.command_bar.set_feedback(feedback);
        if failed {
            self.reveal_output(cx);
        }
        cx.notify();
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Import".into(), |s| s.to_string_lossy().into_owned())
}

fn is_base_part(dom: &WeakDom, database: &ReflectionDatabase, target: Ref) -> bool {
    dom.get(target)
        .is_some_and(|i| database.is_subclass_of(i.class(), "BasePart"))
}

/// Blocking: reads and checks the file, uploads it, and downloads the model
/// Roblox made of it.
pub(crate) fn upload_model(
    path: &Path,
    name: &str,
    avatar: Option<super::ugc::ItemKind>,
) -> Result<Imported, String> {
    let (report, upload) = rbx_import::prepare(path)?;
    if let Some(refusal) = report.refusal() {
        return Err(refusal);
    }
    let mut unchecked = match (report.unchecked.clone(), report.decimation_note()) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    if let Some(kind) = avatar {
        let findings = super::ugc::check_file(path, kind)?;
        if rbx_ugc::blocks(&findings) {
            let errors: Vec<&str> = findings
                .iter()
                .filter(|f| f.severity == rbx_ugc::Severity::Error)
                .map(|f| f.message.as_str())
                .collect();
            return Err(t!(
                "import3d-not-avatar-item",
                name = name,
                errors = errors.join(" ")
            ));
        }
        let rest: Vec<&str> = findings.iter().map(|f| f.message.as_str()).collect();
        if !rest.is_empty() {
            let joined = rest.join(" ");
            unchecked = Some(match unchecked {
                Some(existing) => format!("{existing} {joined}"),
                None => joined,
            });
        }
    }
    if let Ok(message) = std::env::var(MOCK_ERROR_VARIABLE) {
        return Err(message);
    }
    if let Ok(mock) = std::env::var(MOCK_VARIABLE) {
        let bytes = std::fs::read(&mock).map_err(|err| format!("{mock}: {err}"))?;
        return Ok(Imported {
            dom: read_model(&bytes)?,
            asset_id: std::env::var(MOCK_ID_VARIABLE)
                .ok()
                .and_then(|id| id.parse().ok())
                .unwrap_or(0),
            note: unchecked,
        });
    }
    let (client, user) = authorize()?;
    let file = ModelFile {
        name: &upload.file_name,
        content_type: upload.content_type,
        content: FileContent::Bytes(&upload.bytes),
    };
    let asset_id = client
        .create_model_asset(
            name,
            "Imported by rbx-native.",
            rbx_cloud::Owner::User(user),
            &file,
        )
        .map_err(|err| describe(&err))?;
    let model = fetch_asset(&client, asset_id)?;
    if let Some(dir) = std::env::var_os(KEEP_VARIABLE).map(PathBuf::from) {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{asset_id}.{ext}")), &upload.bytes);
        let _ = std::fs::write(dir.join(format!("{asset_id}.rbxm")), &model);
    }
    let dom = read_model(&model)
        .map_err(|err| t!("import3d-uploaded-but", id = asset_id, error = err))?;
    Ok(Imported {
        dom,
        asset_id,
        note: unchecked,
    })
}

fn upload_image(path: &Path) -> Result<u64, String> {
    if std::env::var_os(MOCK_VARIABLE).is_some() {
        return Ok(0);
    }
    let (client, user) = authorize()?;
    client
        .create_image_asset(
            &stem(path),
            "Imported by rbx-native.",
            user,
            FileContent::Disk(path),
        )
        .map_err(|err| describe(&err))
}

/// Only the `MeshPart`s of the import under `parent`: a lone one by its own
/// name, several in a `Model`.
fn place_meshes(dom: &mut WeakDom, imported: &WeakDom, name: &str, parent: Ref) -> Option<Ref> {
    let mut meshes = Vec::new();
    let mut pending: Vec<Ref> = imported.root_refs().to_vec();
    while let Some(next) = pending.pop() {
        let instance = imported.get(next)?;
        if instance.class() == "MeshPart" {
            meshes.push(next);
        } else {
            pending.extend(instance.children());
        }
    }
    meshes.reverse();
    let root = match meshes[..] {
        [] => return None,
        [only] => clipboard::graft(dom, imported, only, parent)?,
        _ => {
            let holder = dom.new_instance("Model", name, Some(parent));
            for mesh in meshes {
                clipboard::graft(dom, imported, mesh, holder);
            }
            holder
        }
    };
    let _ = dom.set_name(root, name);
    Some(root)
}

/// The imported model under `parent`, named `name`: Roblox's `Model` as it
/// came, or a new one holding whatever else the import's top level held.
pub(super) fn place_model(
    dom: &mut WeakDom,
    imported: &WeakDom,
    name: &str,
    parent: Ref,
) -> Option<Ref> {
    let roots = imported.root_refs();
    let single_model = match roots {
        [only] => imported
            .get(*only)
            .filter(|i| i.class() == "Model")
            .map(|_| *only),
        _ => None,
    };
    let root = match single_model {
        Some(model) => clipboard::graft(dom, imported, model, parent)?,
        None if roots.is_empty() => return None,
        None => {
            let holder = dom.new_instance("Model", name, Some(parent));
            for &root in roots {
                clipboard::graft(dom, imported, root, holder);
            }
            holder
        }
    };
    let _ = dom.set_name(root, name);
    Some(root)
}

#[cfg(test)]
#[path = "import3d/tests.rs"]
mod tests;
