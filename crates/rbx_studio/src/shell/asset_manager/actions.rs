//! What can be done with the selected assets: insert them, find what uses
//! them, copy their ids, look at them on the web, keep a copy.

use std::path::Path;

use gpui_kit::*;
use rbx_assets::{beside, AssetRef};
use rbx_dom::{Ref, WeakDom};
use rbx_viewer::pick::Ray;

use super::collect::Kind;
use super::facts::Rights;
use super::Shell;
use crate::command_bar::Feedback;
use crate::shell::{export, video_upload};

/// The class and property an asset of `kind` goes in on its own; the other
/// kinds are models to download, or can't be.
fn holder(kind: Kind) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        Kind::Image | Kind::Material => ("Decal", "Texture"),
        Kind::Sound => ("Sound", "SoundId"),
        Kind::Animation => ("Animation", "AnimationId"),
        _ => return None,
    })
}

/// `name` with what a file name can't have taken out.
fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let clean = clean.trim().trim_matches('.');
    match clean.is_empty() {
        true => "asset".to_owned(),
        false => clean.to_owned(),
    }
}

impl Shell {
    /// Says what came of something, in Output and beside the Command Bar.
    pub(super) fn say_asset(&mut self, message: String, cx: &mut Context<Self>) {
        self.report_asset(Feedback::Output(message), cx);
    }

    pub(super) fn report_asset(&mut self, feedback: Feedback, cx: &mut Context<Self>) {
        self.output.push(t!("assetmanager-title"), feedback.clone());
        self.command_bar.set_feedback(feedback);
        cx.notify();
    }

    /// Whether the open tree is the place itself, not a running game's.
    pub(super) fn assets_editable(&self) -> bool {
        !self.live_shown() && !self.local_run_shown()
    }

    /// The selected assets that show, in their order, with their kinds.
    pub(super) fn picked_assets(&mut self, cx: &App) -> Vec<(AssetRef, Kind)> {
        let shown = self.shown_assets(cx);
        let manager = &self.asset_manager;
        shown
            .order
            .iter()
            .filter_map(|&at| shown.pool.get(at))
            .filter(|asset| manager.selection.has(&asset.key))
            .map(|asset| (asset.key.clone(), manager.facts.kind(asset)))
            .collect()
    }

    pub(super) fn copy_asset_ids(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .picked_assets(cx)
            .into_iter()
            .map(|(key, _)| key.uri())
            .collect();
        if ids.is_empty() {
            return;
        }
        let message = match ids.as_slice() {
            [only] => t!("assetmanager-copied", id = only),
            ids => tn!(ids.len(), "assetmanager-copied-many"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(ids.join("\n")));
        self.say_asset(message, cx);
    }

    /// Selects every instance that uses a selected asset in the Explorer.
    pub(super) fn select_asset_users(&mut self, cx: &mut Context<Self>) {
        let mut users: Vec<Ref> = Vec::new();
        for (key, _) in self.picked_assets(cx) {
            if let Some(asset) = self.asset_manager.in_place(&key) {
                users.extend(asset.users.iter().chain(&asset.texts));
            }
        }
        users.retain(|&user| self.dom.get(user).is_some());
        let mut seen = std::collections::HashSet::new();
        users.retain(|&user| seen.insert(user));
        if !users.is_empty() {
            self.reselect(users, cx);
        }
    }

    pub(super) fn insert_picked_assets(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked_assets(cx);
        self.insert_assets(picked, None, None, cx);
    }

    /// Puts `assets` in the place, selected: under `parent`, else where
    /// `ray` meets the view, else where the view looks. Pictures, sounds and
    /// animations are made here, so they work offline; meshes and models
    /// are downloaded first.
    pub(in crate::shell) fn insert_assets(
        &mut self,
        assets: Vec<(AssetRef, Kind)>,
        parent: Option<Ref>,
        ray: Option<Ray>,
        cx: &mut Context<Self>,
    ) {
        if assets.is_empty() || self.toolbox.busy.is_some() || self.toolbox.notice.is_some() {
            return;
        }
        let mut contents: Vec<(WeakDom, String)> = Vec::new();
        let mut downloads: Vec<u64> = Vec::new();
        let mut videos: Vec<(u64, String)> = Vec::new();
        let mut left_out = 0;
        for (key, kind) in assets {
            let name = self.asset_label(&key);
            match (holder(kind), &key) {
                (Some((class, property)), _) => {
                    let mut content = WeakDom::new();
                    let made = content.new_instance(class, &name, None);
                    let set = crate::properties::edit::commit(
                        &mut content,
                        &self.database,
                        made,
                        property,
                        &key.uri(),
                    );
                    match set {
                        Ok(_) => contents.push((content, name)),
                        Err(err) => self.report_asset(Feedback::Error(err), cx),
                    }
                }
                (None, _) if beside::name_of(&key).is_some() && kind != Kind::Font => {
                    match super::local::content(&key, &name) {
                        Ok(content) => contents.push((content, name)),
                        Err(err) => self.report_asset(Feedback::Error(err), cx),
                    }
                }
                (None, AssetRef::Id(id)) if kind == Kind::Video => videos.push((*id, name)),
                (None, AssetRef::Id(id)) if kind != Kind::Font => downloads.push(*id),
                _ => left_out += 1,
            }
        }
        if left_out > 0 {
            let message = tn!(left_out, "assetmanager-not-insertable");
            self.report_asset(Feedback::Warning(message), cx);
        }
        self.insert_asset_videos(videos, cx);
        let Some(&first) = downloads.first() else {
            return self.place_assets(contents, parent, ray, cx);
        };
        self.toolbox.busy = Some(first);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let fetched = cx
                .background_spawn(async move {
                    downloads
                        .into_iter()
                        .map(crate::mcp::toolbox_fetch)
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.toolbox.busy = None;
                for fetched in fetched {
                    match fetched {
                        Ok(content) => contents.push(content),
                        Err(err) => shell.report_asset(Feedback::Error(err), cx),
                    }
                }
                shell.place_assets(contents, parent, ray, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn place_assets(
        &mut self,
        contents: Vec<(WeakDom, String)>,
        parent: Option<Ref>,
        ray: Option<Ray>,
        cx: &mut Context<Self>,
    ) {
        let name = match contents.as_slice() {
            [] => return,
            [(_, only)] => only.clone(),
            many => tn!(many.len(), "assetmanager-assets"),
        };
        // It may have been deleted while the rest downloaded.
        let parent = parent.filter(|&parent| self.dom.get(parent).is_some());
        let doms: Vec<&WeakDom> = contents.iter().map(|(content, _)| content).collect();
        let apart = doms.len() > 1;
        match self.insert_along(ray, &doms, &name, parent, apart, cx) {
            Ok(roots) => self.review_scripts(name, &roots, cx),
            Err(err) => self.report_asset(Feedback::Error(err), cx),
        }
    }

    /// A video goes in a GUI: the selected one, or a new one.
    fn insert_asset_videos(&mut self, videos: Vec<(u64, String)>, cx: &mut Context<Self>) {
        if videos.is_empty() || !self.assets_editable() {
            return;
        }
        let selected = self.selected();
        let mut failed = None;
        self.commit_dom_edit(true, cx, |dom, database| {
            let mut made = Vec::new();
            for (id, name) in videos {
                match video_upload::place(dom, database, selected, &name, id) {
                    Ok(frame) => made.push(frame),
                    Err(err) => failed = Some(err),
                }
            }
            made
        });
        if let Some(err) = failed {
            self.report_asset(Feedback::Error(err), cx);
        }
    }

    /// What to call the asset: its name, else its address.
    pub(super) fn asset_label(&self, key: &AssetRef) -> String {
        match self.asset_manager.asset(key) {
            Some(asset) => self.asset_manager.facts.name(asset),
            None => key.uri(),
        }
    }

    pub(super) fn open_asset_page(&mut self, key: &AssetRef, cx: &mut Context<Self>) {
        if let AssetRef::Id(id) = key {
            cx.open_url(&format!("https://create.roblox.com/store/asset/{id}"));
        }
    }

    /// Asks where, then writes the asset's file there. Only for what the
    /// game's owner made.
    pub(super) fn save_asset_copy(&mut self, key: AssetRef, cx: &mut Context<Self>) {
        if self.asset_manager.facts.rights(&key) != Rights::Goes {
            return;
        }
        let name = file_name(&self.asset_label(&key));
        cx.spawn(async move |this, cx| {
            let uri = key.uri();
            let read = cx
                .background_spawn(async move { rbx_viewer::asset_bytes(&uri) })
                .await;
            let asked = this.update(cx, |shell, cx| match read {
                Ok(bytes) => {
                    let ending = rbx_assets::sniff(&bytes).extension().unwrap_or("bin");
                    let folder = export::start_directory(&shell.path, None);
                    let suggested = format!("{name}.{ending}");
                    let picked = cx.prompt_for_new_path(&folder, Some(&suggested));
                    Some((picked, bytes))
                }
                Err(err) => {
                    shell.report_asset(Feedback::Error(err), cx);
                    None
                }
            });
            let Ok(Some((picked, bytes))) = asked else {
                return;
            };
            let path = match picked.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(err)) => {
                    let message = t!("misc5-export-no-dialog", error = format!("{err:#}"));
                    let _ = this.update(cx, |shell, cx| {
                        shell.report_asset(Feedback::Error(message), cx)
                    });
                    return;
                }
                _ => return,
            };
            let feedback = cx
                .background_spawn(async move { write_copy(&path, &bytes) })
                .await;
            let _ = this.update(cx, |shell, cx| shell.report_asset(feedback, cx));
        })
        .detach();
    }

    /// Plays or pauses a sound through the preview Properties uses.
    pub(super) fn play_asset_sound(&mut self, key: &AssetRef, cx: &mut Context<Self>) {
        self.toggle_sound_preview(None, key.uri(), cx);
    }

    /// An `Animation` in the place that names `key` and has a rig to play on.
    pub(super) fn playable_animation(&self, key: &AssetRef) -> Option<Ref> {
        let bound = self.anim_bound_model();
        let users = &self.asset_manager.in_place(key)?.users;
        users.iter().copied().find(|&user| {
            crate::shell::animation::published::playable(&self.dom, user, bound).is_some()
        })
    }
}

fn write_copy(path: &Path, bytes: &[u8]) -> Feedback {
    let path_text = path.display();
    match std::fs::write(path, bytes) {
        Ok(()) => Feedback::Output(t!("assetmanager-saved", path = path_text)),
        Err(err) => Feedback::Error(t!(
            "assetmanager-save-failed",
            path = path_text,
            error = err
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_file_name_keeps_only_what_every_system_takes() {
        assert_eq!(file_name("Rock / big: \"v2\""), "Rock _ big_ _v2_");
        assert_eq!(file_name("..."), "asset");
        assert_eq!(file_name("  Épée 2 "), "Épée 2");
    }

    #[::core::prelude::v1::test]
    fn pictures_sounds_and_animations_need_no_download() {
        assert_eq!(holder(Kind::Material), Some(("Decal", "Texture")));
        assert_eq!(holder(Kind::Sound), Some(("Sound", "SoundId")));
        assert_eq!(holder(Kind::Model), None);
        assert_eq!(holder(Kind::Font), None);
    }
}
