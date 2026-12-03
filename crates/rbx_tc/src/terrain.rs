//! Terrain edits (`0x8d` packets): other clients' sculpting, painting and
//! generating arrive as zstd frames of 16-voxel chunks. Seen on the wire, not
//! documented: a section is `04 dx dy dz 00` (the chunk's position as a signed
//! step from the previous chunk's, from 0,0,0 for the first), then run
//! records in the shape of a saved `SmoothGrid` filling 16x16x16 voxels (x
//! fastest, then z, then y), then a `00`. `c1 dx dy dz 01 00` is a chunk of
//! nothing but air (the server sends the empty ones around the terrain too).

use crate::Result;
use rbx_terrain::{Cell, Material};

/// Voxels along one chunk edge here (saved files use 32).
pub const EDGE: i32 = 16;
const CELLS: usize = (EDGE * EDGE * EDGE) as usize;

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    /// Chunk position, in chunks of [`EDGE`] voxels.
    pub key: [i32; 3],
    pub cells: Vec<Cell>,
}

/// The chunks in a `0x8d` packet (after any LZ4 wrapper).
pub fn decode_packet(packet: &[u8]) -> Result<Vec<Chunk>> {
    // 8d, 01, u32 stream, 02, u32 compressed length, u32 uncompressed length.
    let frame = packet.get(15..).ok_or("short terrain packet")?;
    decode_payload(&crate::packet::zstd(frame)?)
}

pub fn decode_payload(p: &[u8]) -> Result<Vec<Chunk>> {
    let (mut at, mut key, mut out) = (0, [0i32; 3], Vec::new());
    let byte = |at: &mut usize| -> Result<u8> {
        let b = *p.get(*at).ok_or("truncated terrain chunk")?;
        *at += 1;
        Ok(b)
    };
    while at < p.len() && matches!(p[at], 4 | 0xc1) {
        let empty = p[at] == 0xc1;
        at += 1;
        for k in &mut key {
            *k += i32::from(byte(&mut at)? as i8);
        }
        let mode = byte(&mut at)?;
        if mode != u8::from(empty) {
            return Err("terrain chunk header".into());
        }
        let mut cells = Vec::with_capacity(CELLS);
        if empty {
            cells.resize(CELLS, Cell::AIR);
        }
        while cells.len() < CELLS {
            let lead = byte(&mut at)?;
            let slot = lead & 0x3f;
            let material =
                Material::from_slot(slot).ok_or_else(|| format!("terrain material {slot}"))?;
            let occupancy = if lead & 0x40 != 0 {
                byte(&mut at)?
            } else {
                rbx_terrain::FULL
            };
            let (run, liquid) = if lead & 0x80 != 0 {
                match byte(&mut at)? {
                    0 => (1, byte(&mut at)?),
                    n => (usize::from(n) + 1, 0),
                }
            } else {
                (1, 0)
            };
            if cells.len() + run > CELLS {
                return Err("terrain run overflows its chunk".into());
            }
            cells.resize(cells.len() + run, Cell::new(material, occupancy, liquid));
        }
        if byte(&mut at)? != 0 {
            return Err("terrain chunk end".into());
        }
        out.push(Chunk { key, cells });
    }
    Ok(out)
}

/// Packets (`8d 01 <terrain id> 03 <clen> <ulen> <zstd>`) carrying `chunks` to
/// the server, in the sections [`decode_payload`] reads. A new packet starts
/// where a step from the previous chunk would not fit a byte.
pub fn encode_packets(target: u32, chunks: &[Chunk]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let (mut payload, mut prev) = (Vec::new(), [0i32; 3]);
    let mut flush = |payload: &mut Vec<u8>| {
        if payload.is_empty() {
            return;
        }
        let mut frame = Vec::new();
        ruzstd::encoding::compress(
            &payload[..],
            &mut frame,
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        let mut m = vec![0x8d, 1];
        m.extend_from_slice(&target.to_le_bytes());
        m.push(3);
        m.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        m.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        m.extend_from_slice(&frame);
        out.push(m);
        payload.clear();
    };
    for c in chunks {
        if c.key.iter().any(|k| i8::try_from(*k).is_err()) {
            continue; // the sections count in bytes from the origin
        }
        let mut step = [c.key[0] - prev[0], c.key[1] - prev[1], c.key[2] - prev[2]];
        if step.iter().any(|d| i8::try_from(*d).is_err()) {
            flush(&mut payload);
            step = c.key;
        }
        let empty = c.cells.iter().all(|x| *x == Cell::AIR);
        payload.push(if empty { 0xc1 } else { 4 });
        payload.extend(step.map(|d| d as i8 as u8));
        payload.push(u8::from(empty));
        if !empty {
            rbx_terrain::smooth_grid::write_chunk(&mut payload, &c.cells);
        }
        payload.push(0);
        prev = c.key;
    }
    flush(&mut payload);
    out
}

/// Where cell `i` of a chunk sits in the world's voxel grid.
pub fn voxel(key: [i32; 3], i: usize) -> [i32; 3] {
    let i = i as i32;
    [
        key[0] * EDGE + i % EDGE,
        key[1] * EDGE + i / (EDGE * EDGE),
        key[2] * EDGE + i / EDGE % EDGE,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real edit: one chunk, a few layers of terrain under open air.
    const SAMPLE: &str = "04feff020080ff80ff80ff80ff80ff80ff80ff80ff80ff80ff80ff80ff8f0880068f0880068f0880068f0880068f0880068f0880068f0880068f0880868808800688088006880880068808800688088006880748fc8006880748fb8006880748f8808688088006880880068808800688088006880748fb8006880748f88006880748f78006880548fd48fa48f280868b044be4cbbf0280068b05cbbf0280068b044bcccbbf0280064bf08b02cbbe02cbbf018006cbbd02cbbe034bba4bb58006cbbd02cbbe024bba4bb54bae800648becbbd034bbe4bb84bb34bab80064bbccbbd044bb84bb14ba8808600";

    #[test]
    fn decodes_a_captured_chunk() {
        let bytes: Vec<u8> = (0..SAMPLE.len() / 2)
            .map(|i| u8::from_str_radix(&SAMPLE[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let chunks = decode_payload(&bytes).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].key, [-2, -1, 2]);
        assert_eq!(chunks[0].cells.len(), 4096);
        // Twelve air layers on top of the ground, as the stream reads.
        assert!(chunks[0].cells[..12 * 256]
            .iter()
            .all(|c| c.material == Material::Air));
        assert!(chunks[0].cells[12 * 256..]
            .iter()
            .any(|c| c.material != Material::Air));
        assert_eq!(voxel([-2, -1, 2], 0), [-32, -16, 32]);
        assert_eq!(voxel([0, 0, 0], 16), [0, 0, 1]);
        assert_eq!(voxel([0, 0, 0], 256), [0, 1, 0]);
    }
}

#[cfg(test)]
mod capture_tests {
    /// Every `0x8d` packet saved in `RBX_TC_TERRAIN_DIR` decodes whole.
    #[test]
    fn captured_packets_decode() {
        let Some(dir) = std::env::var_os("RBX_TC_TERRAIN_DIR") else {
            return;
        };
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let bytes = std::fs::read(e.unwrap().path()).unwrap();
            if bytes[0] != 0x8d {
                continue;
            }
            // Another opcode after the chunks ends what is read, not an error.
            super::decode_packet(&bytes).unwrap();
            n += 1;
        }
        println!("{n} terrain packets decoded");
    }

    #[test]
    fn chunks_survive_encoding() {
        use crate::terrain::{decode_packet, encode_packets, Chunk};
        use rbx_terrain::{Cell, Material};
        let mut cells = vec![Cell::AIR; 4096];
        cells[4095] = Cell::new(Material::Grass, rbx_terrain::FULL, 0);
        cells[17] = Cell::new(Material::Water, 90, 0);
        let chunks = vec![
            Chunk {
                key: [-100, 2, 7],
                cells,
            },
            Chunk {
                key: [-99, 2, 7],
                cells: vec![Cell::AIR; 4096],
            },
            Chunk {
                key: [100, 0, 0],
                cells: vec![Cell::new(Material::Rock, rbx_terrain::FULL, 0); 4096],
            },
        ];
        let got: Vec<Chunk> = encode_packets(7, &chunks)
            .iter()
            .flat_map(|p| decode_packet(p).unwrap())
            .collect();
        assert_eq!(got, chunks);
    }

    #[test]
    fn an_empty_chunk_is_all_air() {
        let chunks = super::decode_payload(&[0xc1, 0xfc, 0xfe, 0x00, 0x01, 0x00]).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].key, [-4, -2, 0]);
        assert!(chunks[0].cells.iter().all(|c| *c == rbx_terrain::Cell::AIR));
    }
}
