//! Limbs a joint's `Transform` poses.
//!
//! A body has its parts where they stood when it was built; the layout
//! shows a posed limb elsewhere. A script that moves a part moves the
//! assembly as it is shown: `PivotTo` writes every part from where it stands,
//! and each must put the body in the same place.

use super::*;

#[derive(Default)]
pub(super) struct Posed {
    /// Where the last step's layout put the limbs.
    laid: Vec<(Ref, CFrameData)>,
    /// `laid` by part, once something asks.
    frames: Option<HashMap<Ref, CFrameData>>,
    /// The assemblies past these were built since, from the DOM: their
    /// bodies have the limbs where they are shown.
    built: usize,
    /// How the posed limbs of each assembly moved since stand to its body.
    noted: HashSet<usize>,
    offsets: HashMap<Ref, Pose>,
}

impl Posed {
    pub(super) fn clear(&mut self) {
        self.noted.clear();
        self.offsets.clear();
    }

    pub(super) fn forget(&mut self, part: Ref) {
        self.offsets.remove(&part);
    }

    fn frames(&mut self) -> &HashMap<Ref, CFrameData> {
        self.frames
            .get_or_insert_with(|| self.laid.iter().copied().collect())
    }
}

impl World {
    /// For the layout that follows a step to note where it puts the limbs.
    pub(crate) fn lay_anew(&mut self) -> &mut Vec<(Ref, CFrameData)> {
        self.posed.laid.clear();
        self.posed.frames = None;
        self.posed.built = self.assemblies.len();
        &mut self.posed.laid
    }

    /// Before assembly `index` first moves since the last step: where its
    /// limbs are shown.
    pub(super) fn note_posed(&mut self, index: usize) {
        let assembly = &self.assemblies[index];
        if self.posed.laid.is_empty()
            || index >= self.posed.built
            // It stands where the last part its owner sent puts it.
            || assembly.remote
            || !self.posed.noted.insert(index)
        {
            return;
        }
        let Some(body) = self.bodies.get(assembly.body) else {
            return;
        };
        let was = *body.position();
        let frames = self.posed.frames();
        let mut offsets = Vec::new();
        for part in &assembly.parts {
            let (Some(at), Some(placed)) = (frames.get(part), self.parts.get(part)) else {
                continue;
            };
            if !same_place(at, &cframe_of(&(was * placed.offset))) {
                offsets.push((*part, was.inverse() * pose_of(at)));
            }
        }
        self.posed.offsets.extend(offsets);
    }

    pub(crate) fn assembly_of(&self, part: Ref) -> Option<usize> {
        self.parts.get(&part).map(|placed| placed.assembly)
    }

    /// The assemblies `referent`, a part or a joint, is built into.
    pub(crate) fn held_by(&self, referent: Ref) -> impl Iterator<Item = usize> + '_ {
        let (a, b) = match self.joint_ends.get(&referent) {
            Some(&(a, b)) => (Some(a), Some(b)),
            None => (Some(referent), None),
        };
        (a.into_iter().chain(b)).filter_map(|part| self.assembly_of(part))
    }

    /// Where the parts `with` `part` go when it goes to `to`, from where they
    /// are shown.
    pub(crate) fn along(
        &mut self,
        part: Ref,
        to: &CFrameData,
        with: &[Ref],
    ) -> Vec<(Ref, CFrameData)> {
        let Some(index) = self.assembly_of(part) else {
            return Vec::new();
        };
        self.note_posed(index);
        let pose = pose_of(to) * self.shown(part, &self.parts[&part]).inverse();
        let mut along = vec![(part, *to)];
        for other in with.iter().filter(|&&other| other != part) {
            let placed = self.parts.get(other).filter(|p| p.assembly == index);
            if let Some(placed) = placed {
                along.push((*other, cframe_of(&(pose * self.shown(*other, placed)))));
            }
        }
        along
    }

    /// How `part` stands to its body where it is shown.
    pub(super) fn shown(&self, part: Ref, placed: &Placed) -> Pose {
        match self.posed.offsets.is_empty() {
            true => placed.offset,
            false => *self.posed.offsets.get(&part).unwrap_or(&placed.offset),
        }
    }
}
