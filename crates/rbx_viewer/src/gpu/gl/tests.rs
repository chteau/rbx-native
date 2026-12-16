use std::collections::BTreeSet;
use std::sync::Mutex;

use super::float_depth_reads;

/// What sets a [`gl_device`] apart. wgpu-core numbers devices per instance,
/// so two no-op devices compare equal, but a device keeps the limits it was
/// asked for; the renderer never reads this one.
const GL_STRIDE: u32 = 2044;

/// A no-op device (no GPU needed) the renderer takes its OpenGL path on.
pub(crate) fn gl_device() -> (wgpu::Device, wgpu::Queue) {
    wgpu::Device::noop(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_vertex_buffer_array_stride: GL_STRIDE,
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(in crate::gpu) fn pretends_gl(device: &wgpu::Device) -> bool {
    device.limits().max_vertex_buffer_array_stride == GL_STRIDE
}

/// Every WGSL source `gpu::shader` compiled for a [`gl_device`], as the GL
/// backend gets it.
static SOURCES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(in crate::gpu) fn record(device: &wgpu::Device, source: &str) {
    if pretends_gl(device) {
        lock().insert(source.to_owned());
    }
}

/// What [`record`] kept.
pub(crate) fn sources() -> BTreeSet<String> {
    lock().clone()
}

fn lock() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    SOURCES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The oldest desktop GL the renderer asks for (see `vendor/wgpu-hal`), and
/// the version its GLSL is written for there.
const GLSL: naga::back::glsl::Version = naga::back::glsl::Version::Desktop(430);

/// Writes every entry point of `source` out as GLSL the way wgpu's OpenGL
/// backend does when it builds a pipeline, or says what stopped it.
pub(crate) fn write_glsl(source: &str) -> Result<usize, String> {
    use naga::back::glsl;
    let module = naga::front::wgsl::parse_str(source).map_err(|e| e.emit_to_string(source))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| e.emit_to_string(source))?;
    let options = glsl::Options {
        version: GLSL,
        writer_flags: glsl::WriterFlags::ADJUST_COORDINATE_SPACE
            | glsl::WriterFlags::TEXTURE_SHADOW_LOD,
        ..Default::default()
    };
    for entry in &module.entry_points {
        // Every `override` at its default: no pipeline sets one.
        let (module, info) = naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            Some((entry.stage, &entry.name)),
            &Default::default(),
        )
        .map_err(|e| format!("{}: {e}", entry.name))?;
        let pipeline = glsl::PipelineOptions {
            shader_stage: entry.stage,
            entry_point: entry.name.clone(),
            multiview: None,
        };
        let mut out = String::new();
        glsl::Writer::new(
            &mut out,
            &module,
            &info,
            &options,
            &pipeline,
            naga::proc::BoundsCheckPolicies::default(),
        )
        .and_then(|mut writer| writer.write())
        .map_err(|e| format!("{}: {e}", entry.name))?;
    }
    Ok(module.entry_points.len())
}

#[test]
fn naga_writes_no_glsl_for_a_loaded_depth_texture_and_does_once_it_is_a_float_one() {
    let source = "@group(0) @binding(0) var depth: texture_depth_2d;
@fragment
fn fs_main(@builtin(position) p: vec4<f32>) -> @location(0) f32 {
    return textureLoad(depth, vec2<i32>(p.xy), 0);
}";
    assert!(write_glsl(source).is_err());
    assert_eq!(write_glsl(&float_depth_reads(source)), Ok(1));
}

#[test]
fn a_loaded_depth_texture_becomes_a_float_one_and_a_compared_one_stays() {
    let source = "@group(0) @binding(0) var shadow: texture_depth_2d;
@group(0) @binding(1) var shadows: texture_depth_2d_array;
@group(1) @binding(0)
var scene_depth: texture_depth_2d;
fn read(p: vec2<i32>) -> f32 {
    return min(textureLoad(scene_depth, p, 0), textureLoad(scene_depth, vec2<i32>(p.x, (p.y)), 0));
}";
    let out = float_depth_reads(source);
    assert!(out.contains("var shadow: texture_depth_2d;"));
    assert!(out.contains("var shadows: texture_depth_2d_array;"));
    assert!(out.contains("var scene_depth: texture_2d<f32>;"));
    assert!(out.contains(
        "min(textureLoad(scene_depth, p, 0).x, textureLoad(scene_depth, vec2<i32>(p.x, (p.y)), 0).x)"
    ));
}

#[test]
fn a_multisampled_depth_texture_becomes_a_multisampled_float_one() {
    let source = "var d: texture_depth_multisampled_2d;
fn f() -> f32 { return textureLoad(d, vec2<i32>(0), 1); }";
    assert_eq!(
        float_depth_reads(source),
        "var d: texture_multisampled_2d<f32>;
fn f() -> f32 { return textureLoad(d, vec2<i32>(0), 1).x; }"
    );
}

#[test]
fn an_array_texture_gl_would_take_for_a_plain_or_cube_one_gets_a_layer_more() {
    let (gl, _) = gl_device();
    let (other, _) = wgpu::Device::noop(&wgpu::DeviceDescriptor::default());
    let layers = [1, 2, 5, 6, 12, 13];
    assert_eq!(
        layers.map(|n| super::array_layers(&gl, n)),
        [2, 2, 5, 7, 13, 13]
    );
    assert_eq!(layers.map(|n| super::array_layers(&other, n)), layers);
}
