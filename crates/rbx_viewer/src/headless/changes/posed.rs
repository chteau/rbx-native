//! A running game's parts placed between two of its steps: every display
//! frame moves them a little, and only their `CFrame` ever differs from
//! what the picture last drew, so each is placed again from that alone
//! rather than read back off the DOM the way a change log's write is.

use rbx_dom::{CFrameData, Ref, WeakDom};

use super::{Headless, MovedFaces, Patcher};
use crate::changes::{Applied, Rebuild};
use crate::scene::Drawn;

impl Headless {
    /// Moves each part of `posed` to its `CFrame`, which `dom` already
    /// holds and is the only thing written on it since the picture last
    /// had it. What hangs on it moves along, exactly as for
    /// [`Headless::apply_changes`]. A part this cannot place (a union, one
    /// inside a `ViewportFrame`) is pushed onto `rest`, for
    /// `apply_changes` to take as a `CFrame` write.
    pub fn pose_parts(
        &mut self,
        dom: &WeakDom,
        posed: &[(Ref, CFrameData)],
        rest: &mut Vec<Ref>,
    ) -> Result<Applied, String> {
        if posed.is_empty() {
            return Ok(Applied::Patched);
        }
        let mut patcher = self.patcher(dom, None);
        let mut ran = Ok(());
        for (referent, cframe) in posed {
            // Put in where it stands by then.
            if patcher.waits(*referent) {
                continue;
            }
            match patcher.pose_part(*referent, cframe) {
                Ok(true) => {}
                Ok(false) => rest.push(*referent),
                Err(why) => {
                    ran = Err(why);
                    break;
                }
            }
        }
        let ran = ran.and_then(|()| patcher.finish());
        self.patched(dom, ran)
    }
}

impl Patcher<'_> {
    /// Whether `referent` sits in a `ViewportFrame` (see [`framed`]), with
    /// the canvases hanging off anything it is in noted to be hung again: a
    /// name tag on a character follows whichever of its limbs moved.
    ///
    /// The limbs of one character come one after the other and are all in
    /// the same model, so what is above the last one is remembered. Nothing
    /// in a batch of poses moves anything in the tree.
    fn above(&mut self, referent: Ref) -> bool {
        let parent = self.dom.parent(referent);
        if let Some((held, framed)) = self.above {
            if held == parent {
                return framed;
            }
        }
        if let Some(parent) = parent {
            let canvases = self.loaded.scene().adorning(self.dom, parent);
            self.pending.hung.extend(canvases);
        }
        let framed = framed(self.dom, referent);
        self.above = Some((parent, framed));
        framed
    }

    fn pose_part(&mut self, referent: Ref, cframe: &CFrameData) -> Result<bool, Rebuild> {
        if self.above(referent) {
            return Ok(false);
        }
        let moved = self.loaded.scene_mut().move_to(self.dom, referent, cframe);
        let Some(sync) = moved else {
            return Ok(false);
        };
        if !self.render_part(referent, &sync) {
            return Err(Rebuild::Asset);
        }
        let (model, mesh) = match sync.drawn {
            Drawn::Box(part) => (part.transform, None),
            Drawn::Mesh { placement, .. } => (placement.model, Some(())),
            _ => return Ok(true),
        };
        // An isolation hides it: its faces are read where it is drawn,
        // which only the change log's re-read knows.
        let scene = self.loaded.scene();
        let faces = match scene.placement_of(referent).map(|_| ()).or(mesh) {
            Some(()) => {
                let mut faces = self.loaded.move_faces(referent, model);
                let cuts = (faces.iter())
                    .filter(|(_, face)| face.cut > 0)
                    .cloned()
                    .collect();
                if mesh.is_some() && !faces.is_empty() {
                    // A skinned mesh has none.
                    let onto = self.loaded.scene().decal_mesh(referent);
                    match onto {
                        Some((_, mesh)) => faces.iter_mut().for_each(|f| f.1.mesh = Some(mesh)),
                        None => faces.clear(),
                    }
                }
                Some(MovedFaces { own: faces, cuts })
            }
            None => {
                self.loaded.replan_faces(self.dom, self.database, referent);
                None
            }
        };
        self.follow(referent, true, faces)?;
        Ok(true)
    }
}

/// Whether `referent` sits in a `ViewportFrame`, whose GUI tree draws it:
/// that tree is re-planned, which only the change log does. A class no
/// other class derives from, so its name is compared rather than asking
/// the reflection database at every level for every part every frame.
fn framed(dom: &WeakDom, referent: Ref) -> bool {
    let mut at = dom.parent(referent);
    while let Some(here) = at {
        if dom.get(here).is_some_and(|i| i.class() == "ViewportFrame") {
            return true;
        }
        at = dom.parent(here);
    }
    false
}
