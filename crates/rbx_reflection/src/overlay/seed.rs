//! Defaults for what a newer dump added, which `reflection-defaults.json`
//! can't know: without one a new property has no value to show, edit
//! against, or read back from a file that leaves it out.
//!
//! A property takes the default the dump spells out when it has one (Roblox's
//! `Full-API-Dump.json` does for most); an inherited one otherwise takes the
//! default another creatable class records for it (a new `Instance`
//! subclass's `Archivable` is `true`, as every other's); anything else takes
//! its type's zero, an enum its first item.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_dom::{
    CFrameData, Color3Data, ColorSequence, ColorSequenceKeypoint, Content, NumberRange,
    NumberSequence, NumberSequenceKeypoint, UDim, UDim2, Variant, Vector2Data, Vector3Data,
};

use crate::database::ReflectionDatabase;

impl ReflectionDatabase {
    /// Fills a default, where none is recorded, for every property of a
    /// creatable class in `new_classes`, and for every property in
    /// `new_properties` (declaring class, name) on each creatable class that
    /// inherits it. Defaults the file records are never touched.
    pub(super) fn seed_defaults(
        &mut self,
        new_classes: &HashSet<String>,
        new_properties: &HashSet<(String, String)>,
    ) {
        if new_classes.is_empty() && new_properties.is_empty() {
            return;
        }
        let mut names: Vec<&str> = self.class_names().collect();
        // Sorted so the donor a default is copied from is the same every run.
        names.sort_unstable();
        let mut donors: HashMap<(&str, &str), Option<Variant>> = HashMap::new();
        let mut fills = Vec::new();
        for &class in &names {
            if !self.is_creatable(class) {
                continue;
            }
            let is_new = new_classes.contains(class);
            for declaring in self.lineage(class) {
                for property in &self.classes[declaring].properties {
                    let wanted = is_new
                        || new_properties.contains(&(declaring.to_owned(), property.name.clone()));
                    if !wanted || self.default_value(class, &property.name).is_some() {
                        continue;
                    }
                    let spelled = property
                        .dump_default
                        .as_deref()
                        .and_then(|text| self.parse_dump_default(&property.value_type, text));
                    if let Some(value) = spelled {
                        fills.push((class.to_owned(), property.name.clone(), value));
                        continue;
                    }
                    let donor = donors
                        .entry((declaring, property.name.as_str()))
                        .or_insert_with(|| {
                            names
                                .iter()
                                .filter(|other| self.is_subclass_of(other, declaring))
                                .find_map(|other| self.default_value(other, &property.name))
                                .cloned()
                        })
                        .clone();
                    if let Some(value) = donor.or_else(|| self.zero_of(&property.value_type)) {
                        fills.push((class.to_owned(), property.name.clone(), value));
                    }
                }
            }
        }
        let defaults = Arc::make_mut(&mut self.defaults);
        for (class, property, value) in fills {
            defaults.fill(&class, &property, value);
        }
    }

    /// A `Default` from `Full-API-Dump.json` as a value of `value_type`;
    /// `None` for the dump's placeholders (`__api_dump_no_string_value__`)
    /// and types it doesn't spell.
    fn parse_dump_default(&self, value_type: &str, text: &str) -> Option<Variant> {
        if text.starts_with("__api_dump_") {
            return None;
        }
        let numbers = || -> Option<Vec<f32>> {
            text.split(|c: char| c == ',' || c == '{' || c == '}' || c.is_whitespace())
                .filter(|part| !part.is_empty())
                .map(|part| part.parse().ok())
                .collect()
        };
        let color = |n: &[f32]| Color3Data {
            r: n[0],
            g: n[1],
            b: n[2],
        };
        Some(match value_type {
            "bool" => Variant::Bool(text.parse().ok()?),
            "int" => Variant::Int32(text.parse().ok()?),
            "int64" => Variant::Int64(text.parse().ok()?),
            "float" => Variant::Float32(text.parse().ok()?),
            "double" => Variant::Float64(text.parse().ok()?),
            "string" | "ContentId" => Variant::String(text.to_owned()),
            "Vector2" => match numbers()?[..] {
                [x, y] => Variant::Vector2(Vector2Data { x, y }),
                _ => return None,
            },
            "Vector3" => match numbers()?[..] {
                [x, y, z] => Variant::Vector3(Vector3Data { x, y, z }),
                _ => return None,
            },
            "Color3" => match numbers()?[..] {
                [r, g, b] => Variant::Color3(Color3Data { r, g, b }),
                _ => return None,
            },
            "UDim" => match numbers()?[..] {
                [scale, offset] => Variant::UDim(UDim {
                    scale,
                    offset: offset as i32,
                }),
                _ => return None,
            },
            "UDim2" => match numbers()?[..] {
                [xs, xo, ys, yo] => Variant::UDim2(UDim2 {
                    x: UDim {
                        scale: xs,
                        offset: xo as i32,
                    },
                    y: UDim {
                        scale: ys,
                        offset: yo as i32,
                    },
                }),
                _ => return None,
            },
            "CFrame" => match numbers()?[..] {
                [x, y, z, r0, r1, r2, r3, r4, r5, r6, r7, r8] => Variant::CFrame(CFrameData {
                    position: Vector3Data { x, y, z },
                    rotation: [r0, r1, r2, r3, r4, r5, r6, r7, r8],
                }),
                _ => return None,
            },
            "NumberRange" => match numbers()?[..] {
                [min, max] => Variant::NumberRange(NumberRange { min, max }),
                _ => return None,
            },
            "NumberSequence" => {
                let n = numbers()?;
                if n.len() < 6 || n.len() % 3 != 0 {
                    return None;
                }
                Variant::NumberSequence(NumberSequence {
                    keypoints: n
                        .chunks(3)
                        .map(|k| NumberSequenceKeypoint {
                            time: k[0],
                            value: k[1],
                            envelope: k[2],
                        })
                        .collect(),
                })
            }
            "ColorSequence" => {
                let n = numbers()?;
                if n.len() < 10 || n.len() % 5 != 0 {
                    return None;
                }
                Variant::ColorSequence(ColorSequence {
                    keypoints: n
                        .chunks(5)
                        .map(|k| ColorSequenceKeypoint {
                            time: k[0],
                            color: color(&k[1..4]),
                            envelope: k[4],
                        })
                        .collect(),
                })
            }
            _ => Variant::Enum(
                self.enum_items(value_type)?
                    .iter()
                    .find(|(name, _)| name == text)?
                    .1,
            ),
        })
    }

    /// The empty value of a dump type, where it has an obvious one.
    fn zero_of(&self, value_type: &str) -> Option<Variant> {
        let origin = Vector3Data {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let udim = UDim {
            scale: 0.0,
            offset: 0,
        };
        Some(match value_type {
            "bool" => Variant::Bool(false),
            "int" => Variant::Int32(0),
            "int64" => Variant::Int64(0),
            "float" => Variant::Float32(0.0),
            "double" => Variant::Float64(0.0),
            "string" => Variant::String(String::new()),
            "Vector2" => Variant::Vector2(Vector2Data { x: 0.0, y: 0.0 }),
            "Vector3" => Variant::Vector3(origin),
            "CFrame" => Variant::CFrame(CFrameData {
                position: origin,
                rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            }),
            "Color3" => Variant::Color3(Color3Data {
                r: 0.0,
                g: 0.0,
                b: 0.0,
            }),
            "UDim" => Variant::UDim(udim),
            "UDim2" => Variant::UDim2(UDim2 { x: udim, y: udim }),
            "Content" => Variant::Content(Content::None),
            "NumberRange" => Variant::NumberRange(NumberRange { min: 0.0, max: 0.0 }),
            "NumberSequence" => Variant::NumberSequence(NumberSequence {
                keypoints: [0.0, 1.0]
                    .map(|time| NumberSequenceKeypoint {
                        time,
                        value: 0.0,
                        envelope: 0.0,
                    })
                    .to_vec(),
            }),
            "ColorSequence" => Variant::ColorSequence(ColorSequence {
                keypoints: [0.0, 1.0]
                    .map(|time| ColorSequenceKeypoint {
                        time,
                        color: Color3Data {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                        },
                        envelope: 0.0,
                    })
                    .to_vec(),
            }),
            _ => Variant::Enum(self.enum_items(value_type)?.first()?.1),
        })
    }
}
