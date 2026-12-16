//! The links integration specs start with and switch to: the Network
//! Simulator's presets by name, and `LocalRun.setNetwork`'s argument.

use mlua::{Table, Value};

use crate::link::{Network, Way};

/// The Network Simulator's presets (`rbx_play::netsim::PRESETS`, as the
/// editor turns them into Local Run's link), by short name, and `none`.
pub const PROFILES: &[(&str, Network)] = &[
    ("none", net(way(0.0, 0.0, 0.0), way(0.0, 0.0, 0.0))),
    ("fiber", net(way(8.0, 0.0, 0.0), way(8.0, 0.0, 0.0))),
    ("broadband", net(way(25.0, 3.0, 0.0), way(25.0, 3.0, 0.0))),
    ("wifi", net(way(30.0, 12.0, 0.2), way(30.0, 15.0, 0.3))),
    ("4g", net(way(45.0, 20.0, 0.4), way(55.0, 30.0, 0.5))),
    ("3g", net(way(150.0, 70.0, 0.5), way(180.0, 90.0, 0.5))),
];

pub(super) const fn way(latency_ms: f64, jitter_ms: f64, loss_percent: f64) -> Way {
    Way {
        latency: latency_ms / 1000.0,
        jitter: jitter_ms / 1000.0,
        loss: loss_percent / 100.0,
    }
}

pub(super) const fn net(down: Way, up: Way) -> Network {
    Network { down, up }
}

/// A profile by name, any case.
pub fn profile(name: &str) -> Option<Network> {
    PROFILES
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, network)| *network)
}

/// `LocalRun.setNetwork`'s argument: a profile's name, or `{latency,
/// jitter, loss}` for both ways, or `{down = {...}, up = {...}}`.
pub(super) fn network(value: &Value) -> mlua::Result<Network> {
    let way = |t: &Table| -> mlua::Result<Way> {
        let get = |key| t.get::<Option<f64>>(key).map(Option::unwrap_or_default);
        Ok(Way {
            latency: get("latency")?,
            jitter: get("jitter")?,
            loss: get("loss")?.clamp(0.0, 1.0),
        })
    };
    match value {
        Value::String(name) => {
            let name = name.to_str()?.to_string();
            profile(&name).ok_or_else(|| {
                let names: Vec<_> = PROFILES.iter().map(|(n, _)| *n).collect();
                mlua::Error::runtime(format!(
                    "LocalRun.setNetwork: no profile named '{name}' (one of {})",
                    names.join(", ")
                ))
            })
        }
        Value::Table(t) => match (
            t.get::<Option<Table>>("down")?,
            t.get::<Option<Table>>("up")?,
        ) {
            (None, None) => Ok(net(way(t)?, way(t)?)),
            (down, up) => Ok(Network {
                down: down.as_ref().map(way).transpose()?.unwrap_or_default(),
                up: up.as_ref().map(way).transpose()?.unwrap_or_default(),
            }),
        },
        _ => Err(mlua::Error::runtime(
            "LocalRun.setNetwork expects a profile name or a table",
        )),
    }
}
