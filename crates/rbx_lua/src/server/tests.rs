use std::cell::RefCell;
use std::rc::Rc;

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::{Event, Physics, ServerVm};

struct NoPhysics;

impl Physics for NoPhysics {
    fn mass(&self, _: Ref) -> Option<f64> {
        Some(2.5)
    }
    fn assembly_mass(&self, _: Ref) -> Option<f64> {
        None
    }
    fn apply_impulse(&self, _: Ref, _: [f64; 3], _: bool) {}
}

fn place(scripts: &[(&str, &str, &str)]) -> (Rc<RefCell<WeakDom>>, Vec<Ref>) {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let sss = dom.new_instance("ServerScriptService", "ServerScriptService", None);
    let mut refs = Vec::new();
    for (class, name, source) in scripts {
        let r = dom.new_instance(class, name, Some(sss));
        dom.set_property(r, "Source", Variant::String((*source).into()))
            .unwrap();
        refs.push(r);
    }
    dom.new_instance("Part", "Part", Some(workspace));
    dom.take_changes();
    (Rc::new(RefCell::new(dom)), refs)
}

fn vm(dom: Rc<RefCell<WeakDom>>) -> ServerVm {
    let db = ReflectionDatabase::shared().clone();
    ServerVm::new(dom, db, Rc::new(NoPhysics)).unwrap()
}

#[test]
fn scripts_run_with_their_own_script_and_require() {
    let (dom, refs) = place(&[
        ("ModuleScript", "Mod", "return { n = 41 }"),
        (
            "Script",
            "Main",
            "print(script.Name, require(script.Parent.Mod).n + 1, game:GetService('RunService'):IsServer())",
        ),
    ]);
    let mut vm = vm(dom);
    vm.start_script(refs[1]).unwrap();
    vm.resume();
    assert_eq!(vm.take_output().lines(), ["Main 42 true"]);
}

#[test]
fn task_wait_follows_the_frame_clock() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local beats = 0
         game:GetService('RunService').Heartbeat:Connect(function(dt) beats += 1 end)
         local waited = task.wait(0.05)
         print(beats, string.format('%.4f', waited))",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    for frame in 1..=4 {
        vm.set_time(frame as f64 / 60.0);
        vm.fire(Event::RunService("Heartbeat", vec![1.0 / 60.0]));
        vm.resume();
    }
    // The first frame strictly past 0.05 s: the fourth (WaitRounding golden).
    assert_eq!(vm.take_output().lines(), ["4 0.0667"]);
}

#[test]
fn touched_and_mass_reach_scripts() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local p = workspace.Part
         p.Touched:Connect(function(o) print('touched', o.Name, p:GetMass()) end)",
    )]);
    let part = dom
        .borrow()
        .root_refs()
        .iter()
        .find_map(|r| {
            let dom = dom.borrow();
            dom.get(*r)
                .filter(|i| i.class() == "Workspace")
                .map(|i| i.children()[0])
        })
        .unwrap();
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    vm.fire(Event::Touched { part, other: part });
    assert_eq!(vm.take_output().lines(), ["touched Part 2.5"]);
}

#[test]
fn collision_groups_register_and_pair() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local ps = game:GetService('PhysicsService')
         ps:RegisterCollisionGroup('A')
         ps:CollisionGroupSetCollidable('A', 'Default', false)
         print(ps:CollisionGroupsAreCollidable('A', 'Default'), ps:IsCollisionGroupRegistered('A'))",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    assert_eq!(vm.take_output().lines(), ["false true"]);
    assert!(!vm.collision_groups().borrow().collides("A", "Default"));
}

// Instances a deferred thread keeps making, round after round, are no
// re-entrancy of `DescendantAdded`: no handler of it made them. Only a
// handler re-firing its own event is capped (ScriptLimits golden).
#[test]
fn instances_made_round_after_round_are_not_re_entrancy() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local heard = 0
         workspace.DescendantAdded:Connect(function()
             heard += 1
             if heard == 12 then print('heard', heard) end
         end)
         local made = 1
         workspace.ChildAdded:Connect(function()
             if made < 12 then
                 made += 1
                 task.defer(function() Instance.new('Part', workspace) end)
             end
         end)
         Instance.new('Part', workspace)",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    vm.resume();
    assert_eq!(vm.take_output().lines(), ["heard 12"]);
}

/// A Play server keeps its own `GetLogHistory` (Studio 0.751: it starts
/// without the edit session's lines), and `MessageOut` hands handlers the
/// line's context table as a third argument.
#[test]
fn log_history_is_this_vms_output() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local L = game:GetService('LogService')
         L.MessageOut:Connect(function(m, t, context)
             if m == 'a' then print('heard', t.Name, typeof(context)) end
         end)
         print('a') warn('b')
         task.wait()
         for i, e in L:GetLogHistory() do
             print(i, e.message, e.messageType.Name, typeof(e.timestamp))
         end
         L:ClearOutput()
         print('cleared', #L:GetLogHistory())",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    for frame in 1..=3 {
        vm.set_time(frame as f64 / 60.0);
        vm.fire(Event::RunService("Heartbeat", vec![1.0 / 60.0]));
        vm.resume();
    }
    let output = vm.take_output();
    let lines = output.lines();
    for expected in [
        "heard MessageOutput table",
        "1 a MessageOutput number",
        "2 b MessageWarning number",
        "3 heard MessageOutput table MessageOutput number",
        "cleared 0",
    ] {
        assert!(lines.iter().any(|l| l == expected), "{expected}: {lines:?}");
    }
}

#[test]
fn an_instance_is_the_same_value_however_it_is_reached() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local seen = { [script] = 'me', [script.Parent] = 'parent' }
         local kids = script.Parent:GetChildren()
         print(seen[kids[1]], seen[script.Parent.S], seen[kids[1].Parent], seen[workspace])
         print(rawequal(workspace.Part, workspace:GetChildren()[1]), workspace.Part == script)",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    assert_eq!(vm.take_output().lines(), ["me me parent nil", "true false"]);
}

/// Instances nobody connected to are passed over when something moves;
/// whoever did connect, above or on it, once or by a property, still hears.
#[test]
fn a_move_is_heard_past_ancestors_nobody_listens_to() {
    let (dom, refs) = place(&[(
        "Script",
        "S",
        "local top = Instance.new('Folder')
         local middle = Instance.new('Folder', top)
         local parent = Instance.new('Folder', middle)
         local part = Instance.new('Part')
         local inside = Instance.new('Part', part)
         inside.Name = 'Inside'
         top.Parent = workspace
         task.wait()
         local heard = {}
         local function hear(name)
             return function(what)
                 table.insert(heard, name .. ':' .. (typeof(what) == 'Instance' and what.Name or tostring(what)))
             end
         end
         top.DescendantAdded:Connect(hear('top'))
         parent.ChildAdded:Once(hear('child'))
         inside.AncestryChanged:Connect(hear('inside'))
         part:GetPropertyChangedSignal('Parent'):Connect(hear('parent'))
         middle.DescendantAdded:Connect(hear('middle')):Disconnect()
         part.Parent = parent
         task.wait()
         print(table.concat(heard, ' '))
         table.clear(heard)
         top.DescendantRemoving:Connect(hear('leaving'))
         part.Parent = nil
         task.wait()
         print(table.concat(heard, ' '))",
    )]);
    let mut vm = vm(dom);
    vm.start_script(refs[0]).unwrap();
    vm.resume();
    for frame in 1..=6 {
        vm.set_time(frame as f64 / 60.0);
        vm.fire(Event::RunService("Heartbeat", vec![1.0 / 60.0]));
        vm.resume();
    }
    assert_eq!(
        vm.take_output().lines(),
        [
            "top:Part top:Inside child:Part inside:Part parent:nil",
            "leaving:Part leaving:Inside inside:Part parent:nil"
        ]
    );
}
