//! Defaults for what a newer dump added, which `reflection-defaults.json`
//! can't know: without one a new property has no value to show, edit
//! against, or read back from a file that leaves it out.
//!
//! An inherited property takes the default another creatable class records
//! for it (a new `Instance` subclass's `Archivable` is `true`, as every
//! other's); anything else takes its type's zero, an enum its first item.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rbx_dom::{CFrameData, Color3Data, UDim, UDim2, Variant, Vector2Data, Vector3Data};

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
            _ => Variant::Enum(self.enum_items(value_type)?.first()?.1),
        })
    }
}
