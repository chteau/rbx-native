//! Class defaults applied by `Instance.new`.
//!
//! Studio hands a freshly created instance a full set of default property
//! values; `rbx_reflection`'s database carries none (it only knows property
//! *types*, from the API dump). Without them a new `Part` has no `size` or
//! `CFrame`, so the viewer cannot draw it and a save sees a near-empty
//! instance. This is a small, hand-picked approximation of Studio's
//! defaults for the classes editing relies on today, not a full
//! reproduction of every default Studio would set.
//!
//! Keys match the file's own storage spelling (`size`, not `Size`) so they
//! round-trip through the DOM exactly like a value Studio would have saved.

use rbx_dom::{CFrameData, Ref, Variant, Vector3Data};

use crate::ctx::Ctx;

const IDENTITY_ROTATION: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

// Enum ordinals below, from `assets/API-Dump.json`: `Material.Plastic` = 256,
// `PartType.Block` = 1.
const MATERIAL_PLASTIC: u32 = 256;
const PART_TYPE_BLOCK: u32 = 1;

fn base_part_defaults() -> [(&'static str, Variant); 11] {
    [
        (
            "size",
            Variant::Vector3(Vector3Data {
                x: 4.0,
                y: 1.2,
                z: 2.0,
            }),
        ),
        (
            "CFrame",
            Variant::CFrame(CFrameData {
                position: Vector3Data {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                rotation: IDENTITY_ROTATION,
            }),
        ),
        (
            "Color3uint8",
            Variant::Color3uint8 {
                r: 163,
                g: 162,
                b: 165,
            },
        ),
        ("Material", Variant::Enum(MATERIAL_PLASTIC)),
        ("Anchored", Variant::Bool(false)),
        ("CanCollide", Variant::Bool(true)),
        ("Transparency", Variant::Float32(0.0)),
        ("Reflectance", Variant::Float32(0.0)),
        ("CastShadow", Variant::Bool(true)),
        ("Locked", Variant::Bool(false)),
        ("Massless", Variant::Bool(false)),
    ]
}

/// Sets `referent`'s hand-picked defaults for `class`, if any are known.
///
/// Every class the reflection database considers a `BasePart` (`Part`,
/// `WedgePart`, `SpawnLocation`, ...) gets the shared geometry/appearance
/// defaults above; `Part` additionally gets its `shape` (Studio always
/// creates blocks). Everything else (`Model`, `Folder`, services, ...) is
/// left untouched.
pub(crate) fn apply(ctx: &Ctx, class: &str, referent: Ref) {
    // A new `Handles`/`ArcHandles` shows every face/axis until told
    // otherwise; with neither stored, the renderer would draw none.
    match class {
        "Handles" => {
            let all = rbx_dom::Faces::from_bits(0b11_1111);
            let _ = ctx
                .dom_mut()
                .set_property(referent, "Faces", Variant::Faces(all));
            return;
        }
        "ArcHandles" => {
            let all = rbx_dom::Axes {
                x: true,
                y: true,
                z: true,
            };
            let _ = ctx
                .dom_mut()
                .set_property(referent, "Axes", Variant::Axes(all));
            return;
        }
        // Studio's own inserts one active; a script's starts off
        // (AudioApi golden).
        "AudioDeviceInput" => {
            let _ = ctx
                .dom_mut()
                .set_property(referent, "Active", Variant::Bool(false));
            return;
        }
        // The dump's defaults leave it out; a new one is selectable
        // (DragDetectorApi golden).
        "UIDragDetector" => {
            let _ = ctx
                .dom_mut()
                .set_property(referent, "Selectable", Variant::Bool(true));
            return;
        }
        // Newer than the dump's defaults (NewApis golden, read live).
        "AvatarCollisionRules" => {
            let mut dom = ctx.dom_mut();
            let hitbox = Variant::Vector3(Vector3Data {
                x: 2.0,
                y: 5.5,
                z: 1.0,
            });
            let _ = dom.set_property(referent, "BodyPartsCollidableOnDeath", Variant::Bool(true));
            let _ = dom.set_property(referent, "HitboxSize", hitbox);
            let _ = dom.set_property(referent, "TouchAndQueryDetectionMode", Variant::Enum(0));
            return;
        }
        // Mono Float32 at 48 kHz, a Medium window (NewApis golden).
        "AudioStreamReader" | "AudioStreamWriter" => {
            let mut dom = ctx.dom_mut();
            let _ = dom.set_property(referent, "Layout", Variant::Enum(0));
            let _ = dom.set_property(referent, "SampleFormat", Variant::Enum(1));
            let _ = dom.set_property(referent, "SampleRate", Variant::Int32(48000));
            let _ = dom.set_property(referent, "WindowSize", Variant::Enum(1));
            return;
        }
        // Also missing from the dump's defaults (InputActions golden).
        "InputBinding" => {
            let deadzone = Variant::NumberRange(rbx_dom::NumberRange { min: 0.1, max: 1.0 });
            let _ = ctx.dom_mut().set_property(referent, "Deadzone", deadzone);
            return;
        }
        // Missing from the dump's defaults (Studio reads 1).
        "ColorCorrectionEffect" => {
            let _ =
                ctx.dom_mut()
                    .set_property(referent, "ColorLutIntensity", Variant::Float32(1.0));
            return;
        }
        // A new button or TextBox takes the clicks it gets (`Activate`).
        "TextButton" | "ImageButton" | "TextBox" => {
            let _ = ctx
                .dom_mut()
                .set_property(referent, "InputSink", Variant::Enum(1));
            return;
        }
        _ => {}
    }
    if !ctx.database().is_subclass_of(class, "BasePart") {
        return;
    }
    let mut dom = ctx.dom_mut();
    for (key, value) in base_part_defaults() {
        let _ = dom.set_property(referent, key, value);
    }
    match class {
        "Part" => {
            let _ = dom.set_property(referent, "shape", Variant::Enum(PART_TYPE_BLOCK));
        }
        "TrussPart" | "CornerWedgePart" => {
            let size = Vector3Data {
                x: 2.0,
                y: 2.0,
                z: 2.0,
            };
            let _ = dom.set_property(referent, "size", Variant::Vector3(size));
        }
        _ => {}
    }
}

/// The `Name` a new `class` starts with: its class name, except where
/// Studio's reads otherwise (every creatable class compared, Studio 0.751).
pub(crate) fn name(class: &str) -> &str {
    match class {
        "IntValue"
        | "NumberValue"
        | "StringValue"
        | "BoolValue"
        | "ObjectValue"
        | "CFrameValue"
        | "Vector3Value"
        | "Color3Value"
        | "BrickColorValue"
        | "RayValue"
        | "BinaryStringValue"
        | "IntConstrainedValue"
        | "DoubleConstrainedValue" => "Value",
        "BindableEvent" => "Event",
        "BindableFunction" => "Function",
        "SpecialMesh" | "BlockMesh" | "CylinderMesh" | "FileMesh" => "Mesh",
        "BloomEffect" => "Bloom",
        "BlurEffect" => "Blur",
        "ColorCorrectionEffect" => "ColorCorrection",
        "ColorGradingEffect" => "ColorGrading",
        "SunRaysEffect" => "SunRays",
        "DepthOfFieldEffect" => "DepthOfField",
        "WedgePart" => "Wedge",
        "CornerWedgePart" => "CornerWedge",
        "TrussPart" => "Truss",
        "UnionOperation" => "Union",
        "IntersectOperation" => "Intersection",
        "NegateOperation" => "NegativePart",
        "BodyColors" => "Body Colors",
        "Shirt" | "Pants" => "Clothing",
        "ShirtGraphic" => "Shirt Graphic",
        "GeneratedFolder" => "Folder",
        "Hint" => "Message",
        "NumberPose" => "Pose",
        "Plane" => "PlaneConstraint",
        "RunService" => "Run Service",
        "ScriptContext" => "Script Context",
        "TeleportService" => "Teleport Service",
        _ if NAMED_INSTANCE.binary_search(&class).is_ok() => "Instance",
        _ => class,
    }
}

/// The service whose fresh `Name` is `name`, where that isn't its class
/// name (`game["Run Service"]`).
pub(crate) fn service_named(name: &str) -> Option<&'static str> {
    ["RunService", "ScriptContext", "TeleportService"]
        .into_iter()
        .find(|class| self::name(class) == name)
}

/// The classes Studio never gave a name: a new one is called `Instance`.
/// Sorted, for the lookup.
const NAMED_INSTANCE: &[&str] = &[
    "AnimationGraphDefinition",
    "AnimationNodeDefinition",
    "AnimationValueNodeDefinition",
    "AnimationValueOutputDefinition",
    "Annotation",
    "AudioSearchParams",
    "BubbleChatMessageProperties",
    "CompositeValueCurve",
    "CurveAnimation",
    "DataStoreGetOptions",
    "DataStoreIncrementOptions",
    "DataStoreOptions",
    "DataStoreSetOptions",
    "EulerRotationCurve",
    "ExperienceInviteOptions",
    "FloatCurve",
    "FunctionalTest",
    "GetTextBoundsParams",
    "HiddenSurfaceRemovalAsset",
    "HumanoidController",
    "MarkerCurve",
    "PartOperationAsset",
    "PluginAction",
    "ReflectionMetadata",
    "ReflectionMetadataCallbacks",
    "ReflectionMetadataClass",
    "ReflectionMetadataClasses",
    "ReflectionMetadataEnum",
    "ReflectionMetadataEnumItem",
    "ReflectionMetadataEnums",
    "ReflectionMetadataEvents",
    "ReflectionMetadataFunctions",
    "ReflectionMetadataMember",
    "ReflectionMetadataProperties",
    "ReflectionMetadataYieldFunctions",
    "RotationCurve",
    "StateMachineTransitionDefinition",
    "TeleportOptions",
    "TextChatMessageProperties",
    "ValueCurve",
    "Vector3Curve",
    "VehicleController",
    "VisualizationMode",
    "VisualizationModeCategory",
    "WorkspaceAnnotation",
];

#[cfg(test)]
mod tests {
    #[test]
    fn unnamed_classes_stay_sorted() {
        assert!(super::NAMED_INSTANCE
            .windows(2)
            .all(|pair| pair[0] < pair[1]));
    }
}
