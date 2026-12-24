//! `execute_luau`, `start_stop_play`, `get_console_output` and
//! `screen_capture`: tools only the shell can carry out. Each reads its
//! arguments here and leaves a [`Job`] for the shell, which answers the call.

#[cfg(test)]
mod tests;

use serde_json::Value;

use super::datamodel::{datamodel_argument, require_live};
use super::{required_text, Outcome};
use crate::mcp::{EffectShot, Job, Session};

pub(super) const EXECUTE_LUAU: &str = "execute_luau";
pub(super) const START_STOP_PLAY: &str = "start_stop_play";
pub(super) const CONSOLE_OUTPUT: &str = "get_console_output";
pub(super) const SCREEN_CAPTURE: &str = "screen_capture";
/// Not one of Studio's tools: its MCP has no way to save the place.
pub(super) const SAVE_PLACE: &str = "save_place";
/// Not one of Studio's tools: lays the UI out at several devices' screens.
pub(super) const UI_CHECK: &str = "ui_check";

/// Not Studio's either: pictures of an effect at chosen moments, and of a
/// model from every side.
pub(super) const RENDER_EFFECT: &str = "render_effect";
pub(super) const RENDER_SHEET: &str = "render_sheet";
/// The most pictures one call takes, and the latest one.
const MAX_SHOTS: usize = 12;
const LAST_SHOT: f64 = 30.0;

const CAMERA_POSITION: &str = "camera_position";
const LOOK_AT_POSITION: &str = "look_at_position";

/// The shell answers every job; what a tool returns here is never sent.
pub(super) fn leave(session: &mut Session, job: Job) -> Outcome {
    session.job = Some(job);
    Ok(Value::Null)
}

pub(super) fn execute(arguments: &Value, session: &mut Session) -> Outcome {
    let code = required_text(arguments, "code")?;
    let datamodel =
        datamodel_argument(arguments)?.ok_or_else(|| "datamodel_type is required".to_owned())?;
    require_live(datamodel, session.studio)?;
    let job = Job::Luau {
        code: code.to_owned(),
        datamodel,
    };
    leave(session, job)
}

pub(super) fn start_stop(arguments: &Value, session: &mut Session) -> Outcome {
    let start = arguments
        .get("is_start")
        .and_then(Value::as_bool)
        .ok_or_else(|| "missing the `is_start` argument".to_owned())?;
    leave(session, Job::Play { start })
}

pub(super) fn console(session: &mut Session) -> Outcome {
    leave(session, Job::Console)
}

pub(super) fn save(arguments: &Value, session: &mut Session) -> Outcome {
    let path = match arguments.get("path") {
        None | Some(Value::Null) => None,
        Some(Value::String(path)) if !path.trim().is_empty() => Some(path.trim().into()),
        Some(_) => return Err("path must be a file path".to_owned()),
    };
    leave(session, Job::Save { path })
}

pub(super) fn ui_check(arguments: &Value, session: &mut Session) -> Outcome {
    let screen = super::text_argument(arguments, "screen")
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let per_device = super::flag_argument(arguments, "per_device").unwrap_or(false);
    leave(session, Job::UiCheck { screen, per_device })
}

pub(super) fn render_effect(arguments: &Value, session: &mut Session) -> Outcome {
    let code = required_text(arguments, "code")?.to_owned();
    let shot = EffectShot {
        code,
        times: times(arguments)?,
        camera: camera(arguments)?,
        empty: super::flag_argument(arguments, "empty_stage").unwrap_or(false),
    };
    leave(session, Job::RenderEffect(shot))
}

/// `times`, checked and put in order.
pub(super) fn times(arguments: &Value) -> Result<Vec<f32>, String> {
    let times = arguments
        .get("times")
        .and_then(Value::as_array)
        .and_then(|times| times.iter().map(Value::as_f64).collect::<Option<Vec<_>>>())
        .filter(|times| (1..=MAX_SHOTS).contains(&times.len()))
        .ok_or_else(|| format!("times must be 1 to {MAX_SHOTS} numbers, in seconds"))?;
    if !times.iter().all(|t| (0.0..=LAST_SHOT).contains(t)) {
        return Err(format!("times must be between 0 and {LAST_SHOT} seconds"));
    }
    let mut times: Vec<f32> = times.into_iter().map(|t| t as f32).collect();
    times.sort_by(f32::total_cmp);
    Ok(times)
}

pub(super) fn render_sheet(arguments: &Value, session: &mut Session) -> Outcome {
    let path = required_text(arguments, "path")?.trim().to_owned();
    leave(session, Job::RenderSheet { path })
}

pub(super) fn capture(arguments: &Value, session: &mut Session) -> Outcome {
    let camera = camera(arguments)?;
    leave(session, Job::Capture { camera })
}

type Aim = Option<([f32; 3], [f32; 3])>;

/// The eye and the point it looks at, given together or not at all.
pub(super) fn camera(arguments: &Value) -> Result<Aim, String> {
    let eye = arguments.get(CAMERA_POSITION).filter(|v| !v.is_null());
    let target = arguments.get(LOOK_AT_POSITION).filter(|v| !v.is_null());
    match (eye, target) {
        (None, None) => Ok(None),
        (Some(eye), Some(target)) => Ok(Some((vector(eye)?, vector(target)?))),
        _ => Err(format!(
            "{CAMERA_POSITION} and {LOOK_AT_POSITION} must be provided together"
        )),
    }
}

pub(super) fn vector(value: &Value) -> Result<[f32; 3], String> {
    let items = value
        .as_array()
        .filter(|items| items.len() == 3)
        .ok_or_else(|| {
            format!("{CAMERA_POSITION} and {LOOK_AT_POSITION} must be 3-element arrays")
        })?;
    let mut out = [0.0; 3];
    for (slot, item) in out.iter_mut().zip(items) {
        // Studs fit an f32; the viewport works in f32.
        *slot = item
            .as_f64()
            .ok_or_else(|| format!("{CAMERA_POSITION} and {LOOK_AT_POSITION} must be numbers"))?
            as f32;
    }
    Ok(out)
}
