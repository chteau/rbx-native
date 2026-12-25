//! `edit_model`, ours: a model as a recipe of steps, for the shell to
//! build, picture and save. Only the call's own shape is checked here.

use serde_json::Value;

use super::{flag_argument, luau, text_argument, Outcome};
use crate::mcp::{Job, ModelEdit, Session};

pub(super) const NAME: &str = "edit_model";

pub(super) fn edit(arguments: &Value, session: &mut Session) -> Outcome {
    let edit = ModelEdit {
        model: text_argument(arguments, "model")
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned),
        recipe: json(arguments, "recipe")?,
        add_steps: list(arguments, "add_steps")?,
        step_changes: list(arguments, "step_changes")?,
        smooth: number(arguments, "smooth")?,
        shade: number(arguments, "shade")?,
        position: match arguments.get("position") {
            None | Some(Value::Null) => None,
            Some(value) => Some(luau::vector(value)?),
        },
        save: flag_argument(arguments, "save").unwrap_or(false),
        show_recipe: flag_argument(arguments, "show_recipe").unwrap_or(false),
    };
    luau::leave(session, Job::EditModel(Box::new(edit)))
}

/// A JSON argument, which some clients send as text.
pub(super) fn json(arguments: &Value, key: &str) -> Result<Option<Value>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => serde_json::from_str(text)
            .map(Some)
            .map_err(|err| format!("{key} is not valid JSON: {err}")),
        Some(value) => Ok(Some(value.clone())),
    }
}

fn number(arguments: &Value, key: &str) -> Result<Option<f64>, String> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_f64() {
            Some(number) => Ok(Some(number)),
            None => Err(format!("{key} is a number")),
        },
    }
}

pub(super) fn list(arguments: &Value, key: &str) -> Result<Vec<Value>, String> {
    match json(arguments, key)? {
        None => Ok(Vec::new()),
        Some(Value::Array(steps)) => Ok(steps),
        // One on its own is as clear.
        Some(step @ Value::Object(_)) => Ok(vec![step]),
        Some(_) => Err(format!("{key} is a list of objects")),
    }
}

#[cfg(test)]
mod tests {
    use rbx_reflection::ReflectionDatabase;
    use serde_json::json;

    use super::*;
    use crate::mcp::tools::tests::{place, studio};
    use crate::properties::Properties;

    fn planned(arguments: Value) -> Result<ModelEdit, String> {
        let dom = place();
        let properties = Properties::new(ReflectionDatabase::embedded());
        let studio = studio();
        let mut session = Session::new(&dom, &properties, &studio);
        edit(&arguments, &mut session)?;
        match session.job {
            Some(Job::EditModel(edit)) => Ok(*edit),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn steps_come_as_json_or_as_text() {
        let step = json!({"do": "box", "size": [1, 2, 3]});
        let plain =
            planned(json!({"model": " Crate ", "add_steps": [step], "position": [1, 2, 3]}))
                .unwrap();
        assert_eq!(plain.model.as_deref(), Some("Crate"));
        assert_eq!(plain.position, Some([1.0, 2.0, 3.0]));
        assert!(!plain.save);
        let text = planned(json!({"add_steps": json!([step]).to_string(), "save": true})).unwrap();
        assert_eq!(text.add_steps, plain.add_steps);
        assert!(text.save);
        let one = planned(json!({"add_steps": step})).unwrap();
        assert_eq!(one.add_steps, plain.add_steps);
        assert!(planned(json!({"add_steps": 3})).is_err());
        assert!(planned(json!({"recipe": "{"})).is_err());
    }

    #[test]
    fn its_description_names_every_step_and_its_fields() {
        let tools = crate::mcp::tools::list();
        let tools = tools.as_array().unwrap();
        let tool = tools.iter().find(|t| t["name"] == NAME).unwrap();
        let text = tool["description"].as_str().unwrap();
        for word in rbx_modeler::Step::words() {
            assert!(text.contains(&format!("{word} {{")), "{word}");
        }
    }
}
