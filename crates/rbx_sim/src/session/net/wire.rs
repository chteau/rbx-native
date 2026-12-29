//! Values and changes as bytes, and back. What comes in was written by a
//! stranger: every length is checked against the bytes that are left, tables
//! nest only so deep, and anything odd is an `Err`, never a panic.

use std::borrow::Cow;

use rbx_dom::rotation::IDENTITY;
use rbx_dom::{CFrameData, Properties, Ref, Variant, Vector3Data};
use rbx_lua::server::{Arg, Packet, Wire};
use rustc_hash::FxHashSet;

use super::shelf::Shelf;
use crate::animation::TrackOp;
use crate::remote::{read_variant, write_variant};
use crate::replay::format::{In, Out, R};
use crate::session::{Node, Snap};
use crate::sim::Placed;

/// Bodies smaller than this go as they are.
const SQUEEZE: usize = 256;

/// How deep tables in a remote's arguments nest.
const DEEP: usize = 48;

/// Property and class names are kept for good once seen
/// (`rbx_dom::PropName`), so a guest only takes so many of them.
const NAMES: usize = 8192;
const LONGEST_NAME: usize = 100;

/// Whole numbers under this go short.
const WHOLE: f64 = 281_474_976_710_656.0;

/// The tag of a [`Shelf`] text, past `write_variant`'s own.
const SHELVED: u8 = 64;

/// `body` as it travels: one byte saying whether it's compressed.
pub(super) fn pack(body: Out) -> Vec<u8> {
    if body.0.len() >= SQUEEZE {
        let small = lz4_flex::compress_prepend_size(&body.0);
        if small.len() < body.0.len() {
            let mut out = Vec::with_capacity(small.len() + 1);
            out.push(1);
            out.extend(small);
            return out;
        }
    }
    let mut out = Vec::with_capacity(body.0.len() + 1);
    out.push(0);
    out.extend(body.0);
    out
}

/// What [`pack`] packed, when it's at most `most` bytes. The size a message
/// claims is only believed as far as LZ4 could have squeezed it.
pub(super) fn unpack(bytes: &[u8], most: usize) -> R<Cow<'_, [u8]>> {
    match bytes {
        [0, body @ ..] if body.len() <= most => Ok(Cow::Borrowed(body)),
        [1, a, b, c, d, body @ ..] => {
            let size = u32::from_le_bytes([*a, *b, *c, *d]) as usize;
            if size > most || size > body.len().saturating_mul(255).saturating_add(64) {
                return Err("a message too big".into());
            }
            (lz4_flex::decompress(body, size))
                .map(Cow::Owned)
                .map_err(|_| "a message that doesn't unpack".into())
        }
        _ => Err("a message too big or empty".into()),
    }
}

/// The names one end has taken from the other.
#[derive(Default)]
pub(super) struct Names(FxHashSet<Box<str>>);

impl Names {
    fn check(&mut self, name: &str) -> R<()> {
        if self.0.contains(name) {
            return Ok(());
        }
        if name.len() > LONGEST_NAME || self.0.len() >= NAMES {
            return Err("too many names".into());
        }
        self.0.insert(name.into());
        Ok(())
    }
}

/// A message being read.
pub(super) struct Reader<'a> {
    pub r: In<'a>,
    pub shelf: &'a Shelf,
    pub names: &'a mut Names,
}

pub(super) fn write_ref(w: &mut Out, r: Ref) {
    w.u(r.value().into());
}

pub(super) fn read_ref(r: &mut In) -> R<Ref> {
    let n = u32::try_from(r.u()?).map_err(|_| "a bad instance")?;
    Ok(Ref::new(n))
}

pub(super) fn write_refs(w: &mut Out, refs: &[Ref]) {
    w.list(refs, |w, r| write_ref(w, *r));
}

pub(super) fn read_refs(r: &mut In) -> R<Vec<Ref>> {
    r.list(read_ref)
}

pub(super) fn write_value(w: &mut Out, shelf: &Shelf, value: &Variant) {
    if let Variant::String(text) = value {
        if let Some(at) = shelf.find(text) {
            w.0.push(SHELVED);
            w.u(at.into());
            return;
        }
    }
    write_variant(w, value);
}

impl Reader<'_> {
    /// The value of property `name`. A script's source that isn't on the
    /// shelf reads empty: a guest runs its own copy's scripts, no others.
    fn value(&mut self, name: &str) -> R<Variant> {
        if self.r.0.first() == Some(&SHELVED) {
            self.r.take(1)?;
            let at = self.r.u()?;
            let text = self.shelf.get(at).ok_or("a text this game lacks")?;
            return Ok(Variant::String(text.to_owned()));
        }
        let value = read_variant(&mut self.r)?;
        Ok(match name {
            "Source" => Variant::String(String::new()),
            _ => value,
        })
    }

    fn name(&mut self) -> R<String> {
        let name = self.r.s()?;
        self.names.check(&name)?;
        Ok(name)
    }

    pub(super) fn end(&self) -> R<()> {
        if self.r.0.is_empty() {
            Ok(())
        } else {
            Err("a message with something left over".into())
        }
    }

    pub(super) fn node(&mut self) -> R<Node> {
        let at = read_ref(&mut self.r)?;
        let class = self.name()?;
        let name = self.r.s()?;
        let parent = self.r.opt(read_ref)?;
        let count = self.r.n()?;
        let mut properties = Properties::new();
        for _ in 0..count {
            let key = self.name()?;
            let value = self.value(&key)?;
            properties.insert(key.into(), value);
        }
        Ok((at, class, name, parent, properties))
    }

    pub(super) fn nodes(&mut self) -> R<Vec<Node>> {
        let count = self.r.n()?;
        (0..count).map(|_| self.node()).collect()
    }

    pub(super) fn snap(&mut self) -> R<Snap> {
        Ok(match self.r.take(1)?[0] {
            0 => {
                let r = read_ref(&mut self.r)?;
                let name = self.name()?;
                let value = match self.r.b()? {
                    true => Some(self.value(&name)?),
                    false => None,
                };
                let character = self.r.opt(|r| r.opt(read_ref))?;
                Snap::Property {
                    r,
                    name,
                    value,
                    character,
                }
            }
            1 => Snap::Fleeting {
                r: read_ref(&mut self.r)?,
                class: self.name()?,
                name: self.r.s()?,
                parent: read_ref(&mut self.r)?,
            },
            2 => Snap::Leave(read_ref(&mut self.r)?),
            3 => Snap::Place {
                r: read_ref(&mut self.r)?,
                parent: self.r.opt(read_ref)?,
                nodes: match self.r.b()? {
                    true => Some(self.nodes()?),
                    false => None,
                },
            },
            4 => Snap::Removed(read_ref(&mut self.r)?),
            5 => Snap::Packet(read_packet(&mut self.r)?),
            6 => Snap::StreamIn {
                r: read_ref(&mut self.r)?,
                parent: self.r.opt(read_ref)?,
                nodes: self.nodes()?,
            },
            _ => return Err("an unknown change".into()),
        })
    }
}

pub(super) fn write_node(w: &mut Out, shelf: &Shelf, node: &Node) {
    let (at, class, name, parent, properties) = node;
    write_ref(w, *at);
    w.s(class);
    w.s(name);
    w.opt(*parent, write_ref);
    w.u(properties.len() as u64);
    for (key, value) in properties {
        w.s(key);
        write_value(w, shelf, value);
    }
}

fn write_nodes(w: &mut Out, shelf: &Shelf, nodes: &[Node]) {
    w.list(nodes, |w, node| write_node(w, shelf, node));
}

pub(super) fn write_snap(w: &mut Out, shelf: &Shelf, snap: &Snap) {
    match snap {
        Snap::Property {
            r,
            name,
            value,
            character,
        } => {
            w.0.push(0);
            write_ref(w, *r);
            w.s(name);
            w.opt(value.as_ref(), |w, v| write_value(w, shelf, v));
            w.opt(*character, |w, c| w.opt(c, write_ref));
        }
        Snap::Fleeting {
            r,
            class,
            name,
            parent,
        } => {
            w.0.push(1);
            write_ref(w, *r);
            w.s(class);
            w.s(name);
            write_ref(w, *parent);
        }
        Snap::Leave(r) => {
            w.0.push(2);
            write_ref(w, *r);
        }
        Snap::Place { r, parent, nodes } => {
            w.0.push(3);
            write_ref(w, *r);
            w.opt(*parent, write_ref);
            w.opt(nodes.as_deref(), |w, nodes| write_nodes(w, shelf, nodes));
        }
        Snap::Removed(r) => {
            w.0.push(4);
            write_ref(w, *r);
        }
        Snap::Packet(packet) => {
            w.0.push(5);
            write_packet(w, packet);
        }
        Snap::StreamIn { r, parent, nodes } => {
            w.0.push(6);
            write_ref(w, *r);
            w.opt(*parent, write_ref);
            write_nodes(w, shelf, nodes);
        }
    }
}

pub(super) fn write_packet(w: &mut Out, packet: &Packet) {
    match packet {
        Packet::Event {
            remote,
            args,
            unreliable,
        } => {
            w.0.push(if *unreliable { 1 } else { 0 });
            write_ref(w, *remote);
            write_args(w, args);
        }
        Packet::Invoke { remote, id, args } => {
            w.0.push(2);
            write_ref(w, *remote);
            w.u((*id).into());
            write_args(w, args);
        }
        Packet::Reply { id, result } => {
            w.0.push(3);
            w.u((*id).into());
            w.res(result, |w, args| write_args(w, args));
        }
        Packet::Chat {
            channel,
            text,
            id,
            source,
        } => {
            w.0.push(4);
            write_ref(w, *channel);
            w.s(text);
            w.s(id);
            w.opt(*source, write_ref);
        }
        Packet::Drag {
            phase,
            detector,
            part,
            numbers,
        } => {
            w.0.push(5);
            w.s(phase);
            write_ref(w, *detector);
            w.opt(*part, write_ref);
            w.list(numbers, |w, n| w.f64(*n));
        }
    }
}

fn id(r: &mut In) -> R<u32> {
    u32::try_from(r.u()?).map_err(|_| "a bad call number".into())
}

pub(super) fn read_packet(r: &mut In) -> R<Packet> {
    Ok(match r.take(1)?[0] {
        kind @ (0 | 1) => Packet::Event {
            remote: read_ref(r)?,
            args: read_args(r)?,
            unreliable: kind == 1,
        },
        2 => Packet::Invoke {
            remote: read_ref(r)?,
            id: id(r)?,
            args: read_args(r)?,
        },
        3 => Packet::Reply {
            id: id(r)?,
            result: r.res(read_args)?,
        },
        4 => Packet::Chat {
            channel: read_ref(r)?,
            text: r.s()?,
            id: r.s()?,
            source: r.opt(read_ref)?,
        },
        5 => Packet::Drag {
            phase: r.s()?,
            detector: read_ref(r)?,
            part: r.opt(read_ref)?,
            numbers: r.list(tame)?,
        },
        _ => return Err("an unknown packet".into()),
    })
}

fn write_args(w: &mut Out, args: &[Wire]) {
    w.list(args, |w, arg| write_wire(w, arg, 0));
}

fn read_args(r: &mut In) -> R<Vec<Wire>> {
    r.list(|r| read_wire(r, 0))
}

fn write_wire(w: &mut Out, value: &Wire, depth: usize) {
    match value {
        Wire::Nil => w.0.push(0),
        Wire::Bool(v) => w.0.push(1 + u8::from(*v)),
        Wire::Number(n) => {
            let whole = *n as i64;
            // Not -0, which a whole number can't say.
            if n.abs() < WHOLE && whole as f64 == *n && (whole != 0 || n.is_sign_positive()) {
                w.0.push(3);
                w.i(whole);
            } else {
                w.0.push(4);
                w.f64(*n);
            }
        }
        Wire::String(bytes) => {
            w.0.push(5);
            w.bytes(bytes);
        }
        Wire::Buffer(bytes) => {
            w.0.push(6);
            w.bytes(bytes);
        }
        Wire::Instance(r) => {
            w.0.push(7);
            write_ref(w, *r);
        }
        Wire::Enum {
            enum_name,
            item,
            value,
        } => {
            w.0.push(8);
            w.s(enum_name);
            w.s(item);
            w.u((*value).into());
        }
        Wire::Data(value, _) => {
            w.0.push(9);
            write_variant(w, value);
        }
        // Past what the other end would read: nothing, rather than a
        // message it refuses whole.
        Wire::Table(_) if depth >= DEEP => w.0.push(0),
        Wire::Table(entries) => {
            let array = (entries.iter().enumerate())
                .all(|(i, (key, _))| *key == Wire::Number((i + 1) as f64));
            w.0.push(if array { 10 } else { 11 });
            w.list(entries, |w, (key, value)| {
                if !array {
                    write_wire(w, key, depth + 1);
                }
                write_wire(w, value, depth + 1);
            });
        }
    }
}

fn read_wire(r: &mut In, depth: usize) -> R<Wire> {
    Ok(match r.take(1)?[0] {
        0 => Wire::Nil,
        1 => Wire::Bool(false),
        2 => Wire::Bool(true),
        3 => Wire::Number(r.i()? as f64),
        4 => Wire::Number(r.f64()?),
        5 => Wire::String(r.bytes()?),
        6 => Wire::Buffer(r.bytes()?),
        7 => Wire::Instance(read_ref(r)?),
        8 => Wire::Enum {
            enum_name: r.s()?,
            item: r.s()?,
            value: u32::try_from(r.u()?).map_err(|_| "a bad enum item")?,
        },
        9 => {
            let value = read_variant(r)?;
            let kind = datatype(&value).ok_or("a value remotes don't carry")?;
            Wire::Data(value, kind.to_owned())
        }
        10 | 11 if depth >= DEEP => return Err("tables too deep".into()),
        10 => {
            let count = r.n()?;
            let mut entries = Vec::new();
            for i in 0..count {
                let value = read_wire(r, depth + 1)?;
                entries.push((Wire::Number((i + 1) as f64), value));
            }
            Wire::Table(entries)
        }
        11 => Wire::Table(r.list(|r| Ok((read_wire(r, depth + 1)?, read_wire(r, depth + 1)?)))?),
        _ => return Err("an unknown value".into()),
    })
}

/// What `typeof` calls a datatype a remote carries.
fn datatype(value: &Variant) -> Option<&'static str> {
    Some(match value {
        Variant::Vector3(_) => "Vector3",
        Variant::Vector2(_) => "Vector2",
        Variant::CFrame(_) => "CFrame",
        Variant::Color3(_) => "Color3",
        Variant::UDim(_) => "UDim",
        Variant::UDim2(_) => "UDim2",
        Variant::NumberRange(_) => "NumberRange",
        Variant::BrickColor(_) => "BrickColor",
        Variant::NumberSequence(_) => "NumberSequence",
        Variant::ColorSequence(_) => "ColorSequence",
        Variant::Rect(_) => "Rect",
        Variant::PhysicalProperties(_) => "PhysicalProperties",
        Variant::Font(_) => "Font",
        _ => return None,
    })
}

pub(super) fn write_arg(w: &mut Out, arg: &Arg) {
    match arg {
        Arg::Nil => w.0.push(0),
        Arg::Bool(v) => w.0.push(1 + u8::from(*v)),
        Arg::Number(n) => {
            w.0.push(3);
            w.f64(*n);
        }
        Arg::String(text) => {
            w.0.push(4);
            w.s(text);
        }
        Arg::Instance(r) => {
            w.0.push(5);
            write_ref(w, *r);
        }
        Arg::Instances(refs) => {
            w.0.push(6);
            write_refs(w, refs);
        }
        Arg::Vector2(v) => {
            w.0.push(7);
            write_floats(w, v);
        }
        Arg::Vector3(v) => {
            w.0.push(8);
            write_floats(w, v);
        }
        Arg::Color3(v) => {
            w.0.push(9);
            write_floats(w, v);
        }
        Arg::BrickColor(n) => {
            w.0.push(10);
            w.u((*n).into());
        }
        Arg::Enum { enum_name, item } => {
            w.0.push(11);
            w.s(enum_name);
            w.s(item);
        }
        Arg::Table(entries) => {
            w.0.push(12);
            w.list(entries, |w, (key, value)| {
                w.s(key);
                write_arg(w, value);
            });
        }
        Arg::List(items) => {
            w.0.push(13);
            w.list(items, write_arg);
        }
    }
}

pub(super) fn read_arg(r: &mut In) -> R<Arg> {
    read_arg_at(r, 0)
}

fn read_arg_at(r: &mut In, depth: usize) -> R<Arg> {
    Ok(match r.take(1)?[0] {
        0 => Arg::Nil,
        1 => Arg::Bool(false),
        2 => Arg::Bool(true),
        3 => Arg::Number(tame(r)?),
        4 => Arg::String(r.s()?),
        5 => Arg::Instance(read_ref(r)?),
        6 => Arg::Instances(read_refs(r)?),
        7 => Arg::Vector2(tame_floats(r)?),
        8 => Arg::Vector3(tame_floats(r)?),
        9 => Arg::Color3(tame_floats(r)?),
        10 => Arg::BrickColor(u32::try_from(r.u()?).map_err(|_| "a bad colour")?),
        11 => Arg::Enum {
            enum_name: r.s()?,
            item: r.s()?,
        },
        12 | 13 if depth >= DEEP => return Err("tables too deep".into()),
        12 => Arg::Table(r.list(|r| Ok((r.s()?, read_arg_at(r, depth + 1)?)))?),
        13 => Arg::List(r.list(|r| read_arg_at(r, depth + 1))?),
        _ => return Err("an unknown argument".into()),
    })
}

fn write_floats(w: &mut Out, vs: &[f32]) {
    vs.iter().for_each(|v| w.f32(*v));
}

/// A number a peer's script gave: NaN and infinity read as zero, which no
/// call of ours minds.
fn tame(r: &mut In) -> R<f64> {
    let v = r.f64()?;
    Ok(if v.is_finite() { v } else { 0.0 })
}

fn tame_floats<const N: usize>(r: &mut In) -> R<[f32; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = r.f32()?;
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    Ok(out)
}

fn floats<const N: usize>(r: &mut In) -> R<[f32; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = r.f32()?;
        if !v.is_finite() {
            return Err("a number that isn't one".into());
        }
    }
    Ok(out)
}

pub(super) fn write_track(w: &mut Out, op: &TrackOp) {
    match op {
        TrackOp::Load {
            track,
            animator,
            animation,
            id,
        } => {
            w.0.push(0);
            write_ref(w, *track);
            write_ref(w, *animator);
            write_ref(w, *animation);
            w.s(id);
        }
        TrackOp::Call {
            track,
            method,
            args,
        } => {
            w.0.push(1);
            write_ref(w, *track);
            w.s(method);
            w.list(args, write_arg);
        }
        TrackOp::Write { track, key, value } => {
            w.0.push(2);
            write_ref(w, *track);
            w.s(key);
            write_arg(w, value);
        }
    }
}

pub(super) fn read_track(r: &mut In) -> R<TrackOp> {
    Ok(match r.take(1)?[0] {
        0 => TrackOp::Load {
            track: read_ref(r)?,
            animator: read_ref(r)?,
            animation: read_ref(r)?,
            id: r.s()?,
        },
        1 => TrackOp::Call {
            track: read_ref(r)?,
            method: r.s()?,
            args: r.list(read_arg)?,
        },
        2 => TrackOp::Write {
            track: read_ref(r)?,
            key: r.s()?,
            value: read_arg(r)?,
        },
        _ => return Err("an unknown animation change".into()),
    })
}

/// A pose at rest, turned nowhere, takes a byte for each it leaves out.
const TURNED: u8 = 1;
const MOVING: u8 = 2;
const SPINNING: u8 = 4;
/// The rotation is nine numbers: not one a quaternion says.
const SKEWED: u8 = 8;
/// Everything at full precision.
const EXACT: u8 = 16;

/// Velocities go in steps this small, or in full when they don't fit.
const LINEAR_STEP: f32 = 1.0 / 32.0;
const ANGULAR_STEP: f32 = 1.0 / 256.0;

/// Whether the other end would take `placed`: a pose physics blew up stays
/// home.
pub(super) fn sound(placed: &Placed) -> bool {
    let (p, l, a) = (placed.cframe.position, placed.linear, placed.angular);
    (placed.cframe.rotation.iter())
        .chain(&[p.x, p.y, p.z, l.x, l.y, l.z, a.x, a.y, a.z])
        .all(|v| v.is_finite())
}

/// `exact`: as the peer had it, for what Server Authority compares.
pub(super) fn write_placed(w: &mut Out, placed: &Placed, exact: bool) {
    let v3 = |w: &mut Out, v: Vector3Data| [v.x, v.y, v.z].iter().for_each(|v| w.f32(*v));
    let still = |v: Vector3Data| v.x == 0.0 && v.y == 0.0 && v.z == 0.0;
    let rotation = placed.cframe.rotation;
    let turn = (!exact).then(|| quaternion(&rotation)).flatten();
    let mut flags = 0;
    for (flag, on) in [
        (TURNED, rotation != IDENTITY),
        (MOVING, !still(placed.linear)),
        (SPINNING, !still(placed.angular)),
        (SKEWED, turn.is_none()),
        (EXACT, exact),
    ] {
        flags |= if on { flag } else { 0 };
    }
    write_ref(w, placed.part);
    w.0.push(flags);
    v3(w, placed.cframe.position);
    if flags & TURNED != 0 {
        match turn {
            Some(turn) => turn.iter().for_each(|v| w.0.extend(v.to_le_bytes())),
            None => rotation.iter().for_each(|v| w.f32(*v)),
        }
    }
    for (flag, v, step) in [
        (MOVING, placed.linear, LINEAR_STEP),
        (SPINNING, placed.angular, ANGULAR_STEP),
    ] {
        if flags & flag == 0 {
            continue;
        }
        if exact {
            v3(w, v);
            continue;
        }
        let steps = [v.x, v.y, v.z].map(|v| (v / step).round());
        let fits = steps.iter().all(|s| s.abs() < f32::from(i16::MAX));
        w.b(fits);
        if fits {
            (steps.iter()).for_each(|s| w.0.extend((*s as i16).to_le_bytes()));
        } else {
            v3(w, v);
        }
    }
}

pub(super) fn read_placed(r: &mut In) -> R<Placed> {
    let zero = Vector3Data {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let part = read_ref(r)?;
    let flags = r.take(1)?[0];
    let position = v3(r)?;
    let rotation = if flags & TURNED == 0 {
        IDENTITY
    } else if flags & (SKEWED | EXACT) != 0 {
        floats(r)?
    } else {
        let mut turn = [0i16; 4];
        for v in &mut turn {
            *v = short(r)?;
        }
        matrix(turn)
    };
    let mut speeds = [zero; 2];
    for (speed, (flag, step)) in
        (speeds.iter_mut()).zip([(MOVING, LINEAR_STEP), (SPINNING, ANGULAR_STEP)])
    {
        if flags & flag == 0 {
            continue;
        }
        *speed = if flags & EXACT == 0 && r.b()? {
            let [x, y, z] = [short(r)?, short(r)?, short(r)?];
            Vector3Data {
                x: f32::from(x) * step,
                y: f32::from(y) * step,
                z: f32::from(z) * step,
            }
        } else {
            v3(r)?
        };
    }
    let [linear, angular] = speeds;
    Ok(Placed {
        part,
        cframe: CFrameData { position, rotation },
        linear,
        angular,
    })
}

fn v3(r: &mut In) -> R<Vector3Data> {
    let [x, y, z] = floats(r)?;
    Ok(Vector3Data { x, y, z })
}

fn short(r: &mut In) -> R<i16> {
    let bytes = r.take(2)?;
    Ok(i16::from_le_bytes([bytes[0], bytes[1]]))
}

/// `m` (rows) as a quaternion `[w, x, y, z]` in shorts; `None` for one that
/// isn't a plain turn.
fn quaternion(m: &[f32; 9]) -> Option<[i16; 4]> {
    let [a, b, c, d, e, f, g, h, i] = m.map(f64::from);
    // The largest part comes from the diagonal, the rest from it: dividing
    // by a small one would lose the turn.
    let squares = [
        1.0 + a + e + i,
        1.0 + a - e - i,
        1.0 - a + e - i,
        1.0 - a - e + i,
    ];
    let most = (0..4).max_by(|x, y| squares[*x].total_cmp(&squares[*y]))?;
    let s = squares[most].max(0.0).sqrt() * 2.0;
    if !(s.is_finite() && s > 0.0) {
        return None;
    }
    let q = match most {
        0 => [s / 4.0, (h - f) / s, (c - g) / s, (d - b) / s],
        1 => [(h - f) / s, s / 4.0, (b + d) / s, (c + g) / s],
        2 => [(c - g) / s, (b + d) / s, s / 4.0, (f + h) / s],
        _ => [(d - b) / s, (c + g) / s, (f + h) / s, s / 4.0],
    };
    let packed = q.map(|v| (v * f64::from(i16::MAX)).round() as i16);
    let back = matrix(packed);
    (back.iter().zip(m).all(|(x, y)| (x - y).abs() < 1e-3)).then_some(packed)
}

/// The turn `q` says, whatever its length: a stranger's zeros are no turn.
fn matrix(q: [i16; 4]) -> [f32; 9] {
    let [w, x, y, z] = q.map(f64::from);
    let length = w * w + x * x + y * y + z * z;
    if length == 0.0 {
        return IDENTITY;
    }
    let s = 2.0 / length;
    [
        1.0 - s * (y * y + z * z),
        s * (x * y - z * w),
        s * (x * z + y * w),
        s * (x * y + z * w),
        1.0 - s * (x * x + z * z),
        s * (y * z - x * w),
        s * (x * z - y * w),
        s * (y * z + x * w),
        1.0 - s * (x * x + y * y),
    ]
    .map(|v| v as f32)
}
