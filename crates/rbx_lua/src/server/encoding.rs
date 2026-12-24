//! `EncodingService`'s hashes and Zstandard, for `services/helpers.luau`.

mod blake3;

use md5::Digest;
use mlua::{Lua, Result, Table};

/// The most a script's buffer may hold, so a tiny frame that says it
/// unpacks to terabytes can't take the editor down.
const LARGEST: u64 = 1 << 30;

fn hash(algorithm: &str, input: &[u8]) -> Option<Vec<u8>> {
    Some(match algorithm {
        "Md5" => md5::Md5::digest(input).to_vec(),
        "Sha1" => sha1::Sha1::digest(input).to_vec(),
        "Sha256" => sha2::Sha256::digest(input).to_vec(),
        "Blake2b" => blake2::Blake2b::<blake2::digest::consts::U32>::digest(input).to_vec(),
        "Blake3" => blake3::hash(input).to_vec(),
        _ => return None,
    })
}

/// The size a frame's header gives, when it is one and says.
fn unpacked_size(input: &[u8]) -> Option<u64> {
    let mut frame = ruzstd::decoding::FrameDecoder::new();
    frame.init(input).ok()?;
    match frame.content_size() {
        // A frame may leave it out, as our own encoder does.
        0 => unpack(input).map(|out| out.len() as u64),
        size => Some(size),
    }
}

fn unpack(input: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let decoder = ruzstd::decoding::StreamingDecoder::new(input).ok()?;
    let mut out = Vec::new();
    decoder.take(LARGEST + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= LARGEST).then_some(out)
}

pub(super) fn add(lua: &Lua, host: &Table) -> Result<()> {
    host.set(
        "hash",
        lua.create_function(|lua, (algorithm, input): (String, mlua::LuaString)| {
            hash(&algorithm, &input.as_bytes())
                .map(|digest| lua.create_string(digest))
                .transpose()
        })?,
    )?;
    host.set(
        "pack",
        lua.create_function(|lua, input: mlua::LuaString| {
            lua.create_string(ruzstd::encoding::compress_to_vec(
                &*input.as_bytes(),
                ruzstd::encoding::CompressionLevel::Fastest,
            ))
        })?,
    )?;
    host.set(
        "unpack",
        lua.create_function(|lua, input: mlua::LuaString| {
            unpack(&input.as_bytes())
                .map(|out| lua.create_string(out))
                .transpose()
        })?,
    )?;
    host.set(
        "unpacked_size",
        lua.create_function(|_, input: mlua::LuaString| {
            Ok(unpacked_size(&input.as_bytes()).map(|size| size as f64))
        })?,
    )
}
