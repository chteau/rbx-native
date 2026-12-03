//! Property values as the replicator writes them. Each wire type id has a fixed
//! or self-describing layout; types we don't interpret keep their exact bytes
//! (`Raw`) so they can be stored and sent back unchanged.

use crate::{packet, schema::Schema, wire::Reader, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Float32(f32),
    Float64(f64),
    String(String),
    Binary(Vec<u8>),
    /// A plain enum value (the property's schema type names the enum).
    Enum(u32),
    /// An enum value tagged with its enum index (inside arrays and maps).
    EnumItem {
        index: u16,
        value: u32,
    },
    Color3([f32; 3]),
    Color3u8([u8; 3]),
    Vector2([f32; 2]),
    Vector3([f32; 3]),
    CFrame {
        pos: [f32; 3],
        rot: [f32; 9],
    },
    /// An instance reference: the server's referent, `None` for nil.
    Ref(Option<u64>),
    /// A shared string, by its 16-byte hash.
    Shared([u8; 16]),
    Array(Vec<Value>),
    Dict(Vec<(String, Value)>),
    /// A type we keep opaque: wire type id and its exact bytes.
    Raw {
        ty: u8,
        bytes: Vec<u8>,
    },
}

/// Handles of net assets (meshes, unions) carry a guid and index.
fn skip_net_asset(r: &mut Reader, s: &Schema) -> Result<Vec<u8>> {
    let start = r.pos();
    if s.net_asset_handles() {
        let ty = r.varint()?;
        if ty != 0xffff {
            r.u64()?;
            r.varint()?;
        }
    } else {
        r.u64()?;
        r.varint()?;
        r.u64()?;
    }
    Ok(r.rest_from(start).to_vec())
}

impl Reader<'_> {
    /// `0` is nil; otherwise a varint scope then a u32 index. Scope 1 is the
    /// server's own namespace, other scopes belong to peer-created instances.
    pub fn reference(&mut self) -> Result<Option<u64>> {
        let scope = self.varint()?;
        if scope == 0 {
            return Ok(None);
        }
        if scope > u32::MAX as u64 {
            return Err("reference scope exceeds u32".into());
        }
        let index = u64::from(self.u32()?);
        Ok(Some(if scope == 1 {
            index
        } else {
            scope << 32 | index
        }))
    }

    fn f32s<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut a = [0f32; N];
        for v in &mut a {
            *v = self.f32()?;
        }
        Ok(a)
    }
}

fn rotation(id: u8, r: &mut Reader) -> Result<[f32; 9]> {
    if id == 0 {
        return r.f32s();
    }
    rbx_dom::rotation::basic_rotation(id).ok_or_else(|| format!("rotation id {id:#x}"))
}

/// A rotation packed as a quaternion: three 15-bit components and the index of
/// the largest one (smallest-three encoding).
fn rotation_compressed(id: u8, r: &mut Reader) -> Result<[f32; 9]> {
    if id != 0 {
        return rotation(id, r);
    }
    let a = r.u16()?;
    let b = r.u32()?;
    let max = (b >> 30) as usize;
    let scale = std::f32::consts::FRAC_1_SQRT_2 / 16383.0;
    let c0 = (((a as i32) << 17) >> 17) as f32 * scale;
    let c1 = (((b as i32) << 2) >> 17) as f32 * scale;
    let c2 = (((b as i32) << 17) >> 17) as f32 * scale;
    const OTHERS: [[usize; 3]; 4] = [[1, 2, 3], [0, 2, 3], [0, 1, 3], [0, 1, 2]];
    let mut q = [0f32; 4];
    for (i, v) in OTHERS[max].iter().zip([c0, c1, c2]) {
        q[*i] = v;
    }
    q[max] = (1.0 - (c0 * c0 + c1 * c1 + c2 * c2)).max(0.0).sqrt();
    let len = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if len > 0.0 {
        q.iter_mut().for_each(|v| *v /= len);
    }
    let [x, y, z, w] = q;
    Ok([
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - z * w),
        2.0 * (x * z + y * w),
        2.0 * (x * y + z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - x * w),
        2.0 * (x * z - y * w),
        2.0 * (y * z + x * w),
        1.0 - 2.0 * (x * x + y * y),
    ])
}

fn replication_pv_v1(r: &mut Reader) -> Result<()> {
    let flags = r.u8()?;
    if flags & 0x80 == 0 {
        let exp = r.u8()? >> 3;
        r.take(if exp <= 4 {
            4
        } else if exp <= 10 {
            6
        } else {
            8
        })?;
    }
    match flags & 0x1f {
        0x1f => {
            r.take(28)?;
        }
        0 => {
            r.take(6)?;
        }
        1..=24 => {}
        x => return Err(format!("ReplicationPV rotation id {x}")),
    }
    if flags & 0x40 == 0 && r.u8()? != 0 {
        r.take(4)?;
    }
    if flags & 0x20 == 0 && r.u8()? != 0 {
        r.take(4)?;
    }
    Ok(())
}

/// Bytes of a packed vector whose shared exponent is `exp`.
fn pv_vec_bytes(exp: u8) -> usize {
    let bits = ((f64::from(exp) - 0.01f64.log2()).ceil() as i32).max(0) + 1;
    let per_component = match bits {
        ..=12 => 12,
        13..=20 => 20,
        21..=28 => 28,
        29..=36 => 36,
        37..=44 => 44,
        _ => 52,
    };
    (4 + 3 * per_component) / 8
}

fn replication_pv_v2(r: &mut Reader) -> Result<()> {
    let h = r.u8()?;
    if h & 1 == 0 {
        let exp = (h >> 1 & 3) << 4 | r.peek()? & 0x0f;
        r.take(pv_vec_bytes(exp))?;
    }
    for zero_bit in [5, 6] {
        if h >> zero_bit & 1 == 0 {
            let exp = r.peek()? & 0x0f;
            r.take(pv_vec_bytes(exp))?;
        }
    }
    r.take([0, 4, 5, 6][(h >> 3 & 3) as usize])?;
    Ok(())
}

impl Schema {
    /// One value of wire type `ty`. `prefixed` is set where ContentId values
    /// carry the schema's content prefix (new-object items, changes) and clear
    /// for join-data records.
    pub fn value(&self, ty: u8, r: &mut Reader, prefixed: bool) -> Result<Value> {
        self.value_at(ty, r, prefixed, 0)
    }

    fn content_id(&self, r: &mut Reader, prefixed: bool) -> Result<String> {
        if !prefixed {
            return r.varstr();
        }
        let tag = r.u8()?;
        let idx = usize::from(tag >> 1);
        let prefix = match self.content_prefixes.get(idx) {
            Some(p) => p.as_str(),
            None if idx == 0 => "",
            None => return Err(format!("content prefix {idx}")),
        };
        if tag & 1 != 0 {
            Ok(format!("{prefix}{}", r.zigzag()?))
        } else {
            Ok(format!("{prefix}{}", r.varstr()?))
        }
    }

    fn tagged(&self, r: &mut Reader, prefixed: bool, depth: usize) -> Result<Value> {
        match r.u8()? {
            0 => Ok(Value::Raw {
                ty: 3,
                bytes: vec![],
            }),
            7 => Ok(Value::EnumItem {
                index: r.u16()?,
                value: r.varint()? as u32,
            }),
            t => self.value_at(t, r, prefixed, depth + 1),
        }
    }

    fn value_at(&self, ty: u8, r: &mut Reader, prefixed: bool, depth: usize) -> Result<Value> {
        if depth > 32 {
            return Err("value nesting".into());
        }
        let raw = |r: &mut Reader, n: usize| -> Result<Value> {
            Ok(Value::Raw {
                ty,
                bytes: r.take(n)?.to_vec(),
            })
        };
        Ok(match ty {
            0x02 => {
                let n = r.varint()? as usize;
                let b = r.take(n)?.to_vec();
                String::from_utf8(b).map_or_else(|e| Value::Binary(e.into_bytes()), Value::String)
            }
            0x03 => Value::Raw { ty, bytes: vec![] },
            0x06 | 0x2e | 0x2f => Value::Shared(r.take(16)?.try_into().unwrap()),
            0x07 => Value::Enum(r.varint()? as u32),
            0x08 => {
                let n = r.varint()? as usize;
                Value::Binary(r.take(n)?.to_vec())
            }
            0x09 => Value::Bool(r.u8()? != 0),
            0x0a => Value::Int(i64::from(r.zigzag()? as i32)),
            0x0b => Value::Float32(r.f32()?),
            0x0c => Value::Float64(r.f64()?),
            0x0d | 0x25 | 0x37 | 0x24 | 0x30 | 0x3e => raw(r, if ty == 0x24 { 12 } else { 8 })?,
            0x0e | 0x28 | 0x34 | 0x43 => raw(r, 16)?,
            0x0f | 0x2a => raw(r, 24)?,
            0x10 | 0x11 | 0x18 => raw(r, 4)?,
            0x12 => raw(r, 2)?,
            0x13 => Value::Color3(r.f32s()?),
            0x14 => Value::Color3u8(r.take(3)?.try_into().unwrap()),
            0x15 => Value::Vector2(r.f32s()?),
            0x16 => Value::Vector3(r.f32s()?),
            0x19 => raw(r, 6)?,
            0x1a => {
                let pos = r.f32s()?;
                let id = r.u8()?;
                Value::CFrame {
                    pos,
                    rot: rotation(id, r)?,
                }
            }
            0x1b => {
                let pos = r.f32s()?;
                let id = r.u8()?;
                Value::CFrame {
                    pos,
                    rot: rotation_compressed(id, r)?,
                }
            }
            0x1c | 0x45 => Value::Ref(r.reference()?),
            0x1d..=0x20 => {
                let n = r.varint()? as usize;
                if n > r.left() {
                    return Err("container count exceeds data".into());
                }
                let map = matches!(ty, 0x1f | 0x20);
                let (mut arr, mut dict) = (Vec::new(), Vec::new());
                for _ in 0..n {
                    let key = if map { Some(r.varstr()?) } else { None };
                    let v = self.tagged(r, prefixed, depth)?;
                    match key {
                        Some(k) => dict.push((k, v)),
                        None => arr.push(v),
                    }
                }
                if map {
                    Value::Dict(dict)
                } else {
                    Value::Array(arr)
                }
            }
            0x21 => Value::String(self.content_id(r, prefixed)?),
            0x22 => Value::Int(r.varint()? as i64),
            0x23 | 0x26 => {
                let n = r.u32()? as usize;
                if n > 1024 {
                    return Err(format!("sequence of {n}"));
                }
                raw(r, n * if ty == 0x23 { 12 } else { 20 })?
            }
            0x27 => raw(r, 20)?,
            0x29 => {
                let f = r.u8()?;
                let n = if f & 1 == 0 {
                    0
                } else if f >= 2 {
                    24
                } else {
                    20
                };
                Value::Raw {
                    ty,
                    bytes: [&[f][..], r.take(n)?].concat(),
                }
            }
            0x2b => raw(r, 12)?,
            0x2c => Value::Int(r.zigzag()?),
            0x31 => {
                let b = r.u8()?;
                if b & 0x80 != 0 {
                    let lo = b & 0x7f;
                    let idx = if lo == 0x7f {
                        0x7f + r.varint()? as usize
                    } else {
                        usize::from(lo)
                    };
                    Value::String(
                        self.names
                            .get(idx)
                            .cloned()
                            .ok_or_else(|| format!("name index {idx}"))?,
                    )
                } else if b == 0x7f {
                    Value::String(r.varstr()?)
                } else {
                    Value::String(String::from_utf8_lossy(r.take(usize::from(b))?).into_owned())
                }
            }
            0x32 | 0x33 => {
                let b = r.u8()?;
                if b & 0x80 == 0 {
                    Value::Raw {
                        ty: 0x32,
                        bytes: vec![],
                    }
                } else {
                    let id = b & 0x7f;
                    let rot = if ty == 0x32 {
                        rotation(id, r)?
                    } else {
                        rotation_compressed(id, r)?
                    };
                    Value::CFrame {
                        pos: r.f32s()?,
                        rot,
                    }
                }
            }
            0x35 => {
                let start = r.pos();
                r.take(12)?;
                if r.u8()? >= 3 {
                    return Err("PathWaypoint action".into());
                }
                let n = r.u32()? as usize;
                r.take(n)?;
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x36 => {
                let start = r.pos();
                r.take(3)?;
                for _ in 0..2 {
                    let n = r.u32()? as usize;
                    r.take(n)?;
                }
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x38 => {
                let (comp, size) = (r.varint()? as usize, r.varint()? as usize);
                if comp == 0 {
                    Value::Binary(r.take(size)?.to_vec())
                } else {
                    let out = packet::zstd(r.take(comp)?)?;
                    if out.len() != size {
                        return Err("zstd size mismatch".into());
                    }
                    Value::Binary(out)
                }
            }
            0x39 => {
                let start = r.pos();
                if self.replication_pv_v2() {
                    replication_pv_v2(r)?
                } else {
                    replication_pv_v1(r)?
                }
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x3a => {
                let start = r.pos();
                r.take(7)?;
                let n = usize::from(r.u8()?);
                r.take(n)?;
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x3b | 0x3c => Value::Raw {
                ty,
                bytes: skip_net_asset(r, self)?,
            },
            0x3d => match r.varint()? {
                0 => Value::String(String::new()),
                1 | 3 => Value::String(self.content_id(r, prefixed)?),
                2 => {
                    let start = r.pos();
                    r.reference()?;
                    Value::Raw {
                        ty,
                        bytes: r.rest_from(start).to_vec(),
                    }
                }
                k => return Err(format!("content kind {k:#x}")),
            },
            0x3f => {
                let start = r.pos();
                let n = usize::from(r.u8()?);
                r.take(n * 8)?;
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x41 => raw(r, 13)?,
            0x42 => raw(r, 3)?,
            0x44 => {
                let start = r.pos();
                for _ in 0..4 {
                    r.varint()?;
                }
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            0x46 => raw(r, 15)?,
            0x47 => {
                let start = r.pos();
                let base = r.take(15)?;
                match base[12] {
                    0x0c => {
                        r.take(8)?;
                    }
                    0x0b => {
                        let n = usize::from(r.u8()?);
                        r.take(n * 8)?;
                    }
                    _ => {}
                }
                Value::Raw {
                    ty,
                    bytes: r.rest_from(start).to_vec(),
                }
            }
            t => return Err(format!("value type {t:#x}")),
        })
    }
}

#[cfg(test)]
pub(crate) fn rotation_for_test(r: &mut Reader) -> [f32; 9] {
    rotation_compressed(0, r).unwrap()
}
