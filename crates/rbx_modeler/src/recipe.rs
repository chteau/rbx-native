//! The list of steps itself: reading it, changing it, writing it.

use serde::{Deserialize, Serialize};

use crate::step::Step;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub steps: Vec<Step>,
    /// Edges bent less than this many degrees are shaded round.
    #[serde(default = "smooth")]
    pub smooth: f64,
    /// How dark the soft shadows baked into its colours are, 0 to 1.
    #[serde(default, skip_serializing_if = "none")]
    pub shade: f64,
}

fn none(v: &f64) -> bool {
    *v == 0.0
}

fn smooth() -> f64 {
    40.0
}

impl Recipe {
    pub fn new(steps: Vec<Step>) -> Recipe {
        Recipe {
            steps,
            smooth: smooth(),
            shade: 0.0,
        }
    }

    /// Reads a recipe, or a bare list of steps. The error names the step
    /// at fault, which serde alone would not.
    pub fn parse(text: &str) -> Result<Recipe, String> {
        let value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        Recipe::from_value(value)
    }

    pub fn from_value(value: serde_json::Value) -> Result<Recipe, String> {
        let (steps, smooth, shade) = match value {
            serde_json::Value::Array(steps) => (steps, smooth(), 0.0),
            serde_json::Value::Object(mut map) => {
                let steps = match map.remove("steps") {
                    Some(serde_json::Value::Array(steps)) => steps,
                    _ => return Err("a model needs a `steps` list".into()),
                };
                let angle = match map.remove("smooth") {
                    Some(v) => v.as_f64().ok_or("`smooth` is a number of degrees")?,
                    None => smooth(),
                };
                let shade = match map.remove("shade") {
                    Some(v) => v
                        .as_f64()
                        .filter(|v| (0.0..=1.0).contains(v))
                        .ok_or("`shade` goes from 0 to 1")?,
                    None => 0.0,
                };
                if let Some(extra) = map.keys().next() {
                    return Err(format!(
                        "a model has no `{extra}`, only `steps`, `smooth` and `shade`"
                    ));
                }
                (steps, angle, shade)
            }
            _ => return Err("a model is a list of steps".into()),
        };
        let steps = steps
            .into_iter()
            .enumerate()
            .map(|(at, step)| Step::read(step).map_err(|e| format!("step {}: {e}", at + 1)))
            .collect::<Result<_, _>>()?;
        Ok(Recipe {
            steps,
            smooth,
            shade,
        })
    }

    /// The recipe with some of its steps changed: each of `changes` says
    /// which by its place (`"step"`, from 1) and gives fields to lay over
    /// it, `null` to take one away, or `"remove": true`. A new `do` starts
    /// that step over. Places are those before any change.
    pub fn changed(&self, changes: &[serde_json::Value]) -> Result<Recipe, String> {
        let mut steps: Vec<Option<serde_json::Value>> = self
            .steps
            .iter()
            .map(|s| serde_json::to_value(s).ok())
            .collect();
        for change in changes {
            let mut change = change
                .as_object()
                .cloned()
                .ok_or("a step change is an object")?;
            let at = change
                .remove("step")
                .and_then(|n| n.as_u64())
                .ok_or("a step change says which `step`, from 1")? as usize;
            let count = steps.len();
            let slot = at
                .checked_sub(1)
                .and_then(|i| steps.get_mut(i))
                .ok_or_else(|| format!("there is no step {at}, there are {count}"))?;
            if change.remove("remove") == Some(serde_json::Value::Bool(true)) {
                *slot = None;
                continue;
            }
            if change.contains_key("do") {
                *slot = Some(serde_json::Value::Object(change));
                continue;
            }
            let Some(step) = slot.as_mut().and_then(|s| s.as_object_mut()) else {
                return Err(format!("step {at} was removed by another change"));
            };
            for (field, value) in change {
                if value.is_null() {
                    step.remove(&field);
                } else {
                    step.insert(field, value);
                }
            }
        }
        let steps = steps.into_iter().flatten().collect();
        let mut recipe = Recipe::from_value(serde_json::Value::Array(steps))?;
        recipe.smooth = self.smooth;
        recipe.shade = self.shade;
        Ok(recipe)
    }

    /// The recipe with another `smooth` or `shade`, where given.
    pub fn finished(mut self, smooth: Option<f64>, shade: Option<f64>) -> Result<Recipe, String> {
        if shade.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
            return Err("`shade` goes from 0 to 1".into());
        }
        self.smooth = smooth.unwrap_or(self.smooth);
        self.shade = shade.unwrap_or(self.shade);
        Ok(self)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}
