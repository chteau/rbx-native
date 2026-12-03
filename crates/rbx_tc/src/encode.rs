//! Items this client sends: property changes, new instances, deletes and
//! reparents, framed as `0x83 <item>* 0x00`. Layouts follow the server's own
//! items, which share the decoder's readers; the rules about ordering and
//! groups were found on the live server (a wrong item closes the session with
//! code 0x104).

use crate::{handshake::put_varint, schema::Schema, value::Value, Result};
use blake2::{
    digest::{Update, VariableOutput},
    Blake2bVar,
};
use std::collections::HashSet;

/// Shared-string hashes whose contents this connection already sent: the
/// contents go on the wire only with the first item that uses a hash.
pub type SharedSent = HashSet<[u8; 16]>;

/// The hash a shared string goes by on the wire.
pub fn shared_hash(bytes: &[u8]) -> [u8; 16] {
    let mut h = [0; 16];
    let mut b = Blake2bVar::new(16).expect("16 is a valid length");
    b.update(bytes);
    b.finalize_variable(&mut h).expect("buffer matches");
    h
}

pub fn zigzag(v: i64) -> u64 {
    (v << 1 ^ v >> 63) as u64
}

pub fn put_ref(out: &mut Vec<u8>, id: u64) {
    put_varint(out, if id <= u32::MAX as u64 { 1 } else { id >> 32 });
    out.extend_from_slice(&(id as u32).to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &[u8]) {
    put_varint(out, s.len() as u64);
    out.extend_from_slice(s);
}

/// A ContentId: the longest known prefix by index, then a numeric id or text.
fn put_content(out: &mut Vec<u8>, s: &Schema, uri: &str, prefixed: bool) {
    if !prefixed {
        return put_str(out, uri.as_bytes());
    }
    for idx in (1..s.content_prefixes.len().min(128)).rev() {
        let p = &s.content_prefixes[idx];
        if let Some(rest) = uri.strip_prefix(p.as_str()).filter(|_| !p.is_empty()) {
            if let Some(id) = rest
                .parse::<i64>()
                .ok()
                .filter(|_| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            {
                out.push((idx as u8) << 1 | 1);
                put_varint(out, zigzag(id));
            } else {
                out.push((idx as u8) << 1);
                put_str(out, rest.as_bytes());
            }
            return;
        }
    }
    out.push(0);
    put_str(out, uri.as_bytes());
}

fn rotation_id(rot: &[f32; 9]) -> Option<u8> {
    let snapped = rot.map(|v| {
        if (v - v.round()).abs() < 1e-4 {
            v.round()
        } else {
            v
        }
    });
    rbx_dom::rotation::basic_rotation_id(&snapped)
}

/// Smallest-three packing: the largest component is dropped, the other three
/// kept as 15-bit values, and its index goes in the top two bits.
fn put_packed_rotation(out: &mut Vec<u8>, rot: &[f32; 9]) {
    let [m00, m01, m02, m10, m11, m12, m20, m21, m22] = *rot;
    let t = m00 + m11 + m22;
    let mut q = if t > 0.0 {
        let s = (t + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    let n = q
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        .sqrt()
        .max(f32::EPSILON);
    q = q.map(|v| v / n);
    let big = (0..4)
        .max_by(|&a, &b| q[a].abs().total_cmp(&q[b].abs()))
        .unwrap_or(3);
    if q[big] < 0.0 {
        q = q.map(|v| -v);
    }
    let field = |v: f32| {
        ((v / std::f32::consts::FRAC_1_SQRT_2 * 16383.0)
            .round()
            .clamp(-16383.0, 16383.0) as i32 as u32)
            & 0x7fff
    };
    let o = [[1, 2, 3], [0, 2, 3], [0, 1, 3], [0, 1, 2]][big];
    let a = field(q[o[0]]) as u16;
    let b = (big as u32) << 30 | field(q[o[1]]) << 15 | field(q[o[2]]);
    out.extend_from_slice(&a.to_le_bytes());
    out.extend_from_slice(&b.to_le_bytes());
}

fn put_f32s(out: &mut Vec<u8>, v: &[f32]) {
    for f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
}

fn put_tagged(out: &mut Vec<u8>, s: &Schema, v: &Value) -> Result<()> {
    let ty = match v {
        Value::String(_) => 0x02,
        Value::Binary(_) => 0x08,
        Value::Bool(_) => 0x09,
        Value::Int(_) => 0x0a,
        Value::Float32(_) => 0x0b,
        Value::Float64(_) => 0x0c,
        Value::Color3(_) => 0x13,
        Value::Ref(_) => 0x1c,
        Value::Vector2(_) => 0x15,
        Value::Vector3(_) => 0x16,
        Value::EnumItem { index, value } => {
            out.push(0x07);
            out.extend_from_slice(&index.to_le_bytes());
            put_varint(out, u64::from(*value));
            return Ok(());
        }
        Value::Raw { ty: 3, .. } => {
            out.push(0);
            return Ok(());
        }
        _ => return Err("container element without a wire type".into()),
    };
    out.push(ty);
    put_value(out, s, ty, v, false)
}

/// One value as wire type `ty`.
pub fn put_value(out: &mut Vec<u8>, s: &Schema, ty: u8, v: &Value, prefixed: bool) -> Result<()> {
    match (ty, v) {
        (0x03, Value::Raw { bytes, .. }) if bytes.is_empty() => {}
        (0x09, Value::Bool(b)) => out.push(u8::from(*b)),
        (0x0a, Value::Int(i)) | (0x2c, Value::Int(i)) => put_varint(out, zigzag(*i)),
        (0x22, Value::Int(i)) => put_varint(out, u64::try_from(*i).map_err(|_| "unsigned range")?),
        (0x07, Value::Enum(e)) | (0x07, Value::EnumItem { value: e, .. }) => {
            put_varint(out, u64::from(*e))
        }
        (0x0b, Value::Float32(f)) => out.extend_from_slice(&f.to_le_bytes()),
        (0x0b, Value::Float64(f)) => out.extend_from_slice(&(*f as f32).to_le_bytes()),
        (0x0c, Value::Float64(f)) => out.extend_from_slice(&f.to_le_bytes()),
        (0x0c, Value::Float32(f)) => out.extend_from_slice(&f64::from(*f).to_le_bytes()),
        (0x02, Value::String(t)) => put_str(out, t.as_bytes()),
        (0x02, Value::Binary(b)) | (0x08, Value::Binary(b)) => put_str(out, b),
        (0x08, Value::String(t)) => put_str(out, t.as_bytes()),
        (0x21, Value::String(t)) => put_content(out, s, t, prefixed),
        (0x3d, Value::String(t)) if t.is_empty() => out.push(0),
        (0x3d, Value::String(t)) => {
            out.push(1);
            put_content(out, s, t, prefixed);
        }
        (0x31, Value::String(t)) => match s.names.iter().position(|n| n == t) {
            Some(i) if i < 0x7f => out.push(0x80 | i as u8),
            Some(i) => {
                out.push(0xff);
                put_varint(out, (i - 0x7f) as u64);
            }
            None if t.len() < 0x7f => {
                out.push(t.len() as u8);
                out.extend_from_slice(t.as_bytes());
            }
            None => {
                out.push(0x7f);
                put_str(out, t.as_bytes());
            }
        },
        (0x13, Value::Color3(c)) => put_f32s(out, c),
        (0x13, Value::Color3u8(c)) => put_f32s(out, &c.map(|b| f32::from(b) / 255.0)),
        (0x14, Value::Color3u8(c)) => out.extend_from_slice(c),
        (0x14, Value::Color3(c)) => {
            out.extend(c.map(|f| (f.clamp(0.0, 1.0) * 255.0).round() as u8))
        }
        (0x15, Value::Vector2(v)) => put_f32s(out, v),
        (0x16, Value::Vector3(v)) => put_f32s(out, v),
        (0x1a, Value::CFrame { pos, rot }) => {
            put_f32s(out, pos);
            out.push(0);
            put_f32s(out, rot);
        }
        (0x1b, Value::CFrame { pos, rot }) => {
            put_f32s(out, pos);
            match rotation_id(rot) {
                Some(id) => out.push(id),
                None => {
                    out.push(0);
                    put_packed_rotation(out, rot);
                }
            }
        }
        (0x33, Value::CFrame { pos, rot }) => {
            match rotation_id(rot) {
                Some(id) => out.push(0x80 | id),
                None => {
                    out.push(0x80);
                    put_packed_rotation(out, rot);
                }
            }
            put_f32s(out, pos);
        }
        (0x1c | 0x45, Value::Ref(Some(id))) => put_ref(out, *id),
        (0x1c | 0x45, Value::Ref(None)) => out.push(0),
        (0x06 | 0x2e | 0x2f, Value::Shared(h)) => out.extend_from_slice(h),
        (0x06 | 0x2e | 0x2f, Value::String(t)) => out.extend_from_slice(&shared_hash(t.as_bytes())),
        (0x06 | 0x2e | 0x2f, Value::Binary(b)) => out.extend_from_slice(&shared_hash(b)),
        (0x38, Value::Binary(b)) => {
            put_varint(out, 0);
            put_varint(out, b.len() as u64);
            out.extend_from_slice(b);
        }
        (0x1d | 0x1e, Value::Array(a)) => {
            put_varint(out, a.len() as u64);
            for v in a {
                put_tagged(out, s, v)?;
            }
        }
        (0x1f | 0x20, Value::Dict(d)) => {
            put_varint(out, d.len() as u64);
            for (k, v) in d {
                put_str(out, k.as_bytes());
                put_tagged(out, s, v)?;
            }
        }
        // Opaque values go back exactly as they were read.
        (_, Value::Raw { bytes, .. }) => out.extend_from_slice(bytes),
        _ => return Err(format!("no wire form for {v:?} as type {ty:#x}")),
    }
    Ok(())
}

/// The text a shared-string value stands for, to send once per hash.
fn shared_body(v: &Value) -> Option<([u8; 16], Vec<u8>)> {
    match v {
        Value::String(t) => Some((shared_hash(t.as_bytes()), t.clone().into_bytes())),
        Value::Binary(b) => Some((shared_hash(b), b.clone())),
        _ => None,
    }
}

fn append_shared(out: &mut Vec<u8>, ty: u8, v: &Value, sent: &mut SharedSent) {
    if matches!(ty, 0x06 | 0x2e | 0x2f) {
        if let Some((h, body)) = shared_body(v) {
            if sent.insert(h) {
                out.extend_from_slice(&h);
                out.push(0);
                put_str(out, &body);
            }
        }
    }
}

fn find_prop(s: &Schema, class: &str, name: &str) -> Option<(usize, u8)> {
    s.global_props
        .iter()
        .enumerate()
        .find_map(|(g, &(ci, pi))| {
            let c = &s.classes[usize::from(ci)];
            let p = &c.props[usize::from(pi)];
            (c.name == class && p.name == name).then_some((g, p.ty))
        })
}

/// Properties a create left out: `(name, reason)`.
pub type Skipped = Vec<(String, String)>;

/// Wraps encoded items as one message.
pub fn frame(items: &[Vec<u8>]) -> Vec<u8> {
    let mut m = vec![0x83];
    items.iter().for_each(|i| m.extend_from_slice(i));
    m.push(0);
    m
}

pub fn change(
    s: &Schema,
    id: u64,
    class: &str,
    prop: &str,
    v: &Value,
    sent: &mut SharedSent,
) -> Result<Vec<u8>> {
    let (g, ty) = find_prop(s, class, prop)
        .ok_or_else(|| format!("{class}.{prop} is not replicated by this server"))?;
    let mut out = vec![0x03];
    put_ref(&mut out, id);
    out.extend_from_slice(
        &u16::try_from(g)
            .map_err(|_| "property index range")?
            .to_le_bytes(),
    );
    out.push(0);
    put_value(&mut out, s, ty, v, true)?;
    append_shared(&mut out, ty, v, sent);
    Ok(out)
}

/// A remote event fired on instance `id` (`Class.Event`), its arguments
/// written as the schema types them.
pub fn event(s: &Schema, id: u64, class: &str, name: &str, args: &[Value]) -> Result<Vec<u8>> {
    let (g, ev) = s
        .global_events
        .iter()
        .enumerate()
        .find_map(|(g, &(ci, ei))| {
            let c = &s.classes[usize::from(ci)];
            let e = &c.events[usize::from(ei)];
            (c.name == class && e.name == name).then_some((g, e))
        })
        .ok_or_else(|| format!("{class}.{name} is not an event of this server"))?;
    if ev.args.len() != args.len() {
        return Err(format!("{class}.{name} takes {} arguments", ev.args.len()));
    }
    let mut out = vec![0x07];
    put_ref(&mut out, id);
    out.extend_from_slice(
        &u16::try_from(g)
            .map_err(|_| "event index range")?
            .to_le_bytes(),
    );
    for (&ty, v) in ev.args.iter().zip(args) {
        put_value(&mut out, s, ty, v, true)?;
    }
    Ok(out)
}

pub fn delete(id: u64) -> Vec<u8> {
    let mut out = vec![0x01];
    put_ref(&mut out, id);
    out
}

/// The parent is a reserved property after every ordinary one; 0 means nil.
pub fn reparent(s: &Schema, id: u64, parent: u64) -> Result<Vec<u8>> {
    let mut out = vec![0x03];
    put_ref(&mut out, id);
    out.extend_from_slice(
        &u16::try_from(s.global_props.len())
            .map_err(|_| "descriptor range")?
            .to_le_bytes(),
    );
    out.push(0);
    if parent == 0 {
        out.push(0);
    } else {
        put_ref(&mut out, parent);
    }
    Ok(out)
}

/// A new instance. Properties without a wire form are returned as skipped
/// `(name, reason)`; the instance is still created with the rest. Reference
/// properties are left out (send them as changes afterwards: one inside a new
/// object closes the session).
pub fn create(
    s: &Schema,
    id: u64,
    class: &str,
    parent: u64,
    props: &[(String, Value)],
    sent: &mut SharedSent,
) -> Result<(Vec<u8>, Skipped)> {
    let (ci, cls) = s
        .classes
        .iter()
        .enumerate()
        .find(|(_, c)| c.name == class)
        .ok_or_else(|| format!("class {class} is not replicated by this server"))?;
    let mut skipped = Vec::new();
    let mut enc: Vec<(u8, u8, &Value)> = Vec::new();
    for (name, v) in props {
        let Some((pi, p)) = cls.props.iter().enumerate().find(|(_, p)| &p.name == name) else {
            skipped.push((
                name.clone(),
                format!("{class}.{name} is not replicated by this server"),
            ));
            continue;
        };
        if pi >= 255 || p.ty == 0x1c {
            skipped.push((name.clone(), "sent as a change after the create".into()));
            continue;
        }
        if let Err(e) = put_value(&mut Vec::new(), s, p.ty, v, false) {
            skipped.push((name.clone(), e));
            continue;
        }
        enc.push((pi as u8, p.ty, v));
    }
    // Ascending schema index inside each group, or the server closes us.
    enc.sort_by_key(|e| e.0);
    enc.dedup_by_key(|e| e.0);
    let first = |ty: u8| matches!(ty, 0x03 | 0x06 | 0x1c | 0x21 | 0x22 | 0x2f | 0x45);
    let mut out = vec![0x02];
    put_ref(&mut out, id);
    out.extend_from_slice(&(ci as u16).to_le_bytes());
    for group in [true, false] {
        for (pi, ty, v) in enc.iter().filter(|e| first(e.1) == group) {
            out.push(*pi);
            put_value(&mut out, s, *ty, v, false)?;
        }
        out.push(0xff);
    }
    for (_, ty, v) in enc
        .iter()
        .filter(|e| first(e.1))
        .chain(enc.iter().filter(|e| !first(e.1)))
    {
        append_shared(&mut out, *ty, v, sent);
    }
    if parent == 0 {
        out.push(0);
    } else {
        put_ref(&mut out, parent);
    }
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{Decoder, Item};

    fn decoder() -> Option<Decoder> {
        let dir = std::env::var("RBX_TC_CAPTURE_DIR").ok()?;
        let log = std::fs::read_to_string(format!("{dir}/relay.txt")).unwrap();
        let hex = log
            .lines()
            .find(|l| {
                l.contains("S>C MSG 4 [0, 0, 0, 1]")
                    && l.rsplit(' ').next().is_some_and(|h| h.starts_with("97"))
            })?
            .rsplit(' ')
            .next()?;
        let m: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let mut d = Decoder::default();
        d.message(&m).unwrap();
        Some(d)
    }

    #[test]
    fn a_list_of_instances_is_tagged_like_studios() {
        let mut out = Vec::new();
        let list = Value::Array(vec![Value::Ref(Some(0x6450))]);
        put_value(&mut out, &Schema::default(), 0x1d, &list, false).unwrap();
        // What Studio sent for a selection of one: count, tag, reference.
        assert_eq!(out, [0x01, 0x1c, 0x01, 0x50, 0x64, 0x00, 0x00]);
    }

    #[test]
    fn items_survive_the_wire() {
        let Some(mut d) = decoder() else { return };
        let s = d.schema.clone().unwrap();
        let mut sent = SharedSent::new();
        let props = vec![
            ("Anchored".to_string(), Value::Bool(true)),
            ("size".to_string(), Value::Vector3([3.0, 4.0, 5.0])),
            ("Color3uint8".to_string(), Value::Color3u8([10, 200, 30])),
            ("Name".to_string(), Value::String("TCProbe".into())),
            (
                "CFrame".to_string(),
                Value::CFrame {
                    pos: [0.0, 12.0, 0.0],
                    rot: rbx_dom::rotation::IDENTITY,
                },
            ),
        ];
        let (new, skipped) = create(&s, 77, "Part", 0, &props, &mut sent).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        let ch = change(
            &s,
            77,
            "Part",
            "Transparency",
            &Value::Float32(0.5),
            &mut sent,
        )
        .unwrap();
        let rp = reparent(&s, 77, 5).unwrap();
        let del = delete(77);
        let msg = frame(&[new, ch, rp, del]);
        let items = d.message(&msg).unwrap();
        assert!(
            matches!(&items[0], Item::New { id: 77, class, parent: None, props } if class == "Part" && props.len() == 5)
        );
        assert!(
            matches!(&items[1], Item::Change { prop, value: Value::Float32(f), .. } if prop == "Transparency" && *f == 0.5)
        );
        assert_eq!(items[2], Item::Reparent { id: 77, parent: 5 });
        assert_eq!(items[3], Item::Delete { id: 77 });
    }

    #[test]
    fn rotations_round_trip() {
        let mut out = Vec::new();
        let (c, sn) = (30f32.to_radians().cos(), 30f32.to_radians().sin());
        put_packed_rotation(&mut out, &[c, 0.0, sn, 0.0, 1.0, 0.0, -sn, 0.0, c]);
        let mut r = crate::wire::Reader::new(&out);
        let back = super::super::value::rotation_for_test(&mut r);
        assert!(
            (back[0] - c).abs() < 1e-3 && (back[2] - sn).abs() < 1e-3,
            "{back:?}"
        );
    }
}
