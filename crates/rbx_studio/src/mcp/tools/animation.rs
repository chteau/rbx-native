//! `edit_animation`, ours: an animation as a few poses, for the shell to
//! fill in, picture and save. Only the call's own shape is checked here.

use serde_json::Value;

use super::model::{json, list};
use super::{flag_argument, luau, text_argument, Outcome};
use crate::mcp::{AnimationEdit, Job, Session};

pub(super) const NAME: &str = "edit_animation";

pub(super) fn edit(arguments: &Value, session: &mut Session) -> Outcome {
    let text = |key: &str| {
        text_argument(arguments, key)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let edit = AnimationEdit {
        rig: text("rig"),
        name: text("name"),
        motion: json(arguments, "motion")?,
        settings: json(arguments, "settings")?,
        pose_changes: list(arguments, "pose_changes")?,
        save: flag_argument(arguments, "save").unwrap_or(false),
        playable: flag_argument(arguments, "playable").unwrap_or(false),
        show_motion: flag_argument(arguments, "show_motion").unwrap_or(false),
        times: match arguments.get("times") {
            None | Some(Value::Null) => Vec::new(),
            Some(_) => luau::times(arguments)?,
        },
        view: text("view"),
    };
    if edit.playable && !edit.save {
        return Err("`playable` goes with `save`: it writes into the place".to_owned());
    }
    luau::leave(session, Job::EditAnimation(Box::new(edit)))
}

#[cfg(test)]
mod tests {
    use rbx_reflection::ReflectionDatabase;
    use serde_json::json;

    use super::*;
    use crate::mcp::tools::tests::{place, studio};
    use crate::properties::Properties;

    fn planned(arguments: Value) -> Result<AnimationEdit, String> {
        let dom = place();
        let properties = Properties::new(ReflectionDatabase::embedded());
        let studio = studio();
        let mut session = Session::new(&dom, &properties, &studio);
        edit(&arguments, &mut session)?;
        match session.job {
            Some(Job::EditAnimation(edit)) => Ok(*edit),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_motion_comes_as_json_or_as_text() {
        let motion = json!({"poses": []});
        let plain = planned(json!({"rig": " Fox ", "motion": motion, "times": [1, 0]})).unwrap();
        assert_eq!(plain.rig.as_deref(), Some("Fox"));
        assert_eq!(plain.times, [0.0, 1.0]);
        let text = planned(json!({"motion": motion.to_string(), "save": true, "playable": true}));
        assert_eq!(text.unwrap().motion, Some(motion));
        assert!(planned(json!({"playable": true})).is_err());
    }

    #[test]
    fn its_description_names_every_ease_and_view() {
        let tools = crate::mcp::tools::list();
        let tools = tools.as_array().unwrap();
        let tool = tools
            .iter()
            .find(|t| t["name"] == NAME)
            .unwrap()
            .to_string();
        for word in ["smooth", "linear", "hold", "in_out", "bounce", "elastic"] {
            assert!(tool.contains(word), "{word}");
        }
        for (view, _) in crate::shell::VIEWS {
            assert!(tool.contains(view), "{view}");
        }
    }
}
