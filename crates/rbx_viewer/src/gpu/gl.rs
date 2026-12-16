//! What the OpenGL backend needs done differently: the only backend old
//! GPUs without Vulkan (NVIDIA Fermi, say) have.
//!
//! wgpu hands out an adapter's downlevel flags but not a device's, so these
//! go by the device's backend, each naming the flag or gap it stands for.

/// Whether `device` draws through wgpu's OpenGL backend.
fn on_gl(device: &wgpu::Device) -> bool {
    #[cfg(test)]
    if tests::pretends_gl(device) {
        return true;
    }
    device.adapter_info().backend == wgpu::Backend::Gl
}

/// Whether frames are drawn multisampled where the quality level asks. Not
/// on OpenGL: with four samples the whole frame came out black, without one
/// error, on both NVIDIA's driver and Mesa's radeonsi.
pub(crate) fn multisamples(device: &wgpu::Device) -> bool {
    !on_gl(device)
}

/// Whether depth buffers are read as plain floats. naga's GLSL writer has no
/// `textureLoad` of a depth texture, and no downlevel flag says so, so it
/// goes by backend. WebGPU lets a `Depth32Float` view be bound as an
/// unfilterable float texture, which GLSL reads with `texelFetch` like any
/// other.
pub(crate) fn reads_depth_as_float(device: &wgpu::Device) -> bool {
    on_gl(device)
}

/// The sample type a depth buffer read with `textureLoad` is bound as, to
/// match [`float_depth_reads`].
pub(crate) fn depth_read_sample_type(device: &wgpu::Device) -> wgpu::TextureSampleType {
    if reads_depth_as_float(device) {
        wgpu::TextureSampleType::Float { filterable: false }
    } else {
        wgpu::TextureSampleType::Depth
    }
}

/// Whether a texture can be viewed as another format than its own, its
/// non-sRGB twin say. wgpu's OpenGL backend never can (it has no
/// `DownlevelFlags::VIEW_FORMATS`).
pub(crate) fn views_other_formats(device: &wgpu::Device) -> bool {
    !on_gl(device)
}

/// How many layers a 2D array texture of `layers` is allocated with. wgpu's
/// OpenGL backend fixes a texture's target when it is created, guessing it
/// from the layer count alone: one layer is a plain 2D texture and a square
/// multiple of six a cube (array), and an array view of either samples
/// nothing. Elsewhere it is `layers` as asked.
pub(crate) fn array_layers(device: &wgpu::Device, layers: u32) -> u32 {
    if !on_gl(device) {
        return layers;
    }
    match layers {
        0 | 1 => 2,
        n if n % 6 == 0 => n + 1,
        n => n,
    }
}

/// Whether a shader can read the depth buffer in a pass that holds it as a
/// read-only attachment. wgpu's OpenGL backend has no read-only attachment
/// (`DownlevelFlags::READ_ONLY_DEPTH_STENCIL`), so the depth is copied out
/// there instead (see `renderer::scene_depth::copy`).
pub(crate) fn reads_attached_depth(device: &wgpu::Device) -> bool {
    !on_gl(device)
}

const DEPTH_TYPES: [(&str, &str); 2] = [
    (
        "texture_depth_multisampled_2d",
        "texture_multisampled_2d<f32>",
    ),
    ("texture_depth_2d", "texture_2d<f32>"),
];

/// `source` with every depth texture it `textureLoad`s declared as a float
/// texture instead, each load taking the `.x` its depth was. Depth textures
/// only sampled with a comparison (the shadow maps) are left as they are:
/// GLSL has those.
pub(crate) fn float_depth_reads(source: &str) -> String {
    let mut out = source.to_owned();
    for (depth, float) in DEPTH_TYPES {
        for name in declared(&out, depth) {
            let load = format!("textureLoad({name},");
            if !out.contains(&load) {
                continue;
            }
            out = out.replace(&format!("{name}: {depth};"), &format!("{name}: {float};"));
            out = component_after_calls(&out, &load);
        }
    }
    out
}

/// The names of the variables declared as `ty` exactly (not a longer type
/// it begins, `texture_depth_2d_array` for `texture_depth_2d`).
fn declared(source: &str, ty: &str) -> Vec<String> {
    let declaration = format!(": {ty};");
    source
        .match_indices(&declaration)
        .filter_map(|(at, _)| {
            let before = &source[..at];
            let start = before
                .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
                .map_or(0, |i| i + 1);
            let name = &before[start..];
            before[..start]
                .trim_end()
                .ends_with("var")
                .then(|| name.to_owned())
        })
        .collect()
}

/// `source` with `.x` after the closing parenthesis of every call that
/// starts with `call`.
fn component_after_calls(source: &str, call: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find(call) {
        let open = at + call.find('(').unwrap_or(0);
        let mut depth = 0usize;
        let close = rest[open..]
            .char_indices()
            .find_map(|(i, c)| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(open + i)
            })
            .unwrap_or(rest.len() - 1);
        out.push_str(&rest[..=close]);
        out.push_str(".x");
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The X display the OpenGL backend opens its EGL display on, where there is
/// one. Without a display wgpu takes EGL's Mesa-only surfaceless platform,
/// which an NVIDIA driver without it (390 for one) cannot answer, so glvnd
/// hands it to Mesa and the GPU is never found: llvmpipe draws instead, or
/// nothing does. X11 is a platform every EGL vendor has, and the one the
/// `rbxview` window presents to.
#[cfg(all(unix, not(target_os = "macos"), not(target_arch = "wasm32")))]
pub(super) fn x11_display() -> Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>> {
    #[derive(Debug)]
    struct DefaultX11;
    impl wgpu::rwh::HasDisplayHandle for DefaultX11 {
        fn display_handle(&self) -> Result<wgpu::rwh::DisplayHandle<'_>, wgpu::rwh::HandleError> {
            // No connection of our own: EGL opens `DISPLAY` itself.
            let handle = wgpu::rwh::XlibDisplayHandle::new(None, 0);
            // SAFETY: the handle holds no pointer.
            Ok(unsafe { wgpu::rwh::DisplayHandle::borrow_raw(handle.into()) })
        }
    }
    std::env::var_os("DISPLAY")
        .filter(|display| !display.is_empty())
        .map(|_| Box::new(DefaultX11) as Box<dyn wgpu::wgt::WgpuHasDisplayHandle>)
}

#[cfg(test)]
pub(crate) mod tests;
