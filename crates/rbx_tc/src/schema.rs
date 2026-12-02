//! The replication schema (packet `0x97`, zstd inside): every later item
//! refers to classes, properties, events, content prefixes and common names by
//! index into it, so a client needs no built-in class table.

use crate::{wire::Reader, Result};

#[derive(Debug, Clone)]
pub struct Prop {
    pub name: String,
    /// Wire type id (see `value.rs`).
    pub ty: u8,
    /// Enum index for enum properties (type `0x07`).
    pub enum_id: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub name: String,
    /// Wire type id of each argument.
    pub args: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: String,
    pub props: Vec<Prop>,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Default)]
pub struct Schema {
    pub enums: Vec<String>,
    pub classes: Vec<Class>,
    /// (class, prop) by global property index.
    pub global_props: Vec<(u16, u16)>,
    /// (class, event) by global event index.
    pub global_events: Vec<(u16, u16)>,
    pub content_prefixes: Vec<String>,
    /// Common-name dictionary: a `Name` value `0x80 | n` means `names[n]`.
    pub names: Vec<String>,
    /// Header configuration word.
    pub config: u64,
}

impl Schema {
    /// Net asset handles carry a varint asset type before the id (config bit 5).
    pub fn net_asset_handles(&self) -> bool {
        self.config >> 5 & 1 != 0
    }

    /// ReplicationPV uses the bit-packed v2 layout (config bit 53).
    pub fn replication_pv_v2(&self) -> bool {
        self.config >> 53 & 1 != 0
    }

    pub fn class(&self, name: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.name == name)
    }

    /// Parses the decompressed `0x97` body.
    pub fn parse(d: &[u8]) -> Result<Schema> {
        let mut r = Reader::new(d);
        let version = r.varint()?;
        if version != 3 {
            return Err(format!("schema version {version}"));
        }
        let mut s = Schema {
            config: r.u64()?,
            ..Schema::default()
        };
        for _ in 0..r.varint()? {
            s.enums.push(r.varstr()?);
            r.u8()?;
        }
        let n_classes = r.varint()?;
        r.varint()?;
        r.varint()?;
        for ci in 0..n_classes {
            let name = r.varstr()?;
            let mut props = Vec::new();
            for pi in 0..r.varint()? {
                let pname = r.varstr()?;
                let ty = r.u8()?;
                let enum_id = match ty {
                    0x07 => {
                        let b = r.take(2)?;
                        Some(u16::from_le_bytes([b[0], b[1]]))
                    }
                    0x3c => {
                        r.take(1)?;
                        None
                    }
                    _ => None,
                };
                s.global_props.push((ci as u16, pi as u16));
                props.push(Prop {
                    name: pname,
                    ty,
                    enum_id,
                });
            }
            r.take(2)?;
            let mut events = Vec::new();
            for ei in 0..r.varint()? {
                let ename = r.varstr()?;
                let mut args = Vec::new();
                for _ in 0..r.varint()? {
                    args.push(r.take(3)?[0]);
                }
                s.global_events.push((ci as u16, ei as u16));
                events.push(Event { name: ename, args });
            }
            s.classes.push(Class {
                name,
                props,
                events,
            });
        }
        for _ in 0..r.varint()? {
            s.content_prefixes.push(r.varstr()?);
        }
        for _ in 0..r.varint()? {
            s.names.push(r.varstr()?);
        }
        // A short trailer (flag tables) follows the names; nothing reads it yet.
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses the schema out of a private relay capture (`RBX_TC_CAPTURE_DIR`).
    #[test]
    fn parses_a_real_schema() {
        let Ok(dir) = std::env::var("RBX_TC_CAPTURE_DIR") else {
            return;
        };
        let log = std::fs::read_to_string(format!("{dir}/relay.txt")).unwrap();
        let hex = log
            .lines()
            .find(|l| {
                l.contains("S>C MSG 4 [0, 0, 0, 1]")
                    && l.rsplit(' ').next().is_some_and(|h| h.starts_with("97"))
            })
            .unwrap()
            .rsplit(' ')
            .next()
            .unwrap();
        let m: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let s = Schema::parse(&crate::packet::zstd(&m[9..]).unwrap()).unwrap();
        assert!(s.classes.len() > 500 && s.enums.len() > 500);
        let part = s.class("Part").unwrap();
        assert!(part.props.iter().any(|p| p.name == "Anchored"));
    }
}
