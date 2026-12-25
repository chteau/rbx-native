//! A recipe as what goes in the place: a folder holding one template per
//! layer, ordinary instances anyone can open and change, and the
//! ModuleScript that plays them.

use rbx_dom::{attributes, CFrameData, Ref, Variant, Vector3Data, WeakDom};
use rbx_reflection::ReflectionDatabase;
use serde_json::Value;

use crate::{lua, props, track, Effect, Kind, Layer, MODULE, RECIPE};

/// Set on every part an effect moves, whatever the recipe says of the rest.
const LOOSE: [(&str, bool); 5] = [
    ("Anchored", true),
    ("CanCollide", false),
    ("CanQuery", false),
    ("CanTouch", false),
    ("CastShadow", false),
];

fn set(dom: &mut WeakDom, target: Ref, class: &str, name: &str, value: Variant) {
    let stored = ReflectionDatabase::shared().saved_name(class, name);
    let _ = dom.set_property(target, stored, value);
}

fn number(v: f32) -> Variant {
    Variant::Float32(v)
}

fn vector(v: &[f32]) -> Variant {
    Variant::Vector3(Vector3Data {
        x: v[0],
        y: v[1],
        z: v[2],
    })
}

const TEMPLATES: &str = "Templates";

/// Writes `effect` into `dom` under `parent` and answers its folder.
pub fn write(effect: &Effect, dom: &mut WeakDom, parent: Option<Ref>) -> Ref {
    let folder = dom.new_instance("Folder", &effect.name, None);
    fill(effect, dom, folder);
    dom.set_parent(folder, parent);
    folder
}

/// Writes `effect` over the one in `folder`, which stays the same instance:
/// whatever else somebody keeps in it, or points at it, is left alone.
pub fn rewrite(effect: &Effect, dom: &mut WeakDom, folder: Ref) {
    let ours: Vec<Ref> = dom.get(folder).map_or(Vec::new(), |held| {
        let children = held.children().iter().copied();
        children
            .filter(|c| {
                dom.get(*c)
                    .is_some_and(|i| i.name() == TEMPLATES || i.name() == MODULE)
            })
            .collect()
    });
    for child in ours {
        dom.remove(child);
    }
    let _ = dom.set_name(folder, &effect.name);
    fill(effect, dom, folder);
}

fn fill(effect: &Effect, dom: &mut WeakDom, folder: Ref) {
    let recipe = Variant::String(effect.to_json().to_string());
    let held = dom
        .get(folder)
        .and_then(|i| i.properties().get("AttributesSerialize"))
        .cloned();
    if let Some(held) = attributes::set_attribute(held.as_ref(), RECIPE, Some(&recipe), None) {
        let _ = dom.set_property(folder, "AttributesSerialize", held);
    }
    let templates = dom.new_instance("Folder", TEMPLATES, Some(folder));
    let mut names: Vec<String> = Vec::new();
    for layer in &effect.layers {
        let mut name = layer.name.clone();
        let mut n = 2;
        // The script finds a template by name, so two can't share one.
        while names.contains(&name) {
            name = format!("{} {n}", layer.name);
            n += 1;
        }
        if !layer.muted {
            template(layer, &name, dom, templates);
        }
        names.push(name);
    }
    let module = dom.new_instance("ModuleScript", MODULE, Some(folder));
    let source = lua::module(effect, &names);
    let _ = dom.set_property(module, "Source", Variant::String(source));
}

/// The effect a saved folder holds, `None` for any other instance.
pub fn recipe_of(dom: &WeakDom, folder: Ref) -> Option<Value> {
    let held = dom.get(folder)?.properties().get("AttributesSerialize");
    match attributes::decode(held).remove(RECIPE)? {
        Variant::String(text) => serde_json::from_str(&text).ok(),
        _ => None,
    }
}

fn template(layer: &Layer, name: &str, dom: &mut WeakDom, parent: Ref) {
    let text = |key: &str| layer.settings.get(key).and_then(Value::as_str);
    match layer.kind {
        Kind::Particles => {
            // A tiny box is as good as a point, and a part can carry the
            // shapes an attachment can't.
            let area = layer
                .settings
                .get("area")
                .and_then(|v| track::vector(v, false).ok())
                .unwrap_or_else(|| vec![0.05; 3]);
            let part = loose_part(dom, "Part", name, parent);
            set(dom, part, "Part", "Transparency", number(1.0));
            set(dom, part, "Part", "Size", vector(&area));
            let emitter = dom.new_instance("ParticleEmitter", "Emitter", Some(part));
            set(
                dom,
                emitter,
                "ParticleEmitter",
                "Enabled",
                Variant::Bool(false),
            );
            texture(dom, emitter, "ParticleEmitter", text("texture"));
            carry(layer, dom, emitter, "ParticleEmitter");
        }
        Kind::Part => part(layer, name, dom, parent),
        Kind::Beam | Kind::Trail => {
            let class = if layer.kind == Kind::Beam {
                "Beam"
            } else {
                "Trail"
            };
            let made = dom.new_instance(class, name, Some(parent));
            set(dom, made, class, "Enabled", Variant::Bool(false));
            // Roblox's own default is a flat ribbon that vanishes edge on.
            set(dom, made, class, "FaceCamera", Variant::Bool(true));
            // Nor half gone and lit by the place, black at night.
            set(dom, made, class, "LightInfluence", number(0.0));
            let solid = props::read(class, "Transparency", &Value::from(0));
            if let Ok(solid) = solid {
                set(dom, made, class, "Transparency", solid);
            }
            texture(dom, made, class, text("texture"));
            carry(layer, dom, made, class);
        }
        Kind::Light => {
            let class = text("class").unwrap_or("PointLight");
            let made = dom.new_instance(class, name, Some(parent));
            set(dom, made, class, "Enabled", Variant::Bool(false));
            carry(layer, dom, made, class);
        }
        Kind::Sound => {
            let made = dom.new_instance("Sound", name, Some(parent));
            if let Some(id) = text("sound") {
                set(
                    dom,
                    made,
                    "Sound",
                    "SoundId",
                    Variant::String(id.to_owned()),
                );
            }
            carry(layer, dom, made, "Sound");
        }
        Kind::Figure => figure(layer, name, dom, parent),
        // Theirs is the place's own camera and lighting.
        Kind::Camera | Kind::Lighting => {}
    }
}

/// A block for each piece of a body; the script sizes and moves them.
fn figure(layer: &Layer, name: &str, dom: &mut WeakDom, parent: Ref) {
    let db = ReflectionDatabase::shared();
    let color = |key: &str, default: [f32; 3]| {
        let held = layer.settings.get(key).map(track::color);
        held.and_then(Result::ok).unwrap_or(default.to_vec())
    };
    let skin = color("skin", [0.96, 0.8, 0.19]);
    let shirt = color("shirt", [0.05, 0.41, 0.67]);
    let trousers = color("trousers", [0.29, 0.59, 0.29]);
    let model = dom.new_instance("Model", name, Some(parent));
    for (limb, color) in [
        ("torso", &shirt),
        ("head", &skin),
        ("left_arm", &skin),
        ("right_arm", &skin),
        ("left_leg", &trousers),
        ("right_leg", &trousers),
    ] {
        let made = loose_part(dom, "Part", limb, model);
        for face in ["TopSurface", "BottomSurface"] {
            set(dom, made, "Part", face, Variant::Enum(0));
        }
        let material = layer.settings.get("material").and_then(Value::as_str);
        let material = material.unwrap_or("SmoothPlastic");
        if let Some(material) = db.enum_value("Material", material) {
            set(dom, made, "Part", "Material", Variant::Enum(material));
        }
        paint(dom, made, "Part", color);
    }
    if layer.settings.contains_key("outline") {
        let rim = dom.new_instance("Highlight", "Outline", Some(model));
        let color = Variant::Color3(props::color(&color("outline", [1.0; 3])));
        set(dom, rim, "Highlight", "OutlineColor", color);
        set(dom, rim, "Highlight", "FillTransparency", number(1.0));
    }
}

fn paint(dom: &mut WeakDom, target: Ref, class: &str, color: &[f32]) {
    let color = props::color(color);
    let byte = |v: f32| (v * 255.0).round() as u8;
    let color = Variant::Color3uint8 {
        r: byte(color.r),
        g: byte(color.g),
        b: byte(color.b),
    };
    set(dom, target, class, "Color", color);
}

fn part(layer: &Layer, name: &str, dom: &mut WeakDom, parent: Ref) {
    let db = ReflectionDatabase::shared();
    let text = |key: &str| layer.settings.get(key).and_then(Value::as_str);
    let class = if text("mesh").is_some() {
        "MeshPart"
    } else {
        "Part"
    };
    let made = loose_part(dom, class, name, parent);
    if let Some(mesh) = text("mesh") {
        set(dom, made, class, "MeshId", Variant::String(mesh.to_owned()));
        if let Some(id) = text("texture") {
            set(
                dom,
                made,
                class,
                "TextureID",
                Variant::String(id.to_owned()),
            );
        }
    } else if let Some(shape) = db.enum_value("PartType", text("shape").unwrap_or("Block")) {
        set(dom, made, class, "Shape", Variant::Enum(shape));
    }
    for face in ["TopSurface", "BottomSurface"] {
        set(dom, made, class, face, Variant::Enum(0));
    }
    let material = text("material").unwrap_or("Neon");
    if let Some(material) = db.enum_value("Material", material) {
        set(dom, made, class, "Material", Variant::Enum(material));
    }
    // How it looks at the start, so the template shows what it is.
    let first = |read: fn(&Value) -> Result<track::Track, String>, key: &str| {
        let track = read(layer.settings.get(key)?).ok()?;
        track.keys.into_iter().next()?.value
    };
    if let Some(size) = first(|v| track::vectors(v, true), "size") {
        set(dom, made, class, "Size", vector(&size));
    }
    if let Some(color) = first(track::colors, "color") {
        paint(dom, made, class, &color);
    }
    carry(layer, dom, made, class);
}

fn loose_part(dom: &mut WeakDom, class: &str, name: &str, parent: Ref) -> Ref {
    let made = dom.new_instance(class, name, Some(parent));
    for (property, value) in LOOSE {
        set(dom, made, class, property, Variant::Bool(value));
    }
    let identity = CFrameData {
        position: Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    };
    set(dom, made, class, "CFrame", Variant::CFrame(identity));
    made
}

fn texture(dom: &mut WeakDom, target: Ref, class: &str, id: Option<&str>) {
    if let Some(id) = id {
        set(
            dom,
            target,
            class,
            "Texture",
            Variant::String(id.to_owned()),
        );
    }
}

/// The layer's `props`, already checked when the recipe was read.
fn carry(layer: &Layer, dom: &mut WeakDom, target: Ref, class: &str) {
    let Some(held) = layer.settings.get("props").and_then(Value::as_object) else {
        return;
    };
    for (name, value) in held {
        if let Ok(value) = props::read(class, name, value) {
            set(dom, target, class, name, value);
        }
    }
}
