//! Putting a rig in the place: the dialog's Insert button, the "My Avatar"
//! download behind it, and the undo step around both.

use gpui_kit::Context;
use rbx_dom::{Ref, Variant, WeakDom};

use crate::command_bar::Feedback;
use crate::explorer;
use crate::shell::Shell;

use rbx_cloud::Avatar;

use super::avatar::{self, Fate, Worn};
use super::dialog::{parse_user_id, Character};
use super::{build_rig, BodyScale, BodyShape, JointStyle, RigOptions, RigType, V3};

/// A downloaded avatar and the fates [`avatar::apply_packages`] gave its items.
type Import<'a> = (&'a Avatar, &'a [Worn], Vec<Fate>);

const SOURCE: &str = key!("rig4-source");

impl Shell {
    pub(crate) fn confirm_rig_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.rig_dialog.take() else {
            return;
        };
        let joints = JointStyle::of_place(&self.dom);
        match dialog.character {
            Character::Mannequin => {
                let options = RigOptions::new(dialog.rig_type, dialog.shape, dialog.scale, joints);
                self.place_rig(options, None, cx);
            }
            Character::MyAvatar => self.insert_avatar(None, dialog.avatar_type, joints, cx),
            Character::Player => match parse_user_id(&self.rig_user.read(cx).value()) {
                Ok(id) => self.insert_avatar(Some(id), dialog.avatar_type, joints, cx),
                // The dialog stays up so the id can be fixed.
                Err(message) => {
                    self.rig_dialog = Some(dialog);
                    self.rig_user_focus = true;
                    self.rig_report(Err(message), cx);
                }
            },
        }
        cx.notify();
    }

    /// The Rig Builder's stock character of `rig_type` (classic masculine
    /// proportions), with `joints` in place of the place's own setting when
    /// given: what the Animation Editor's scripted runs pose.
    pub(in crate::shell) fn insert_stock_rig(
        &mut self,
        rig_type: RigType,
        joints: Option<JointStyle>,
        cx: &mut Context<Self>,
    ) {
        let joints = joints.unwrap_or_else(|| JointStyle::of_place(&self.dom));
        let options = RigOptions::new(rig_type, BodyShape::Masculine, BodyScale::Classic, joints);
        self.place_rig(options, None, cx);
    }

    /// `user` is `None` for the signed-in user ("My Avatar").
    /// `rig_type` is `None` to keep the avatar's own type.
    fn insert_avatar(
        &mut self,
        user: Option<u64>,
        rig_type: Option<RigType>,
        joints: JointStyle,
        cx: &mut Context<Self>,
    ) {
        let label = user.map_or_else(
            || t!("rig4-my-avatar").to_string(),
            |id| t!("rig4-player-id", id = id),
        );
        self.rig_report(Ok(t!("rig4-fetching", who = label)), cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { avatar::fetch(user) })
                .await;
            let _ = this.update(cx, |shell, cx| match result {
                Ok(fetched) => {
                    for line in &fetched.log {
                        shell
                            .output
                            .push(crate::i18n::text(SOURCE), Feedback::Output(line.clone()));
                    }
                    let mut options =
                        avatar::options_for(&fetched.avatar, joints, [0.; 3], rig_type);
                    let early = avatar::apply_packages(&mut options, &fetched.worn);
                    let own = avatar::own_type(&fetched.avatar);
                    if options.rig_type != own {
                        let message = t!(
                            "rig4-type-overridden",
                            who = label,
                            own = format!("{own:?}"),
                            picked = format!("{:?}", options.rig_type)
                        );
                        shell
                            .output
                            .push(crate::i18n::text(SOURCE), Feedback::Output(message));
                    }
                    shell.place_rig(options, Some((&fetched.avatar, &fetched.worn, early)), cx);
                }
                // Nothing is inserted: a default body here would pass for
                // the player's own.
                Err(err) => {
                    shell.rig_report(Err(t!("rig4-fetch-failed", who = label, error = err)), cx)
                }
            });
        })
        .detach();
    }

    /// One undo step: the rig, then whatever it wears.
    fn place_rig(
        &mut self,
        mut options: RigOptions,
        import: Option<Import>,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = explorer::find_by_name(&self.dom, "Workspace") else {
            return self.rig_report(Err(t!("rig4-no-workspace").into()), cx);
        };
        options.feet = spawn_top(&self.dom, workspace);
        self.push_history();
        let rig = build_rig(&mut self.dom, &options, workspace);
        let (dressed, total, notes) = match import {
            Some((avatar, worn, early)) => {
                let late = avatar::dress(&mut self.dom, rig, worn);
                avatar::describe_avatar(&mut self.dom, rig, avatar);
                let (used, notes) = avatar::settle(avatar, worn, &avatar::merge(early, late));
                (used, avatar.assets.len(), notes)
            }
            None => (0, 0, Vec::new()),
        };
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(vec![rig], cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        for note in notes {
            self.output.push(
                crate::i18n::text(SOURCE),
                Feedback::Warning(t!("rig4-not-applied", note = note)),
            );
        }
        let name = self
            .dom
            .get(rig)
            .map_or_else(String::new, |i| i.name().to_owned());
        let inserted = if total == 0 {
            t!("rig4-inserted", name = name)
        } else {
            tn!(
                total,
                "rig4-inserted-wearing",
                name = name,
                dressed = dressed
            )
        };
        self.rig_report(Ok(inserted), cx);
        // Built for the Animation Editor (its own buttons, or the dialog
        // opened from it): the new rig is the one it animates.
        if self.document == crate::shell::chrome::Document::Animation {
            self.bind_rig(rig, cx);
        }
    }

    fn rig_report(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        let feedback = match result {
            Ok(message) => Feedback::Output(message),
            Err(message) => Feedback::Error(message),
        };
        self.output
            .push_once(crate::i18n::text(SOURCE), feedback.clone());
        self.command_bar.set_feedback(feedback);
        cx.notify();
    }
}

/// The top of the first `SpawnLocation`, or the origin: where a rig's feet go.
pub(crate) fn spawn_top(dom: &WeakDom, workspace: Ref) -> V3 {
    let mut pending = vec![workspace];
    while let Some(next) = pending.pop() {
        let Some(instance) = dom.get(next) else {
            continue;
        };
        pending.extend(instance.children());
        if instance.class() != "SpawnLocation" {
            continue;
        }
        if let (Some(Variant::CFrame(at)), Some(Variant::Vector3(size))) = (
            instance.properties().get("CFrame"),
            instance.properties().get("size"),
        ) {
            return [at.position.x, at.position.y + size.y / 2., at.position.z];
        }
    }
    [0.; 3]
}
