//! Where an animated model's joints put its parts.

use super::*;

/// Lays the parts of every animated model out through their joints, from
/// the parts no such joint moves down: a Motor6D puts
/// `Part1 = Part0 * C0 * Transform * C1⁻¹`, a kinematic
/// `AnimationConstraint` its attachments' parts likewise, and a weld (an accessory's
/// `AccessoryWeld`, its handle as `Part0`) holds its two parts the same way
/// with no `Transform`, whichever side is reached first. Where the renderer
/// and scripts see the limbs and what they wear. Not logged: returns the
/// parts it moved. `laid`, when given, gets where each part it places goes.
pub fn lay_out(
    dom: &mut WeakDom,
    animations: &Animations,
    mut laid: Option<&mut Vec<(Ref, CFrameData)>>,
) -> Vec<Ref> {
    let mut models: Vec<Ref> = animations
        .rigs
        .keys()
        .filter_map(|animator| model_of(dom, *animator))
        .collect();
    // A scripted motor poses the model it is in, or just its own parts
    // when it is in none.
    models.extend(animations.scripted.iter().filter_map(|&motor| {
        let parent = dom.parent(motor)?;
        let mut at = parent;
        while let Some(i) = dom.get(at) {
            match i.class() {
                "Model" => return Some(at),
                "Workspace" => break,
                _ => at = dom.parent(at)?,
            }
        }
        Some(parent)
    }));
    models.sort_unstable();
    models.dedup();
    let mut posed = Vec::new();
    let mut work = Work::default();
    for model in models {
        let joints = animations.joints.under(dom, model, true);
        work.lay_out(dom, &joints);
        if let Some(laid) = &mut laid {
            laid.extend_from_slice(&work.placed);
        }
        for (part, frame) in work.placed.drain(..) {
            let Some(i) = dom.get_mut(part) else {
                continue;
            };
            let old = i.properties_mut().set("CFrame", Variant::CFrame(frame));
            if old != Some(Variant::CFrame(frame)) {
                posed.push(part);
            }
        }
    }
    posed
}

/// One joint that holds its two parts together: `to` stands at `from *
/// offset`, both by their number in [`Work::parts`].
struct Held {
    from: u32,
    to: u32,
    /// Whether it carries an animation, or a weld does it.
    animated: bool,
}

/// A model's joints as its layout walks them, kept from one model to the
/// next: a crowd has hundreds.
#[derive(Default)]
struct Work {
    joints: Vec<Held>,
    offsets: Vec<CFrameData>,
    /// The parts the joints hold, and each one's number.
    parts: Vec<Ref>,
    numbers: HashMap<Ref, u32>,
    /// Whether an animated joint moves the part, and whether it is placed.
    moved: Vec<bool>,
    done: Vec<bool>,
    frontier: Vec<(u32, Option<CFrameData>)>,
    /// Where the parts go, in the order they were reached.
    placed: Vec<(Ref, CFrameData)>,
}

impl Work {
    /// Fills `placed` with where `joints` put their parts.
    fn lay_out(&mut self, dom: &WeakDom, joints: &[Ref]) {
        self.joints.clear();
        self.offsets.clear();
        self.parts.clear();
        self.numbers.clear();
        self.placed.clear();
        for (from, to, offset, animated) in joints.iter().filter_map(|&j| held(dom, j)) {
            let (from, to) = (self.number(from), self.number(to));
            self.joints.push(Held { from, to, animated });
            self.offsets.push(offset);
        }
        self.moved.clear();
        self.moved.resize(self.parts.len(), false);
        self.done.clear();
        self.done.resize(self.parts.len(), false);
        for joint in self.joints.iter().filter(|j| j.animated) {
            self.moved[joint.to as usize] = true;
        }
        // From the parts no animated joint moves, which stay where they are.
        self.frontier.clear();
        for joint in self.joints.iter().filter(|j| j.animated) {
            let root = joint.from as usize;
            let again = self.frontier.last().is_some_and(|f| f.0 == joint.from);
            if !self.moved[root] && !again {
                let part = dom.get(self.parts[root]);
                let at = part.and_then(|part| cframe(part, "CFrame"));
                self.frontier.push((joint.from, at));
                self.done[root] = true;
            }
        }
        while let Some((at, base)) = self.frontier.pop() {
            let Some(base) = base else { continue };
            for (joint, offset) in self.joints.iter().zip(&self.offsets) {
                let next = match (joint.from == at, joint.to == at) {
                    (true, _) => joint.to,
                    (_, true) => joint.from,
                    _ => continue,
                };
                if std::mem::replace(&mut self.done[next as usize], true) {
                    continue;
                }
                let frame = match joint.from == at {
                    true => mul(&base, offset),
                    false => mul(&base, &inverse(offset)),
                };
                self.placed.push((self.parts[next as usize], frame));
                self.frontier.push((next, Some(frame)));
            }
        }
    }

    fn number(&mut self, part: Ref) -> u32 {
        *self.numbers.entry(part).or_insert_with(|| {
            self.parts.push(part);
            self.parts.len() as u32 - 1
        })
    }
}

fn cframe(instance: &rbx_dom::Instance, key: &str) -> Option<CFrameData> {
    match instance.properties().get(key) {
        Some(Variant::CFrame(c)) => Some(*c),
        _ => None,
    }
}

/// The two parts `joint` holds and how the second stands to the first.
pub(crate) fn holds(dom: &WeakDom, joint: Ref) -> Option<(Ref, Ref, CFrameData)> {
    held(dom, joint).map(|(part0, part1, offset, _)| (part0, part1, offset))
}

/// The two parts `joint` holds, how the second stands to the first, and
/// whether it is one an animation moves.
fn held(dom: &WeakDom, joint: Ref) -> Option<(Ref, Ref, CFrameData, bool)> {
    let instance = dom.get(joint)?;
    // A disabled joint holds nothing: physics has its parts.
    if matches!(
        instance.properties().get("Enabled"),
        Some(Variant::Bool(false))
    ) {
        return None;
    }
    // A crowd has thousands of joints: each is looked up once.
    let get = |key: &str| cframe(instance, key);
    let end = |key: &str| match instance.properties().get(key) {
        Some(Variant::Ref(r)) if dom.get(*r).is_some() => Some(*r),
        _ => None,
    };
    let frame = |at: Ref| cframe(dom.get(at)?, "CFrame");
    // A drive's parts are where physics puts them.
    let animated = instance.class() == "AnimationConstraint";
    let kinematic = || instance.properties().get("IsKinematic");
    if animated && !matches!(kinematic(), Some(Variant::Bool(true))) {
        return None;
    }
    // `Humanoid:AddAccessory`'s RigidConstraint holds its
    // attachments' parts with the attachments together, an
    // upgraded rig's joint a `Transform` apart.
    if animated || instance.class() == "RigidConstraint" {
        let a0 = end("Attachment0")?;
        let a1 = end("Attachment1")?;
        let (p0, p1) = (dom.parent(a0)?, dom.parent(a1)?);
        let c0 = frame(a0).unwrap_or(IDENTITY);
        let c1 = frame(a1).unwrap_or(IDENTITY);
        let t = match animated {
            true => get("Transform").unwrap_or(IDENTITY),
            false => IDENTITY,
        };
        let offset = mul(&mul(&c0, &t), &inverse(&c1));
        return Some((p0, p1, offset, animated));
    }
    let p0 = end("Part0")?;
    let p1 = end("Part1")?;
    let motor = instance.class() == "Motor6D";
    let c0 = get("C0").unwrap_or(IDENTITY);
    let c1 = get("C1").unwrap_or(IDENTITY);
    let t = if motor {
        get("Transform").unwrap_or(IDENTITY)
    } else {
        IDENTITY
    };
    Some((p0, p1, mul(&mul(&c0, &t), &inverse(&c1)), motor))
}
