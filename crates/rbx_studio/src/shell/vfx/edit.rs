//! The effect being edited, and every change the tab makes to it, apart
//! from any window. A field's change goes through the recipe's own checks,
//! so the tab can't make an effect a file or an assistant couldn't.

use rbx_vfx::{Effect, Kind, Layer, Shape, SHORTEST};
use serde_json::{json, Map, Value};

use super::words;

/// Times land on the preview's own frames.
const SNAP: f32 = 0.05;
const UNDO: usize = 100;

pub(super) struct Editor {
    pub(super) effect: Effect,
    pub(super) selected: Option<usize>,
    /// Changed since it was saved or opened.
    pub(super) dirty: bool,
    undo: Vec<Effect>,
    redo: Vec<Effect>,
    /// The setting a colour is being dragged in: one undo for the drag.
    sliding: Option<(usize, Vec<String>)>,
}

/// How a bar is dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Grab {
    Move,
    End,
}

impl Editor {
    pub(super) fn new(effect: Effect) -> Editor {
        Editor {
            selected: (!effect.layers.is_empty()).then_some(0),
            effect,
            dirty: false,
            undo: Vec::new(),
            redo: Vec::new(),
            sliding: None,
        }
    }

    /// Keeps the effect as it is for one undo; a drag calls it once.
    pub(super) fn mark(&mut self) {
        self.undo.push(self.effect.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.sliding = None;
        self.dirty = true;
    }

    /// Swaps in a whole other effect, one undo back.
    pub(super) fn replace(&mut self, effect: Effect) {
        if effect != self.effect {
            self.mark();
            self.effect = effect;
            self.keep_selection();
        }
    }

    pub(super) fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.effect, before));
        self.dirty = true;
        self.keep_selection();
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.effect, after));
        self.dirty = true;
        self.keep_selection();
        true
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn keep_selection(&mut self) {
        let last = self.effect.layers.len().checked_sub(1);
        self.selected = self.selected.and_then(|at| last.map(|last| at.min(last)));
    }

    pub(super) fn layer(&self) -> Option<&Layer> {
        self.effect.layers.get(self.selected?)
    }

    fn free_name(&self, wanted: &str) -> String {
        let taken = |name: &str| self.effect.layers.iter().any(|l| l.name == name);
        let base = wanted.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ');
        let base = if base.is_empty() { wanted } else { base };
        std::iter::once(wanted.to_owned())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|name| !taken(name))
            .unwrap_or_default()
    }

    /// A new layer over the whole effect, selected.
    pub(super) fn add(&mut self, kind: Kind) -> bool {
        let mut sample = kind.sample();
        sample["name"] = json!(self.free_name(kind.title()));
        let at = self.effect.layers.len();
        if at >= rbx_vfx::MOST_LAYERS {
            return false;
        }
        let Ok(layer) = Layer::read(&sample, at, self.effect.length, &mut Vec::new()) else {
            return false;
        };
        self.mark();
        self.effect.layers.push(layer);
        self.selected = Some(at);
        true
    }

    pub(super) fn duplicate(&mut self) -> bool {
        let Some((at, layer)) = self.selected.zip(self.layer().cloned()) else {
            return false;
        };
        if self.effect.layers.len() >= rbx_vfx::MOST_LAYERS {
            return false;
        }
        let name = self.free_name(&layer.name);
        self.mark();
        self.effect.layers.insert(at + 1, Layer { name, ..layer });
        self.selected = Some(at + 1);
        true
    }

    pub(super) fn delete(&mut self) -> bool {
        let Some(at) = self.selected.filter(|at| *at < self.effect.layers.len()) else {
            return false;
        };
        self.mark();
        self.effect.layers.remove(at);
        self.keep_selection();
        true
    }

    pub(super) fn mute(&mut self, at: usize) {
        if at < self.effect.layers.len() {
            self.mark();
            let layer = &mut self.effect.layers[at];
            layer.muted = !layer.muted;
        }
    }

    /// Puts a dragged bar where the pointer has taken it: `was` is its start
    /// and length when it was grabbed, `by` how far since, in seconds. The
    /// effect grows with a bar pulled past its end.
    pub(super) fn drag(&mut self, at: usize, grab: Grab, was: (f32, f32), by: f32, fine: bool) {
        let Some(layer) = self.effect.layers.get_mut(at) else {
            return;
        };
        let snap = |t: f32| if fine { t } else { (t / SNAP).round() * SNAP };
        let most = rbx_vfx::LENGTHS.1;
        match grab {
            Grab::Move => layer.start = snap(was.0 + by).clamp(0.0, most - was.1),
            Grab::End => {
                let end = snap(was.0 + was.1 + by).min(most);
                layer.length = (end - was.0).max(SHORTEST);
            }
        }
        let end = layer.start + layer.length;
        self.effect.length = self.effect.length.max(end);
    }

    /// What a row shows.
    pub(super) fn text(&self, layer: usize, path: &[String]) -> String {
        let Some(layer) = self.effect.layers.get(layer) else {
            return String::new();
        };
        words::shown(path, at(&layer.to_json(), path).unwrap_or(&Value::Null))
    }

    /// Writes `text` at `path` of a layer; empty takes the setting away.
    /// `Ok` holds what the checks put right on the way.
    pub(super) fn set(
        &mut self,
        at: usize,
        path: &[String],
        text: &str,
    ) -> Result<Vec<String>, String> {
        let Some(layer) = self.effect.layers.get(at) else {
            return Ok(Vec::new());
        };
        let shape = path
            .first()
            .filter(|_| path.len() == 1)
            .and_then(|key| layer.kind.field(key))
            .map(|field| field.shape);
        let value = value_of(text, path, shape);
        self.change(at, |recipe| put(recipe, path, value))
    }

    /// Like [`Editor::set`], for a value that is still being dragged.
    pub(super) fn slide(
        &mut self,
        at: usize,
        path: &[String],
        text: &str,
    ) -> Result<Vec<String>, String> {
        let same = self
            .sliding
            .as_ref()
            .is_some_and(|(layer, held)| *layer == at && held == path);
        let steps = self.undo.len();
        let outcome = self.set(at, path, text);
        if same && self.undo.len() > steps {
            self.undo.pop();
        }
        self.sliding = Some((at, path.to_vec()));
        outcome
    }

    /// One change of a layer's recipe, taken only if the checks take it.
    fn change(
        &mut self,
        at: usize,
        change: impl FnOnce(&mut Value),
    ) -> Result<Vec<String>, String> {
        let Some(layer) = self.effect.layers.get(at) else {
            return Ok(Vec::new());
        };
        let mut recipe = layer.to_json();
        change(&mut recipe);
        let mut notes = Vec::new();
        let changed = Layer::read(&recipe, at, self.effect.length, &mut notes)
            .map_err(|errors| errors.join("\n"))?;
        if changed == *layer {
            return Ok(notes);
        }
        let mut next = self.effect.clone();
        next.layers[at] = changed;
        if next.pieces() > rbx_vfx::MOST_PIECES {
            return Err(Effect::read(&next.to_json())
                .err()
                .unwrap_or_default()
                .join("\n"));
        }
        self.replace(next);
        Ok(notes)
    }

    /// The value at `path` made to change over the layer, or held still at
    /// what it starts with.
    pub(super) fn animate(&mut self, layer: usize, path: &[String]) -> Result<Vec<String>, String> {
        self.change(layer, |recipe| {
            let next = match at(recipe, path) {
                None | Some(Value::Null) => return,
                Some(held) => match keys(held) {
                    Some(keys) => keys[0][1].clone(),
                    None if words::is_list_of_colors(held) => held[0].clone(),
                    None => json!([[0, held], [1, held]]),
                },
            };
            put(recipe, path, next);
        })
    }

    /// One more key, or colour, after the one at `n`: halfway to the next.
    pub(super) fn add_key(
        &mut self,
        layer: usize,
        path: &[String],
        n: usize,
    ) -> Result<Vec<String>, String> {
        self.change(layer, |recipe| {
            let Some(Value::Array(list)) = at_mut(recipe, path) else {
                return;
            };
            let Some(mut made) = list.get(n).cloned() else {
                return;
            };
            let when = |key: Option<&Value>| key.and_then(|k| k.get(0)).and_then(Value::as_f64);
            if let Some(from) = when(list.get(n)) {
                // After the last there is no room but before it.
                let to = when(list.get(n + 1)).unwrap_or(1.0);
                let half = ((from + to) * 500.0).round() / 1000.0;
                made[0] = json!(half);
            }
            list.insert(n + 1, made);
        })
    }

    /// Takes a key or a colour out; the last one left stays as the value.
    pub(super) fn drop_key(
        &mut self,
        layer: usize,
        path: &[String],
        n: usize,
    ) -> Result<Vec<String>, String> {
        self.change(layer, |recipe| {
            let Some(held) = at_mut(recipe, path) else {
                return;
            };
            if let Some(list) = held.as_array_mut().filter(|list| n < list.len()) {
                list.remove(n);
            }
            if let Some([one]) = held.as_array().map(Vec::as_slice) {
                *held = one.get(1).unwrap_or(one).clone();
            }
        })
    }

    /// A new property from "Name = value", under `path`.
    pub(super) fn add_property(
        &mut self,
        at: usize,
        path: &[String],
        text: &str,
    ) -> Result<Vec<String>, String> {
        let (name, value) = text
            .split_once('=')
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, value)| !name.is_empty() && !value.is_empty())
            .ok_or_else(|| t!("vfx-add-property-form").to_owned())?;
        let mut path = path.to_vec();
        path.push(name.to_owned());
        self.set(at, &path, value)
    }
}

/// The keys of a value that changes, `[when, value, ...]` each.
pub(super) fn keys(value: &Value) -> Option<&Vec<Value>> {
    let list = value.as_array()?;
    let key = |k: &Value| k.as_array().is_some_and(|k| k.len() >= 2);
    (!list.is_empty() && list.iter().all(key)).then_some(list)
}

pub(super) fn at<'a>(held: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(held, |held, key| match held {
        Value::Array(list) => list.get(key.parse::<usize>().ok()?),
        held => held.get(key),
    })
}

fn at_mut<'a>(held: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    path.iter().try_fold(held, |held, key| match held {
        Value::Array(list) => list.get_mut(key.parse::<usize>().ok()?),
        held => held.get_mut(key),
    })
}

fn value_of(text: &str, path: &[String], shape: Option<Shape>) -> Value {
    let text = text.trim();
    if text.is_empty() {
        return Value::Null;
    }
    let digits = text.bytes().all(|b| b.is_ascii_digit());
    match shape {
        // An id copied from a page's address is only its number.
        Some(Shape::Text) if digits => json!(format!("rbxassetid://{text}")),
        Some(Shape::Text | Shape::Choice(_)) => json!(text),
        None if path == ["name"] => json!(text),
        _ => words::read(text),
    }
}

fn put(held: &mut Value, path: &[String], value: Value) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    if let Value::Array(list) = held {
        let Some(at) = key.parse::<usize>().ok().filter(|at| *at <= list.len()) else {
            return;
        };
        if at == list.len() {
            list.push(Value::Null);
        }
        match rest.is_empty() {
            true => list[at] = value,
            false => put(&mut list[at], rest, value),
        }
        return;
    }
    let Some(map) = held.as_object_mut() else {
        return;
    };
    if rest.is_empty() {
        match value {
            Value::Null => {
                map.remove(key);
            }
            value => {
                map.insert(key.clone(), value);
            }
        }
        return;
    }
    let inner = map
        .entry(key.clone())
        .or_insert_with(|| Value::Object(Map::new()));
    put(inner, rest, value);
    // A path without its type is no path at all.
    if key == "path" && inner.get("type").is_none() {
        map.remove(key);
    }
}

#[cfg(test)]
#[path = "edit/tests.rs"]
mod tests;
