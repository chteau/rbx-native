// `Terrain.Decoration`'s animated grass, concatenated after `atmosphere.wgsl`
// (bind group 0, `plastic`, `shade`) and `grass_cover.wgsl`.
//
// One small tapered blade mesh, instanced once per blade: the instance
// carries where it stands and four random bytes, and everything else (its
// height, its lean in the wind, its fade with distance) is worked out here.
// Roblox publishes nothing about its grass beyond `GrassLength` and
// `GlobalWind`; the size, the colour and the shade inside it are read off
// films of the real client, the sway is matched by eye.

@group(1) @binding(0) var<uniform> grass: GrassLook;

struct BladeVertex {
    // x: the side, -1 to 1 (0 at the tip); y: the height along the blade, 0 to 1.
    @location(0) corner: vec2<f32>,
}

struct BladeInstance {
    @location(1) root: vec3<f32>,
    // Yaw, height variation, sway offset, rank; each 0 to 1.
    @location(2) shape: vec4<f32>,
}

struct GrassOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec3<f32>,
    // The blade's own face; the fragment turns it to the eye.
    @location(1) face: vec3<f32>,
    // How much of the sun and of the sky the blades around leave.
    @location(2) cover: vec2<f32>,
}

const GRASS_TAU: f32 = 6.2831853;
// Root width in studs: Roblox's blades are broad spikes, not hair.
const GRASS_WIDTH: f32 = 0.5;
// How white a blade goes where it mirrors the sun, and how narrowly.
const GRASS_GLINT: f32 = 0.35;
const GRASS_GLINT_POWER: f32 = 60.0;
// The sun on a blade, for one unit of it on a face turned right to it: this
// much under a sun straight above, and more by this power of the sun's height
// the lower it gets. At 9 degrees the client's blades are lit twice as bright
// as a white wall facing the sun.
const GRASS_SUN: f32 = 0.46;
const GRASS_SUN_POWER: f32 = 0.65;
// The lowest sun that was filmed, as its height: under it nothing is added.
const GRASS_LOWEST_SUN: f32 = 0.15;
// How much of that hangs on the way the blade faces.
const GRASS_RELIEF: f32 = 0.6;
// The share of the sky's own light a blade gets: hardly any, it is lit by the
// ambient light and the sun.
const GRASS_SKY: f32 = 0.15;
// The white a blade shows from straight above, in squared colour. None is
// left along the ground.
const GRASS_SHEEN: f32 = 0.035;
// What the light in between the blades takes from the grass, in squared
// colour: the real client's are that much greener than their own tint.
const GRASS_GREEN: vec3<f32> = vec3<f32>(0.95, 1.05, 1.08);

@vertex
fn vs_main(vertex: BladeVertex, blade: BladeInstance) -> GrassOut {
    let distance = length(lighting.camera.xyz - blade.root);
    // A blade shrinks away just before its rank drops out of the density
    // wanted where it stands, so thinning with distance never pops.
    let grow = saturate((grass_density(grass, distance) - blade.shape.w) * 12.0);
    let height = grass.tint.w * mix(0.55, 1.0, blade.shape.y) * grow;
    let t = vertex.corner.y;

    let yaw = blade.shape.x * GRASS_TAU;
    let across = vec3<f32>(cos(yaw), 0.0, sin(yaw));
    let wind = vec3<f32>(grass.wind.x, 0.0, grass.wind.z);
    let phase = uniforms.viewport.z;
    let downwind = dot(blade.root.xz, wind.xz);
    // A slow gust rolling across the field and a quicker flutter of each
    // blade, both travelling downwind.
    let gust = 0.5 + 0.5 * sin(GRASS_TAU * (grass.params.z * phase - downwind / 70.0));
    let flutter = sin(GRASS_TAU * (grass.params.y * phase - downwind / 15.0 + blade.shape.z));
    let lean = grass.wind.w * (0.35 + 0.65 * gust) + 0.05 * flutter;
    // Each blade also rests leaning its own way, straight as a spike.
    let rest_angle = fract(blade.shape.z * 7.31) * GRASS_TAU;
    let rest = vec3<f32>(cos(rest_angle), 0.0, sin(rest_angle))
        * mix(0.1, 0.95, fract(blade.shape.z * 5.77));
    // Only the wind curves it over: the tip sweeps along an arc, keeping
    // roughly the blade's length.
    let bend = rest * t + wind * lean * t * t;
    let rise = t / sqrt(1.0 + dot(bend, bend) / max(t * t, 1e-4));

    // Fewer stand far off, and broader, so the carpet stays closed.
    let spread = 1.0 + distance / 150.0;
    let width = GRASS_WIDTH * spread * mix(0.7, 1.15, blade.shape.y) * (1.0 - t) * min(grow * 2.0, 1.0);
    let world = blade.root + across * (vertex.corner.x * width * 0.5)
        + (bend + vec3<f32>(0.0, rise, 0.0)) * height;

    var out: GrassOut;
    out.clip_position = uniforms.view_projection * vec4<f32>(world, 1.0);
    out.world_position = world;
    out.face = normalize(cross(across, bend + vec3<f32>(0.0, max(rise, 0.01), 0.0)));
    out.cover = grass_cover(grass, world.y - blade.root.y, distance);
    return out;
}

@fragment
fn fs_main(in: GrassOut) -> @location(0) vec4<f32> {
    // Thin and upright: in the real client the blades light up from either
    // side, the more the lower the sun, whichever way they stand. The normal
    // is the ground's, so what `shade` finds for the sun is its height, and
    // `hidden` makes that the light a blade gets.
    let light = normalize(lighting.sun_direction.xyz);
    let lamp = select(-light, light, light.y > 0.0);
    let face = select(-in.face, in.face, dot(in.face, lamp) > 0.0) / max(length(in.face), 1e-3);
    var surface = plastic(grass.tint.rgb, vec3<f32>(0.0, 1.0, 0.0), in.world_position, 0.0);
    // No sheen of the sky, which the real blades never show, against the light
    // least of all: only a blade that happens to mirror the sun goes pale.
    surface.gloss = 0.0;
    let to_eye = normalize(lighting.camera.xyz - in.world_position);
    let above = GRASS_SHEEN * to_eye.y * to_eye.y;
    surface.albedo = from_frame(sqrt(squared(surface.albedo) * GRASS_GREEN + vec3<f32>(above))) / FRAME_WHITE;
    let mirror = saturate(dot(face, normalize(lamp + to_eye))) * step(0.0, dot(face, to_eye));
    // A low sun lights the blades without one.
    let glint = pow(mirror, GRASS_GLINT_POWER) * smoothstep(0.2, 0.6, lamp.y);
    surface.albedo = mix(surface.albedo, vec3<f32>(1.0), glint * GRASS_GLINT);
    surface.spec_strength = 0.0;
    let height = max(lamp.y, GRASS_LOWEST_SUN);
    let relief = 1.0 + GRASS_RELIEF * (2.0 * saturate(dot(face, lamp)) - 1.0);
    let caught = GRASS_SUN * relief / (pow(height, GRASS_SUN_POWER) * height);
    // Clamped, as a sample outside the blade reads past its corners.
    let cover = saturate(in.cover);
    surface.hidden = 1.0 - vec3<f32>(cover.x * caught, cover.y, GRASS_SKY);
    return framed(vec4<f32>(shade(surface), 1.0));
}
