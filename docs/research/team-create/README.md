# Team Create: the wire protocol, as verified (native client in `crates/rbx_tc`)

Everything here was seen on the wire between a real Studio 0.749 and a real
CloudEdit server, through a plaintext relay (`crates/rbx_tc/examples/relay.rs`
plus the gamejoin proxy in `rbx-native-targets/tools/tc-capture/`), and
replayed with our own client. Control plane (REST) is in
`crates/rbx_cloud/src/team_create.rs`.

## Join (gamejoin)

`POST gamejoin.roblox.com/v1/team-create {"placeId", "gameJoinAttemptId"}`
with the web session and **Studio's User-Agent** (unknown agents get a 500).
`status` 0/1 = starting (poll, about 0.5 s), 2 = ready. The reply's `settings`
is the join script: `MachineAddress`, `NetStackPort`, `NetStackTokenValue`
(16 bytes, the RUPP token), `NetStackConfig` (URL-encoded JSON: `pubKey`,
`port`, `caps`, `certHashes`), `UdmuxEndpoints`, `ClientTicket`, `SessionId`,
`UserId` and the player fields. `matchmaker.rs`, `joinscript.rs`.

## TLS / QUIC

- ClientHello: TLS 1.3 only, cipher suites `0x1302`, `0x1303`; ALPN
  `rbx-rtcio`; SNI is the RCC IP; group x25519; QUIC v1, 1200-byte datagrams.
- **Raw public key** (RFC 7250): Studio offers `server_certificate_type =
  [RawPublicKey]`; the server key is the ed25519 key in `NetStackConfig.pubKey`.
  `certHashes` is only the X.509 fallback for clients that do not ask for RPK.
- Two private extensions: `0xff00` (8 bytes, capability bits, little-endian
  u64) and `0xff02` (58 bytes: the same 8 bytes, then fixed fields). The values
  are per Roblox build (`hello` in `crates/rbx_tc/builds.json`). **Without them the server
  gives a downgraded session** (`0x93` reply, no schema, then
  `ApplicationClose 0x100_00000106`). rustls cannot send them, hence
  `vendor/rustls`.
- RUPP framing (UDMUX header) in `rupp.rs`, with a server flavour for tests
  and the relay.

## Opening, client to server (channel 4, lane 1)

`a8` session-crypto hello (rebuilt byte for byte from `ClientTicket`), `90`
protocol sync (flag-name list, player JSON, per-build digest), `92` place
verification, `8a` submit ticket (user id, ticket, per-build block, compacted
`SessionId` JSON, 4-byte tail), `8f 00`. Control lane messages: `00 00`, then
`02 <app> <u32 BE channel> <u32 BE wire>` to open unreliable channels.
`handshake.rs` rebuilds these; its capture test needs `RBX_TC_CAPTURE_DIR`.

## Server to client

`a9` is an LZ4-block wrapper (varint uncompressed length, then the block).
Then `93` (protocol sync reply), `97` (schema: a zstd frame at offset 9 holding
enums, classes with their properties and events, content prefixes and the
common-name dictionary), `81` (globals: seven flag bytes, then the varint
namespace this client's own instances use, 6 in the captures), `84`, and `83`
(ID_DATA): items until a zero byte. `schema.rs`, `value.rs` and `items.rs`
decode them; every message of a captured session decodes (tests need
`RBX_TC_CAPTURE_DIR`). Item kinds: `01` delete, `02` new object (two property
groups, shared strings inline, parent), `03` change property (global property
index, version byte, value; the index one past the last is the parent), `07`
event, `0b`/`0d`/`16` join data (zstd record batches, staged in `16`), `10` tag
(13 = initial data complete), `15` attribute, `1b` destroy, plus the stream and
ping items that are read and skipped.

## Client to server

`encode.rs` writes `83 <item>* 00`. Verified live: creates, property changes,
reparents, deletes, script `Source` (a shared string, its text sent with the
first item that names its hash) all land and persist (a fresh join sees them).
Rules found the hard way: properties go in ascending schema index within a
group; reference, ContentId and script-source types belong to the first group;
a reference property inside a new object closes the session, so send it as a
change afterwards; resending a shared string's text closes it too. A closed
session says why in its close code (`session::describe_close`).

## Per-build constants

What the server checks that changes with Roblox's client build lives in
`crates/rbx_tc/builds.json`, one entry per Studio release (`0.<minor>`):

| field | where it goes |
|---|---|
| `flags` | `90`: the synced flag names, in Studio's order. The bytes around them are fixed and rebuilt (`90 01`, protocol `u32` 36, `03 0e`, `u16` count, length-prefixed names) |
| `sync_tail` | `90` after the player JSON (20 bytes on 0.749, 24 on 0.750) |
| `key` | `8a`: the `<40 hex>!<32 hex>.` string; around it the fixed protocol `u32` 36, `Win32`, `01 3f` |
| `mask` | `92` |
| `hello` | ClientHello `0xff02` block; its first 8 bytes are also `0xff00` |

The file is compiled in, and the editor also fetches it from `dev`
(`raw.githubusercontent.com/chteau/rbx-native/dev/crates/rbx_tc/builds.json`,
4 s timeout) each time it joins, caches a good copy under the asset cache
(`team-create/`) for offline joins, and falls back to the compiled copy. A
published entry wins over a compiled one for the same release.
`RBX_TC_BUILDS_URL` points it at another URL or a local file. So a new Studio
release only needs an entry merged into `builds.json`, no app release.

It joins with the live release's values if known (live release from
clientsettings), else the newest. If the server refuses them during the
handshake (`0x106`, or `0x110` for a refused ticket block) and there are
newer values, it tries once more with the newest before saying Roblox
updated Team Create's handshake (that message only shows on a release newer
than every entry). The daily `local-run-watchdog` workflow keeps an issue
labelled `team-create-watchdog` open while live Studio has no entry.

**New release, the manual step:** capture a Studio join with
`tools/tc-capture` (relay run with `RBX_TC_TAP=<out>/tap.hex`), then
`cargo run -p rbx_tc --example build_entry -- <out> 0.<minor>` prints the
entry (it refuses a capture whose framing doesn't match the fixed parts, as
then code has to change too). Append it, run
`RBX_TC_CAPTURE_DIR=<out> cargo test -p rbx_tc` (rebuilds the captured
`90`/`8a` byte for byte from the entry and the join reply), merge. Bytes
26..29 of `hello` differ between connections even on one build; any
captured value is accepted.

### Can these be derived instead? (checked 2026-12-10, no)

Tested against both builds (0.749 = `version-7f4fdf0456f844a4`, 0.750 =
`version-1c723b482cbb4ba4`), public data only, nothing decompiled:

- **Flag list.** The names are Studio's `SF*` (synced) flags without the
  prefix. clientsettings (`v2/settings/application/PCStudioApp`, same for
  `PCDesktopClient`) only publishes overridden flags: 20 of the 54 names on
  0.750 (21 of 53 on 0.749) are there, 19 published `SF*` flags aren't in the
  list (filters, flags dropped from the build like
  `AnimGraphServerAuthorityNodeIndices` on 0.750), values don't matter (an
  `SF` flag set to `False` is listed) and the order is Studio's own. Not
  derivable.
- **`key` in `8a` and the digest in `90`.** Neither half of the key is the
  md5/sha1/sha256 of `RobloxStudioBeta.exe`, of any of its PE sections, of
  the version string, the `version-` GUID, the flag list (several joins,
  sorted or not, with or without `SFFlag`) or of each other; none of the
  values appear in the exe or in `rbxPkgManifest.txt`. One real link: rows
  0..2 of the 20-byte digest are the key's md5 half transposed as a 4x4 byte
  matrix (`digest[4r+c] = md5[4c+r]`), on both builds. Row 3 and the last 4
  bytes aren't. 0.750 also puts the digest's first row in front of it (the
  4 extra bytes).
- **`92` mask and `0xff00`.** No CRC32/CRC32C/Adler/FNV-1(a) 32/64,
  xxHash32/64, Murmur3, djb2, or md5/sha prefix of any of the inputs above
  (both endians), nor an XOR/sum fold of the key, digest or caps. The caps
  look like a feature bitmask rather than a hash: 0.749 to 0.750 flips only
  6 bits (`9e08f350c7db4d10` to `8c08f050c7d96d10`).

So all of it stays in the manifest, and only the framing is computed.

Live, 2026-12-10: zeroed caps in `hello` get `0x106` before the schema (and
the retry with the next entry then joins). A key with one hex digit changed
joined fine, so the server doesn't seem to check all of the key; not relied
on.

## One account, two sessions

An account gets one Team Create session per place. Seen live with two
RbxNative instances on one account: the newer join wins, and the older
session is closed with application code `0x114` right away. Rejoining from
the evicted one evicts the other the same way, so the two can trade the
session back and forth. `0x101` (an earlier session still held) never showed
up in those runs. What Roblox Studio itself shows when RbxNative takes its
session wasn't checked: the Studio install used for testing is signed in
with another account.

## Presence (seen with a second account in a live place)

- Every client has a `Collaborator` instance under `CollaboratorsService`
  (`UserId`, `Username`, `CollaboratorColor3`, then `CFrame` = camera,
  `IsIdle`, `Status`, `CurDocGUID` = the open script's `ScriptGuid`,
  `CurScriptLineNumber`). A client's writes to its own instance are kept.
- Studio also keeps its camera on its `Player` instance
  (`CloudEditCameraCoordinateFrame`), and announces its selection as the
  event `Player.CloudEditSelectionChanged(Array<Ref>)` on that instance
  (item `07`; `encode::event`).
- Scripts have no draft layer in this protocol: typing arrives as a change of
  `Script.Source` (a new shared string) per keystroke.
- A union's carved tree is `ChildData2` (shared string); the viewer reads it
  as type `0x1c`, which `model::typed` sets.

## Terrain

The join sends no terrain, on any lane or in the datagrams. The server streams
it once the client's `Player.ReplicationFocus` (a reference property, which
Studio sets to its camera-side instances) is set: pointing it at the `Terrain`
instance makes the server send the place's terrain as `0x8d` packets, the same
packets that carry other clients' sculpting, painting and generating
(`Replica::set_focus`, `examples/focus_test.rs`).

`8d 01 <u32 LE id of the Terrain instance> 03 <u32 compressed length> <u32 uncompressed length>`
then a zstd frame (`terrain.rs`). The frame holds sections:

- `04 dx dy dz 00` then run records exactly as in a saved `SmoothGrid`
  filling 16x16x16 voxels, then `00`;
- `c1 dx dy dz 01 00`: a chunk of nothing but air (the server sends the empty
  chunks around the terrain too).

`dx dy dz` is the chunk's position in chunks of 16 voxels as a signed step from
the previous chunk, from 0,0,0 for the first. Checked against a real place's
saved file (`MARKED`): every streamed chunk equals the saved voxels, with the
voxel order x fastest, then z, then y (the swapped reading matches ~85% at
best), and every `c1` chunk is air in the file. Streaming is not radius-limited: a
3000-stud terrain (2308 chunks) arrived whole on join, and edits made by a real
Studio user afterwards (a ball of mud, a carved air ball) arrived live. The
saved file caught up with the session within about two minutes. A stroke resends
the same chunks every few milliseconds. `0xa5` (a handful per session) is another blob, not
decoded. The editor merges chunks into the Terrain's `SmoothGrid`
(`model::apply_terrain`), over the saved file's terrain
(`Model::seed_terrain`, read again every few minutes) which covers whatever the
server has not streamed.

## Sending terrain

The client sends the same `0x8d` packets (`terrain::encode_packets`) on lane 1
for chunks the user changed: `Model::local_terrain` compares the editor's
`SmoothGrid` with the session's copy, 16-voxel chunk by chunk. The server takes
them silently: a fresh join afterwards streams exactly those chunks, and
sending air chunks removes them again (`examples/send_terrain.rs`). Chunk keys
must fit a signed byte from the origin (about 2000 voxels out).

## Known gaps

Terrain beyond what the server streams around the focus comes from the saved
file, which can lag the session (autosave). The `0xa5` messages (seen four
times, while terrain was being generated) are not decoded; they look like
collision data, which the editor does not need. A later run with a real Studio
doing FillBall/FillBlock/Clear and the Terrain Editor's Generate (up to 1500
studs, 114 `0x8d` packets) produced no `0xa5` at all, so they are not tied to
plain terrain edits. Two sessions of one account
evict each other (see "One account, two sessions").
