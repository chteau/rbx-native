//! A `ViewportFrame` carries its `CurrentCamera`'s pose itself: "when you set
//! this property, `Camera.CFrame` and `Camera.FieldOfView` will be saved and
//! replicate with the ViewportFrame internally" (`ViewportFrame.CurrentCamera`),
//! as the hidden `CameraCFrame` and `CameraFieldOfView` (radians). A shop's
//! preview camera is often never parented, or sits in `Workspace`, and a
//! renderer that only sees the game's tree draws the frame from these.

use std::collections::HashMap;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

/// Every camera a frame looks through, with the frames it was set on.
#[derive(Default)]
pub(crate) struct ViewportCameras(HashMap<Ref, Vec<Ref>>);

impl ViewportCameras {
    /// A script wrote `class.key` on `referent`.
    pub(crate) fn written(
        &mut self,
        dom: &mut WeakDom,
        db: &ReflectionDatabase,
        referent: Ref,
        class: &str,
        key: &str,
    ) {
        if key == "CurrentCamera" && db.is_subclass_of(class, "ViewportFrame") {
            match current(dom, referent) {
                Some(camera) => {
                    let frames = self.0.entry(camera).or_default();
                    if !frames.contains(&referent) {
                        frames.push(referent);
                    }
                    stamp(dom, referent, camera);
                }
                None => {
                    let _ = dom.remove_property(referent, "CameraCFrame");
                    let _ = dom.remove_property(referent, "CameraFieldOfView");
                }
            }
        } else if matches!(key, "CFrame" | "FieldOfView") && db.is_subclass_of(class, "Camera") {
            let Some(frames) = self.0.get_mut(&referent) else {
                return;
            };
            frames.retain(|&frame| current(dom, frame) == Some(referent));
            for &frame in frames.iter() {
                stamp(dom, frame, referent);
            }
            if frames.is_empty() {
                self.0.remove(&referent);
            }
        }
    }
}

fn current(dom: &WeakDom, frame: Ref) -> Option<Ref> {
    match dom.get(frame)?.properties().get("CurrentCamera") {
        Some(Variant::Ref(camera)) if dom.get(*camera).is_some() => Some(*camera),
        _ => None,
    }
}

fn stamp(dom: &mut WeakDom, frame: Ref, camera: Ref) {
    let Some(properties) = dom.get(camera).map(|camera| camera.properties()) else {
        return;
    };
    let cframe = properties.get("CFrame").cloned();
    let fov = match properties.get("FieldOfView") {
        Some(Variant::Float32(degrees)) => *degrees,
        Some(Variant::Float64(degrees)) => *degrees as f32,
        _ => 70.0,
    };
    if let Some(cframe @ Variant::CFrame(_)) = cframe {
        let _ = dom.set_property(frame, "CameraCFrame", cframe);
    }
    let _ = dom.set_property(
        frame,
        "CameraFieldOfView",
        Variant::Float32(fov.to_radians()),
    );
}
