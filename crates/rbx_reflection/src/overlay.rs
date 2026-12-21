//! A newer API dump laid over the bundled one, so a build keeps up with
//! classes, members and enum items Roblox shipped after it.
//!
//! The merge only ever adds. The bundled dump is the floor: a member a newer
//! release dropped stays known, so a place that still stores it loads and
//! saves as before. From the newer dump an existing class takes its tags,
//! an existing member its tags (and a property its category), and a class
//! its new superclass only when the old one is still above it.

mod seed;

use std::collections::HashSet;
use std::fmt;

use crate::database::ReflectionDatabase;

/// Classes every real dump has; one missing means a broken download.
const CORE_CLASSES: &[&str] = &[
    "Instance",
    "DataModel",
    "Workspace",
    "BasePart",
    "Part",
    "Model",
    "Script",
];
/// Releases retire a few classes at a time; a dump with far fewer than the
/// bundled one is stale or stripped, not newer.
const MIN_CLASS_SHARE_PERCENT: usize = 90;
/// Far fewer than any release since 2018 has (about 950 in 2026).
const MIN_CLASSES: usize = 500;

/// What a newer dump added to the bundled one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub classes: usize,
    /// Properties, methods, events and callbacks added to existing classes.
    pub members: usize,
    pub enums: usize,
    /// Items added to existing enums.
    pub enum_items: usize,
}

impl MergeReport {
    pub fn is_empty(&self) -> bool {
        *self == MergeReport::default()
    }
}

impl fmt::Display for MergeReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} classes, {} members, {} enums, {} enum items",
            self.classes, self.members, self.enums, self.enum_items
        )
    }
}

impl ReflectionDatabase {
    /// Why this doesn't look like a whole API dump, if it doesn't: a core
    /// class or enum missing, or a fraction of the classes any release has.
    pub fn check_whole(&self) -> Result<(), String> {
        if let Some(missing) = CORE_CLASSES.iter().find(|c| self.class(c).is_none()) {
            return Err(format!("it has no {missing} class"));
        }
        if self.enum_items("Material").is_none() {
            return Err("it has no Material enum".to_owned());
        }
        if self.classes.len() < MIN_CLASSES {
            return Err(format!("it has only {} classes", self.classes.len()));
        }
        Ok(())
    }

    /// Why `newer` doesn't look like a real dump next to this one, if it
    /// doesn't (see also [`Self::check_whole`]).
    pub fn check_newer(&self, newer: &ReflectionDatabase) -> Result<(), String> {
        newer.check_whole()?;
        if newer.classes.len() * 100 < self.classes.len() * MIN_CLASS_SHARE_PERCENT {
            return Err(format!(
                "it has {} classes against {} bundled",
                newer.classes.len(),
                self.classes.len()
            ));
        }
        Ok(())
    }

    /// Adds what `newer` has and this database lacks (see the module doc),
    /// and gives each property it added a default (see `seed`). A dump that
    /// fails [`Self::check_newer`] changes nothing.
    pub fn merge_newer(&mut self, newer: ReflectionDatabase) -> Result<MergeReport, String> {
        self.check_newer(&newer)?;
        let mut report = MergeReport::default();
        let mut new_classes = HashSet::new();
        let mut new_properties = HashSet::new();
        let mut moved = Vec::new();

        for (name, class) in newer.classes {
            let Some(ours) = self.classes.get_mut(&name) else {
                report.classes += 1;
                new_classes.insert(name.clone());
                self.classes.insert(name, class);
                continue;
            };
            ours.tags = class.tags;
            if class.superclass != ours.superclass {
                moved.push((name.clone(), class.superclass));
            }
            for property in class.properties {
                match ours.properties.iter_mut().find(|p| p.name == property.name) {
                    Some(known) => {
                        known.tags = property.tags;
                        known.category = property.category;
                    }
                    None => {
                        report.members += 1;
                        new_properties.insert((name.clone(), property.name.clone()));
                        ours.properties.push(property);
                    }
                }
            }
            for function in class.functions {
                match ours.functions.iter_mut().find(|f| f.name == function.name) {
                    Some(known) => known.deprecated = function.deprecated,
                    None => {
                        report.members += 1;
                        ours.functions.push(function);
                    }
                }
            }
            for (list, theirs) in [
                (&mut ours.events, class.events),
                (&mut ours.callbacks, class.callbacks),
            ] {
                for member in theirs {
                    if !list.iter().any(|m| m.name == member.name) {
                        report.members += 1;
                        list.push(member);
                    }
                }
            }
        }
        for (name, superclass) in moved {
            let old = self.classes[&name].superclass.clone();
            let keeps_lineage = match (&superclass, &old) {
                (Some(new), Some(old)) => {
                    self.descends_from(new, old) && !self.descends_from(new, &name)
                }
                _ => false,
            };
            if keeps_lineage {
                if let Some(class) = self.classes.get_mut(&name) {
                    class.superclass = superclass;
                }
            }
        }
        self.index();
        for (name, theirs) in newer.enums {
            let Some(ours) = self.enums.get_mut(&name) else {
                report.enums += 1;
                self.enums.insert(name, theirs);
                continue;
            };
            for item in theirs.items {
                if !ours.items.iter().any(|(known, _)| *known == item.0) {
                    report.enum_items += 1;
                    ours.items.push(item);
                }
            }
            for legacy in theirs.legacy {
                if !ours.legacy.iter().any(|(known, _)| *known == legacy.0) {
                    ours.legacy.push(legacy);
                }
            }
        }
        self.seed_defaults(&new_classes, &new_properties);
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
