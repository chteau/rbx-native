//! The first cut of `prompts.luau`'s per-frame search: which of the known
//! ProximityPrompts could be in reach of the character at all. A client
//! checks every prompt in the workspace each frame, and in Luau that is a
//! handful of engine calls per prompt (`Enabled`, `IsDescendantOf`,
//! `Parent`, `IsA`, `Position`, both distances): a city with a few thousand
//! prompts spent about 100 ms a frame there. Read straight off the DOM it
//! costs next to nothing, and the Luau only measures the few left.
//!
//! The cut is generous, never tight: a prompt it keeps may still be out of
//! reach (the Luau decides), but one it drops can't be in reach.

use std::collections::HashMap;

use rbx_dom::{Instance, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::instance::tree::is_ancestor_of;

/// What a prompt hangs under, as `prompts.luau`'s `position` reads it.
#[derive(Clone, Copy)]
enum Holder {
    Part,
    Attachment,
    Model,
    Other,
}

struct Cut<'a> {
    dom: &'a WeakDom,
    db: &'a ReflectionDatabase,
    workspace: Ref,
    /// The two distances' class defaults, for prompts that don't store them.
    activation: f64,
    indicator: f64,
    holders: HashMap<&'a str, Holder>,
}

/// The prompts of `prompts` that may be within reach of `at`.
pub(crate) fn near(
    dom: &WeakDom,
    db: &ReflectionDatabase,
    prompts: &[u32],
    at: [f64; 3],
) -> Vec<u32> {
    let Some(workspace) = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))
    else {
        return Vec::new();
    };
    let default = |name| as_number(db.stored_default("ProximityPrompt", name));
    let mut cut = Cut {
        dom,
        db,
        workspace,
        activation: default("MaxActivationDistance"),
        indicator: default("MaxIndicatorDistance"),
        holders: HashMap::new(),
    };
    prompts
        .iter()
        .copied()
        .filter(|&id| cut.may_reach(Ref::new(id), at))
        .collect()
}

impl<'a> Cut<'a> {
    fn holder(&mut self, class: &'a str) -> Holder {
        let db = self.db;
        *self.holders.entry(class).or_insert_with(|| {
            if db.is_subclass_of(class, "BasePart") {
                Holder::Part
            } else if db.is_subclass_of(class, "Attachment") {
                Holder::Attachment
            } else if db.is_subclass_of(class, "Model") {
                Holder::Model
            } else {
                Holder::Other
            }
        })
    }

    fn number(&self, instance: &Instance, name: &str, default: f64) -> f64 {
        match instance.properties().get(name) {
            None => default,
            stored => as_number(stored),
        }
    }

    fn may_reach(&mut self, prompt: Ref, at: [f64; 3]) -> bool {
        let dom = self.dom;
        let Some(instance) = dom.get(prompt) else {
            return false;
        };
        let Some(parent) = dom.parent(prompt).and_then(|p| dom.get(p)) else {
            return false;
        };
        let reach = self
            .number(instance, "MaxActivationDistance", self.activation)
            .max(self.number(instance, "MaxIndicatorDistance", self.indicator));
        // Where `prompts.luau`'s `position` puts it, or a point no further
        // than `slack` from there.
        let (center, slack) = match self.holder(parent.class()) {
            Holder::Part => match position(self.db, parent) {
                Some(center) => (center, 0.0),
                None => return true,
            },
            // The part's position, give or take the attachment's offset
            // from it: rotating the offset into the world doesn't change
            // its length.
            Holder::Attachment => {
                let part = dom.parent(parent.referent()).and_then(|p| dom.get(p));
                match (
                    part.and_then(|p| position(self.db, p)),
                    position(self.db, parent),
                ) {
                    (Some(center), Some(offset)) => (center, length(offset)),
                    _ => return true,
                }
            }
            // A model's pivot takes more working out; there are few of these.
            Holder::Model => return true,
            // `position` has nothing for it: never a candidate.
            Holder::Other => return false,
        };
        let gap = length([center[0] - at[0], center[1] - at[1], center[2] - at[2]]);
        gap <= reach + slack + 1e-3 && is_ancestor_of(dom, self.workspace, prompt)
    }
}

fn position(db: &ReflectionDatabase, instance: &Instance) -> Option<[f64; 3]> {
    let cframe = match instance.properties().get("CFrame") {
        Some(stored) => stored,
        None => db.stored_or_default(instance, "CFrame")?.1,
    };
    match cframe {
        Variant::CFrame(cframe) => Some([
            f64::from(cframe.position.x),
            f64::from(cframe.position.y),
            f64::from(cframe.position.z),
        ]),
        _ => None,
    }
}

/// Unknown means no cut: kept for the Luau to measure.
fn as_number(value: Option<&Variant>) -> f64 {
    match value {
        Some(Variant::Float32(v)) => f64::from(*v),
        Some(Variant::Float64(v)) => *v,
        _ => f64::INFINITY,
    }
}

fn length([x, y, z]: [f64; 3]) -> f64 {
    (x * x + y * y + z * z).sqrt()
}
