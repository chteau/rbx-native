//! How far an effect spreads, so a camera nobody placed can take it all in.

use serde_json::Value;

use crate::{Effect, Kind, Layer};

/// The largest number anywhere in a value or its keys; a key's own time is
/// never above 1, so it can't stand out by mistake.
fn most(value: Option<&Value>) -> f32 {
    match value {
        Some(Value::Array(list)) => list.iter().map(|v| most(Some(v))).fold(0.0, f32::max),
        Some(value) => value.as_f64().map_or(0.0, |v| v.abs() as f32),
        None => 0.0,
    }
}

impl Effect {
    /// Studs from its origin to about where it ends, from 3 to 80. What
    /// matters is the body of it, so the few layers that go farthest, a bolt
    /// from the sky or a last ring, don't count.
    pub fn reach(&self) -> f32 {
        let mut all: Vec<f32> = self
            .layers
            .iter()
            .filter(|layer| !layer.muted)
            .map(Layer::reach)
            .filter(|reach| *reach > 0.0)
            .collect();
        all.sort_by(|a, b| b.total_cmp(a));
        let body = all.get(all.len() / 3).copied();
        body.unwrap_or(0.0).clamp(3.0, 80.0)
    }
}

impl Layer {
    fn reach(&self) -> f32 {
        let held = |key: &str| most(self.settings.get(key));
        let path = most(self.settings.get("path").and_then(|p| p.get("radius")));
        let at = held("position") + path;
        match self.kind {
            Kind::Particles => {
                let prop = |key: &str| most(self.property(key));
                let life = prop("Lifetime").clamp(0.0, 4.0);
                let drag = prop("Drag") * std::f32::consts::LN_2;
                let flown = match drag > 0.01 {
                    true => prop("Speed") * (1.0 - (-drag * life).exp()) / drag,
                    false => prop("Speed") * life,
                };
                at + held("area") / 2.0 + flown * 0.6 + prop("Size") / 2.0
            }
            Kind::Part => at + held("size") / 2.0,
            Kind::Beam => held("from").max(held("to")),
            Kind::Trail => at,
            Kind::Figure => at + 3.0 * held("scale").max(1.0),
            Kind::Light | Kind::Sound | Kind::Camera | Kind::Lighting => 0.0,
        }
    }
}
