//! The renderer's OpenGL path, checked without a GPU: built on a no-op
//! device that pretends to be an OpenGL one, every shader it compiles there
//! has to come out of naga's GLSL writer, which is what wgpu's GL backend
//! runs at pipeline creation.

use rbx_dom::WeakDom;

use super::*;
use crate::gpu::gl_tests::{gl_device, sources, write_glsl};

/// Glass and a `ForceField` (the blended surfaces that read the scene's
/// depth), a `SurfaceGui` canvas, a `CanvasGroup` and a `Highlight`: what
/// builds the pipelines a bare place leaves unbuilt.
const PLACE: &str = r#"<roblox version="4">
<Item class="Workspace" referent="W"><Properties><string name="Name">Workspace</string></Properties>
 <Item class="Part" referent="WALL"><Properties><string name="Name">Wall</string><bool name="Anchored">true</bool>
  <CoordinateFrame name="CFrame"><X>0</X><Y>6</Y><Z>0</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame>
  <Vector3 name="size"><X>12</X><Y>12</Y><Z>1</Z></Vector3></Properties>
  <Item class="SurfaceGui" referent="SIGN"><Properties><string name="Name">Sign</string><token name="Face">5</token></Properties>
   <Item class="Frame" referent="RED"><Properties><string name="Name">Red</string>
    <UDim2 name="Size"><XS>0.5</XS><XO>0</XO><YS>0.5</YS><YO>0</YO></UDim2>
    <float name="BackgroundTransparency">0.4</float></Properties></Item>
  </Item>
 </Item>
 <Item class="Part" referent="GLASS"><Properties><string name="Name">Glass</string><bool name="Anchored">true</bool>
  <CoordinateFrame name="CFrame"><X>0</X><Y>4</Y><Z>-6</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame>
  <Vector3 name="size"><X>6</X><Y>8</Y><Z>1</Z></Vector3><token name="Material">1568</token><float name="Transparency">0.5</float></Properties></Item>
 <Item class="Part" referent="FIELD"><Properties><string name="Name">Field</string><bool name="Anchored">true</bool>
  <CoordinateFrame name="CFrame"><X>8</X><Y>3</Y><Z>-3</Z><R00>1</R00><R01>0</R01><R02>0</R02><R10>0</R10><R11>1</R11><R12>0</R12><R20>0</R20><R21>0</R21><R22>1</R22></CoordinateFrame>
  <Vector3 name="size"><X>4</X><Y>6</Y><Z>4</Z></Vector3><token name="Material">1584</token></Properties>
  <Item class="Highlight" referent="HL"><Properties><string name="Name">Highlight</string></Properties></Item>
 </Item>
</Item>
<Item class="StarterGui" referent="SG"><Properties><string name="Name">StarterGui</string></Properties>
 <Item class="ScreenGui" referent="HUD"><Properties><string name="Name">Hud</string></Properties>
  <Item class="CanvasGroup" referent="GROUP"><Properties><string name="Name">Group</string><float name="GroupTransparency">0.3</float>
   <UDim2 name="Size"><XS>0</XS><XO>120</XO><YS>0</YS><YO>60</YO></UDim2></Properties>
   <Item class="Frame" referent="INNER"><Properties><string name="Name">Inner</string>
    <UDim2 name="Size"><XS>0</XS><XO>40</XO><YS>0</YS><YO>20</YO></UDim2></Properties></Item>
  </Item>
 </Item>
</Item>
</roblox>"#;

fn named(dom: &WeakDom, name: &str) -> Ref {
    let mut stack = dom.root_refs().to_vec();
    while let Some(at) = stack.pop() {
        let instance = dom.get(at).expect("in the tree");
        if instance.name() == name {
            return at;
        }
        stack.extend_from_slice(instance.children());
    }
    panic!("the place has no {name}")
}

#[test]
fn every_shader_the_gl_path_builds_writes_out_as_glsl() {
    let dom = rbx_xml::deserialize(PLACE).expect("the place parses");
    let (device, queue) = gl_device();
    let mut headless = Headless::build(
        &dom,
        Toggles {
            textures: false,
            materials: true,
            lights: true,
            clock_time: None,
            show_development_gui: false,
        },
        ReflectionDatabase::embedded(),
        View::default(),
        QualityLevel::MAX,
        Some(On::Given((device, queue))),
        false,
    )
    .expect("the no-op device builds anything");
    // The editor's cues build their pipelines on first use.
    let wall = named(&dom, "Wall");
    headless.set_selection(&[Selected::part(wall)]);
    headless.set_hover(vec![Selected::part(named(&dom, "Glass"))]);
    headless.set_lines(
        0,
        vec![Segment {
            from: Vec3::ZERO,
            to: Vec3::Y * 10.0,
            color: [1.0, 0.5, 0.0, 1.0],
            on_top: false,
            width: 2.0,
        }],
    );
    for _ in 0..2 {
        headless.render_frame(320, 180).expect("a frame queues");
    }

    let sources = sources();
    let mut entry_points = 0;
    let failures: Vec<String> = sources
        .iter()
        .filter_map(|source| match write_glsl(source) {
            Ok(count) => {
                entry_points += count;
                None
            }
            Err(err) => Some(err),
        })
        .collect();
    assert!(failures.is_empty(), "{failures:#?}");
    // Every surface, post, shadow, GUI and cue shader, not a handful.
    assert!(entry_points >= 60, "only {entry_points} entry points built");
    for (built, what) in [
        (
            "var scene_depth_texture: texture_2d<f32>;",
            "the blended surfaces",
        ),
        ("var scene_depth: texture_2d<f32>;", "the resolve"),
        ("var painted: texture_2d<f32>;", "the GUI twin conversion"),
        ("var depth: texture_2d<f32>;", "the depth copy"),
        ("encode_srgb(mapped.r)", "the encoding resolve"),
    ] {
        assert!(
            sources.iter().any(|source| source.contains(built)),
            "{what} never built"
        );
    }
}
