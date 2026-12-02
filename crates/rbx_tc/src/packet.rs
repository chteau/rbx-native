//! Replicator packets as they come off a lane: an optional LZ4 wrapper (`0xa9`)
//! around a packet whose first byte is its id.

use crate::{handshake::get_varint, Result};

pub const COMPRESSED: u8 = 0xa9;
pub const PROTOCOL_SYNC_REPLY: u8 = 0x93;
pub const NEW_SCHEMA: u8 = 0x97;
pub const DATA: u8 = 0x83;

/// The packet inside an `0xa9` wrapper (varint uncompressed length, LZ4 block),
/// or the packet itself.
pub fn unwrap(msg: &[u8]) -> Result<Vec<u8>> {
    if msg.first() != Some(&COMPRESSED) {
        return Ok(msg.to_vec());
    }
    let mut o = 1;
    let len = get_varint(msg, &mut o).ok_or("truncated 0xa9 header")? as usize;
    if len > 64 << 20 {
        return Err(format!("0xa9 claims {len} bytes"));
    }
    lz4_flex::block::decompress(&msg[o..], len).map_err(|e| format!("lz4: {e}"))
}

/// Decompress one zstd frame.
pub fn zstd(frame: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    ruzstd::decoding::StreamingDecoder::new(frame)
        .map_err(|e| format!("zstd: {e}"))?
        .read_to_end(&mut out)
        .map_err(|e| format!("zstd: {e}"))?;
    Ok(out)
}
