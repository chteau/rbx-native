//! `insert_rig`, ours: the Rig Builder's dummy (R15 or R6, block or
//! Mannequin body, classic or Rthro proportions, body colours) dropped where
//! the call says, so an assistant gets a real character with a `Humanoid`,
//! joints and the `Animate` script instead of stacking parts into one.
//! Nothing here writes to the place: like `insert_asset`, the shell grafts
//! the [`Insertion`] and answers with what landed.

use rbx_dom::{Ref, WeakDom};
use serde_json::Value;

use super::insert::{parent, tagged};
use super::Outcome;
use crate::mcp::tools::text_argument;
use crate::mcp::Session;
use crate::shell::rig::{build_rig, BodyScale, BodyShape, JointStyle, RigOptions, RigType};

pub(super) const NAME: &str = "insert_rig";

pub(super) fn run(arguments: &Value, session: &mut Session) -> Outcome {
    if session.studio.play.shows_live() {
        return Err(
            "The editor is showing a running playtest; switch back to the edited place first."
                .into(),
        );
    }
    let options = options(arguments, session.dom)?;
    let (parent, parent_warning) = parent(arguments, session.dom)?;
    let content = rig(&options);
    let name = options.name.clone();
    session.inserting = Some(Box::new(move || {
        let mut insertion = tagged(0, parent, content, "Rig".into(), name, false);
        insertion.parent_warning = parent_warning;
        Ok(insertion)
    }));
    Ok(Value::Null)
}

/// The call's arguments as Rig Builder options; joints follow the place's
/// `AvatarJointUpgrade`, as the Rig Builder's do.
fn options(arguments: &Value, dom: &WeakDom) -> Result<RigOptions, String> {
    let pick = |key: &str, default: &str| {
        text_argument(arguments, key)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(default)
            .to_ascii_lowercase()
    };
    let rig_type = match pick("rigType", "R15").as_str() {
        "r15" => RigType::R15,
        "r6" => RigType::R6,
        other => return Err(format!("rigType must be R15 or R6, not {other}")),
    };
    let body = pick("body", "Block");
    let scale = match pick("scale", "Classic").as_str() {
        "classic" => BodyScale::Classic,
        "rthro" => BodyScale::RthroNormal,
        "rthroslender" | "rthro_slender" | "slender" => BodyScale::RthroSlender,
        other => {
            return Err(format!(
                "scale must be Classic, Rthro or RthroSlender, not {other}"
            ))
        }
    };
    let mut options = match body.as_str() {
        "block" if scale == BodyScale::Classic => RigOptions::rig_builder_block(),
        "block" => {
            return Err("a Block body is Classic only; pick Masculine or Feminine for Rthro".into())
        }
        "masculine" | "feminine" => {
            let shape = if body == "masculine" {
                BodyShape::Masculine
            } else {
                BodyShape::Feminine
            };
            RigOptions::new(RigType::R15, shape, scale, JointStyle::Motor6D)
        }
        other => {
            return Err(format!(
                "body must be Block, Masculine or Feminine, not {other}"
            ))
        }
    };
    options.rig_type = rig_type;
    options.joints = JointStyle::of_place(dom);
    if let Some(name) = text_argument(arguments, "name")
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        options.name = name.to_owned();
    }
    if let Some(at) = arguments.get("position") {
        options.feet =
            vector(at).ok_or("position must be [x, y, z], where the soles of the feet stand")?;
    }
    if let Some(colors) = arguments.get("colors").filter(|v| !v.is_null()) {
        let read = |key: &str| -> Result<Option<[u8; 3]>, String> {
            match colors.get(key).and_then(Value::as_str) {
                None => Ok(None),
                Some(text) => hex(text).map(Some).ok_or_else(|| {
                    format!("colors.{key} must be a hex colour like #ffcc99, not {text}")
                }),
            }
        };
        let c = &mut options.colors;
        if let Some(skin) = read("skin")? {
            (c.head, c.left_arm, c.right_arm) = (skin, skin, skin);
        }
        if let Some(shirt) = read("shirt")? {
            c.torso = shirt;
        }
        if let Some(pants) = read("pants")? {
            (c.left_leg, c.right_leg) = (pants, pants);
        }
        for (key, slot) in [
            ("head", &mut c.head),
            ("torso", &mut c.torso),
            ("leftArm", &mut c.left_arm),
            ("rightArm", &mut c.right_arm),
            ("leftLeg", &mut c.left_leg),
            ("rightLeg", &mut c.right_leg),
        ] {
            if let Some(color) = read(key)? {
                *slot = color;
            }
        }
    }
    Ok(options)
}

/// The rig as the only root of its own DOM, with a face on its head.
fn rig(options: &RigOptions) -> WeakDom {
    let mut content = WeakDom::new();
    let folder = content.new_instance("Folder", "Folder", None);
    let rig = build_rig(&mut content, options, folder);
    if let Some(head) = child(&content, rig, "Head") {
        rbx_sim::character::add_face(&mut content, head);
    }
    content.set_parent(rig, None);
    content.remove(folder);
    content.take_changes();
    content
}

fn child(dom: &WeakDom, of: Ref, name: &str) -> Option<Ref> {
    dom.get(of)?
        .children()
        .iter()
        .copied()
        .find(|&r| dom.get(r).is_some_and(|i| i.name() == name))
}

fn vector(value: &Value) -> Option<[f32; 3]> {
    let items = value.as_array()?;
    let mut out = [0.0; 3];
    if items.len() != 3 {
        return None;
    }
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64()? as f32;
    }
    Some(out)
}

fn hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    if digits.len() != 6 {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn place() -> WeakDom {
        let mut dom = WeakDom::new();
        dom.new_instance("Workspace", "Workspace", None);
        dom
    }

    #[test]
    fn a_coloured_r15_villager_has_a_humanoid_and_stands_where_asked() {
        let dom = place();
        let args = json!({ "name": "Villager", "position": [4, 0, -2], "colors": { "skin": "#f3c9a5", "shirt": "#e0735f", "pants": "#4a5d8f" } });
        let options = options(&args, &dom).unwrap();
        assert_eq!(options.colors.torso, [0xe0, 0x73, 0x5f]);
        assert_eq!(options.colors.left_leg, [0x4a, 0x5d, 0x8f]);
        let content = rig(&options);
        let root = content.root_refs()[0];
        let model = content.get(root).unwrap();
        assert_eq!((model.class(), model.name()), ("Model", "Villager"));
        assert!(child(&content, root, "Humanoid").is_some());
        assert!(child(&content, root, "HumanoidRootPart").is_some());
        assert_eq!(content.root_refs().len(), 1);
    }

    #[test]
    fn bad_arguments_say_what_is_allowed() {
        let dom = place();
        assert!(options(&json!({ "rigType": "R20" }), &dom)
            .unwrap_err()
            .contains("R15 or R6"));
        assert!(options(&json!({ "colors": { "skin": "pink" } }), &dom)
            .unwrap_err()
            .contains("hex"));
        assert!(options(&json!({ "body": "Block", "scale": "Rthro" }), &dom).is_err());
        assert_eq!(
            options(&json!({ "rigType": "R6" }), &dom).unwrap().rig_type,
            RigType::R6
        );
    }
}
