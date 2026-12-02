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
}
