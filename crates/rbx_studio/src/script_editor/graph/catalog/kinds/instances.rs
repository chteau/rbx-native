//! The instance tree and its properties.

use super::super::{Category::*, Code, Kind, PinType::*, Prec};
use super::*;

pub(super) const KINDS: &[Kind] = &[
    // Instances.
    node(
        "get_parent",
        key!("graph-node-get-parent"),
        Instances,
        pins![wired("Instance", Instance)],
        pins![wired("Parent", Instance)],
        expression("{Instance}.Parent", Prec::Atom),
    ),
    node(
        "get_children",
        key!("graph-node-get-children"),
        Instances,
        pins![wired("Instance", Instance)],
        pins![wired("Children", List)],
        call("{Instance}:GetChildren()"),
    ),
    node(
        "get_descendants",
        key!("graph-node-get-descendants"),
        Instances,
        pins![wired("Instance", Instance)],
        pins![wired("Descendants", List)],
        call("{Instance}:GetDescendants()"),
    ),
    Kind {
        names_local: Some("Name"),
        ..node(
            "find_first_child",
            key!("graph-node-find-first-child"),
            Instances,
            pins![wired("Parent", Instance), literal("Name", String, "")],
            pins![wired("Result", Instance)],
            call("{Parent}:FindFirstChild({Name})"),
        )
    },
    Kind {
        names_local: Some("Class"),
        ..node(
            "find_child_of_class",
            key!("graph-node-find-child-of-class"),
            Instances,
            pins![
                wired("Parent", Instance),
                literal("Class", String, "Humanoid")
            ],
            pins![wired("Result", Instance)],
            call("{Parent}:FindFirstChildOfClass({Class})"),
        )
    },
    Kind {
        names_local: Some("Class"),
        ..node(
            "find_ancestor_of_class",
            key!("graph-node-find-ancestor-of-class"),
            Instances,
            pins![
                wired("Instance", Instance),
                literal("Class", String, "Model")
            ],
            pins![wired("Result", Instance)],
            call("{Instance}:FindFirstAncestorOfClass({Class})"),
        )
    },
    Kind {
        names_local: Some("Name"),
        ..node(
            "wait_for_child",
            key!("graph-node-wait-for-child"),
            Instances,
            pins![wired("Parent", Instance), literal("Name", String, "")],
            pins![wired("Result", Instance)],
            call("{Parent}:WaitForChild({Name})"),
        )
    },
    node(
        "is_a",
        key!("graph-node-is-a"),
        Instances,
        pins![
            wired("Instance", Instance),
            literal("Class", String, "BasePart")
        ],
        pins![wired("Result", Bool)],
        call("{Instance}:IsA({Class})"),
    ),
    Kind {
        names_local: Some("Service"),
        ..node(
            "get_service",
            key!("graph-node-get-service"),
            Instances,
            pins![literal("Service", String, "Players")],
            pins![wired("Service", Instance)],
            call("game:GetService({Service})"),
        )
    },
    node(
        "player_from_character",
        key!("graph-node-player-from-character"),
        Instances,
        pins![wired("Character", Instance)],
        pins![wired("Player", Instance)],
        call("game:GetService(\"Players\"):GetPlayerFromCharacter({Character})"),
    ),
    node(
        "clone",
        key!("graph-node-clone"),
        Instances,
        pins![wired("Instance", Instance)],
        pins![wired("Clone", Instance)],
        call("{Instance}:Clone()"),
    ),
    node(
        "new_instance",
        key!("graph-node-new-instance"),
        Instances,
        pins![literal("Class", String, "Part")],
        pins![wired("Instance", Instance)],
        call("Instance.new({Class})"),
    ),
    node(
        "set_parent",
        key!("graph-node-set-parent"),
        Instances,
        pins![
            IN,
            wired("Instance", Instance),
            literal("Parent", Instance, "workspace")
        ],
        pins![THEN],
        Code::Statement("{Instance}.Parent = {Parent}"),
    ),
    node(
        "destroy",
        key!("graph-node-destroy"),
        Instances,
        pins![IN, wired("Instance", Instance)],
        pins![THEN],
        Code::Statement("{Instance}:Destroy()"),
    ),
    // Properties.
    node(
        "get_property",
        key!("graph-node-get-property"),
        Properties,
        pins![
            wired("Target", Instance),
            literal("Property", String, "Name")
        ],
        pins![wired("Value", Any)],
        expression("{Target}{.Property}", Prec::Atom),
    ),
    node(
        "set_property",
        key!("graph-node-set-property"),
        Properties,
        pins![
            IN,
            wired("Target", Instance),
            literal("Property", String, "Name"),
            literal("Value", Any, "nil")
        ],
        pins![THEN],
        Code::Statement("{Target}{.Property} = {Value}"),
    ),
    node(
        "get_attribute",
        key!("graph-node-get-attribute"),
        Properties,
        pins![wired("Instance", Instance), literal("Name", String, "")],
        pins![wired("Value", Any)],
        call("{Instance}:GetAttribute({Name})"),
    ),
    node(
        "set_attribute",
        key!("graph-node-set-attribute"),
        Properties,
        pins![
            IN,
            wired("Instance", Instance),
            literal("Name", String, ""),
            literal("Value", Any, "nil")
        ],
        pins![THEN],
        Code::Statement("{Instance}:SetAttribute({Name}, {Value})"),
    ),
    node(
        "get_tag",
        key!("graph-node-get-tag"),
        Properties,
        pins![wired("Instance", Instance), literal("Tag", String, "")],
        pins![wired("Result", Bool)],
        call("{Instance}:HasTag({Tag})"),
    ),
    node(
        "add_tag",
        key!("graph-node-add-tag"),
        Properties,
        pins![IN, wired("Instance", Instance), literal("Tag", String, "")],
        pins![THEN],
        Code::Statement("{Instance}:AddTag({Tag})"),
    ),
    node(
        "remove_tag",
        key!("graph-node-remove-tag"),
        Properties,
        pins![IN, wired("Instance", Instance), literal("Tag", String, "")],
        pins![THEN],
        Code::Statement("{Instance}:RemoveTag({Tag})"),
    ),
    node(
        "get_name",
        key!("graph-node-get-name"),
        Properties,
        pins![wired("Instance", Instance)],
        pins![wired("Name", String)],
        expression("{Instance}.Name", Prec::Atom),
    ),
];
