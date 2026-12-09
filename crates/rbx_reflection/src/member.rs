//! Methods, events and callbacks, looked up the way properties are.

use crate::class::{FunctionDescriptor, MemberDescriptor};
use crate::database::ReflectionDatabase;

/// A class member that is not a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Member<'a> {
    Function(&'a FunctionDescriptor),
    Event(&'a MemberDescriptor),
    Callback(&'a MemberDescriptor),
}

impl Member<'_> {
    pub fn scriptable(&self) -> bool {
        match self {
            Member::Function(function) => function.scriptable,
            Member::Event(member) | Member::Callback(member) => member.scriptable,
        }
    }
}

impl ReflectionDatabase {
    /// `class`'s method, event or callback `name`, found up its superclass
    /// chain, with the class that declares it.
    pub fn resolve_member(&self, class: &str, name: &str) -> Option<(&str, Member<'_>)> {
        self.lineage(class).find_map(|declaring| {
            let class = &self.classes[declaring];
            let member = class
                .functions
                .iter()
                .find(|f| f.name == name)
                .map(Member::Function)
                .or_else(|| {
                    class
                        .events
                        .iter()
                        .find(|e| e.name == name)
                        .map(Member::Event)
                })
                .or_else(|| {
                    class
                        .callbacks
                        .iter()
                        .find(|c| c.name == name)
                        .map(Member::Callback)
                })?;
            Some((declaring, member))
        })
    }

    /// The class declaring property `name` of `class` (found up its
    /// superclass chain), and whether the property has Simulation Access.
    pub fn property_owner(&self, class: &str, name: &str) -> Option<(&str, bool)> {
        self.lineage(class).find_map(|declaring| {
            let class = &self.classes[declaring];
            let property = class.properties.iter().find(|p| p.name == name)?;
            Some((self.classes[declaring].name.as_str(), property.simulation))
        })
    }

    /// Whether member `name` of `class` (a property, method or event, found
    /// up its superclass chain) has Simulation Access.
    pub fn simulation_access(&self, class: &str, name: &str) -> bool {
        self.lineage(class).any(|declaring| {
            let class = &self.classes[declaring];
            class
                .properties
                .iter()
                .any(|p| p.name == name && p.simulation)
                || class
                    .functions
                    .iter()
                    .any(|f| f.name == name && f.simulation)
                || class.events.iter().any(|e| e.name == name && e.simulation)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::ReflectionDatabase;

    #[test]
    fn simulation_access_follows_the_dump_up_the_class_chain() {
        let dump = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/API-Dump.json"
        ));
        let db = ReflectionDatabase::from_json_str(dump).expect("bundled dump must parse");
        // A property, an inherited property, a method, an inherited method.
        assert!(db.simulation_access("Part", "CFrame"));
        assert!(db.simulation_access("Part", "GetAttribute"));
        assert!(db.simulation_access("RunService", "IsResimulating"));
        assert!(db.simulation_access("MeshPart", "ApplyImpulse"));
        assert!(!db.simulation_access("Part", "Color"));
        assert!(!db.simulation_access("Part", "Destroy"));
        assert!(!db.simulation_access("Part", "NoSuchMember"));
        assert_eq!(
            db.property_owner("Part", "Color"),
            Some(("BasePart", false))
        );
        assert_eq!(
            db.property_owner("Folder", "Parent"),
            Some(("Instance", false))
        );
        assert_eq!(
            db.property_owner("Part", "CFrame"),
            Some(("BasePart", true))
        );
    }
}
