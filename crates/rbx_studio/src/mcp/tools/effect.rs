//! `edit_effect`, ours: an effect as a recipe, for the shell to check, film
//! and save. Only the call's own shape is checked here.

use serde_json::Value;

use super::{flag_argument, luau, text_argument, Outcome};
use crate::mcp::{EffectEdit, Job, Session};

pub(super) const NAME: &str = "edit_effect";

pub(super) fn edit(arguments: &Value, session: &mut Session) -> Outcome {
    let text = |key: &str| {
        text_argument(arguments, key)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let edit = EffectEdit {
        effect: text("effect"),
        starter: text("starter"),
        recipe: json(arguments, "recipe")?,
        changes: json(arguments, "layer_changes")?,
        save: flag_argument(arguments, "save").unwrap_or(false),
        show_recipe: flag_argument(arguments, "show_recipe").unwrap_or(false),
        times: match arguments.get("times") {
            None | Some(Value::Null) => Vec::new(),
            Some(_) => luau::times(arguments)?,
        },
        camera: luau::camera(arguments)?,
    };
    if edit.recipe.is_some() && edit.starter.is_some() {
        return Err("give a recipe or a starter, not both".to_owned());
    }
    luau::leave(session, Job::EditEffect(Box::new(edit)))
}

/// A JSON argument, which some clients send as text.
fn json(arguments: &Value, key: &str) -> Result<Option<Value>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => serde_json::from_str(text)
            .map(Some)
            .map_err(|err| format!("{key} is not valid JSON: {err}")),
        Some(value) => Ok(Some(value.clone())),
    }
}

#[cfg(test)]
mod tests {
    use rbx_reflection::ReflectionDatabase;
    use serde_json::json;

    use super::*;
    use crate::mcp::tools::tests::{place, studio};
    use crate::properties::Properties;

    fn planned(arguments: Value) -> Result<EffectEdit, String> {
        let dom = place();
        let properties = Properties::new(ReflectionDatabase::embedded());
        let studio = studio();
        let mut session = Session::new(&dom, &properties, &studio);
        edit(&arguments, &mut session)?;
        match session.job {
            Some(Job::EditEffect(edit)) => Ok(*edit),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_recipe_comes_as_json_or_as_text() {
        let recipe = json!({"layers": []});
        let plain = planned(json!({"recipe": recipe, "times": [1, 0.5], "save": true})).unwrap();
        assert_eq!(plain.recipe, Some(recipe.clone()));
        assert_eq!(plain.times, [0.5, 1.0]);
        assert!(plain.save);
        let text = planned(json!({"recipe": recipe.to_string()})).unwrap();
        assert_eq!(text.recipe, Some(recipe));
        assert!(text.times.is_empty() && !text.save);
        assert!(planned(json!({"recipe": "{"}))
            .unwrap_err()
            .contains("JSON"));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        assert!(planned(json!({"recipe": {}, "starter": "fire"})).is_err());
        assert!(planned(json!({"effect": "Fire", "times": [99]})).is_err());
        assert!(planned(json!({"effect": "Fire", "camera_position": [0, 1, 2]})).is_err());
    }

    #[test]
    fn its_description_names_every_kind_and_starter() {
        let tools = crate::mcp::tools::list();
        let tool = tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == NAME)
            .unwrap()
            .to_string();
        for kind in rbx_vfx::Kind::ALL {
            assert!(tool.contains(kind.name()), "{kind:?}");
        }
        for name in rbx_vfx::starters::names() {
            assert!(tool.contains(name), "{name}");
        }
    }
}
