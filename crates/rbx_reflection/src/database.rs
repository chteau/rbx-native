//! In-memory index of class and enum metadata.

use rustc_hash::FxHashMap as HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use crate::class::{ClassDescriptor, PropertyDescriptor};
use crate::defaults::Defaults;
use crate::enums::EnumDescriptor;
use crate::error::ReflectionError;
use crate::parse::parse_dump;

/// A searchable collection of Roblox class and enum descriptors.
///
/// Supports property resolution via superclass inheritance and enum value lookup.
#[derive(Debug, Clone)]
pub struct ReflectionDatabase {
    pub(crate) classes: HashMap<String, ClassDescriptor>,
    /// Each class's superclass chain, itself first, worked out once (see
    /// [`ReflectionDatabase::index`]): [`ReflectionDatabase::is_subclass_of`]
    /// is asked several times of every instance a renderer or a run looks
    /// at, and walking the chain was a hash lookup per level each time.
    /// Shared: a database is cloned per Command Bar run.
    lineages: Arc<HashMap<String, Box<[Box<str>]>>>,
    pub(crate) enums: HashMap<String, EnumDescriptor>,
    /// Shared rather than copied: a database is cloned per Command Bar run.
    pub(crate) defaults: Arc<Defaults>,
    /// The dump's name for a legacy ContentId (see `content_id`).
    pub(crate) content_id_type: &'static str,
}

impl ReflectionDatabase {
    /// Parses a JSON API dump into a searchable database.
    pub fn from_json_str(json: &str) -> Result<Self, ReflectionError> {
        let (classes, enums) = parse_dump(json)?;
        let content_id_type = crate::content_id::spelling(&classes);

        let mut database = ReflectionDatabase {
            classes: classes.into_iter().map(|c| (c.name.clone(), c)).collect(),
            lineages: Arc::default(),
            enums: enums.into_iter().map(|e| (e.name.clone(), e)).collect(),
            defaults: Arc::default(),
            content_id_type,
        };
        database.index();
        Ok(database)
    }

    /// Works `lineages` out again: after anything adds a class or moves one
    /// under another superclass.
    pub(crate) fn index(&mut self) {
        let lineages = (self.classes.keys())
            .map(|class| {
                // A dump that loops a chain back on itself stops there.
                let mut chain: Vec<Box<str>> = Vec::new();
                for name in self.lineage(class) {
                    if chain.iter().any(|known| &**known == name) {
                        break;
                    }
                    chain.push(name.into());
                }
                (class.clone(), chain.into_boxed_slice())
            })
            .collect();
        self.lineages = Arc::new(lineages);
        // What names a property is stored under follows the lineage.
        self.defaults = Arc::new((*self.defaults).clone());
    }

    /// Adds what the API dump leaves out, class defaults and the names
    /// properties are saved under (see `defaults`), from a
    /// `reflection-defaults.json`. Without it a database still answers
    /// everything else; those lookups just find nothing.
    pub fn with_defaults(mut self, json: &str) -> Result<Self, ReflectionError> {
        let weight = |name: &str| {
            self.enum_items("FontWeight")?
                .iter()
                .find(|(item, _)| item == name)
                .and_then(|(_, value)| u16::try_from(*value).ok())
        };
        self.defaults = Arc::new(Defaults::parse(json, weight)?);
        Ok(self)
    }

    /// Reads a JSON API dump from any reader and builds a database.
    pub fn from_reader<R: Read>(mut reader: R) -> Result<Self, ReflectionError> {
        let mut json = String::new();
        reader.read_to_string(&mut json)?;
        Self::from_json_str(&json)
    }

    /// Loads a JSON API dump file from disk and builds a database.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ReflectionError> {
        let json = fs::read_to_string(path)?;
        Self::from_json_str(&json)
    }

    /// Looks up a class descriptor by name.
    pub fn class(&self, name: &str) -> Option<&ClassDescriptor> {
        self.classes.get(name)
    }

    /// Every class the dump names, in no particular order, the backing map is
    /// a `HashMap`, so a caller that shows these to a person has to sort them
    /// itself rather than inherit an order that changes between runs.
    pub fn class_names(&self) -> impl Iterator<Item = &str> {
        self.classes.keys().map(String::as_str)
    }

    /// Resolves a property descriptor by walking the superclass chain.
    ///
    /// Most properties (Name, Parent, etc.) are declared once on `Instance` and
    /// inherited by every other class. This method searches from the given class
    /// up through its superclass chain until a match is found.
    pub fn resolve_property(
        &self,
        class_name: &str,
        prop_name: &str,
    ) -> Option<&PropertyDescriptor> {
        let mut current = self.classes.get(class_name);

        while let Some(class) = current {
            if let Some(prop) = class.properties.iter().find(|p| p.name == prop_name) {
                return Some(prop);
            }
            current = class
                .superclass
                .as_deref()
                .and_then(|name| self.classes.get(name));
        }

        None
    }

    /// Whether `class`'s method `name`, found up its superclass chain, is
    /// tagged `Deprecated`; `None` when no class in the chain has it.
    pub fn function_deprecated(&self, class: &str, name: &str) -> Option<bool> {
        self.lineage(class).find_map(|class| {
            self.classes[class]
                .functions
                .iter()
                .find(|function| function.name == name)
                .map(|function| function.deprecated)
        })
    }

    /// Every method name the dump tags `Deprecated` on each class that has
    /// it, so a call to one is a deprecated call whatever its receiver is
    /// (`FindPartOnRay`, `isA`, but not `Remove`, current on `Tween`).
    pub fn always_deprecated_functions(&self) -> std::collections::BTreeSet<&str> {
        let mut deprecated = std::collections::BTreeSet::new();
        let mut current = std::collections::HashSet::new();
        for function in self.classes.values().flat_map(|class| &class.functions) {
            if function.deprecated {
                deprecated.insert(function.name.as_str());
            } else {
                current.insert(function.name.as_str());
            }
        }
        deprecated.retain(|name| !current.contains(name));
        deprecated
    }

    /// The type Studio saves `class`'s `name` as: the dump's value type, a
    /// legacy ContentId always spelled `ContentId` whichever spelling the
    /// dump uses, and `BinaryString` for the instance-wide `Tags` and
    /// `AttributesSerialize` blobs, which every place saves but the dump
    /// never lists. `None` for a property neither knows.
    pub fn saved_type(&self, class: &str, name: &str) -> Option<&str> {
        if matches!(name, "Tags" | "AttributesSerialize") {
            return Some("BinaryString");
        }
        let property = self.resolve_property(class, name)?;
        Some(if property.value_type == self.content_id_type {
            "ContentId"
        } else {
            &property.value_type
        })
    }

    /// `class` and every superclass above it, nearest first; nothing for a
    /// class the dump does not know.
    pub(crate) fn lineage<'a>(&'a self, class: &str) -> impl Iterator<Item = &'a str> + 'a {
        std::iter::successors(self.classes.get(class), |descriptor| {
            self.classes.get(descriptor.superclass.as_deref()?)
        })
        .map(|descriptor| descriptor.name.as_str())
    }

    /// Tests whether a class is the ancestor class itself or inherits from it.
    ///
    /// Walks the superclass chain from `class` upward. Classes unknown to the API dump
    /// return `false`: we cannot assume anything about unknown names, and assume the dump
    /// is the sole authority on the hierarchy.
    pub fn is_subclass_of(&self, class: &str, ancestor: &str) -> bool {
        self.lineages
            .get(class)
            .is_some_and(|chain| chain.iter().any(|name| &**name == ancestor))
    }

    /// `class` and every superclass above it, nearest first: what
    /// [`ReflectionDatabase::is_subclass_of`] looks through, for a caller
    /// with several ancestors to ask about of one class. Empty for a class
    /// the dump does not know.
    pub fn superclasses(&self, class: &str) -> &[Box<str>] {
        self.lineages.get(class).map_or(&[], |chain| chain)
    }

    /// [`ReflectionDatabase::is_subclass_of`] read off the classes as they
    /// stand, for the middle of a merge, where the index is not yet theirs.
    pub(crate) fn descends_from(&self, class: &str, ancestor: &str) -> bool {
        self.lineage(class).any(|name| name == ancestor)
    }

    /// Tags carried by a class in the API dump (e.g. `Service`, `NotCreatable`,
    /// `NotBrowsable`). An unknown class or one with no tags returns an empty slice.
    pub fn class_tags(&self, class: &str) -> &[String] {
        self.classes
            .get(class)
            .map(|descriptor| descriptor.tags.as_slice())
            .unwrap_or(&[])
    }

    /// Whether the class is tagged `Service` (a singleton reachable from `DataModel`).
    pub fn is_service(&self, class: &str) -> bool {
        self.class_tags(class).iter().any(|tag| tag == "Service")
    }

    /// Whether instances of the class can be created directly.
    ///
    /// Classes are creatable by default; only an explicit `NotCreatable` tag says
    /// otherwise, so an unknown class is treated as creatable rather than refused.
    pub fn is_creatable(&self, class: &str) -> bool {
        !self
            .class_tags(class)
            .iter()
            .any(|tag| tag == "NotCreatable")
    }

    /// Whether the class should be shown in a class browser/picker.
    ///
    /// Classes are browsable by default; only an explicit `NotBrowsable` tag hides
    /// them, so an unknown class is treated as browsable rather than hidden.
    pub fn is_browsable(&self, class: &str) -> bool {
        !self
            .class_tags(class)
            .iter()
            .any(|tag| tag == "NotBrowsable")
    }

    /// Every enum's name, sorted.
    pub fn enum_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.enums.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// Every value of an enum, in the order the dump lists them.
    pub fn enum_items(&self, enum_name: &str) -> Option<&[(String, u32)]> {
        self.enums.get(enum_name).map(|e| e.items.as_slice())
    }

    /// The value an item name stands for, its current name or a legacy
    /// one (`Enum.KeyCode.Unknown`).
    pub fn enum_value(&self, enum_name: &str, item: &str) -> Option<u32> {
        let e = self.enums.get(enum_name)?;
        e.items
            .iter()
            .chain(&e.legacy)
            .find(|(name, _)| name == item)
            .map(|(_, value)| *value)
    }

    /// Converts an enum value to its symbolic name.
    pub fn enum_name(&self, enum_name: &str, value: u32) -> Option<&str> {
        self.enums
            .get(enum_name)
            .and_then(|e| e.items.iter().find(|(_, v)| *v == value))
            .map(|(name, _)| name.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const API_DUMP_JSON: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/API-Dump.json"
    ));

    fn database() -> ReflectionDatabase {
        ReflectionDatabase::from_json_str(API_DUMP_JSON).expect("bundled dump must parse")
    }

    #[test]
    fn resolves_inherited_property() {
        let db = database();

        let prop = db
            .resolve_property("Part", "Name")
            .expect("Name is inherited from Instance");
        assert_eq!(prop.value_type, "string");
    }

    #[test]
    fn resolves_enum_ordinal_to_name() {
        let db = database();

        assert_eq!(db.enum_name("Material", 272), Some("SmoothPlastic"));
    }

    #[test]
    fn resolves_property_category() {
        let db = database();

        // Declared directly on Part, and inherited from Instance, both
        // carry a real Category, not the "Function"/"Event" members' blank
        // default (see `parse::RawMember::category`).
        assert_eq!(
            db.resolve_property("Part", "Anchored").unwrap().category,
            "Part"
        );
        assert_eq!(
            db.resolve_property("Part", "Name").unwrap().category,
            "Data"
        );
    }

    #[test]
    fn unreflected_property_resolves_to_none() {
        let db = database();

        assert_eq!(db.resolve_property("Part", "Tags"), None);
    }

    #[test]
    fn hidden_and_not_serializable_properties_parse_their_tags_and_serialization() {
        let db = database();

        // Position/Orientation are tagged Hidden since Studio only exposes
        // them through the dedicated Position/Orientation UI, not as a raw
        // property row, and the dump marks both non-serializable too.
        let position = db.resolve_property("BasePart", "Position").unwrap();
        assert!(position.tags.iter().any(|tag| tag == "Hidden"));
        assert!(position.is_hidden());
        assert!(!position.can_load);
        assert!(!position.can_save);
        assert!(position.is_read_only());
    }

    #[test]
    fn cframe_carries_no_tags_and_is_fully_serializable() {
        let db = database();

        // This is exactly the distinction that matters: CFrame is this
        // project's own stand-in for the not-yet-built Position/Orientation
        // UI, so it must stay visible and editable after Hidden filtering.
        let cframe = db.resolve_property("BasePart", "CFrame").unwrap();
        assert!(cframe.tags.is_empty());
        assert!(!cframe.is_hidden());
        assert!(cframe.can_load);
        assert!(cframe.can_save);
        assert!(!cframe.is_read_only());
    }

    #[test]
    fn read_only_can_come_from_either_the_tag_or_serialization_alone() {
        let db = database();

        // Instance.Parent: CanSave is false but the dump never tags it
        // ReadOnly, the two signals are independent, both must count.
        let parent = db.resolve_property("Instance", "Parent").unwrap();
        assert!(!parent.is_hidden());
        assert!(parent.can_load);
        assert!(!parent.can_save);
        assert!(parent.is_read_only());
    }

    #[test]
    fn subclass_walks_the_whole_superclass_chain() {
        let db = database();

        // SpawnLocation -> Part -> FormFactorPart -> BasePart.
        assert!(db.is_subclass_of("SpawnLocation", "BasePart"));
        assert!(db.is_subclass_of("Part", "Instance"));
    }

    #[test]
    fn the_superclasses_of_a_class_are_its_chain_nearest_first() {
        let db = database();

        let chain: Vec<&str> = (db.superclasses("SpawnLocation").iter())
            .map(|name| &**name)
            .collect();
        assert_eq!(chain.first(), Some(&"SpawnLocation"));
        // `Instance`, and whatever the dump roots it in after that.
        assert!(chain.contains(&"Instance"));
        assert!(chain.contains(&"BasePart"));
        assert!(db.superclasses("NotAClass").is_empty());
        // The index answers what a walk up the dump answers, for every pair.
        for class in db.classes.keys() {
            for ancestor in ["Instance", "BasePart", "GuiBase", "Folder", class.as_str()] {
                assert_eq!(
                    db.is_subclass_of(class, ancestor),
                    db.descends_from(class, ancestor),
                    "{class} under {ancestor}"
                );
            }
        }
    }

    #[test]
    fn a_class_is_a_subclass_of_itself() {
        let db = database();

        assert!(db.is_subclass_of("BasePart", "BasePart"));
    }

    #[test]
    fn unrelated_and_unknown_classes_are_not_subclasses() {
        let db = database();

        assert!(!db.is_subclass_of("Folder", "BasePart"));
        assert!(!db.is_subclass_of("BasePart", "Part"));
        assert!(!db.is_subclass_of("NotAClass", "Instance"));
    }

    #[test]
    fn is_service_matches_the_service_tag() {
        let db = database();

        assert!(db.is_service("Workspace"));
        assert!(!db.is_service("Part"));
        assert!(!db.is_service("NotAClass"));
    }

    #[test]
    fn is_creatable_defaults_true_unless_tagged_not_creatable() {
        let db = database();

        // Workspace and DataModel are both singletons the engine owns.
        assert!(!db.is_creatable("DataModel"));
        assert!(!db.is_creatable("Workspace"));
        assert!(db.is_creatable("Part"));
        // Unknown classes are treated as creatable: absence of a tag is not a refusal.
        assert!(db.is_creatable("NotAClass"));
    }

    #[test]
    fn is_browsable_defaults_true_unless_tagged_not_browsable() {
        let db = database();

        // RenderSettings/NetworkSettings carry NotBrowsable in the dump.
        assert!(!db.is_browsable("RenderSettings"));
        assert!(!db.is_browsable("NetworkSettings"));
        assert!(db.is_browsable("Part"));
        assert!(db.is_browsable("Workspace"));
    }

    #[test]
    fn class_tags_is_empty_for_unknown_or_untagged_classes() {
        let db = database();

        assert_eq!(db.class_tags("NotAClass"), &[] as &[String]);
        assert_eq!(db.class_tags("Part"), &[] as &[String]);
        assert!(!db.class_tags("Workspace").is_empty());
    }

    #[test]
    fn every_service_tagged_class_is_an_instance_subclass() {
        let db = database();

        for name in db.classes.keys() {
            if db.is_service(name) {
                assert!(
                    db.is_subclass_of(name, "Instance"),
                    "{name} is tagged Service but is not an Instance subclass"
                );
            }
        }
    }
}
