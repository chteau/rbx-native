//! `VirtualUser` in the Command Bar, as Studio's measured: a mouse call
//! given a camera other than the identity moves `workspace.CurrentCamera`
//! there, and while recording, the first button's presses and releases
//! (`ClickButton1` as both) and every key going down or up are written out
//! as a script. Studio's recording has its quirks, kept here because code
//! may parse it: the position is always `Vector2.new(1, 1)`, the camera is
//! the current camera as a position and a quaternion, a release is
//! `SetKeUp`, a key that's already down isn't recorded again, and the text
//! of every recording since the editor started comes back each time.

use std::collections::HashSet;
use std::time::Instant;

use mlua::{Lua, MultiValue, Result, Value};
use rbx_dom::{CFrameData, Ref, Variant};

use crate::ctx::Ctx;
use crate::datatypes::cframe::{ops::matrix_to_quat, LuaCFrame};
use crate::datatypes::g6;

use super::super::services::{arg, fail, func, void};
use super::args::{check, P};

const HEADER: &str =
    "-- Begin Recording\nlocal virtualUser = game:GetService('VirtualUser')\nvirtualUser:CaptureController()\n";

#[derive(Default)]
struct Recorder {
    text: String,
    recording: bool,
    last: Option<Instant>,
    keys_down: HashSet<u8>,
}

impl Recorder {
    fn line(&mut self, line: &str) {
        if !self.recording {
            return;
        }
        let now = Instant::now();
        // Studio's clock here ticks in whole milliseconds.
        let waited = self.last.map_or(0, |at| (now - at).as_millis()) as f32 / 1000.0;
        self.last = Some(now);
        self.text
            .push_str(&format!("wait({})\n{line}\n", g6(waited)));
    }
}

fn recorder(lua: &Lua) -> mlua::AppDataRefMut<'_, Recorder> {
    if lua.app_data_ref::<Recorder>().is_none() {
        lua.set_app_data(Recorder::default());
    }
    lua.app_data_mut::<Recorder>().expect("set above")
}

pub(super) fn member(lua: &Lua, ctx: &Ctx, key: &str) -> Result<Option<Value>> {
    let mouse = [P::Vector2, P::CFrame];
    let ctx = ctx.clone();
    match key {
        "Button1Down" | "Button1Up" | "Button2Down" | "Button2Up" | "ClickButton1"
        | "ClickButton2" | "MoveMouse" => {
            let key = key.to_owned();
            void(lua, move |lua, args| {
                check(lua, &ctx, &args, &mouse, 1)?;
                let camera = camera_of(lua, &ctx, &args)?;
                let lines: &[&str] = match key.as_str() {
                    "Button1Down" => &["Button1Down"],
                    "Button1Up" => &["Button1Up"],
                    "ClickButton1" => &["Button1Down", "Button1Up"],
                    _ => &[],
                };
                let mut recorder = recorder(lua);
                for method in lines {
                    recorder.line(&format!(
                        "virtualUser:{method}(Vector2.new(1, 1), {})",
                        quaternion(&camera)
                    ));
                }
                Ok(())
            })
        }
        "CaptureController" => void(lua, |_, _| Ok(())),
        "SetKeyDown" | "SetKeyUp" | "TypeKey" => {
            let key = key.to_owned();
            void(lua, move |lua, args| {
                check(lua, &ctx, &args, &[P::Str], 1)?;
                let text = arg(&args, 0)
                    .to_string()
                    .map_err(|_| fail("Argument 1 missing or nil"))?;
                let [code] = text.as_bytes() else {
                    return Err(fail(&format!("Unsupported key {text}")));
                };
                let mut recorder = recorder(lua);
                if key != "SetKeyUp" && recorder.keys_down.insert(*code) {
                    recorder.line(&format!("virtualUser:SetKeyDown('0x{code:02x}')"));
                }
                if key != "SetKeyDown" && recorder.keys_down.remove(code) {
                    recorder.line(&format!("virtualUser:SetKeUp('0x{code:02x}')"));
                }
                Ok(())
            })
        }
        "StartRecording" => void(lua, |lua, _| {
            let mut recorder = recorder(lua);
            if recorder.recording {
                return Err(fail("Already recording"));
            }
            recorder.recording = true;
            recorder.last = Some(Instant::now());
            recorder.text.push_str(HEADER);
            Ok(())
        }),
        "StopRecording" => func(lua, |lua, _| {
            let mut recorder = recorder(lua);
            if !recorder.recording {
                return Err(fail("Not recording"));
            }
            recorder.recording = false;
            recorder.text.push_str("-- End Recording\n");
            Ok(Value::String(lua.create_string(&recorder.text)?))
        }),
        _ => Ok(None),
    }
}

/// Moves the current camera to the call's camera unless that's the
/// identity, and gives the camera's frame after.
fn camera_of(lua: &Lua, ctx: &Ctx, args: &MultiValue) -> Result<CFrameData> {
    let given = arg(args, 1)
        .as_userdata()
        .and_then(|u| u.borrow::<LuaCFrame>().ok().map(|c| c.0))
        .filter(|frame| *frame != identity());
    let Some(camera) = current_camera(ctx) else {
        return Ok(given.unwrap_or_else(identity));
    };
    if let Some(frame) = given {
        let value = Value::UserData(lua.create_userdata(LuaCFrame(frame))?);
        crate::property::set(ctx, camera, "CFrame", &value)?;
        return Ok(frame);
    }
    let dom = ctx.dom();
    Ok(
        match dom.get(camera).and_then(|i| i.properties().get("CFrame")) {
            Some(Variant::CFrame(frame)) => *frame,
            _ => identity(),
        },
    )
}

fn current_camera(ctx: &Ctx) -> Option<Ref> {
    let dom = ctx.dom();
    let workspace = dom
        .root_refs()
        .iter()
        .copied()
        .find(|r| dom.get(*r).is_some_and(|i| i.class() == "Workspace"))?;
    match dom.get(workspace)?.properties().get("CurrentCamera") {
        Some(Variant::Ref(camera)) if dom.get(*camera).is_some() => Some(*camera),
        _ => None,
    }
}

fn identity() -> CFrameData {
    CFrameData {
        position: rbx_dom::Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
}

/// `CFrame.new(x, y, z, qx, qy, qz, qw)`, each number as `%g`.
fn quaternion(frame: &CFrameData) -> String {
    let q = matrix_to_quat(&LuaCFrame(*frame));
    let p = frame.position;
    let numbers = [p.x, p.y, p.z, q[0], q[1], q[2], q[3]].map(g6);
    format!("CFrame.new({})", numbers.join(", "))
}
