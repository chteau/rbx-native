# `SerializationService` binary format

Measured in Studio 0.750 (version-1c723b482cbb4ba4) from the Command Bar, black box only: every
value type through `SerializeValue` and a hex dump, then hand-made buffers through `DeserializeValue`.
Implemented in `crates/rbx_lua/src/serialize/`, which is shared by the Command Bar, plugins and Local
Run. The tests in `serialize/tests.rs` use the measured bytes.

## Layout

A value is a one-byte tag and then its payload. Everything is little-endian, and a "string" is a
`u32` length followed by the bytes.

| Tag | Type | Payload |
|---|---|---|
| 01 | nil | nothing |
| 02 | string | string |
| 03 | boolean | `u8`, and decoding refuses anything other than 0 or 1 |
| 04 | number | `i32`, decode only |
| 05 | number | `f32`, decode only |
| 06 | number | `f64`. Every number serializes as this |
| 07 | array | `u32` count, then the values. A nil hole is written as 01 |
| 08 | dictionary | `u32` count, then each key as a string followed by its value. Keys are sorted bytewise |
| 09 | UDim | `f32` scale, `i32` offset |
| 0a | UDim2 | two UDims |
| 0b | Ray | origin, then direction (3 `f32` each) |
| 0c | Faces | `u32` mask: Right 0, Top 1, Back 2, Left 3, Bottom 4, Front 5 |
| 0d | Axes | `u32` mask: X 0, Y 1, Z 2 |
| 0e | BrickColor | `u32` number. An unknown number reads back as Medium stone grey |
| 0f | Color3 | 3 `f32` |
| 10 | Vector2 | 2 `f32` |
| 11 | Vector3 | 3 `f32`. A Luau `vector` is written the same way |
| 12 | Vector2int16 | 2 `i16` |
| 13 | Vector3int16 | 3 `i16` |
| 14 | CFrame | 3 `f32` position, then a `u8` rotation id. An exactly axis-aligned rotation uses its basic id (02 is identity). Any other rotation is 00 followed by 9 `f32`, row-major |
| 15 | EnumItem | enum name as a string, then a `u32` value. An unknown enum or value reads back as nil |
| 16 | Instance | refused on decode |
| 17 | NumberSequence | `u32` count, then envelope, time and value for each keypoint |
| 18 | NumberSequenceKeypoint | envelope, time, value |
| 19 | ColorSequence | `u32` count, then envelope, time, r, g and b for each keypoint |
| 1a | ColorSequenceKeypoint | envelope, time, r, g, b |
| 1b | NumberRange | min, max (not validated) |
| 1c | Rect | 4 `f32`. Decode reads them back as smaller corner, larger corner |
| 1d | PhysicalProperties | `u8` 0 for default. Otherwise 1 followed by density, friction, elasticity, friction weight, elasticity weight and acoustic absorption, clamped on decode |
| 1e | (unknown) | 3 bytes, read back as nil |
| 1f | Region3 | min, max |
| 20 | Region3int16 | min, max |
| 21 | Font | `u16` weight, `u8` style, family string, cached face id string |
| 22 | SecurityCapabilities | `u64` |
| 23 | Path2DControlPoint | 3 UDim2 |
| 24 | TweenInfo | `f32` time, `f32` delay, `i32` repeats, `u32` style, `u32` direction, `u8` reverses |
| 25 | InstanceRef | refused on decode |
| 26 | number | `i64`, decode only |
| 27 | (unknown) | string, read back as nil |
| 28 | buffer | string |
| 2a | TweenInfo | the same as 24, decode only |

Tags 00, 29 and anything from 2b up give `Unknown serialization type`.

## Serializing

- **Arrays and dictionaries.** A table with `#t > 0` is an array of `#t` entries, and its other keys
  are dropped. Any other non-empty table is a dictionary. An empty table is an empty array.
  Metatables are ignored.
- **Dictionary keys.** Strings are kept as they are. A number is truncated to an integer and written
  as decimal; anything out of range, including infinity, becomes `-9223372036854775808`. When two
  keys come out the same, the later one in `next` order wins. Any other key type raises
  `Invalid table key type used`.
- **Written as nil.** Threads, `newproxy` userdata, `Enum` itself, an enum type (`Enum.Material`)
  and `RotationCurveKey`.
- **Refused** with `SerializationService:SerializeValue: value contains a type that cannot be
  serialized`. This covers functions, Instances, `Content`, `DateTime`, `OverlapParams`,
  `RaycastParams`, `CatalogSearchParams`, `SharedTable`, `FloatCurveKey`, `ValueCurveKey`,
  `Random`, `DockWidgetPluginGuiInfo`, signals and connections.
- **Errors in walk order.** They come in the order the walk meets them, and a key is checked before
  its value:
  - `tables cannot be cyclic`.
  - `Max lua stack size reached`. A table on the current path costs one stack slot, or two if it's
    a dictionary, and the error fires on entry once the total reaches 299.
  - `...value has more than the maximum of 250000 table entries`, counted across the whole value as
    each table is entered.
  - `...value has more than the maximum of 4194304 bytes of strings, buffers and keys`. Enum names
    and font strings don't count towards it.
  - `...value has tables nested deeper than the maximum of 100`, raised when the too-deep table is
    left.
- **Arguments.**
  - A nil value gives `Argument 1 missing or nil`, checked before the format.
  - The format can be nil, 0, `"Binary"` or the Binary enum item.
  - Json and Luau give `SerializationService:SerializeValue: SerializationFormat.Json is not yet
    implemented`.
  - Another enum gives `Unable to cast Material to SerializationFormat`.

## Deserializing

- **Argument checks.** A non-buffer argument gives `Unable to cast string to buffer`, and nil gives
  `Argument 1 missing or nil`. These come before the format check.
- **Errors while reading.** None of these carry a method prefix:
  - `Unexpected end of file while reading bytes`.
  - `VariantSerializer length exceeds remaining data`, for a length or count larger than what's
    left.
  - `VariantSerializer element count exceeds the maximum`, past 250000 elements in all.
  - `VariantSerializer nesting exceeds the maximum depth`, past 100 levels.
  - `VariantSerializer CFrame orientation is invalid`.
  - `VariantSerializer Font has an invalid weight or style`, when the weight isn't 100 to 900 in
    steps of 100 or the style isn't 0 or 1.
- **Trailing bytes** give `SerializationService:DeserializeValue: buffer has data after the
  serialized value`.
- **Invalid sequences come back as the default sequence instead of failing.** A sequence is invalid
  when it has fewer than 2 or more than 20 keypoints, doesn't start at time 0 and end at 1, has
  times out of order, or has a colour outside 0 to 1.
- **Unknown easing values.** An unknown easing style or direction reads back as Quad or Out.

## Known gaps here

- `PhysicalProperties` here has no `AcousticAbsorption`. A custom value is written with 1 there and
  the sixth float is dropped on decode, so a material's own value is lost (Studio writes 0.25 for
  Wood, for example).
- `SecurityCapabilities` isn't a datatype here yet, so tag 22 reads back as nil.
