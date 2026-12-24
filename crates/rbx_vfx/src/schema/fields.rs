//! The settings of every kind of layer.

use super::{field, Field, Kind, Shape, LIGHTS, SHAPES};

const POSITION: Field = field(
    "position",
    Shape::VectorTrack,
    "where it is, in studs from the effect's origin",
);
const TURN: Field = field(
    "turn",
    Shape::VectorTrack,
    "its rotation in degrees (x, y, z)",
);
const PATH: Field = field(
    "path",
    Shape::Path,
    "movement added to position: {\"type\": orbit, spiral, pull, burst, sphere or scatter, \"radius\" (keys allowed), \"turns\", \"tilt\" (degrees, or [x, y, z] keys), \"arms\" of a spiral and how \"loose\" they are (0 to 1), \"arc\" degrees of an orbit, \"height\" of a scatter, \"ease\"}",
);

const FLICKER: Field = field(
    "flicker",
    Shape::Number(0.0, 1.0),
    "how unevenly it burns, 0 to 1",
);

const MIRROR: Field = field(
    "mirror",
    Shape::Number(-1000.0, 1000.0),
    "height of a mirror floor: a dim twin of everything shows under it",
);

const PARTICLES: &[Field] = &[
    field(
        "burst",
        Shape::Whole(0, 1000),
        "particles thrown out at the start",
    ),
    field(
        "rate",
        Shape::NumberTrack(0.0, 1000.0),
        "particles a second while it runs",
    ),
    field("texture", Shape::Text, "the particle's image, an asset id"),
    POSITION,
    TURN,
    field(
        "area",
        Shape::Vector,
        "the size of the box they come out of; leave out for a point",
    ),
    field(
        "count",
        Shape::Whole(1, 16),
        "how many emitters, spread along the path",
    ),
    PATH,
    field(
        "props",
        Shape::Props("ParticleEmitter"),
        "any other ParticleEmitter property",
    ),
];
const PART: &[Field] = &[
    field(
        "shape",
        Shape::Choice(SHAPES),
        "Block, Ball, Cylinder, Wedge or CornerWedge",
    ),
    field("mesh", Shape::Text, "a mesh asset id, instead of a shape"),
    field("texture", Shape::Text, "the mesh's texture, an asset id"),
    field("material", Shape::Text, "Neon unless said"),
    field(
        "count",
        Shape::Whole(1, 600),
        "how many copies, spread along the path",
    ),
    field(
        "stagger",
        Shape::Number(0.0, 30.0),
        "seconds the last copy starts after the first",
    ),
    field("size", Shape::SizeTrack, "in studs"),
    field(
        "vary",
        Shape::Number(0.0, 1.0),
        "how much the copies' sizes differ, 0 to 1",
    ),
    POSITION,
    TURN,
    field(
        "color",
        Shape::ColorTrack,
        "\"#rrggbb\" or [r, g, b] from 0 to 255",
    ),
    field(
        "transparency",
        Shape::NumberTrack(0.0, 1.0),
        "0 is solid, 1 gone",
    ),
    PATH,
    field(
        "aim",
        Shape::Flag,
        "point the part's length (z) where it is going",
    ),
    field(
        "along",
        Shape::Flag,
        "lay each copy's length (z) along the path's curve, so they join into a ring or an arc",
    ),
    field(
        "taper",
        Shape::Number(0.0, 1.0),
        "how much thinner the first and last copies are, for a crescent",
    ),
    field(
        "tumble",
        Shape::Number(-60.0, 60.0),
        "turns each copy makes on an axis of its own",
    ),
    field(
        "palette",
        Shape::Palette,
        "colours the copies share out, instead of `color`",
    ),
    MIRROR,
    field("props", Shape::Props("Part"), "any other part property"),
];
const BEAM: &[Field] = &[
    field("from", Shape::VectorTrack, "one end"),
    field("to", Shape::VectorTrack, "the other end"),
    field(
        "width",
        Shape::NumberTrack(0.0, 500.0),
        "in studs, at both ends",
    ),
    field(
        "transparency",
        Shape::NumberTrack(0.0, 1.0),
        "over its whole length",
    ),
    field(
        "count",
        Shape::Whole(1, 12),
        "how many bolts, the first to `to` and the rest near it",
    ),
    field(
        "jag",
        Shape::Number(0.0, 50.0),
        "how far a bolt strays, in studs: lightning that jumps twenty times a second",
    ),
    field(
        "segments",
        Shape::Whole(2, 24),
        "straight pieces in each bolt, 10 unless said",
    ),
    field(
        "spread",
        Shape::Number(0.0, 100.0),
        "how far from `to` the other bolts end",
    ),
    FLICKER,
    field("texture", Shape::Text, "an asset id"),
    field("props", Shape::Props("Beam"), "any other Beam property"),
];
const TRAIL: &[Field] = &[
    POSITION,
    PATH,
    field(
        "count",
        Shape::Whole(1, 100),
        "how many trails, spread along the path",
    ),
    field("width", Shape::Number(0.01, 100.0), "in studs"),
    field("texture", Shape::Text, "an asset id"),
    field("props", Shape::Props("Trail"), "any other Trail property"),
];
const LIGHT: &[Field] = &[
    field("class", Shape::Choice(LIGHTS), "PointLight or SpotLight"),
    POSITION,
    TURN,
    field(
        "color",
        Shape::ColorTrack,
        "\"#rrggbb\" or [r, g, b] from 0 to 255",
    ),
    field(
        "brightness",
        Shape::NumberTrack(0.0, 100.0),
        "1 is a lamp, 8 a flash",
    ),
    field("range", Shape::NumberTrack(0.0, 60.0), "in studs"),
    FLICKER,
    PATH,
    field(
        "props",
        Shape::Props("SpotLight"),
        "any other light property",
    ),
];
const SOUND: &[Field] = &[
    field("sound", Shape::Text, "an asset id"),
    POSITION,
    field("volume", Shape::NumberTrack(0.0, 10.0), "0.5 unless said"),
    field(
        "speed",
        Shape::NumberTrack(0.0, 20.0),
        "playback speed, which is also its pitch",
    ),
    field("props", Shape::Props("Sound"), "any other Sound property"),
];
const CAMERA: &[Field] = &[
    field(
        "from",
        Shape::VectorTrack,
        "where the camera stands; leave out to only shake the player's own",
    ),
    field("look_at", Shape::VectorTrack, "the point it faces"),
    field(
        "fov",
        Shape::NumberTrack(1.0, 120.0),
        "field of view in degrees",
    ),
    field("roll", Shape::NumberTrack(-180.0, 180.0), "tilt in degrees"),
    field(
        "shake",
        Shape::NumberTrack(0.0, 10.0),
        "in degrees; 1.5 is a big blast",
    ),
];
const LIGHTING: &[Field] = &[
    field(
        "lighting",
        Shape::PropTracks("Lighting"),
        "tracks of Lighting's own properties; null is what the place had",
    ),
    field(
        "grade",
        Shape::PropTracks("ColorCorrectionEffect"),
        "tracks of a ColorCorrectionEffect of its own",
    ),
    field(
        "bloom",
        Shape::PropTracks("BloomEffect"),
        "tracks of a BloomEffect of its own",
    ),
];
const FIGURE: &[Field] = &[
    POSITION,
    TURN,
    field(
        "scale",
        Shape::NumberTrack(0.05, 50.0),
        "1 is as tall as a player",
    ),
    field(
        "pose",
        Shape::Pose,
        "[x, y, z] degrees by limb, keys over one cycle: torso, head, left_arm, right_arm, left_leg, right_leg; bob is studs",
    ),
    field(
        "cycles",
        Shape::Number(0.01, 200.0),
        "how many times the pose runs over the layer",
    ),
    field(
        "smear",
        Shape::Number(0.0, 4.0),
        "how long fast arms and legs are drawn out, 1 is a cartoon's",
    ),
    field("skin", Shape::Color, "head and arms"),
    field("shirt", Shape::Color, "torso"),
    field("trousers", Shape::Color, "legs"),
    field("material", Shape::Text, "SmoothPlastic unless said"),
    field(
        "outline",
        Shape::Color,
        "a bright rim round the whole body",
    ),
    MIRROR,
    field(
        "transparency",
        Shape::NumberTrack(0.0, 1.0),
        "0 is solid, 1 gone",
    ),
];

pub(super) fn of(kind: Kind) -> &'static [Field] {
    match kind {
        Kind::Particles => PARTICLES,
        Kind::Part => PART,
        Kind::Beam => BEAM,
        Kind::Trail => TRAIL,
        Kind::Light => LIGHT,
        Kind::Sound => SOUND,
        Kind::Camera => CAMERA,
        Kind::Lighting => LIGHTING,
        Kind::Figure => FIGURE,
    }
}
