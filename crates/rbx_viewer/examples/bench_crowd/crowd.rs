//! The town and the characters in it, built straight into a DOM.

use rbx_dom::{CFrameData, Ref, UDim, UDim2, Variant, Vector3Data, WeakDom};

use crate::assets::{FACE, FIRST_ID, HATS, LIMBS, SHIRT};

/// One moving part: where it stands off its character's middle.
pub struct Limb {
    pub part: Ref,
    pub offset: [f32; 3],
    pub swing: f32,
}

#[derive(Default)]
pub struct Character {
    pub limbs: Vec<Limb>,
    pub joints: Vec<Ref>,
    pub tag: Option<Ref>,
    pub at: [f32; 2],
}

/// A ground and a few streets of blocks round the crowd.
pub fn town() -> WeakDom {
    let mut dom = WeakDom::new();
    let workspace = dom.new_instance("Workspace", "Workspace", None);
    let lighting = dom.new_instance("Lighting", "Lighting", None);
    set(&mut dom, lighting, "GlobalShadows", Variant::Bool(true));
    set(&mut dom, lighting, "ClockTime", Variant::Float32(14.5));
    let town = dom.new_instance("Folder", "Town", Some(workspace));
    block(
        &mut dom,
        town,
        "Ground",
        [600.0, 2.0, 600.0],
        [0.0, -1.0, 0.0],
        [96, 110, 92],
    );
    for z in 0..50 {
        for x in 0..50 {
            let [px, pz] = [x as f32 * 10.0 - 245.0, z as f32 * 10.0 - 245.0];
            if px.abs() < 75.0 && pz.abs() < 75.0 {
                continue;
            }
            let height = 4.0 + ((x * 7 + z * 13) % 17) as f32;
            let grey = 120 + ((x * 3 + z * 5) % 80) as u8;
            block(
                &mut dom,
                town,
                "Wall",
                [6.0, height, 6.0],
                [px, height / 2.0, pz],
                [grey; 3],
            );
        }
    }
    dom
}

pub fn character(dom: &mut WeakDom, workspace: Ref, n: u32, args: &crate::Args) -> Character {
    let model = dom.new_instance("Model", "Character", Some(workspace));
    dom.new_instance("Humanoid", "Humanoid", Some(model));
    let side = (args.crowd as f32).sqrt().ceil() as u32;
    let step = 130.0 / side as f32;
    let mut made = Character {
        at: [
            (n % side) as f32 * step - 65.0,
            (n / side) as f32 * step - 65.0,
        ],
        ..Character::default()
    };
    let root = block(
        dom,
        model,
        "HumanoidRootPart",
        [2.0, 2.0, 1.0],
        [0.0; 3],
        [0; 3],
    );
    set(dom, root, "Transparency", Variant::Float32(1.0));
    made.limb(root, [0.0; 3], 0.0);

    let skin = [180 + (n % 60) as u8, 140, 110];
    let head;
    if n.is_multiple_of(2) {
        head = made.meshed(dom, model, root, skin);
    } else {
        head = made.blocky(dom, model, root, skin);
        let shirt = dom.new_instance("Shirt", "Shirt", Some(model));
        set(dom, shirt, "ShirtTemplate", asset(SHIRT));
    }
    let face = dom.new_instance("Decal", "face", Some(head));
    set(dom, face, "Texture", asset(FACE));
    set(dom, face, "Face", Variant::Enum(5));

    for k in 0..3 {
        let accessory = dom.new_instance("Accessory", "Hat", Some(model));
        let hat = FIRST_ID + LIMBS + u64::from(n * 3 + k) % HATS;
        let handle = mesh(
            dom,
            accessory,
            "Handle",
            hat,
            [1.4, 0.8, 1.4],
            [90, 60, 200],
        );
        dom.new_instance("Attachment", "HatAttachment", Some(handle));
        weld(dom, "Weld", handle, head);
        made.limb(handle, [0.0, 2.2 + k as f32 * 0.5, 0.2], 0.1);
    }
    if n % 4 == 1 {
        let tool = dom.new_instance("Tool", "Tool", Some(model));
        for (name, size, z) in [
            ("Handle", [0.3, 1.2, 0.4], -1.0),
            ("Barrel", [0.3, 0.3, 2.4], -2.0),
        ] {
            let part = block(dom, tool, name, size, [0.0; 3], [40; 3]);
            made.limb(part, [1.5, 0.2, z], 0.3);
        }
    }
    if n.is_multiple_of(40) {
        let lamp = dom.new_instance("PointLight", "Lamp", Some(root));
        set(dom, lamp, "Range", Variant::Float32(10.0));
    }
    if n.is_multiple_of(5) {
        made.tag = Some(name_tag(dom, head, n, true));
    } else if args.hidden_tags {
        name_tag(dom, head, n, false);
    }
    made
}

impl Character {
    fn limb(&mut self, part: Ref, offset: [f32; 3], swing: f32) {
        self.limbs.push(Limb {
            part,
            offset,
            swing,
        });
    }

    /// Fifteen meshes, jointed and with the attachments a real one carries.
    fn meshed(&mut self, dom: &mut WeakDom, model: Ref, root: Ref, skin: [u8; 3]) -> Ref {
        const PARTS: [(&str, [f32; 3], [f32; 3]); LIMBS as usize] = [
            ("Head", [1.2, 1.2, 1.2], [0.0, 1.6, 0.0]),
            ("UpperTorso", [2.0, 1.2, 1.0], [0.0, 0.5, 0.0]),
            ("LowerTorso", [2.0, 0.6, 1.0], [0.0, -0.5, 0.0]),
            ("LeftUpperArm", [0.9, 1.0, 0.9], [-1.5, 0.6, 0.0]),
            ("LeftLowerArm", [0.9, 1.0, 0.9], [-1.5, -0.3, 0.0]),
            ("LeftHand", [0.9, 0.4, 0.9], [-1.5, -1.0, 0.0]),
            ("RightUpperArm", [0.9, 1.0, 0.9], [1.5, 0.6, 0.0]),
            ("RightLowerArm", [0.9, 1.0, 0.9], [1.5, -0.3, 0.0]),
            ("RightHand", [0.9, 0.4, 0.9], [1.5, -1.0, 0.0]),
            ("LeftUpperLeg", [0.9, 1.1, 0.9], [-0.5, -1.3, 0.0]),
            ("LeftLowerLeg", [0.9, 1.1, 0.9], [-0.5, -2.2, 0.0]),
            ("LeftFoot", [0.9, 0.4, 0.9], [-0.5, -2.8, 0.0]),
            ("RightUpperLeg", [0.9, 1.1, 0.9], [0.5, -1.3, 0.0]),
            ("RightLowerLeg", [0.9, 1.1, 0.9], [0.5, -2.2, 0.0]),
            ("RightFoot", [0.9, 0.4, 0.9], [0.5, -2.8, 0.0]),
        ];
        let mut head = root;
        for (id, (name, size, offset)) in PARTS.into_iter().enumerate() {
            let part = mesh(dom, model, name, FIRST_ID + id as u64, size, skin);
            for attachment in ["RigAttachment", "FaceAttachment"] {
                dom.new_instance("Attachment", attachment, Some(part));
            }
            self.joints.push(weld(dom, "Motor6D", part, root));
            self.limb(part, offset, 0.15 * (id % 5) as f32);
            if id == 0 {
                head = part;
            }
        }
        head
    }

    /// Six blocks, the head shaped by a `SpecialMesh`.
    fn blocky(&mut self, dom: &mut WeakDom, model: Ref, root: Ref, skin: [u8; 3]) -> Ref {
        const PARTS: [(&str, [f32; 3], [f32; 3]); 6] = [
            ("Head", [2.0, 1.0, 1.0], [0.0, 1.5, 0.0]),
            ("Torso", [2.0, 2.0, 1.0], [0.0, 0.0, 0.0]),
            ("Left Arm", [1.0, 2.0, 1.0], [-1.5, 0.0, 0.0]),
            ("Right Arm", [1.0, 2.0, 1.0], [1.5, 0.0, 0.0]),
            ("Left Leg", [1.0, 2.0, 1.0], [-0.5, -2.0, 0.0]),
            ("Right Leg", [1.0, 2.0, 1.0], [0.5, -2.0, 0.0]),
        ];
        let mut head = root;
        for (id, (name, size, offset)) in PARTS.into_iter().enumerate() {
            let part = block(dom, model, name, size, [0.0; 3], skin);
            self.joints.push(weld(dom, "Motor6D", part, root));
            self.limb(part, offset, 0.2 * id as f32);
            if id == 0 {
                dom.new_instance("SpecialMesh", "Mesh", Some(part));
                head = part;
            }
        }
        head
    }
}

fn weld(dom: &mut WeakDom, class: &str, part: Ref, to: Ref) -> Ref {
    let weld = dom.new_instance(class, class, Some(part));
    set(dom, weld, "Part0", Variant::Ref(to));
    set(dom, weld, "Part1", Variant::Ref(part));
    weld
}

/// A `BillboardGui` over `head`; answers with the text a step rewrites.
fn name_tag(dom: &mut WeakDom, head: Ref, n: u32, shown: bool) -> Ref {
    let pixels = |offset: i32| UDim { scale: 0.0, offset };
    let udim2 = |x: i32, y: i32| {
        Variant::UDim2(UDim2 {
            x: pixels(x),
            y: pixels(y),
        })
    };
    let gui = dom.new_instance("BillboardGui", "Tag", Some(head));
    set(dom, gui, "Size", udim2(120, 40));
    set(dom, gui, "Enabled", Variant::Bool(shown));
    let mut label = gui;
    for (row, text) in [format!("Fighter {n}"), "100 HP".into()]
        .into_iter()
        .enumerate()
    {
        label = dom.new_instance("TextLabel", "Row", Some(gui));
        set(dom, label, "Size", udim2(120, 20));
        set(dom, label, "Position", udim2(0, row as i32 * 20));
        set(dom, label, "Text", Variant::String(text));
        set(dom, label, "TextSize", Variant::Float32(14.0));
    }
    label
}

pub fn block(
    dom: &mut WeakDom,
    parent: Ref,
    name: &str,
    size: [f32; 3],
    at: [f32; 3],
    [r, g, b]: [u8; 3],
) -> Ref {
    let part = dom.new_instance("Part", name, Some(parent));
    set(dom, part, "shape", Variant::Enum(1));
    set(dom, part, "size", Variant::Vector3(vector(size)));
    set(dom, part, "CFrame", standing(at));
    set(dom, part, "Color3uint8", Variant::Color3uint8 { r, g, b });
    part
}

fn mesh(
    dom: &mut WeakDom,
    parent: Ref,
    name: &str,
    id: u64,
    size: [f32; 3],
    [r, g, b]: [u8; 3],
) -> Ref {
    let part = dom.new_instance("MeshPart", name, Some(parent));
    set(dom, part, "MeshId", asset(id));
    set(dom, part, "size", Variant::Vector3(vector(size)));
    set(dom, part, "CFrame", standing([0.0; 3]));
    set(dom, part, "Color3uint8", Variant::Color3uint8 { r, g, b });
    part
}

fn asset(id: u64) -> Variant {
    Variant::String(format!("rbxassetid://{id}"))
}

fn vector([x, y, z]: [f32; 3]) -> Vector3Data {
    Vector3Data { x, y, z }
}

pub fn standing(at: [f32; 3]) -> Variant {
    Variant::CFrame(CFrameData {
        position: vector(at),
        rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    })
}

pub fn set(dom: &mut WeakDom, referent: Ref, name: &str, value: Variant) {
    dom.set_property(referent, name, value)
        .expect("the instance was just made");
}
