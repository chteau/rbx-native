//! Assets that stay on this computer: files kept beside the place
//! (`rbx_assets::beside`) for a game that lives outside Roblox. They show in
//! a folder of their own, and one can become the other: a file is uploaded
//! and the place pointed at the upload, or one's own upload is kept as a file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui_kit::component::v_flex;
use gpui_kit::*;
use rbx_assets::{beside, sniff, AssetKind, AssetRef};
use rbx_cloud::{Client, FileContent, ModelFile, Owner};
use rbx_dom::{Content, Variant, Vector3Data, WeakDom};

use super::collect::{Asset, Kind};
use super::facts::Rights;
use super::filter::Folder;
use super::replace::replace;
use super::Shell;
use crate::command_bar::Feedback;
use crate::launcher::ui::{self, Weight};
use crate::shell::freeze;
use crate::tokens;

/// The side a mesh added from a file gets at most, in studs: files come in
/// every unit there is.
const LARGEST: f32 = 2048.;

/// Answers uploads with made-up ids, for trying the dialog out.
const MOCK_VARIABLE: &str = "RBX_STUDIO_ASSET_UPLOAD_MOCK";
/// How many files the dialog names before it only counts them.
const NAMED: usize = 6;

/// What an asset was, and what it is now, or why it stayed.
type Moved = Result<(AssetRef, AssetRef), String>;

#[derive(Clone, Copy)]
enum Move {
    Uploaded,
    Kept,
}

#[derive(Default)]
pub(super) struct Local {
    /// What the open dialog would upload.
    asked: Vec<(AssetRef, Kind)>,
    pub(super) busy: bool,
}

/// What a file beside the place is, by its ending.
pub(super) fn kind_of(name: &str) -> Kind {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    match ending {
        "png" | "jpg" | "jpeg" | "bmp" | "tga" | "webp" | "dds" => Kind::Image,
        "mesh" => Kind::Mesh,
        "ogg" | "mp3" | "wav" | "flac" => Kind::Sound,
        "webm" | "mp4" => Kind::Video,
        "rbxm" | "rbxmx" => Kind::Model,
        "json" => Kind::Font,
        _ => Kind::Other,
    }
}

/// `assets`, with the files of `folder` nothing in the place uses yet. In
/// the order of their keys, as `collect` leaves them.
pub(super) fn with_files(mut assets: Vec<Asset>, folder: &Path) -> Vec<Asset> {
    for asset in &mut assets {
        if let (Kind::Other, Some(name)) = (asset.kind, beside::name_of(&asset.key)) {
            asset.kind = kind_of(name);
        }
    }
    let used: BTreeSet<AssetRef> = assets.iter().map(|asset| asset.key.clone()).collect();
    for name in beside::list(folder) {
        let key = beside::reference(&name);
        if !used.contains(&key) {
            let stem = name
                .rsplit_once('.')
                .map_or(name.as_str(), |(stem, _)| stem);
            assets.push(Asset {
                idle: true,
                ..Asset::new(key, kind_of(&name), stem.to_owned())
            });
        }
    }
    assets.sort_by(|a, b| a.key.cmp(&b.key));
    assets
}

/// Copies the file at `path` beside the place, a 3D one as a mesh for each
/// it holds; the names they got. Blocking.
fn keep_file(folder: &Path, path: &Path) -> Result<Vec<String>, String> {
    let said = |err: std::io::Error| format!("{}: {err}", path.display());
    if rbx_import::Format::of(path).is_some() {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let meshes = rbx_import::read_geometry(path)?.meshes;
        let many = meshes.len() > 1;
        let mut names = Vec::new();
        for mesh in meshes {
            let name = match many && !mesh.name.is_empty() {
                true => format!("{stem}-{}.mesh", mesh.name),
                false => format!("{stem}.mesh"),
            };
            let bytes = rbx_autorig::mesh_v2(&centred(mesh));
            names.push(beside::add(folder, &name, &bytes).map_err(said)?);
        }
        return match names.is_empty() {
            true => Err(t!("ugc2-file-no-mesh").to_owned()),
            false => Ok(names),
        };
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if kind_of(&name.to_ascii_lowercase()) == Kind::Other {
        return Err(t!("import3d-unsupported-file", path = path.display()));
    }
    let bytes = std::fs::read(path).map_err(said)?;
    Ok(vec![beside::add(folder, &name, &bytes).map_err(said)?])
}

/// A mesh around its own middle, with the normals its shape gives it.
fn centred(source: rbx_import::SourceMesh) -> rbx_autorig::Mesh {
    use glam::{Vec2, Vec3};
    let at = || source.positions.iter().copied().map(Vec3::from);
    let low = at().fold(Vec3::splat(f32::INFINITY), Vec3::min);
    let high = at().fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
    let middle = match low.is_finite() && high.is_finite() {
        true => (low + high) / 2.,
        false => Vec3::ZERO,
    };
    let positions: Vec<Vec3> = at().map(|at| at - middle).collect();
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for triangle in &source.triangles {
        let corner = |at: u32| positions.get(at as usize).copied().unwrap_or_default();
        let [a, b, c] = triangle.map(corner);
        let normal = (b - a).cross(c - a);
        for &at in triangle {
            if let Some(sum) = normals.get_mut(at as usize) {
                *sum += normal;
            }
        }
    }
    rbx_autorig::Mesh {
        normals: (normals.into_iter())
            .map(|normal| normal.normalize_or(Vec3::Y))
            .collect(),
        positions,
        uvs: source.uvs.into_iter().map(Vec2::from).collect(),
        triangles: source.triangles,
        ..Default::default()
    }
}

/// What goes in the place for a mesh or a model kept beside it: a part
/// wearing the one, or what the other holds.
pub(super) fn content(key: &AssetRef, name: &str) -> Result<WeakDom, String> {
    let bytes = rbx_viewer::asset_bytes(&key.uri())?;
    if matches!(
        sniff(&bytes),
        AssetKind::RobloxBinaryModel | AssetKind::RobloxXmlModel
    ) {
        return crate::mcp::read_model(&bytes, Path::new(name));
    }
    let mesh = rbx_mesh::parse(&bytes).map_err(|err| format!("{}: {err}", key.uri()))?;
    let own = mesh.bounds.size();
    let longest = own.iter().copied().fold(0f32, f32::max);
    let scale = match longest > LARGEST {
        true => LARGEST / longest,
        false => 1.,
    };
    let size = |scale: f32| {
        let [x, y, z] = own.map(|side| (side * scale).max(0.001));
        Variant::Vector3(Vector3Data { x, y, z })
    };
    let mut dom = WeakDom::new();
    let part = dom.new_instance("MeshPart", name, None);
    let uri = Variant::Content(Content::Uri(key.uri()));
    for (property, value) in [
        ("MeshId", uri),
        ("InitialSize", size(1.)),
        ("size", size(scale)),
    ] {
        dom.set_property(part, property, value)
            .map_err(|err| err.to_string())?;
    }
    Ok(dom)
}

/// Uploads one file for `owner`; the id Roblox gave it. Blocking.
fn upload(client: &Client, owner: Owner, key: &AssetRef, name: &str) -> Result<u64, String> {
    let bytes = rbx_viewer::asset_bytes(&key.uri())?;
    let about = "Uploaded from RbxNative.";
    let refused = |err| freeze::describe(&err);
    let send = |kind: &str, file: &str, content_type: &str| {
        let file = ModelFile {
            name: file,
            content_type,
            content: FileContent::Bytes(&bytes),
        };
        (client.create_file_asset(kind, name, about, owner, &file)).map_err(refused)
    };
    match sniff(&bytes) {
        AssetKind::Png => send("Decal", "image.png", "image/png"),
        AssetKind::Jpeg => send("Decal", "image.jpg", "image/jpeg"),
        AssetKind::Bmp => send("Decal", "image.bmp", "image/bmp"),
        AssetKind::Tga => send("Decal", "image.tga", "image/tga"),
        AssetKind::Ogg => send("Audio", "sound.ogg", "audio/ogg"),
        AssetKind::Mp3 => send("Audio", "sound.mp3", "audio/mpeg"),
        AssetKind::RobloxBinaryModel => match is_animation(&bytes) {
            true => send("Animation", "animation.rbxm", "model/x-rbxm"),
            false => send("Model", "model.rbxm", "model/x-rbxm"),
        },
        AssetKind::RobloxMesh { .. } => {
            let mesh = rbx_mesh::parse(&bytes).map_err(|err| err.to_string())?;
            freeze::upload_mesh(client, owner, name, &mesh)
        }
        _ if bytes.starts_with(b"RIFF") => send("Audio", "sound.wav", "audio/wav"),
        _ if bytes.starts_with(b"fLaC") => send("Audio", "sound.flac", "audio/flac"),
        _ => Err(t!("assetmanager-local-not-uploadable", name = name)),
    }
}

/// Uploads `files` one after the other, for the user or for `group`.
fn upload_all(files: Vec<(AssetRef, String)>, group: Option<u64>) -> Vec<Moved> {
    if std::env::var_os(MOCK_VARIABLE).is_some() {
        let ids = (1..).map(AssetRef::Id);
        return (files.into_iter().zip(ids))
            .map(|((key, _), id)| Ok((key, id)))
            .collect();
    }
    let (client, user) = match freeze::authorize() {
        Ok(signed) => signed,
        Err(why) => return vec![Err(why)],
    };
    let owner = group.map_or(Owner::User(user), Owner::Group);
    let one = |(key, name): (AssetRef, String)| {
        let id = upload(&client, owner, &key, &name).map_err(|why| format!("{name}: {why}"))?;
        Ok((key, AssetRef::Id(id)))
    };
    files.into_iter().map(one).collect()
}

fn is_animation(model: &[u8]) -> bool {
    let read = crate::mcp::read_model(model, Path::new("model.rbxm"));
    read.is_ok_and(|dom| {
        let roots = dom.root_refs().iter().filter_map(|&at| dom.get(at));
        let mut classes = roots.map(|root| root.class().to_owned());
        classes.any(|class| class == "KeyframeSequence" || class == "CurveAnimation")
    })
}

impl Shell {
    fn local_folder(&self) -> PathBuf {
        beside::folder_of(&self.path)
    }

    /// The place was saved somewhere else than at `previous`: its files go
    /// along, and are looked for there from now on.
    pub(in crate::shell) fn take_local_assets(&mut self, previous: &Path) {
        let folder = self.local_folder();
        if let Err(err) = beside::copy(&beside::folder_of(previous), &folder) {
            let message = t!("assetmanager-local-failed", error = err);
            let source = t!("assetmanager-title");
            self.output.push(source, Feedback::Error(message));
        }
        beside::open(Some(&self.path));
        self.asset_manager.fresh = false;
    }

    /// Asks for files and keeps them beside the place.
    pub(super) fn add_local_assets(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("assetmanager-local-add").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |shell, cx| shell.keep_files(paths, cx));
            }
        })
        .detach();
    }

    fn keep_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let folder = self.local_folder();
        cx.spawn(async move |this, cx| {
            let kept = cx
                .background_spawn(async move {
                    (paths.iter())
                        .map(|path| keep_file(&folder, path))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                let mut added = Vec::new();
                for kept in kept {
                    match kept {
                        Ok(names) => added.extend(names),
                        Err(why) => shell.report_asset(Feedback::Error(why), cx),
                    }
                }
                let Some(last) = added.last() else {
                    return;
                };
                beside::open(Some(&shell.path));
                shell.asset_manager.selection.only(beside::reference(last));
                shell.asset_manager.fresh = false;
                shell.set_asset_folder(Folder::Local, cx);
                shell.say_asset(tn!(added.len(), "assetmanager-local-added"), cx);
            });
        })
        .detach();
    }

    /// Keeps the user's own uploads as files, and points the place at them.
    pub(super) fn keep_assets_local(&mut self, keys: Vec<AssetRef>, cx: &mut Context<Self>) {
        let facts = &self.asset_manager.facts;
        let mine: Vec<(AssetRef, String)> = keys
            .into_iter()
            .filter(|key| matches!(key, AssetRef::Id(_)) && facts.rights(key) == Rights::Goes)
            .map(|key| (key.clone(), self.asset_label(&key)))
            .collect();
        if mine.is_empty() || self.asset_manager.local.busy {
            return;
        }
        let folder = self.local_folder();
        self.asset_manager.local.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let work = async move {
                mine.into_iter()
                    .map(|(key, name)| {
                        let bytes = rbx_viewer::asset_bytes(&key.uri())?;
                        let ending = sniff(&bytes).extension().unwrap_or("bin");
                        let name = format!("{}.{ending}", name.replace('.', "_"));
                        let name = beside::add(&folder, &name, &bytes)
                            .map_err(|err| t!("assetmanager-local-failed", error = err))?;
                        Ok((key, beside::reference(&name)))
                    })
                    .collect::<Vec<Moved>>()
            };
            let done = cx.background_spawn(work).await;
            let _ = this.update(cx, |shell, cx| {
                beside::open(Some(&shell.path));
                shell.point_assets(done, Move::Kept, cx);
            });
        })
        .detach();
    }

    /// Opens the question before an upload: what goes on Roblox stays there.
    pub(super) fn ask_upload_local(
        &mut self,
        assets: Vec<(AssetRef, Kind)>,
        cx: &mut Context<Self>,
    ) {
        if self.asset_manager.local.busy {
            return;
        }
        let mock = std::env::var_os(MOCK_VARIABLE).is_some();
        if !mock && self.offline_refuses(t!("assetmanager-title"), cx) {
            return;
        }
        self.asset_manager.local.asked = assets;
        cx.notify();
    }

    /// Escape and Cancel; whether it was open.
    pub(in crate::shell) fn close_upload_local(&mut self) -> bool {
        !std::mem::take(&mut self.asset_manager.local.asked).is_empty()
    }

    fn upload_local(&mut self, cx: &mut Context<Self>) {
        let asked = std::mem::take(&mut self.asset_manager.local.asked);
        if asked.is_empty() || !self.assets_editable() {
            return;
        }
        let files: Vec<(AssetRef, String)> = (asked.into_iter())
            .map(|(key, _)| (key.clone(), self.asset_label(&key)))
            .collect();
        // Where the experience's own uploads are: with its group, if it has one.
        let group = match self.asset_manager.makers.owner() {
            Some(Owner::Group(group)) => Some(group),
            _ => None,
        };
        self.asset_manager.local.busy = true;
        self.say_asset(tn!(files.len(), "assetmanager-local-uploading"), cx);
        cx.spawn(async move |this, cx| {
            let done = cx
                .background_spawn(async move { upload_all(files, group) })
                .await;
            let _ = this.update(cx, |shell, cx| shell.point_assets(done, Move::Uploaded, cx));
        })
        .detach();
    }

    /// Points everything set to the first of each pair at the second, as
    /// one undo step, and says how it went.
    fn point_assets(&mut self, done: Vec<Moved>, how: Move, cx: &mut Context<Self>) {
        self.asset_manager.local.busy = false;
        let mut pairs = Vec::new();
        for done in done {
            match done {
                Ok(pair) => pairs.push(pair),
                Err(why) => self.report_asset(Feedback::Error(why), cx),
            }
        }
        cx.notify();
        let Some((_, last)) = pairs.last().cloned() else {
            return;
        };
        // Something may have started running meanwhile. The files are where
        // they belong then, and the ids are in Output.
        let editable = self.assets_editable();
        let mut left = 0;
        if editable {
            let index = &self.asset_manager;
            left = (pairs.iter())
                .filter_map(|(from, _)| index.in_place(from))
                .map(|asset| asset.texts.len())
                .sum();
            self.commit_dom_edit(false, cx, |dom, _| {
                for (from, to) in &pairs {
                    replace(dom, from, to);
                }
                Vec::new()
            });
            self.asset_manager.selection.only(last);
        }
        self.asset_manager.fresh = false;
        for (from, to) in &pairs {
            let line = format!("{} \u{2192} {}", from.uri(), to.uri());
            self.output
                .push(t!("assetmanager-title"), Feedback::Output(line));
        }
        let message = match how {
            Move::Uploaded => tn!(pairs.len(), "assetmanager-local-uploaded"),
            Move::Kept => tn!(pairs.len(), "assetmanager-local-kept"),
        };
        self.say_asset(message, cx);
        if left > 0 || !editable {
            let warning = match editable {
                true => tn!(left, "assetmanager-local-scripts"),
                false => t!("assetmanager-local-running").to_owned(),
            };
            self.report_asset(Feedback::Warning(warning), cx);
        }
    }

    pub(in crate::shell) fn upload_local_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asked = &self.asset_manager.local.asked;
        if asked.is_empty() {
            return None;
        }
        let names = asked.iter().take(NAMED).map(|(key, _)| {
            ui::text(12., 18.)
                .text_color(tokens::text())
                .child(self.asset_label(key))
        });
        let more = asked.len().saturating_sub(NAMED);
        let body = v_flex()
            .mt(px(12.))
            .ml(px(78.))
            .mr(px(20.))
            .gap(px(2.))
            .children(names)
            .children((more > 0).then(|| {
                ui::text(11., 16.)
                    .text_color(tokens::text3())
                    .child(tn!(more, "assetmanager-more"))
            }))
            .into_any_element();
        let cancel = ui::button(
            "upload-local-cancel",
            t!("assetmanager-cancel"),
            Weight::Ghost,
            false,
        )
        .on_click(cx.listener(|shell, _, _, cx| {
            shell.close_upload_local();
            cx.notify();
        }));
        let confirm = ui::button(
            "upload-local-confirm",
            t!("assetmanager-local-upload-confirm"),
            Weight::Primary,
            false,
        )
        .on_click(cx.listener(|shell, _, _, cx| shell.upload_local(cx)));
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    520.,
                    ui::dialog_glyph("upload", ui::accent(), tokens::accent_soft()),
                    tn!(asked.len(), "assetmanager-local-upload-title"),
                    t!("assetmanager-local-upload-hint"),
                    Some(body),
                    vec![cancel.into_any_element(), confirm.into_any_element()],
                ))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let name = format!("rbx_studio_local_{name}_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[::core::prelude::v1::test]
    fn files_nothing_uses_yet_show_and_the_order_stays() {
        let at = folder("files");
        for name in ["a.ogg", "b.png", "c.mesh"] {
            beside::add(&at, name, name.as_bytes()).unwrap();
        }
        let used = Asset {
            users: vec![rbx_dom::Ref::new(1)],
            ..Asset::new(beside::reference("b.png"), Kind::Other, "Logo".into())
        };
        let upload = Asset::new(AssetRef::Id(5), Kind::Image, String::new());
        let assets = with_files(vec![upload, used], &at);
        let _ = std::fs::remove_dir_all(&at);
        let kinds: Vec<Kind> = assets.iter().map(|asset| asset.kind).collect();
        assert_eq!(kinds, [Kind::Image, Kind::Sound, Kind::Image, Kind::Mesh]);
        assert_eq!(assets[2].name, "Logo");
        assert!(assets[1].idle && !assets[2].idle);
        assert!(assets.is_sorted_by(|a, b| a.key < b.key));
    }

    #[::core::prelude::v1::test]
    fn a_3d_file_is_kept_as_meshes_around_their_middle() {
        let from = folder("source");
        std::fs::create_dir_all(&from).unwrap();
        let file = from.join("Rock.obj");
        std::fs::write(&file, "v 10 0 0\nv 12 0 0\nv 10 4 0\nf 1 2 3\n").unwrap();
        let at = folder("meshes");
        assert_eq!(keep_file(&at, &file).unwrap(), ["Rock.mesh"]);
        let mesh = rbx_mesh::parse(&std::fs::read(at.join("Rock.mesh")).unwrap()).unwrap();
        assert_eq!(mesh.bounds.size(), [2., 4., 0.]);
        assert_eq!(mesh.vertices[0].position, [-1., -2., 0.]);
        assert_eq!(mesh.vertices[0].normal, [0., 0., 1.]);

        let note = from.join("note.txt");
        std::fs::write(&note, "hi").unwrap();
        assert!(keep_file(&at, &note).is_err());
        let _ = std::fs::remove_dir_all(&from);
        let _ = std::fs::remove_dir_all(&at);
    }
}
