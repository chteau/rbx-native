//! Freeze Rotation from the Explorer's menu: each selected turned
//! `MeshPart` baked (see `crate::freeze`), uploaded through the stored key
//! off the UI thread, and written back as its own undo step once Roblox has
//! the new mesh.

use std::time::Duration;

use glam::Vec3;
use gpui_kit::*;
use rbx_assets::AssetRef;
use rbx_cloud::{Client, CloudError, FileContent, ModelFile};
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::command_bar::Feedback;
use crate::freeze::{self, Plan, Route};

use super::Shell;

const SOURCE: &str = key!("freeze-source");

/// Answers the upload with a canned result instead of reaching Roblox, for
/// screenshots: `ok` (mesh 1, proportions taken from the bake) or anything
/// else as the error text.
const MOCK_VARIABLE: &str = "RBX_STUDIO_FREEZE_MOCK";

/// How many times to ask for the new model before giving up: a fresh upload
/// can take a moment to become downloadable.
const DOWNLOAD_ATTEMPTS: u32 = 6;

/// Whether any of `selected` can be frozen.
pub(super) fn has_freezable(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    selected: &[Ref],
) -> bool {
    selected
        .iter()
        .any(|&target| freeze::freezable(dom, database, target))
}

impl Shell {
    /// Every selected instance that can be frozen: models, blocks and balls
    /// at once as one undo step, each `MeshPart` once its upload is back.
    pub(super) fn freeze_selected(&mut self, cx: &mut Context<Self>) {
        let (mut local, mut uploads) = (Vec::new(), Vec::new());
        for &target in self.selected_all() {
            match freeze::route(&self.dom, &self.database, target) {
                Some(Route::Local) => local.push(target),
                Some(Route::Upload) => uploads.push(target),
                None => {}
            }
        }
        if !local.is_empty() {
            self.freeze_in_place(&local, cx);
        }
        let meshes = self.viewport.read(cx).meshes().clone();
        for target in uploads {
            let Some(instance) = self.dom.get(target) else {
                continue;
            };
            let name = instance.name().to_string();
            let mesh = freeze::mesh_uri(instance.properties())
                .and_then(|uri| AssetRef::parse(uri).ok())
                .and_then(|asset| meshes.get(&asset).cloned());
            let Some(mesh) = mesh else {
                self.report(Err(t!("freeze-mesh-not-loaded", name = name)), cx);
                continue;
            };
            let plan = match freeze::plan(&self.dom, &self.database, target, &mesh) {
                Ok(plan) => plan,
                Err(err) => {
                    self.report(Err(err), cx);
                    continue;
                }
            };
            self.command_bar
                .set_feedback(Feedback::Output(t!("freeze-uploading", name = name)));
            let document = rbx_viewer::export::gltf(&plan.export);
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_spawn(async move {
                        let uploaded = upload(&plan, document.into_bytes());
                        uploaded.map(|done| (plan, done))
                    })
                    .await;
                let _ = this.update(cx, |shell, cx| shell.finish_freeze(result, cx));
            })
            .detach();
        }
        cx.notify();
    }

    fn freeze_in_place(&mut self, targets: &[Ref], cx: &mut Context<Self>) {
        self.push_history();
        let mut lines = Vec::new();
        for &target in targets {
            let name = self
                .dom
                .get(target)
                .map(|i| i.name().to_string())
                .unwrap_or_default();
            match freeze::freeze_local(&mut self.dom, &self.database, target) {
                Ok(notes) => {
                    lines.push(Ok(t!("freeze-done", name = name)));
                    lines.extend(notes.into_iter().map(Err));
                }
                Err(err) => lines.push(Err(err)),
            }
        }
        let changes = self.dom.take_changes();
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        for line in lines {
            match line {
                Ok(done) => self.report(Ok(done), cx),
                Err(note) => self
                    .output
                    .push(crate::i18n::text(SOURCE), Feedback::Warning(note)),
            }
        }
    }

    fn finish_freeze(
        &mut self,
        result: Result<(Plan, (u64, Vec3)), String>,
        cx: &mut Context<Self>,
    ) {
        let outcome = result.and_then(|(plan, (mesh_id, native))| {
            self.push_history();
            let written = freeze::apply(&mut self.dom, &self.database, &plan, mesh_id, native);
            let changes = self.dom.take_changes();
            self.reflect_changes(&changes, cx);
            self.record_history_change(changes);
            written
                .map(|()| t!("freeze-done-mesh", name = plan.name, mesh = mesh_id))
                .map_err(|err| t!("freeze-named-error", name = plan.name, error = err))
        });
        self.report(outcome, cx);
    }

    fn report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let feedback = match result {
            Ok(message) => Feedback::Output(message),
            Err(message) => Feedback::Error(message),
        };
        self.output
            .push(crate::i18n::text(SOURCE), feedback.clone());
        self.command_bar.set_feedback(feedback);
        cx.notify();
    }
}

/// Blocking: uploads the bake, finds the mesh Roblox made of it, and checks
/// that mesh is the bake's shape. The new mesh's id and its own extent.
fn upload(plan: &Plan, gltf: Vec<u8>) -> Result<(u64, Vec3), String> {
    if let Ok(which) = std::env::var(MOCK_VARIABLE) {
        return match which.as_str() {
            "ok" => Ok((1, plan.size)),
            err => Err(err.to_string()),
        };
    }
    let (client, user) = authorize()?;
    let file = ModelFile {
        name: "frozen.gltf",
        content_type: "model/gltf+json",
        content: FileContent::Bytes(&gltf),
    };
    let model = client
        .create_model_asset(
            &format!("{} (frozen)", plan.name),
            "Rotation applied by rbx-native's Freeze Rotation.",
            rbx_cloud::Owner::User(user),
            &file,
        )
        .map_err(|err| describe(&err))?;
    let fetch = |id: u64| fetch_asset(&client, id);
    resolve(&fetch(model)?, fetch, plan.size)
        .map_err(|err| t!("freeze-uploaded-but", model = model, error = err))
}

/// Blocking: uploads `mesh` as it is, for `owner`; the id of the mesh Roblox
/// made of it.
pub(super) fn upload_mesh(
    client: &Client,
    owner: rbx_cloud::Owner,
    name: &str,
    mesh: &rbx_mesh::Mesh,
) -> Result<u64, String> {
    let document = rbx_viewer::export::gltf(&freeze::as_export(name, mesh));
    let file = ModelFile {
        name: "mesh.gltf",
        content_type: "model/gltf+json",
        content: FileContent::Bytes(document.as_bytes()),
    };
    let model = client
        .create_model_asset(name, "Uploaded from RbxNative.", owner, &file)
        .map_err(|err| describe(&err))?;
    let fetch = |id: u64| fetch_asset(client, id);
    let size = Vec3::from(mesh.bounds.size());
    resolve(&fetch(model)?, fetch, size)
        .map(|(id, _)| id)
        .map_err(|err| t!("freeze-uploaded-but", model = model, error = err))
}

/// The signed-in client, and the user it signs as.
pub(super) fn authorize() -> Result<(Client, u64), String> {
    let client = Client::signed_in();
    if !client.is_signed_in() {
        return Err(t!("freeze-signed-out").to_owned());
    }
    let user = client.whoami().map_err(|err| describe(&err))?.id;
    Ok((client, user))
}

/// A fresh asset is usually downloadable within seconds, not at once.
pub(super) fn fetch_asset(client: &Client, id: u64) -> Result<Vec<u8>, String> {
    let mut attempt = 0;
    loop {
        match client.asset(id) {
            Ok(content) => return Ok(content.bytes),
            Err(_) if attempt + 1 < DOWNLOAD_ATTEMPTS => {
                // ponytail: fixed back-off, a fresh asset is usually
                // downloadable within seconds; poll smarter if not.
                attempt += 1;
                std::thread::sleep(Duration::from_secs(2 * u64::from(attempt)));
            }
            Err(err) => return Err(t!("freeze-asset-error", id = id, error = err)),
        }
    }
}

/// A downloaded `.rbxm`/`.rbxmx`.
pub(super) fn read_model(model: &[u8]) -> Result<WeakDom, String> {
    if rbx_xml::is_xml(model) {
        let text = std::str::from_utf8(model).map_err(|err| err.to_string())?;
        rbx_xml::deserialize(text).map_err(|err| err.to_string())
    } else {
        rbx_binary::deserialize(model).map_err(|err| err.to_string())
    }
}

/// The mesh the uploaded model's `MeshPart` draws, checked against the
/// bake's extent `baked`. `fetch` downloads an asset by id.
pub(super) fn resolve(
    model: &[u8],
    fetch: impl Fn(u64) -> Result<Vec<u8>, String>,
    baked: Vec3,
) -> Result<(u64, Vec3), String> {
    let dom = read_model(model)?;
    let mut stack = dom.root_refs().to_vec();
    let mesh_id = loop {
        let instance = stack
            .pop()
            .and_then(|r| dom.get(r))
            .ok_or(t!("freeze-import-no-mesh"))?;
        stack.extend_from_slice(instance.children());
        if instance.class() == "MeshPart" {
            if let Some(id) = freeze::mesh_asset_id(instance.properties()) {
                break id;
            }
        }
    };
    let mesh = rbx_mesh::parse(&fetch(mesh_id)?)
        .map_err(|err| t!("freeze-mesh-error", id = mesh_id, error = err))?;
    let native = Vec3::from(mesh.bounds.size());
    if !freeze::same_shape(baked, native) {
        return Err(t!(
            "freeze-proportions-changed",
            native = native,
            baked = baked
        ));
    }
    Ok((mesh_id, native))
}

/// What to do about a refusal, ahead of the raw error.
pub(super) fn describe(err: &CloudError) -> String {
    match err {
        CloudError::Http { status: 401, .. }
        | CloudError::Refused { status: 401, .. }
        | CloudError::NotSignedIn => t!("freeze-signed-out").to_string(),
        CloudError::Http { status: 403, .. } | CloudError::Refused { status: 403, .. } => {
            t!("freeze-refused", error = err)
        }
        _ => err.to_string(),
    }
}

#[cfg(test)]
#[path = "freeze/tests.rs"]
mod tests;
