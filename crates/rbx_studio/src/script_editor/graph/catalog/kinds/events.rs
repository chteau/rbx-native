//! Events and run-order flow.

use super::super::{Category::*, Code, Kind, PinType::*};
use super::*;

pub(super) const KINDS: &[Kind] = &[
    // Events.
    node(
        "start",
        key!("graph-node-start"),
        Events,
        pins![],
        pins![THEN],
        Code::Event(None),
    ),
    node(
        "touched",
        key!("graph-node-touched"),
        Events,
        pins![literal("Part", Instance, "script.Parent")],
        pins![THEN, wired("hit", Instance)],
        Code::Event(Some("{Part}.Touched")),
    ),
    node(
        "touch_ended",
        key!("graph-node-touch-ended"),
        Events,
        pins![literal("Part", Instance, "script.Parent")],
        pins![THEN, wired("hit", Instance)],
        Code::Event(Some("{Part}.TouchEnded")),
    ),
    node(
        "clicked",
        key!("graph-node-clicked"),
        Events,
        pins![literal("Detector", Instance, "script.Parent")],
        pins![THEN, wired("player", Instance)],
        Code::Event(Some("{Detector}.MouseClick")),
    ),
    node(
        "player_added",
        key!("graph-node-player-added"),
        Events,
        pins![],
        pins![THEN, wired("player", Instance)],
        Code::Event(Some("game:GetService(\"Players\").PlayerAdded")),
    ),
    node(
        "player_removing",
        key!("graph-node-player-removing"),
        Events,
        pins![],
        pins![THEN, wired("player", Instance)],
        Code::Event(Some("game:GetService(\"Players\").PlayerRemoving")),
    ),
    node(
        "heartbeat",
        key!("graph-node-heartbeat"),
        Events,
        pins![],
        pins![THEN, wired("dt", Number)],
        Code::Event(Some("game:GetService(\"RunService\").Heartbeat")),
    ),
    node(
        "child_added",
        key!("graph-node-child-added"),
        Events,
        pins![literal("Parent", Instance, "script.Parent")],
        pins![THEN, wired("child", Instance)],
        Code::Event(Some("{Parent}.ChildAdded")),
    ),
    node(
        "attribute_changed",
        key!("graph-node-attribute-changed"),
        Events,
        pins![
            literal("Instance", Instance, "script.Parent"),
            literal("Name", String, ""),
        ],
        pins![THEN],
        Code::Event(Some("{Instance}:GetAttributeChangedSignal({Name})")),
    ),
    // Flow.
    node(
        "branch",
        key!("graph-node-branch"),
        Flow,
        pins![IN, wired("Condition", Bool)],
        pins![exec("True"), exec("False"), exec("Completed")],
        Code::Branch,
    ),
    node(
        "for_each_item",
        key!("graph-node-for-each-item"),
        Flow,
        pins![IN, wired("List", List)],
        pins![
            exec("Loop"),
            exec("Completed"),
            wired("Item", Any),
            wired("Index", Number)
        ],
        Code::ForEach,
    ),
    node(
        "repeat_times",
        key!("graph-node-repeat-times"),
        Flow,
        pins![IN, literal("Count", Number, "3")],
        pins![exec("Loop"), exec("Completed"), wired("Index", Number)],
        Code::Repeat,
    ),
    node(
        "wait",
        key!("graph-node-wait"),
        Flow,
        pins![IN, literal("Seconds", Number, "1")],
        pins![THEN],
        Code::Statement("task.wait({Seconds})"),
    ),
    node(
        "luau",
        key!("graph-node-luau"),
        Flow,
        pins![IN, literal("Code", String, "")],
        pins![THEN],
        Code::Raw,
    ),
];
