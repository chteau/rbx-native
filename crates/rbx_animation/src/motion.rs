//! Animations written as a few poses: what a person or an assistant thinks
//! in, turned into the dense keys that make them look good. Between two
//! poses a bone follows a smooth curve instead of stopping at each, a foot
//! told where to stand stays there because its leg is solved again on every
//! frame, and a tail or an ear left loose drags behind.
//!
//! Everything is in the model's own axes as it stands at rest, studs and
//! degrees: X to its right, Y up, -Z ahead.

use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod about;
mod body;
mod curve;
mod keys;
mod limb;
mod loose;
mod make;
mod report;

pub use body::Body;
pub use make::Made;

/// The longest animation, in seconds, and the most poses in one.
pub const LONGEST: f32 = 60.0;
const MOST_POSES: usize = 400;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// Seconds. The last pose's when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f32>,
    #[serde(default, rename = "loop", skip_serializing_if = "std::ops::Not::not")]
    pub looped: bool,
    #[serde(default = "action")]
    pub priority: String,
    /// The second half is the first with left and right swapped: a walk from
    /// one step.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirror_half: bool,
    /// Bones that drag behind what they hang off, from 0 to 1.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub loose: BTreeMap<String, f32>,
    pub poses: Vec<Pose>,
}

fn action() -> String {
    "Action".to_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    /// When, in seconds.
    pub at: f32,
    #[serde(default, skip_serializing_if = "Ease::is_smooth")]
    pub ease: Ease,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bones: BTreeMap<String, Set>,
    /// Where a foot, paw or hand is, from where it is at rest. The limb
    /// above it bends to get there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reach: BTreeMap<String, [f32; 3]>,
    /// An event scripts hear through `GetMarkerReachedSignal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
}

/// How a pose goes over into the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    /// On through, as part of one curve.
    #[default]
    Smooth,
    Linear,
    /// Stays, then is there at once.
    Hold,
    /// Slow at first: a wind-up let go, a fall.
    In,
    /// Fast at first: a hit, a jump.
    Out,
    InOut,
    Bounce,
    Elastic,
}

impl Ease {
    fn is_smooth(&self) -> bool {
        *self == Ease::Smooth
    }
}

/// What a bone does in a pose: a turn alone, or with a move.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Set {
    Turn([f32; 3]),
    Both(Both),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Both {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<[f32; 3]>,
    #[serde(default, rename = "move", skip_serializing_if = "Option::is_none")]
    pub shift: Option<[f32; 3]>,
}

impl Set {
    fn turn(&self) -> Option<Vec3> {
        match self {
            Set::Turn(turn) => Some((*turn).into()),
            Set::Both(both) => both.turn.map(Vec3::from),
        }
    }

    fn shift(&self) -> Option<Vec3> {
        match self {
            Set::Turn(_) => None,
            Set::Both(both) => both.shift.map(Vec3::from),
        }
    }

    fn mirrored(&self) -> Set {
        let turn = |[x, y, z]: [f32; 3]| [x, -y, -z];
        let shift = |[x, y, z]: [f32; 3]| [-x, y, z];
        match self {
            Set::Turn(t) => Set::Turn(turn(*t)),
            Set::Both(both) => Set::Both(Both {
                turn: both.turn.map(turn),
                shift: both.shift.map(shift),
            }),
        }
    }
}

/// `LeftPaw` for `RightPaw` and back; a bone in the middle is its own.
pub(crate) fn swapped(name: &str) -> String {
    for (a, b) in [("Left", "Right"), ("left", "right")] {
        if name.contains(a) {
            return name.replace(a, b);
        }
        if name.contains(b) {
            return name.replace(b, a);
        }
    }
    name.to_owned()
}

impl Motion {
    /// Reads one, naming the pose at fault.
    pub fn from_value(mut value: Value) -> Result<Motion, String> {
        let map = value.as_object_mut().ok_or("an animation is an object")?;
        let poses = match map.insert("poses".to_owned(), Value::Array(Vec::new())) {
            Some(Value::Array(poses)) => poses,
            _ => return Err("an animation needs a `poses` list".into()),
        };
        let mut motion: Motion = serde_json::from_value(value).map_err(|e| e.to_string())?;
        for (i, pose) in poses.into_iter().enumerate() {
            let pose = serde_json::from_value(pose).map_err(|e| {
                // "Did not match any variant of untagged enum" helps nobody.
                let why = match e.to_string() {
                    all if all.contains("untagged") => {
                        "a bone is [x, y, z] degrees, or {\"turn\": [x, y, z], \"move\": [x, y, z]}"
                            .to_owned()
                    }
                    all => all,
                };
                format!("pose {}: {why}", i + 1)
            })?;
            motion.poses.push(pose);
        }
        motion.poses.sort_by(|a, b| a.at.total_cmp(&b.at));
        Ok(motion)
    }

    pub fn parse(text: &str) -> Result<Motion, String> {
        Motion::from_value(serde_json::from_str(text).map_err(|e| e.to_string())?)
    }

    /// This one with `settings` laid over what goes for all of it, and each
    /// of `changes` over the pose at its `at`: fields given replace the old
    /// ones, a bone given `null` is let go of, `"remove": true` drops the
    /// pose, and a time with no pose yet gets one.
    pub fn changed(&self, settings: Option<&Value>, changes: &[Value]) -> Result<Motion, String> {
        let mut json = serde_json::to_value(self).map_err(|e| e.to_string())?;
        if let Some(settings) = settings {
            let settings = settings.as_object().ok_or("`settings` is an object")?;
            for (key, value) in settings {
                if key == "poses" {
                    return Err("poses are changed with `pose_changes`".into());
                }
                lay(&mut json, key, value);
            }
        }
        let mut poses = std::mem::take(&mut json["poses"]);
        let list = poses.as_array_mut().ok_or("an animation needs poses")?;
        for change in changes {
            let change = change.as_object().ok_or("a pose change is an object")?;
            let at = change.get("at").and_then(Value::as_f64);
            let at = at.ok_or("a pose change says which pose by its `at`, in seconds")?;
            let held = list
                .iter()
                .position(|p| p["at"].as_f64().is_some_and(|t| (t - at).abs() < 0.005));
            if change.get("remove") == Some(&Value::Bool(true)) {
                let held = held.ok_or_else(|| format!("there is no pose at {at} to remove"))?;
                list.remove(held);
                continue;
            }
            let held = held.unwrap_or_else(|| {
                list.push(serde_json::json!({ "at": at }));
                list.len() - 1
            });
            for (key, value) in change.iter().filter(|(key, _)| *key != "at") {
                match value.as_object() {
                    Some(each) if ["bones", "reach"].contains(&key.as_str()) => {
                        if !list[held][key].is_object() {
                            list[held][key] = serde_json::json!({});
                        }
                        for (bone, value) in each {
                            lay(&mut list[held][key], bone, value);
                        }
                    }
                    _ => lay(&mut list[held], key, value),
                }
            }
        }
        json["poses"] = poses;
        Motion::from_value(json)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The poses that are played, the mirrored half written out, and how
    /// long it all takes.
    fn played(&self) -> Result<(Vec<Pose>, f32), String> {
        let mut poses = self.poses.clone();
        let last = poses
            .last()
            .ok_or("an animation needs at least one pose")?
            .at;
        let length = self.length.unwrap_or(last);
        if poses.len() > MOST_POSES {
            return Err(format!("an animation takes at most {MOST_POSES} poses"));
        }
        let fine = |v: f32| v.is_finite() && v >= 0.0;
        if !poses.iter().all(|p| fine(p.at)) || !fine(length) {
            return Err("times are seconds from 0".into());
        }
        if length > LONGEST {
            return Err(format!("an animation is at most {LONGEST} seconds long"));
        }
        if length <= 0.0 {
            return Err("give `length`, or a pose after 0 seconds".into());
        }
        if last > length + 1e-4 {
            return Err(format!("the pose at {last} is after the end, {length}"));
        }
        if let Some(two) = poses.windows(2).find(|w| w[1].at - w[0].at < 0.005) {
            return Err(format!("two poses are at {}", two[0].at));
        }
        if self.mirror_half {
            let half = length / 2.0;
            if last > half - 0.005 {
                return Err(format!(
                    "with `mirror_half` every pose is before the middle, {half}: the rest is made \
                     from them"
                ));
            }
            let other = poses.iter().map(|pose| Pose {
                at: pose.at + half,
                bones: swap(&pose.bones, Set::mirrored),
                reach: swap(&pose.reach, |[x, y, z]| [-x, *y, *z]),
                ..pose.clone()
            });
            let other: Vec<Pose> = other.collect();
            poses.extend(other);
        }
        Ok((poses, length))
    }
}

fn swap<T>(of: &BTreeMap<String, T>, flip: impl Fn(&T) -> T) -> BTreeMap<String, T> {
    of.iter().map(|(k, v)| (swapped(k), flip(v))).collect()
}

fn lay(over: &mut Value, key: &str, value: &Value) {
    let Some(map) = over.as_object_mut() else {
        return;
    };
    if value.is_null() {
        map.remove(key);
    } else {
        map.insert(key.to_owned(), value.clone());
    }
}

#[cfg(test)]
mod tests;
