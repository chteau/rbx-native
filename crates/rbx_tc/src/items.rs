//! Replicator items inside `0x83` packets: instance creation, deletion,
//! property changes, events, and the join-data batches that build the place.

use crate::{packet, schema::Schema, value::Value, wire::Reader, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    New {
        id: u64,
        class: String,
        props: Vec<(String, Value)>,
        parent: Option<u64>,
    },
    Delete {
        id: u64,
    },
    Change {
        id: u64,
        class: String,
        prop: String,
        value: Value,
    },
    Reparent {
        id: u64,
        parent: u64,
    },
    /// One attribute set or removed; `value` is a single attribute body.
    Attribute {
        id: u64,
        name: String,
        value: Vec<u8>,
    },
    Event {
        id: u64,
        name: String,
        args: Vec<Value>,
    },
    /// Join data began (the initial place stream).
    JoinBegin,
    /// Tag 13 marks the end of the initial place data.
    Tag(u32),
    /// The instance namespace the server assigned this client (`0x81`).
    Scope(u32),
    /// A shared string the server just sent, by hash.
    Shared {
        hash: [u8; 16],
        bytes: Vec<u8>,
    },
    /// Terrain voxels another client changed (`0x8d`).
    Terrain(Vec<crate::terrain::Chunk>),
    /// A kind we skip over without interpreting.
    Other(u8),
}

/// Decoder state that outlives a packet: the schema, and shared strings seen
/// so far (a hash maps to the string a later item refers to).
#[derive(Default)]
pub struct Decoder {
    pub schema: Option<Schema>,
    pub shared: std::collections::HashMap<[u8; 16], Vec<u8>>,
    began: bool,
    fresh: Vec<([u8; 16], Vec<u8>)>,
    stages: std::collections::HashMap<u8, Vec<u8>>,
}

impl Decoder {
    fn schema(&self) -> Result<&Schema> {
        self.schema
            .as_ref()
            .ok_or_else(|| "no schema yet".to_string())
    }

    /// Decodes one lane-1 message (already framed) into items.
    pub fn message(&mut self, msg: &[u8]) -> Result<Vec<Item>> {
        let msg = packet::unwrap(msg)?;
        let (&id, body) = msg.split_first().ok_or("empty packet")?;
        match id {
            packet::NEW_SCHEMA => {
                self.schema = Some(Schema::parse(&packet::zstd(&body[8..])?)?);
                Ok(vec![])
            }
            0x81 => {
                let mut r = Reader::new(body);
                r.take(7)?;
                let scope = r.varint()?;
                Ok(match u32::try_from(scope) {
                    Ok(s) if s > 1 => vec![Item::Scope(s)],
                    _ => vec![],
                })
            }
            packet::DATA => {
                let mut items = self.data(body)?;
                items.extend(
                    self.fresh
                        .drain(..)
                        .map(|(hash, bytes)| Item::Shared { hash, bytes }),
                );
                Ok(items)
            }
            0x8d => Ok(vec![Item::Terrain(crate::terrain::decode_packet(&msg)?)]),
            _ => Ok(vec![]),
        }
    }

    fn data(&mut self, body: &[u8]) -> Result<Vec<Item>> {
        let mut r = Reader::new(body);
        let mut out = Vec::new();
        while r.left() > 0 && r.peek()? != 0 {
            let at = r.pos();
            self.item(&mut r, &mut out)
                .map_err(|e| format!("item {:#04x} at {at}/{}: {e}", body[at], body.len()))?;
        }
        Ok(out)
    }

    fn item(&mut self, r: &mut Reader, out: &mut Vec<Item>) -> Result<()> {
        let kind = r.u8()?;
        match kind {
            0x01 => {
                if let Some(id) = r.reference()? {
                    out.push(Item::Delete { id });
                }
            }
            0x02 => {
                let id = r.reference()?;
                let ci = r.u16()?;
                let (_, mut props) = self.props(ci, r, true)?;
                let (class, rest) = self.props(ci, r, true)?;
                props.extend(rest);
                for (_, v) in &props {
                    if let Value::Shared(h) = v {
                        self.inline_shared(r, h)?;
                    }
                }
                let parent = r.reference()?;
                if let Some(id) = id {
                    out.push(Item::New {
                        id,
                        class,
                        props,
                        parent,
                    });
                }
            }
            0x03 => {
                let id = r.reference()?;
                let gi = usize::from(r.u16()?);
                r.u8()?;
                let s = self.schema()?;
                if gi == s.global_props.len() {
                    let parent = r.reference()?.unwrap_or(0);
                    if let Some(id) = id {
                        out.push(Item::Reparent { id, parent });
                    }
                    return Ok(());
                }
                let &(ci, pi) = s
                    .global_props
                    .get(gi)
                    .ok_or_else(|| format!("global prop {gi}"))?;
                let class = &s.classes[usize::from(ci)];
                let p = &class.props[usize::from(pi)];
                let value = s.value(p.ty, r, true)?;
                let (class, prop) = (class.name.clone(), p.name.clone());
                if let Value::Shared(h) = &value {
                    self.inline_shared(r, h)?;
                }
                if let Some(id) = id {
                    out.push(Item::Change {
                        id,
                        class,
                        prop,
                        value,
                    });
                }
            }
            0x04 => {
                r.u32()?;
                out.push(Item::Other(kind));
            }
            0x05 | 0x06 => {
                // Whether a 0x10 flag adds a float depends on a capability we do
                // not track: take the reading that parses, with it first.
                let at = r.pos();
                if ping(r, true).is_err() {
                    r.seek(at);
                    ping(r, false)?;
                }
                out.push(Item::Other(kind));
            }
            0x07 => {
                let id = r.reference()?;
                let gi = usize::from(r.u16()?);
                let s = self.schema()?;
                let &(ci, ei) = s
                    .global_events
                    .get(gi)
                    .ok_or_else(|| format!("global event {gi}"))?;
                let class = &s.classes[usize::from(ci)];
                let e = &class.events[usize::from(ei)];
                let name = format!("{}.{}", class.name, e.name);
                let args = e
                    .args
                    .iter()
                    .map(|&t| s.value(t, r, true))
                    .collect::<Result<Vec<_>>>()?;
                for v in &args {
                    if let Value::Shared(h) = v {
                        self.inline_shared(r, h)?;
                    }
                }
                out.push(Item::Event {
                    id: id.unwrap_or(0),
                    name,
                    args,
                });
            }
            0x09 => {
                if r.u8()? != 4 {
                    return Err("pmc config version".into());
                }
                out.push(Item::Other(kind));
            }
            0x0b => {
                if !self.began {
                    self.began = true;
                    out.push(Item::JoinBegin);
                }
                self.join_data(r, out)?;
            }
            0x0c => {
                r.reference()?;
                r.varint()?;
                out.push(Item::Other(kind));
            }
            0x0d => {
                self.join_data(r, out)?;
                // Region markers: bit 3 means more follow; a clear low set carries a coord.
                loop {
                    let f = r.u8()?;
                    if f & !8 == 0 {
                        region_coord(r)?;
                    }
                    if f & 8 == 0 {
                        break;
                    }
                }
                out.push(Item::Other(kind));
            }
            0x10 => out.push(Item::Tag(r.u32()?)),
            0x11 => {
                skip_stats(r)?;
                out.push(Item::Other(kind));
            }
            0x13 => {
                let (child, parent) = (r.reference()?, r.reference()?);
                if let (Some(id), Some(parent)) = (child, parent) {
                    out.push(Item::Reparent { id, parent });
                }
            }
            0x14 => {
                region_coord(r)?;
                r.take(8)?;
                // The count after it is absent in the join-time form (a frame
                // that ends right here, before its zero byte).
                if r.left() > 4 {
                    r.u32()?;
                }
                out.push(Item::Other(kind));
            }
            // Cloud edit appends an attribute-version byte (always 1 so far).
            0x15 => {
                let id = r.reference()?;
                let name = r.varstr()?;
                let n = r.varint()? as usize;
                let value = r.take(n)?.to_vec();
                r.u8()?;
                if let Some(id) = id {
                    out.push(Item::Attribute { id, name, value });
                }
            }
            0x16 => {
                let stage = r.u8()?;
                let clen = r.u32()? as usize;
                let size = r.u32()? as usize;
                let d = packet::zstd(r.take(clen)?)?;
                if d.len() != size {
                    return Err("join data v2 size mismatch".into());
                }
                if stage != 1 {
                    r.u32()?;
                    let n = r.varint()? as usize;
                    if n > r.left() / 2 {
                        return Err("truncated".into());
                    }
                    for _ in 0..n {
                        r.varint()?;
                        r.varint()?;
                    }
                }
                if !self.began {
                    self.began = true;
                    out.push(Item::JoinBegin);
                }
                if stage == 1 {
                    self.shared_strings(&d)?;
                } else {
                    let mut buf = self.stages.remove(&stage).unwrap_or_default();
                    buf.extend_from_slice(&d);
                    let used = self.records(&buf, out);
                    buf.drain(..used?);
                    self.stages.insert(stage, buf);
                }
            }
            0x18 => {
                region_coord(r)?;
                r.take(8)?;
                out.push(Item::Other(kind));
            }
            0x19 => {
                r.take(24)?;
                out.push(Item::Other(kind));
            }
            0x1a => {
                r.u32()?;
                region_coord(r)?;
                r.take(14)?;
                out.push(Item::Other(kind));
            }
            0x1b => {
                let n = r.u32()? as usize;
                if n > r.left() {
                    return Err("truncated".into());
                }
                for _ in 0..n {
                    if let Some(id) = r.reference()? {
                        out.push(Item::Delete { id });
                    }
                }
            }
            0x1d | 0x1e => {
                r.reference()?;
                out.push(Item::Other(kind));
            }
            0x1f => {
                let ty = r.u8()?;
                r.u8()?;
                if ty == 1 || ty == 2 {
                    let n = r.u32()? as usize;
                    r.take(n)?;
                }
                out.push(Item::Other(kind));
            }
            0x20 => {
                r.u32()?;
                let n = r.u32()? as usize;
                r.take(n)?;
                out.push(Item::Other(kind));
            }
            0x23 | 0x24 | 0x28 => {
                r.u32()?;
                out.push(Item::Other(kind));
            }
            0x25 => {
                self.join_data(r, out)?;
                loop {
                    let f = r.u8()?;
                    if f & !8 == 0 {
                        region_coord(r)?;
                    }
                    if f & 8 == 0 {
                        break;
                    }
                }
                r.reference()?;
                r.u32()?;
                r.u8()?;
                out.push(Item::Other(kind));
            }
            0x27 => {
                r.take(64)?;
                out.push(Item::Other(kind));
            }
            0x29 => {
                let n = r.u32()? as usize;
                if n > r.left() / 2 {
                    return Err("truncated".into());
                }
                for _ in 0..n {
                    r.reference()?;
                    r.u8()?;
                }
                out.push(Item::Other(kind));
            }
            k => return Err(format!("unknown item kind {k:#04x}")),
        }
        Ok(())
    }

    fn join_data(&mut self, r: &mut Reader, out: &mut Vec<Item>) -> Result<()> {
        let count = r.u32()? as usize;
        if count == 0 {
            return Ok(());
        }
        let (clen, size) = (r.u32()? as usize, r.u32()? as usize);
        let d = packet::zstd(r.take(clen)?)?;
        if d.len() != size {
            return Err("join data size mismatch".into());
        }
        let used = self.records_n(&d, Some(count), out)?;
        self.shared_strings(&d[used..])
    }

    /// Complete `<ref> <u16 class> props ff <parent>` records; returns the
    /// bytes used, leaving a trailing partial record for the next chunk.
    fn records(&self, d: &[u8], out: &mut Vec<Item>) -> Result<usize> {
        self.records_n(d, None, out)
    }

    fn records_n(&self, d: &[u8], max: Option<usize>, out: &mut Vec<Item>) -> Result<usize> {
        let mut c = Reader::new(d);
        let (mut done, mut n) = (0, 0);
        while c.left() > 0 && max.is_none_or(|m| n < m) {
            let rec = (|| {
                let id = c.reference()?.ok_or("nil instance record")?;
                let ci = c.u16()?;
                let (class, props) = self.props(ci, &mut c, false)?;
                Ok::<_, String>(Item::New {
                    id,
                    class,
                    props,
                    parent: c.reference()?,
                })
            })();
            match rec {
                Ok(item) => {
                    out.push(item);
                    done = c.pos();
                    n += 1;
                }
                Err(e) if e.starts_with("truncated") => break,
                Err(e) => return Err(e),
            }
        }
        Ok(done)
    }

    fn shared_strings(&mut self, d: &[u8]) -> Result<()> {
        let mut c = Reader::new(d);
        while c.left() > 0 {
            let h: [u8; 16] = c.take(16)?.try_into().unwrap();
            c.u8()?;
            let n = c.varint()? as usize;
            let b = c.take(n)?.to_vec();
            self.fresh.push((h, b.clone()));
            self.shared.insert(h, b);
        }
        Ok(())
    }

    /// The inline copy of a shared string after its hash; absent when this
    /// peer already holds it, so it is read only when the hash repeats.
    fn inline_shared(&mut self, r: &mut Reader, hash: &[u8; 16]) -> Result<()> {
        if r.rest().get(..16) != Some(&hash[..]) {
            return Ok(());
        }
        r.take(16)?;
        if r.u8()? != 0 {
            return Err("shared-string encoding".into());
        }
        let n = r.varint()? as usize;
        let b = r.take(n)?.to_vec();
        self.fresh.push((*hash, b.clone()));
        self.shared.insert(*hash, b);
        Ok(())
    }

    /// Class-local properties until `0xff`. `prefixed` is set where ContentId
    /// values carry the schema's content prefix (not in join-data records).
    fn props(
        &self,
        ci: u16,
        r: &mut Reader,
        prefixed: bool,
    ) -> Result<(String, Vec<(String, Value)>)> {
        let s = self.schema()?;
        let class = s
            .classes
            .get(usize::from(ci))
            .ok_or_else(|| format!("class {ci}"))?;
        let mut props = Vec::new();
        loop {
            let pi = r.u8()?;
            if pi == 0xff {
                return Ok((class.name.clone(), props));
            }
            let p = class
                .props
                .get(usize::from(pi))
                .ok_or_else(|| format!("{}: prop {pi}", class.name))?;
            props.push((p.name.clone(), s.value(p.ty, r, prefixed)?));
        }
    }
}

/// Compact region coordinate: mode 0 is three i8, otherwise three i32.
fn ping(r: &mut Reader, float: bool) -> Result<()> {
    let flags = r.u8()?;
    r.u64()?;
    r.u32()?;
    if flags & 1 != 0 {
        r.take(24)?;
    }
    r.u32()?;
    r.u32()?;
    if r.u8()? >= 2 {
        return Err("ping mode".into());
    }
    if flags & 4 != 0 {
        r.u32()?;
    }
    if float && flags & 0x10 != 0 {
        r.f32()?;
    }
    if flags & 8 != 0 && r.u8()? == 1 {
        let n = r.u32()? as usize;
        r.take(n)?;
    }
    Ok(())
}

fn region_coord(r: &mut Reader) -> Result<()> {
    let n = if r.u8()? == 0 { 3 } else { 12 };
    r.take(n).map(|_| ())
}

fn skip_stats(r: &mut Reader) -> Result<()> {
    let str32 = |r: &mut Reader| -> Result<()> {
        let n = r.u32()? as usize;
        r.take(n).map(|_| ())
    };
    let zstd = |r: &mut Reader| -> Result<()> {
        let c = r.u32()? as usize;
        r.u32()?;
        r.take(c).map(|_| ())
    };
    let v = r.u32()? as i32;
    if v >= 9 {
        r.take(8)?;
    }
    if v >= 8 && r.u8()? != 0 {
        zstd(r)?;
    }
    if v >= 7 {
        r.u32()?;
        zstd(r)?;
    }
    if v >= 6 {
        r.take(8)?;
        // Version 9 (first seen with Studio 0.750) has two more name lists.
        for _ in 0..if v >= 9 { 4 } else { 2 } {
            for _ in 0..r.u32()? {
                str32(r)?;
                r.take(8)?;
            }
        }
    }
    if v >= 3 && r.u8()? != 0 {
        r.take(24)?;
    }
    while r.u8()? == 0 {
        str32(r)?;
        r.take(12)?;
    }
    while r.u8()? == 0 {
        str32(r)?;
        r.take(8)?;
    }
    r.take(20).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes every server message of a private relay capture.
    #[test]
    fn decodes_a_real_session() {
        let Ok(dir) = std::env::var("RBX_TC_CAPTURE_DIR") else {
            return;
        };
        let log = std::fs::read_to_string(format!("{dir}/relay.txt")).unwrap();
        let mut d = Decoder::default();
        let (mut ok, mut bad, mut news, mut changes) = (0, 0, 0, 0);
        for l in log.lines().filter(|l| l.contains("S>C MSG 4 [0, 0, 0, 1]")) {
            let hex = l.rsplit(' ').next().unwrap();
            let m: Vec<u8> = (0..hex.len() / 2)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
                .collect();
            match d.message(&m) {
                Ok(items) => {
                    ok += 1;
                    news += items
                        .iter()
                        .filter(|i| matches!(i, Item::New { .. }))
                        .count();
                    changes += items
                        .iter()
                        .filter(|i| matches!(i, Item::Change { .. }))
                        .count();
                }
                Err(e) => {
                    bad += 1;
                    if bad <= 5 {
                        eprintln!("{e}");
                    }
                }
            }
        }
        eprintln!("ok {ok} bad {bad} new {news} change {changes}");
        assert_eq!(bad, 0);
    }
}
