//! What a property reads when neither the instance nor the dump's recorded
//! defaults hold a value for it.

use rbx_dom::{
    Axes, CFrameData, Color3Data, Faces, NumberRange, UDim, Variant, Vector2Data, Vector3Data,
};

use crate::ctx::Ctx;

const ORIGIN: Vector3Data = Vector3Data {
    x: 0.0,
    y: 0.0,
    z: 0.0,
};

/// What real Studio 0.749 reads for a property a fresh instance has no
/// recorded default for, where that isn't its type's zero or its enum's
/// item 0 (measured in its Command Bar).
pub(super) fn engine_default(ctx: &Ctx, class: &str, name: &str) -> Option<Variant> {
    let database = ctx.database();
    let is = |base: &str| database.is_subclass_of(class, base);
    let item =
        |enum_name: &str, item: &str| database.enum_value(enum_name, item).map(Variant::Enum);
    match name {
        // BrickColor 1, "White": a player on no team.
        "TeamColor" if is("Player") => Some(Variant::BrickColor(1)),
        "CollisionFidelity" if is("TriangleMeshPart") => item("CollisionFidelity", "Box"),
        "FloorMaterial" if is("Humanoid") => item("Material", "Air"),
        "CornerRadius" if is("UICorner") => Some(Variant::UDim(UDim {
            scale: 0.0,
            offset: 8,
        })),
        "SortType" if is("AudioSearchParams") => item("AudioSortType", "Relevance"),
        "AudioSubType" if is("AudioSearchParams") => item("AudioSubType", "Music"),
        "AvatarType" if is("AvatarBodyRules") => item("GameAvatarType", "R15"),
        "AdShape" if is("AdGui") => item("AdShape", "HorizontalRectangle"),
        "PreferredTextSize" if is("GuiService") => item("PreferredTextSize", "Medium"),
        // Not laid out yet (Studio 0.751, a fresh one): a screen or surface
        // reads its 800 by 600 canvas, a grid its 100 by 100 cell.
        "AbsoluteSize" if is("ScreenGui") || is("SurfaceGui") => Some(vector2(800.0, 600.0)),
        "AbsoluteCellSize" if is("UIGridLayout") => Some(vector2(100.0, 100.0)),
        _ => measured(ctx, class, name),
    }
}

/// The rest of what a fresh instance of every creatable class reads in
/// Studio 0.751, where the recorded defaults have nothing.
fn measured(ctx: &Ctx, class: &str, name: &str) -> Option<Variant> {
    let database = ctx.database();
    let is = |base: &str| database.is_subclass_of(class, base);
    let on = Some(Variant::Bool(true));
    let float = |value: f32| Some(Variant::Float32(value));
    let int = |value: i32| Some(Variant::Int32(value));
    let range = |min: f32, max: f32| Some(Variant::NumberRange(NumberRange { min, max }));
    let vector3 = |x: f32, y: f32, z: f32| Some(Variant::Vector3(Vector3Data { x, y, z }));
    let color = |r: u8, g: u8, b: u8| {
        let [r, g, b] = [r, g, b].map(|channel| f32::from(channel) / 255.0);
        Some(Variant::Color3(Color3Data { r, g, b }))
    };
    match name {
        "Archivable" => on,
        "Active" if is("AdGui") || is("PhysicsActivitySensor") => on,
        "AutoLocalize" | "EnableVideoAds" | "Enabled" | "ResetOnSpawn" if is("AdGui") => on,
        "Face" if is("AdGui") => database.enum_value("NormalId", "Front").map(Variant::Enum),
        "AudioSubtype" if is("AudioSearchParams") => database
            .enum_value("AudioSubType", "Music")
            .map(Variant::Enum),
        "MaxDuration" if is("AudioSearchParams") => int(i32::MAX),
        "EnableSpawnEffects" if is("AvatarAccessoryRules") => on,
        "CustomBuildBodyType" | "CustomBuildProportions" if is("AvatarBodyRules") => {
            range(0.0, 1.0)
        }
        "CustomBuildHead" if is("AvatarBodyRules") => range(0.95, 1.0),
        "CustomBuildHeight" if is("AvatarBodyRules") => range(0.9, 1.05),
        "CustomBuildWidth" if is("AvatarBodyRules") => range(0.7, 1.0),
        "CustomWorldHeight" if is("AvatarBodyRules") => range(5.5, 5.5),
        "BackgroundColor3" if is("BubbleChatMessageProperties") => color(250, 250, 250),
        "BackgroundTransparency" if is("BubbleChatMessageProperties") => float(0.1),
        "TailVisible" if is("BubbleChatMessageProperties") => on,
        "TextColor3" if is("BubbleChatMessageProperties") => color(57, 59, 61),
        "TextSize" if is("BubbleChatMessageProperties") => int(16),
        "Color" if is("PlayerRole") => color(57, 59, 61),
        "Color" if is("Sparkles") => color(255, 255, 255),
        "MaxAxisFieldOfView" if is("Camera") => float(70.0),
        "DiagonalFieldOfView" if is("Camera") => float(88.876_53),
        "NearPlaneZ" if is("Camera") => float(-0.5),
        "ViewStretch" if is("Camera") => float(1.0),
        "ViewportSize" if is("Camera") => Some(vector2(1.0, 1.0)),
        "OrthographicSize" if is("ViewportCamera") => float(35.0),
        "Localize" if is("GuiBase2d") => on,
        "Elasticity" if is("BasePart") => float(0.5),
        "Friction" if is("BasePart") => float(0.3),
        "SpecificGravity" if is("BasePart") => float(0.7),
        "DataCost" if is("BasePart") => int(24),
        "ResizeIncrement" if is("BasePart") => int(1),
        "ResizeableFaces" if is("BasePart") => Some(Variant::Faces(Faces::from_bits(0b11_1111))),
        "Faces" if is("Handles") => Some(Variant::Faces(Faces::from_bits(0b11_1111))),
        "Axes" if is("ArcHandles") => Some(Variant::Axes(Axes {
            x: true,
            y: true,
            z: true,
        })),
        "WorldRotationAxis" if is("CylindricalConstraint") => vector3(1.0, 0.0, 0.0),
        "UseCache" if is("DataStoreGetOptions") => on,
        "Shiny" if is("Decal") => float(20.0),
        "Size" if is("GetTextBoundsParams") => float(20.0),
        "DevelopmentLanguage" if is("LocalizationTable") => {
            Some(Variant::String("en-us".to_owned()))
        }
        "RobloxLocaleId" | "SystemLocaleId" if is("LocalizationService") => {
            Some(Variant::String("en-us".to_owned()))
        }
        "AllowBinding" if is("PluginAction") => on,
        "IsPaused" if is("Sound") => on,
        "MaxDistance" if is("Sound") => float(10_000.0),
        "MinDistance" if is("Sound") => float(10.0),
        "SurfaceSlot" if is("SurfaceAppearance") => int(-1),
        "AutoColorCharacters" if is("Team") => on,
        "TouchControlsEnabled" if is("GuiService") => on,
        "KeyboardEnabled" | "MouseEnabled" | "MouseIconEnabled" if is("UserInputService") => on,
        _ => None,
    }
}

fn vector2(x: f32, y: f32) -> Variant {
    Variant::Vector2(Vector2Data { x, y })
}

/// The zero value of a property type, where it has an obvious one.
pub(super) fn zero_of(value_type: &str) -> Option<Variant> {
    Some(match value_type {
        "Vector2" => Variant::Vector2(Vector2Data { x: 0.0, y: 0.0 }),
        "Vector3" => Variant::Vector3(ORIGIN),
        "CFrame" => Variant::CFrame(CFrameData {
            position: ORIGIN,
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        }),
        "float" => Variant::Float32(0.0),
        "double" => Variant::Float64(0.0),
        "int" => Variant::Int32(0),
        "int64" => Variant::Int64(0),
        "bool" => Variant::Bool(false),
        "string" => Variant::String(String::new()),
        // An asset nothing set (`Decal.ColorMapContent`): `Content.none`.
        "Content" => Variant::Content(rbx_dom::Content::None),
        // `Instance.Capabilities` of a fresh instance: the empty set.
        "SecurityCapabilities" => Variant::SecurityCapabilities(0),
        "Ray" => Variant::Ray {
            origin: ORIGIN,
            direction: ORIGIN,
        },
        _ => return None,
    })
}
