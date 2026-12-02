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
  are per Roblox build (`transport::BUILD_0_749`). **Without them the server
  gives a downgraded session** (`0x93` reply, no schema, then
  `ApplicationClose 0x100_00000106`). rustls cannot send them, hence
  `vendor/rustls`.
- RUPP framing (UDMUX header) in `rupp.rs`, with a server flavour for tests
  and the relay.

## Opening, client to server (channel 4, lane 1)

`a8` session-crypto hello (rebuilt byte for byte from `ClientTicket`), `90`
protocol sync (flag-name list, player JSON, 20-byte digest), `92` place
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

`crates/rbx_tc/src/builds/<version>/` and `transport::BUILD_*` hold what the
server checks that changes with Roblox's client build: the ClientHello
extension values, the flag list and digest in `90`, the block in `8a`, the
`92` mask. They were identical across two sessions of one build. For a new
build, capture a Studio join with `tools/tc-capture`, split `90` and `8a` at
the length prefix of their JSON (take the prefix's own bytes out of the
constant; it is a varint of one to three bytes) and add a `Build`.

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

## Terrain (captured, not decoded)

Sculpting, generating and subtracting terrain arrive on the replication lane
as packet `0x8d` (the join itself sends none): `8d 01 <u32 stream id> 02 <u32
compressed length> <u32 uncompressed length>` then a zstd frame. The frame
holds `04 <x> <y> <z> 00` (chunk position, signed bytes; chunks 16 voxels
wide at generate time were `fc..fe, ff, 00/01`) followed by run records of the
same shape as a saved `SmoothGrid` (`80 ff` = 256 air voxels, `48 ce` = grass
with an occupancy byte), and further chunks in the same frame start after the
`00 04 dx dy dz 00` seen at the boundaries. A stroke resends the same chunk
every few milliseconds, so a few seconds of dragging is dozens of messages.
`0xa5` (4 in a session) carries other, smaller blobs. The run-count
bookkeeping per chunk did not add up to a power of two, so the exact chunk
volume is unresolved. Captures: `rbx-native-targets/tc-watch/dump-1`
(generate, subtract and add, in that order) and `watch*.log`.

## Known gaps

Terrain sculpting by others (above). Two sessions of one account evict each
other (close code `0x101`/`0x114`).
