//! The attribute blob Roblox packs into a single string property, read by
//! [`decode`] and written back by [`encode`].
//!
//! `AttributesSerialize` (instance attributes) and `StyleRule`'s
//! `PropertiesSerialize` share one format: a `u32` count followed by that many
//! `name`/`type id`/`value` triples, every scalar little-endian. It is kept as
//! an opaque [`Variant::String`]/[`Variant::Unknown`] in the DOM and decoded
//! here on demand, so a file round-trips byte for byte whether or not this
//! module understands every type in it.
//!
//! The type ids are the attribute format's own and do not line up with the
//! binary format's property type ids, `0x0F` is a `Color3` here and a `Ref`
//! there.
//!
//! An `Instance` attribute (`0x25`) is a `u32` little-endian referent: the
//! same number the file's `INST`/`PRNT` chunks and `Ref` properties use for
//! the target, plain rather than interleaved or zigzagged. Evidence: an
//! `AnimationGraphDefinition` saved by Roblox Studio
//! (`rbx_animation/tests/fixtures/studio_state_machine.rbxm`), whose
//! `EntryState` holds `0x25 0b 00 00 00` for the `ObjectValue` at referent
//! 11. It decodes to a [`Variant::Ref`] whose id *is* that referent:
//! `rbx_binary` gives every instance it reads its file referent as its DOM
//! `Ref` and writes each `Ref` back as its referent, so for a binary file
//! the referent map is the identity and the blob needs no rewriting on load
//! or save. Code that renumbers instances (a paste, Save to File) carries
//! these through [`remap_refs`] as it does `Ref` properties. A nil
//! `Instance` attribute cannot exist, `SetAttribute(name, nil)` removes the
//! attribute, so no null referent is written.
//!
//! XML referents are strings (`RBX…`) that a `u32` cannot name, so Studio
//! writes an `Instance` attribute in an XML file outside the blob, as a
//! `__attrRef_<name>` `Ref` property; `rbx_xml` folds it into the blob on
//! reading and splits it back out on writing, so the DOM holds it the same
//! way whichever format a file came from.

use std::collections::BTreeMap;

use crate::reference::Ref;
use crate::rotation::{self, RAW_ROTATION_ID};
use crate::variant::{
    CFrameData, Color3Data, ColorSequence, ColorSequenceKeypoint, Font, FontStyle, NumberRange,
    NumberSequence, NumberSequenceKeypoint, Rect, UDim, UDim2, Variant, Vector2Data, Vector3Data,
};

/// Every attribute in `value`, or an empty map where there are none.
///
/// A blob this cannot read decodes to nothing rather than to a partial map:
/// the entries are variable-length and packed end to end, so one unknown type
/// id leaves no way to find where the next name begins.
pub fn decode(value: Option<&Variant>) -> BTreeMap<String, Variant> {
    let bytes = match value {
        Some(Variant::String(text)) => text.as_bytes(),
        Some(Variant::Unknown { raw, .. }) => raw.as_slice(),
        _ => return BTreeMap::new(),
    };
    read_all(&mut Cursor(bytes)).unwrap_or_default()
}

/// What [`decode`] holds under `name`, with what [`enum_types`] does, for a
/// script that asks for one attribute of the dozens a game keeps on a
/// character.
pub fn decode_one(value: Option<&Variant>, name: &str) -> Option<(Variant, Option<String>)> {
    let bytes = match value? {
        Variant::String(text) => text.as_bytes(),
        Variant::Unknown { raw, .. } => raw.as_slice(),
        _ => return None,
    };
    let mut cursor = Cursor(bytes);
    let mut found = None;
    // To the end whatever is found: a blob that can't be read whole holds
    // nothing, and of two entries of one name the last counts.
    for _ in 0..cursor.u32()? {
        let wanted = cursor.str()? == name;
        let entry = cursor.0;
        let value = cursor.value()?;
        if wanted {
            found = Some((value, entry));
        }
    }
    let (value, entry) = found?;
    let mut entry = Cursor(entry);
    let named = matches!(value, Variant::Enum(_)) && cursor.0.is_empty();
    let enum_type = named.then(|| {
        entry.u8()?;
        entry.string()
    });
    Some((value, enum_type.flatten()))
}

fn read_all(cursor: &mut Cursor<'_>) -> Option<BTreeMap<String, Variant>> {
    let mut attributes = BTreeMap::new();
    // An empty property is the common case: no attributes were ever set.
    if cursor.0.is_empty() {
        return Some(attributes);
    }
    for _ in 0..cursor.u32()? {
        let name = cursor.string()?;
        let value = cursor.value()?;
        attributes.insert(name, value);
    }
    Some(attributes)
}

/// The property an instance's attributes are stored in.
const ATTRIBUTES: &str = "AttributesSerialize";

/// The attribute type id of an `Instance` value; see the module doc.
pub const INSTANCE_TYPE_ID: u8 = 0x25;

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn str(&mut self) -> Option<&'a str> {
        let length = self.u32()? as usize;
        std::str::from_utf8(self.take(length)?).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.str().map(str::to_owned)
    }

    fn udim(&mut self) -> Option<UDim> {
        Some(UDim {
            scale: self.f32()?,
            offset: self.i32()?,
        })
    }

    fn vector2(&mut self) -> Option<Vector2Data> {
        Some(Vector2Data {
            x: self.f32()?,
            y: self.f32()?,
        })
    }

    fn color3(&mut self) -> Option<Color3Data> {
        Some(Color3Data {
            r: self.f32()?,
            g: self.f32()?,
            b: self.f32()?,
        })
    }

    /// A `CFrame`: a position, then one rotation-id byte that is either an
    /// entry in [`rotation`]'s table of axis-aligned bases or `0`, meaning
    /// nine raw floats (the row-major matrix `CFrameData` holds) follow.
    fn cframe(&mut self) -> Option<CFrameData> {
        let position = Vector3Data {
            x: self.f32()?,
            y: self.f32()?,
            z: self.f32()?,
        };
        let rotation = match self.u8()? {
            RAW_ROTATION_ID => {
                let mut matrix = [0.0; 9];
                for component in &mut matrix {
                    *component = self.f32()?;
                }
                matrix
            }
            // An id outside the table leaves no way to know how many bytes
            // belong to this value, so the blob is unreadable from here on.
            id => rotation::basic_rotation(id)?,
        };
        Some(CFrameData { position, rotation })
    }

    /// One value, its type read from the leading id byte.
    fn value(&mut self) -> Option<Variant> {
        Some(match self.u8()? {
            0x02 => Variant::String(self.string()?),
            0x03 => Variant::Bool(self.u8()? != 0),
            0x04 => Variant::Int32(self.i32()?),
            0x05 => Variant::Float32(self.f32()?),
            0x06 => Variant::Float64(self.f64()?),
            0x09 => Variant::UDim(self.udim()?),
            0x0A => Variant::UDim2(UDim2 {
                x: self.udim()?,
                y: self.udim()?,
            }),
            0x0E => Variant::BrickColor(self.u32()?),
            0x0F => Variant::Color3(self.color3()?),
            0x10 => Variant::Vector2(self.vector2()?),
            0x11 => Variant::Vector3(Vector3Data {
                x: self.f32()?,
                y: self.f32()?,
                z: self.f32()?,
            }),
            0x14 => Variant::CFrame(self.cframe()?),
            // The enum's type name is written out beside the ordinal; only the
            // ordinal survives, which is all `Variant::Enum` holds anywhere
            // else in this crate.
            0x15 => {
                let _ty = self.string()?;
                Variant::Enum(self.u32()?)
            }
            0x17 => {
                let count = self.u32()?;
                let mut keypoints = Vec::with_capacity(count.min(1024) as usize);
                for _ in 0..count {
                    keypoints.push(NumberSequenceKeypoint {
                        envelope: self.f32()?,
                        time: self.f32()?,
                        value: self.f32()?,
                    });
                }
                Variant::NumberSequence(NumberSequence { keypoints })
            }
            0x19 => {
                let count = self.u32()?;
                let mut keypoints = Vec::with_capacity(count.min(1024) as usize);
                for _ in 0..count {
                    // The envelope of a `ColorSequenceKeypoint` is always zero;
                    // it is written all the same.
                    keypoints.push(ColorSequenceKeypoint {
                        envelope: self.f32()?,
                        time: self.f32()?,
                        color: self.color3()?,
                    });
                }
                Variant::ColorSequence(ColorSequence { keypoints })
            }
            0x1B => Variant::NumberRange(NumberRange {
                min: self.f32()?,
                max: self.f32()?,
            }),
            0x1C => Variant::Rect(Rect {
                min: self.vector2()?,
                max: self.vector2()?,
            }),
            INSTANCE_TYPE_ID => Variant::Ref(Ref::new(self.u32()?)),
            0x21 => {
                let weight = self.u16()?;
                let style = self.u8()?;
                let family = self.string()?;
                let cached = self.string()?;
                Variant::Font(Font {
                    family,
                    weight,
                    style: FontStyle::from(style),
                    cached_face_id: (!cached.is_empty()).then_some(cached),
                })
            }
            _ => return None,
        })
    }
}

/// The blob [`decode`] would read back as `attributes`, or `None` when one of
/// the values has no type id here.
///
/// `enum_type` names the enum a [`Variant::Enum`] belongs to: the format
/// writes that name beside the ordinal and `Variant::Enum` only carries the
/// ordinal, so the caller, which knows the class the property sits on, has
/// to supply it. An enum whose name it cannot give is refused rather than
/// written with an empty one, since nothing here can say whether Roblox's own
/// reader needs it.
///
/// Every value is written in the same little-endian layout `decode`'s cursor
/// reads, so the pair round-trips byte for byte for a blob this module
/// understands whole.
pub fn encode(
    attributes: &BTreeMap<String, Variant>,
    enum_type: impl Fn(&str) -> Option<String>,
) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.extend((attributes.len() as u32).to_le_bytes());
    for (name, value) in attributes {
        string(&mut out, name);
        write(&mut out, value, || enum_type(name))?;
    }
    Some(out)
}

fn string(out: &mut Vec<u8>, text: &str) {
    out.extend((text.len() as u32).to_le_bytes());
    out.extend(text.as_bytes());
}

fn udim(out: &mut Vec<u8>, value: &UDim) {
    out.extend(value.scale.to_le_bytes());
    out.extend(value.offset.to_le_bytes());
}

fn vector2(out: &mut Vec<u8>, value: &Vector2Data) {
    out.extend(value.x.to_le_bytes());
    out.extend(value.y.to_le_bytes());
}

fn color3(out: &mut Vec<u8>, value: &Color3Data) {
    out.extend(value.r.to_le_bytes());
    out.extend(value.g.to_le_bytes());
    out.extend(value.b.to_le_bytes());
}

/// One value, its type id first, the exact inverse of `Cursor::value`.
fn write(out: &mut Vec<u8>, value: &Variant, enum_type: impl Fn() -> Option<String>) -> Option<()> {
    match value {
        Variant::String(text) => {
            out.push(0x02);
            string(out, text);
        }
        Variant::Bool(flag) => out.extend([0x03, u8::from(*flag)]),
        Variant::Int32(number) => {
            out.push(0x04);
            out.extend(number.to_le_bytes());
        }
        Variant::Float32(number) => {
            out.push(0x05);
            out.extend(number.to_le_bytes());
        }
        Variant::Float64(number) => {
            out.push(0x06);
            out.extend(number.to_le_bytes());
        }
        Variant::UDim(value) => {
            out.push(0x09);
            udim(out, value);
        }
        Variant::UDim2(value) => {
            out.push(0x0A);
            udim(out, &value.x);
            udim(out, &value.y);
        }
        Variant::BrickColor(index) => {
            out.push(0x0E);
            out.extend(index.to_le_bytes());
        }
        Variant::Color3(value) => {
            out.push(0x0F);
            color3(out, value);
        }
        Variant::Vector2(value) => {
            out.push(0x10);
            vector2(out, value);
        }
        Variant::Vector3(value) => {
            out.push(0x11);
            out.extend(value.x.to_le_bytes());
            out.extend(value.y.to_le_bytes());
            out.extend(value.z.to_le_bytes());
        }
        Variant::CFrame(frame) => {
            out.push(0x14);
            out.extend(frame.position.x.to_le_bytes());
            out.extend(frame.position.y.to_le_bytes());
            out.extend(frame.position.z.to_le_bytes());
            // Studio writes the one-byte id whenever the rotation has one,
            // so re-encoding a file it wrote reproduces its bytes.
            match rotation::basic_rotation_id(&frame.rotation) {
                Some(id) => out.push(id),
                None => {
                    out.push(RAW_ROTATION_ID);
                    for component in frame.rotation {
                        out.extend(component.to_le_bytes());
                    }
                }
            }
        }
        Variant::Enum(ordinal) => {
            out.push(0x15);
            string(out, &enum_type()?);
            out.extend(ordinal.to_le_bytes());
        }
        Variant::NumberSequence(sequence) => {
            out.push(0x17);
            out.extend((sequence.keypoints.len() as u32).to_le_bytes());
            for keypoint in &sequence.keypoints {
                out.extend(keypoint.envelope.to_le_bytes());
                out.extend(keypoint.time.to_le_bytes());
                out.extend(keypoint.value.to_le_bytes());
            }
        }
        Variant::ColorSequence(sequence) => {
            out.push(0x19);
            out.extend((sequence.keypoints.len() as u32).to_le_bytes());
            for keypoint in &sequence.keypoints {
                out.extend(keypoint.envelope.to_le_bytes());
                out.extend(keypoint.time.to_le_bytes());
                color3(out, &keypoint.color);
            }
        }
        Variant::NumberRange(range) => {
            out.push(0x1B);
            out.extend(range.min.to_le_bytes());
            out.extend(range.max.to_le_bytes());
        }
        Variant::Rect(rect) => {
            out.push(0x1C);
            vector2(out, &rect.min);
            vector2(out, &rect.max);
        }
        Variant::Font(font) => {
            out.push(0x21);
            out.extend(font.weight.to_le_bytes());
            out.push(u8::from(font.style));
            string(out, &font.family);
            string(out, font.cached_face_id.as_deref().unwrap_or(""));
        }
        Variant::Ref(target) => {
            out.push(INSTANCE_TYPE_ID);
            out.extend(target.value().to_le_bytes());
        }
        _ => return None,
    }
    Some(())
}

/// `value` (an attribute blob) with every `Instance` attribute's target
/// passed through `map`, for code that gives instances new `Ref`s: a target
/// `map` answers `None` for is dropped along with its attribute. `None` when
/// the blob holds no `Instance` attribute or cannot be read whole, in which
/// case the caller keeps `value` as it is.
///
/// Every other entry is copied byte for byte, so an enum's type name (which
/// [`decode`] does not keep) survives.
pub fn remap_refs(value: &Variant, map: impl Fn(Ref) -> Option<Ref>) -> Option<Variant> {
    let bytes = match value {
        Variant::String(text) => text.as_bytes(),
        Variant::Unknown { raw, .. } => raw.as_slice(),
        _ => return None,
    };
    let mut cursor = Cursor(bytes);
    let count = cursor.u32()?;
    let mut kept = 0u32;
    let mut body = Vec::with_capacity(bytes.len());
    let mut changed = false;
    for _ in 0..count {
        let start = bytes.len() - cursor.0.len();
        cursor.string()?;
        let value_at = bytes.len() - cursor.0.len();
        let value = cursor.value()?;
        let end = bytes.len() - cursor.0.len();
        match value {
            Variant::Ref(target) => {
                changed = true;
                if let Some(target) = map(target) {
                    body.extend(&bytes[start..=value_at]);
                    body.extend(target.value().to_le_bytes());
                    kept += 1;
                }
            }
            _ => {
                body.extend(&bytes[start..end]);
                kept += 1;
            }
        }
    }
    if !changed || !cursor.0.is_empty() {
        return None;
    }
    let mut out = kept.to_le_bytes().to_vec();
    out.extend(body);
    // A blob that is no longer valid UTF-8 cannot stay a `String`; the
    // binary writer sends both the same way.
    Some(match String::from_utf8(out) {
        Ok(text) if matches!(value, Variant::String(_)) => Variant::String(text),
        Ok(text) => Variant::Unknown {
            type_id: 0x01,
            raw: text.into_bytes().into(),
        },
        Err(err) => Variant::Unknown {
            type_id: 0x01,
            raw: err.into_bytes().into(),
        },
    })
}

/// `value`, held by the property `name`, as it reads on a copy of its
/// instance: a reference, a `Ref` property's or an `Instance` attribute's,
/// goes through `map`, and one `map` answers `None` for is dropped (`None`
/// here for the property, the entry alone for an attribute). Anything else is
/// cloned.
pub fn copied_value(
    name: &str,
    value: &Variant,
    map: impl Fn(Ref) -> Option<Ref>,
) -> Option<Variant> {
    match value {
        Variant::Ref(target) => map(*target).map(Variant::Ref),
        blob if name == ATTRIBUTES => Some(remap_refs(blob, map).unwrap_or_else(|| blob.clone())),
        other => Some(other.clone()),
    }
}

/// Every instance the `Instance` attributes of `value` name.
pub fn refs(value: Option<&Variant>) -> impl Iterator<Item = Ref> {
    decode(value).into_values().filter_map(|value| match value {
        Variant::Ref(target) => Some(target),
        _ => None,
    })
}

/// Each entry of the blob `value`: its name, its decoded value and its raw
/// bytes (name, type id and value, exactly as stored), for code that mixes
/// entries of two blobs without re-encoding them, an enum's type name,
/// which [`decode`] does not keep, survives that way. `None` when the blob
/// cannot be read whole.
pub(crate) fn split_entries(value: &Variant) -> Option<Vec<(String, Variant, Vec<u8>)>> {
    let bytes = match value {
        Variant::String(text) => text.as_bytes(),
        Variant::Unknown { raw, .. } => raw.as_slice(),
        _ => return None,
    };
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let mut cursor = Cursor(bytes);
    let mut entries = Vec::new();
    for _ in 0..cursor.u32()? {
        let start = bytes.len() - cursor.0.len();
        let name = cursor.string()?;
        let value = cursor.value()?;
        let end = bytes.len() - cursor.0.len();
        entries.push((name, value, bytes[start..end].to_vec()));
    }
    cursor.0.is_empty().then_some(entries)
}

/// The enum name each `EnumItem` attribute of `value` is written with, by
/// attribute name ([`decode`] keeps only the ordinal).
pub fn enum_types(value: Option<&Variant>) -> BTreeMap<String, String> {
    let entries = value.and_then(split_entries).unwrap_or_default();
    entries
        .into_iter()
        .filter(|(_, v, _)| matches!(v, Variant::Enum(_)))
        .filter_map(|(name, _, raw)| {
            let mut cursor = Cursor(&raw);
            cursor.string()?;
            cursor.u8()?;
            Some((name, cursor.string()?))
        })
        .collect()
}

/// The blob `value` with attribute `name` set to `new`, or removed when
/// `new` is `None`; every other entry is kept byte for byte. `enum_type`
/// names the enum when `new` is a [`Variant::Enum`]. `None` when `value`
/// cannot be read whole or `new` has no type id here. A blob that is no
/// longer valid UTF-8 comes back as `Unknown` like [`remap_refs`] does.
pub fn set_attribute(
    value: Option<&Variant>,
    name: &str,
    new: Option<&Variant>,
    enum_type: Option<&str>,
) -> Option<Variant> {
    let entries = match value {
        Some(v) => split_entries(v)?,
        None => Vec::new(),
    };
    let mut body = Vec::new();
    let mut count = 0u32;
    let mut placed = false;
    for (entry, _, raw) in &entries {
        if entry == name {
            placed = true;
            let Some(new) = new else { continue };
            string(&mut body, name);
            write(&mut body, new, || enum_type.map(str::to_string))?;
        } else {
            body.extend(raw);
        }
        count += 1;
    }
    if let (false, Some(new)) = (placed, new) {
        string(&mut body, name);
        write(&mut body, new, || enum_type.map(str::to_string))?;
        count += 1;
    }
    Some(blob(count, body, value))
}

/// What a client's attributes become when the server's blob for the same
/// instance goes from `old` to `new`: Roblox replicates attributes one at a
/// time, so only the entries the server changed, added or removed reach the
/// client, and one a client's own script set (which never replicates up)
/// stays. `old` is `None` when the client hasn't seen the server's blob
/// yet: then nothing counts as removed. `None` when a blob can't be read.
pub fn merge_replicated(
    client: Option<&Variant>,
    old: Option<&Variant>,
    new: Option<&Variant>,
) -> Option<Variant> {
    let entries = |v: Option<&Variant>| match v {
        Some(v) => split_entries(v),
        None => Some(Vec::new()),
    };
    let kind = client.or(new);
    let (mine, old, new) = (entries(client)?, entries(old)?, entries(new)?);
    let raw_in = |list: &[(String, Variant, Vec<u8>)], name: &str| {
        list.iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, _, raw)| raw.clone())
    };
    let mut out: Vec<(String, Vec<u8>)> = mine
        .iter()
        .filter(|(name, _, _)| {
            // Removed on the server since it was last sent.
            !(raw_in(&old, name).is_some() && raw_in(&new, name).is_none())
        })
        .map(|(name, _, raw)| (name.clone(), raw.clone()))
        .collect();
    for (name, _, raw) in &new {
        if raw_in(&old, name).as_ref() == Some(raw) {
            continue;
        }
        match out.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = raw.clone(),
            None => out.push((name.clone(), raw.clone())),
        }
    }
    let body = out
        .iter()
        .flat_map(|(_, raw)| raw.iter().copied())
        .collect();
    Some(blob(out.len() as u32, body, kind))
}

/// The blob of only those entries of `value` that `keep` picks, by index
/// into its entries (see [`split_entries`]); `None` when it can't be read.
pub fn keep_entries(
    value: &Variant,
    keep: impl FnOnce(&[(String, Variant, Vec<u8>)]) -> Vec<usize>,
) -> Option<Variant> {
    let entries = split_entries(value)?;
    let kept = keep(&entries);
    let body = kept
        .iter()
        .flat_map(|&i| entries[i].2.iter().copied())
        .collect();
    Some(blob(kept.len() as u32, body, Some(value)))
}

/// A blob of `count` entries written out in `body`, the same kind of
/// `Variant` as `value` was.
fn blob(count: u32, body: Vec<u8>, value: Option<&Variant>) -> Variant {
    let mut out = Vec::new();
    if count > 0 {
        out.extend(count.to_le_bytes());
        out.extend(body);
    }
    match String::from_utf8(out) {
        Ok(text) if !matches!(value, Some(Variant::Unknown { .. })) => Variant::String(text),
        Ok(text) => Variant::Unknown {
            type_id: 0x01,
            raw: text.into_bytes().into(),
        },
        Err(err) => Variant::Unknown {
            type_id: 0x01,
            raw: err.into_bytes().into(),
        },
    }
}

/// The `CollectionService` tags of an instance: the `Tags` property is the tag
/// names run together, separated by NUL bytes. Studio 0.744 saves it as a
/// SharedString, which both readers hand back as `Unknown`, so that reads too.
pub fn tags(value: Option<&Variant>) -> Vec<&str> {
    let text = match value {
        Some(Variant::String(text)) => text.as_str(),
        Some(Variant::Unknown { raw, .. }) => match std::str::from_utf8(raw) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    text.split('\0').filter(|tag| !tag.is_empty()).collect()
}

/// The `Tags` property text for `tags`: the exact inverse of [`tags`]: each
/// name followed by its own NUL, the same shape a Studio-written file already
/// round-trips through [`tags`] (see this module's tests). A tag holding a
/// NUL byte itself would read back as two, so the caller is expected to have
/// refused one before this is called, this function does not check, the
/// same way [`encode`] does not validate an attribute name.
pub fn encode_tags(tags: &[&str]) -> String {
    tags.iter().map(|tag| format!("{tag}\0")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `StyleRule.PropertiesSerialize` exactly as Roblox Studio wrote it into
    /// `rojo-rbx/rbx-test-files`' `models/stylesheet` sample, for a rule whose
    /// only property is `Size = UDim2.new(1, 0, 0.5, 0)`.
    const REAL_STYLE_RULE: &[u8] = &[
        0x01, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x53, 0x69, 0x7a, 0x65, 0x0a, 0x00, 0x00,
        0x80, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x00, 0x00, 0x00, 0x00,
    ];

    fn blob(bytes: &[u8]) -> Variant {
        Variant::Unknown {
            type_id: 0x01,
            raw: bytes.to_vec().into(),
        }
    }

    #[test]
    fn one_attribute_reads_as_all_of_them_do() {
        let all: BTreeMap<String, Variant> = [
            ("Health", Variant::Float64(3.5)),
            ("Kind", Variant::Enum(4)),
            ("Owner", Variant::String("someone".into())),
            ("", Variant::Bool(true)),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .into();
        let whole = encode(&all, |_| Some("KeyCode".into())).unwrap();
        // Twice the same name, cut short, and with bytes to spare.
        let mut twice = whole.clone();
        twice[0] += 1;
        string(&mut twice, "Health");
        write(&mut twice, &Variant::Bool(false), || None).unwrap();
        let mut spare = whole.clone();
        spare.push(0);
        let blobs = [&whole[..], &twice, &spare, &whole[..whole.len() - 1], &[]];
        for blob in blobs.map(blob) {
            for name in ["Health", "Kind", "Owner", "", "Missing"] {
                let value = decode(Some(&blob)).remove(name);
                let enum_type = enum_types(Some(&blob)).remove(name);
                assert_eq!(
                    decode_one(Some(&blob), name),
                    value.map(|value| (value, enum_type)),
                    "{name} of {blob:?}"
                );
            }
        }
        assert_eq!(decode_one(None, "Health"), None);
    }

    /// One entry named `name` holding `value`, with the count header.
    fn one(name: &str, value: &[u8]) -> Vec<u8> {
        let mut bytes = vec![1, 0, 0, 0];
        bytes.extend((name.len() as u32).to_le_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend(value);
        bytes
    }

    /// The two `CFrame` examples `rojo-rbx/rbx-dom`'s attribute format
    /// document prints byte for byte (`docs/attributes.md`): a bare
    /// translation, which takes the one-byte id `02`, and a 45 degree turn
    /// about Y, which takes the raw nine floats.
    const SPEC_TRANSLATED: &[u8] = &[
        0x14, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x40, 0x40, 0x02,
    ];
    const SPEC_TURNED: &[u8] = &[
        0x14, 0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x40, 0x40, 0x00, 0xf3,
        0x04, 0x35, 0x3f, 0x00, 0x00, 0x00, 0x00, 0xf3, 0x04, 0x35, 0x3f, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x00, 0x00, 0xf3, 0x04, 0x35, 0xbf, 0x00, 0x00, 0x00,
        0x00, 0xf3, 0x04, 0x35, 0x3f,
    ];

    fn frame_at_1_2_3(rotation: [f32; 9]) -> Variant {
        Variant::CFrame(CFrameData {
            position: Vector3Data {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            rotation,
        })
    }

    #[test]
    fn a_cframe_with_an_axis_aligned_rotation_reads_from_its_one_byte_id() {
        let decoded = decode(Some(&blob(&one("Pivot", SPEC_TRANSLATED))));
        assert_eq!(decoded["Pivot"], frame_at_1_2_3(rotation::IDENTITY));
    }

    #[test]
    fn a_cframe_with_a_free_rotation_reads_its_nine_floats() {
        let decoded = decode(Some(&blob(&one("Pivot", SPEC_TURNED))));
        let s = std::f32::consts::FRAC_1_SQRT_2;
        assert_eq!(
            decoded["Pivot"],
            frame_at_1_2_3([s, 0.0, s, 0.0, 1.0, 0.0, -s, 0.0, s])
        );
    }

    #[test]
    fn a_cframe_re_encodes_to_the_bytes_the_spec_prints() {
        for spec in [SPEC_TRANSLATED, SPEC_TURNED] {
            let original = one("Pivot", spec);
            let attributes = decode(Some(&blob(&original)));
            let again = encode(&attributes, |_| None).expect("a CFrame attribute should encode");
            assert_eq!(again, original);
        }
    }

    #[test]
    fn a_cframe_no_longer_takes_the_attributes_after_it_with_it() {
        let mut bytes = vec![2, 0, 0, 0];
        bytes.extend(1u32.to_le_bytes());
        bytes.push(b'A');
        bytes.extend(SPEC_TRANSLATED);
        bytes.extend(1u32.to_le_bytes());
        bytes.push(b'B');
        bytes.extend([0x03, 0x01]);

        let decoded = decode(Some(&blob(&bytes)));
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded["B"], Variant::Bool(true));
    }

    #[test]
    fn a_cframe_with_a_rotation_id_outside_the_table_is_unreadable() {
        // 0x01 and 0x04 are among the 12 collisions the table rejects; the
        // reader cannot know the value's length, so it reads nothing.
        let mut bad = SPEC_TRANSLATED.to_vec();
        *bad.last_mut().unwrap() = 0x01;
        assert!(decode(Some(&blob(&one("Pivot", &bad)))).is_empty());
    }

    #[test]
    fn a_style_rule_written_by_studio_decodes_to_its_one_property() {
        let decoded = decode(Some(&blob(REAL_STYLE_RULE)));

        assert_eq!(
            decoded.get("Size"),
            Some(&Variant::UDim2(UDim2 {
                x: UDim {
                    scale: 1.0,
                    offset: 0
                },
                y: UDim {
                    scale: 0.5,
                    offset: 0
                },
            }))
        );
    }

    #[test]
    fn every_type_a_gui_property_can_hold_decodes() {
        let cases: Vec<(&[u8], Variant)> = vec![
            (&[0x03, 0x01], Variant::Bool(true)),
            (&[0x04, 0x07, 0x00, 0x00, 0x00], Variant::Int32(7)),
            (&[0x05, 0x00, 0x00, 0x80, 0x3f], Variant::Float32(1.0)),
            (&[0x06, 0, 0, 0, 0, 0, 0, 0xf0, 0x3f], Variant::Float64(1.0)),
            (
                &[0x09, 0x00, 0x00, 0x00, 0x3f, 0x0a, 0x00, 0x00, 0x00],
                Variant::UDim(UDim {
                    scale: 0.5,
                    offset: 10,
                }),
            ),
            (
                &[0x0f, 0, 0, 0x80, 0x3f, 0, 0, 0, 0, 0, 0, 0, 0],
                Variant::Color3(Color3Data {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                }),
            ),
            (
                &[0x10, 0, 0, 0, 0x3f, 0, 0, 0x80, 0x3f],
                Variant::Vector2(Vector2Data { x: 0.5, y: 1.0 }),
            ),
            (
                &[0x1b, 0, 0, 0, 0, 0, 0, 0x80, 0x3f],
                Variant::NumberRange(NumberRange { min: 0.0, max: 1.0 }),
            ),
            (&[0x0e, 0x18, 0x01, 0x00, 0x00], Variant::BrickColor(280)),
            // An `EnumItem` writes its enum's name before the ordinal.
            (
                &[
                    0x15, 0x04, 0x00, 0x00, 0x00, b'F', b'o', b'n', b't', 0x03, 0, 0, 0,
                ],
                Variant::Enum(3),
            ),
            (
                &[0x02, 0x02, 0x00, 0x00, 0x00, b'h', b'i'],
                Variant::String("hi".into()),
            ),
        ];

        for (encoded, expected) in cases {
            assert_eq!(
                decode(Some(&blob(&one("Token", encoded)))).get("Token"),
                Some(&expected),
                "decoding {encoded:02x?}"
            );
        }
    }

    #[test]
    fn a_font_keeps_its_family_weight_and_style() {
        let mut value = vec![0x21, 0x90, 0x01, 0x01];
        value.extend(4u32.to_le_bytes());
        value.extend(b"Sans");
        value.extend(0u32.to_le_bytes());

        assert_eq!(
            decode(Some(&blob(&one("Face", &value)))).get("Face"),
            Some(&Variant::Font(Font {
                family: "Sans".into(),
                weight: 400,
                style: FontStyle::Italic,
                cached_face_id: None,
            }))
        );
    }

    #[test]
    fn an_empty_or_absent_blob_is_no_attributes() {
        assert!(decode(None).is_empty());
        assert!(decode(Some(&Variant::String(String::new()))).is_empty());
    }

    #[test]
    fn a_type_this_cannot_read_takes_the_whole_blob_with_it() {
        // 0x7F is no type this format defines: the entries that follow it
        // can no longer be found.
        let mut bytes = vec![2, 0, 0, 0];
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"Here");
        bytes.extend([0x03, 0x01]);
        bytes.extend(4u32.to_le_bytes());
        bytes.extend(b"Gone");
        bytes.push(0x7F);

        assert!(decode(Some(&blob(&bytes))).is_empty());
    }

    #[test]
    fn a_truncated_blob_decodes_to_nothing() {
        assert!(decode(Some(&blob(&REAL_STYLE_RULE[..20]))).is_empty());
    }

    /// `encode` is the inverse of `decode` for every type the cursor reads,
    /// the blob, not just the map, so a re-encoded property is byte for byte
    /// what Studio would have written.
    #[test]
    fn every_type_the_decoder_reads_round_trips_through_encode() {
        let attributes: BTreeMap<String, Variant> = [
            ("AString", Variant::String("hi".into())),
            ("Bool", Variant::Bool(true)),
            ("Int", Variant::Int32(-7)),
            ("Float", Variant::Float32(0.25)),
            ("Double", Variant::Float64(0.125)),
            (
                "Dim",
                Variant::UDim(UDim {
                    scale: 0.5,
                    offset: 10,
                }),
            ),
            (
                "Dim2",
                Variant::UDim2(UDim2 {
                    x: UDim {
                        scale: 1.0,
                        offset: 0,
                    },
                    y: UDim {
                        scale: 0.5,
                        offset: -4,
                    },
                }),
            ),
            ("Brick", Variant::BrickColor(280)),
            (
                "Colour",
                Variant::Color3(Color3Data {
                    r: 1.0,
                    g: 0.0,
                    b: 0.5,
                }),
            ),
            ("Two", Variant::Vector2(Vector2Data { x: 0.5, y: 1.0 })),
            (
                "Three",
                Variant::Vector3(Vector3Data {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                }),
            ),
            ("Member", Variant::Enum(3)),
            (
                "Numbers",
                Variant::NumberSequence(NumberSequence {
                    keypoints: vec![
                        NumberSequenceKeypoint {
                            envelope: 0.0,
                            time: 0.0,
                            value: 1.0,
                        },
                        NumberSequenceKeypoint {
                            envelope: 0.25,
                            time: 1.0,
                            value: 0.0,
                        },
                    ],
                }),
            ),
            (
                "Colours",
                Variant::ColorSequence(ColorSequence {
                    keypoints: vec![ColorSequenceKeypoint {
                        envelope: 0.0,
                        time: 0.5,
                        color: Color3Data {
                            r: 0.0,
                            g: 1.0,
                            b: 0.0,
                        },
                    }],
                }),
            ),
            (
                "Range",
                Variant::NumberRange(NumberRange { min: 0.0, max: 8.0 }),
            ),
            (
                "Box",
                Variant::Rect(Rect {
                    min: Vector2Data { x: 0.0, y: 1.0 },
                    max: Vector2Data { x: 2.0, y: 3.0 },
                }),
            ),
            (
                "Face",
                Variant::Font(Font {
                    family: "Sans".into(),
                    weight: 700,
                    style: FontStyle::Italic,
                    cached_face_id: Some("rbxasset://x".into()),
                }),
            ),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();

        let bytes = encode(&attributes, |_| Some("Font".to_owned())).expect("encodable");

        assert_eq!(decode(Some(&blob(&bytes))), attributes);
    }

    /// The blob a re-encode writes is the same bytes Studio wrote, not just
    /// the same map, what makes writing one back to `PropertiesSerialize`
    /// safe.
    #[test]
    fn a_studio_written_rule_re_encodes_to_the_same_bytes() {
        let decoded = decode(Some(&blob(REAL_STYLE_RULE)));

        assert_eq!(encode(&decoded, |_| None).as_deref(), Some(REAL_STYLE_RULE));
    }

    /// `Variant::Enum` carries no enum name, so one the caller cannot name
    /// is refused rather than written with an empty name that Roblox's own
    /// reader may or may not accept.
    #[test]
    fn an_enum_with_no_type_name_is_refused() {
        let attributes = BTreeMap::from([("Member".to_owned(), Variant::Enum(1))]);

        assert_eq!(encode(&attributes, |_| None), None);
    }

    /// A value the cursor never produces (`decode` stops at an unknown type
    /// id) has no id to write either.
    #[test]
    fn a_type_the_decoder_cannot_read_cannot_be_encoded() {
        let attributes = BTreeMap::from([("Where".to_owned(), Variant::Int64(1))]);

        assert_eq!(encode(&attributes, |_| Some("Font".to_owned())), None);
    }

    #[test]
    fn tags_read_from_a_shared_string_too() {
        let value = Variant::Unknown {
            type_id: 0x1C,
            raw: b"Coin\0Hazard\0".to_vec().into(),
        };

        assert_eq!(tags(Some(&value)), ["Coin", "Hazard"]);
    }

    #[test]
    fn tags_are_split_on_nul_and_never_empty() {
        let value = Variant::String("Container\0BlueOnHover\0".into());

        assert_eq!(tags(Some(&value)), ["Container", "BlueOnHover"]);
        assert!(tags(Some(&Variant::String(String::new()))).is_empty());
        assert!(tags(None).is_empty());
    }

    #[test]
    fn encode_tags_is_the_inverse_of_tags() {
        assert_eq!(
            encode_tags(&["Container", "BlueOnHover"]),
            "Container\0BlueOnHover\0"
        );
        assert_eq!(
            tags(Some(&Variant::String(encode_tags(&["Alone"])))),
            ["Alone"]
        );
        assert_eq!(encode_tags(&[]), "");
    }

    /// `EntryState` as Roblox Studio saved it on a `StateMachineNode`
    /// (`rbx_animation/tests/fixtures/studio_state_machine.rbxm`): the
    /// `ObjectValue` "State" it names is at file referent 11.
    const STUDIO_ENTRY_STATE: &[u8] = &[
        0x01, 0x00, 0x00, 0x00, 0x0a, 0x00, 0x00, 0x00, b'E', b'n', b't', b'r', b'y', b'S', b't',
        b'a', b't', b'e', 0x25, 0x0b, 0x00, 0x00, 0x00,
    ];

    #[test]
    fn an_instance_attribute_reads_as_the_referent_it_holds() {
        let read = decode(Some(&blob(STUDIO_ENTRY_STATE)));

        assert_eq!(read.len(), 1);
        assert_eq!(read["EntryState"], Variant::Ref(Ref::new(11)));
    }

    #[test]
    fn an_instance_attribute_writes_back_the_bytes_studio_saved() {
        let attributes = BTreeMap::from([("EntryState".to_owned(), Variant::Ref(Ref::new(11)))]);

        assert_eq!(
            encode(&attributes, |_| None).as_deref(),
            Some(STUDIO_ENTRY_STATE)
        );
    }

    #[test]
    fn an_instance_attribute_is_plain_little_endian() {
        let bytes = one("Target", &[0x25, 0x04, 0x03, 0x02, 0x01]);

        assert_eq!(
            decode(Some(&blob(&bytes)))["Target"],
            Variant::Ref(Ref::new(0x0102_0304))
        );
    }

    #[test]
    fn the_attributes_after_an_instance_attribute_still_read() {
        let mut bytes = vec![2, 0, 0, 0];
        bytes.extend(&STUDIO_ENTRY_STATE[4..]);
        bytes.extend(&one("Flag", &[0x03, 0x01])[4..]);

        let read = decode(Some(&blob(&bytes)));

        assert_eq!(read["EntryState"], Variant::Ref(Ref::new(11)));
        assert_eq!(read["Flag"], Variant::Bool(true));
    }

    #[test]
    fn remapping_moves_an_instance_attribute_and_keeps_the_rest_verbatim() {
        // An enum's type name is not in `decode`'s output, so only a
        // byte-level rewrite keeps it.
        let mut bytes = vec![2, 0, 0, 0];
        bytes.extend(&one("Curve", &[0x15, 1, 0, 0, 0, b'X', 3, 0, 0, 0])[4..]);
        bytes.extend(&STUDIO_ENTRY_STATE[4..]);

        let moved = remap_refs(&blob(&bytes), |r| Some(Ref::new(r.value() + 100))).unwrap();

        let mut expected = bytes.clone();
        let at = expected.len() - 4;
        expected[at..].copy_from_slice(&111u32.to_le_bytes());
        assert_eq!(moved, blob(&expected));
    }

    #[test]
    fn remapping_drops_an_instance_attribute_whose_target_is_gone() {
        let mut bytes = vec![2, 0, 0, 0];
        bytes.extend(&STUDIO_ENTRY_STATE[4..]);
        bytes.extend(&one("Flag", &[0x03, 0x01])[4..]);

        let dropped = remap_refs(&blob(&bytes), |_| None).unwrap();

        assert_eq!(dropped, blob(&one("Flag", &[0x03, 0x01])));
    }

    #[test]
    fn remapping_a_blob_without_instance_attributes_changes_nothing() {
        assert_eq!(remap_refs(&blob(REAL_STYLE_RULE), Some), None);
    }

    #[test]
    fn setting_one_attribute_keeps_the_others_and_their_enum_names() {
        let start = set_attribute(None, "Kind", Some(&Variant::Enum(3)), Some("Material")).unwrap();
        let both =
            set_attribute(Some(&start), "Speed", Some(&Variant::Float64(16.0)), None).unwrap();
        let attrs = decode(Some(&both));
        assert_eq!(attrs.get("Kind"), Some(&Variant::Enum(3)));
        assert_eq!(attrs.get("Speed"), Some(&Variant::Float64(16.0)));
        assert_eq!(
            enum_types(Some(&both)).get("Kind").map(String::as_str),
            Some("Material")
        );

        let changed =
            set_attribute(Some(&both), "Speed", Some(&Variant::Bool(true)), None).unwrap();
        assert_eq!(
            decode(Some(&changed)).get("Speed"),
            Some(&Variant::Bool(true))
        );
        let removed = set_attribute(Some(&changed), "Speed", None, None).unwrap();
        assert_eq!(removed, start);
        assert_eq!(
            set_attribute(Some(&removed), "Kind", None, None),
            Some(Variant::String(String::new()))
        );
    }
}
