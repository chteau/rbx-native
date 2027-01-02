//! Players on other machines: a session and its guests in one process,
//! talking over a transport that loses, delays and reorders datagrams and
//! only ever carries bytes.

use rbx_dom::{Ref, Variant, WeakDom};
use rbx_sim::{
    conformance, keep_for_clients, Guest, GuestDropped, GuestId, GuestSetup, Limits, Parcel, Peer,
    Session, Shelf,
};

fn service(dom: &WeakDom, class: &str) -> Ref {
    let found = |r: &Ref| dom.get(*r).is_some_and(|i| i.class() == class);
    (dom.root_refs().iter().copied().find(found)).unwrap_or_else(|| panic!("no {class}"))
}

fn script(dom: &mut WeakDom, class: &str, parent: Ref, source: &str) {
    let script = dom.new_instance(class, class, Some(parent));
    let _ = dom.set_property(script, "Source", Variant::String(source.into()));
}

fn place(server: &str, client: &str) -> WeakDom {
    let mut dom = conformance::bare_place();
    let storage = service(&dom, "ReplicatedStorage");
    dom.new_instance("RemoteEvent", "Event", Some(storage));
    dom.new_instance("RemoteFunction", "Ask", Some(storage));
    let sss = service(&dom, "ServerScriptService");
    script(&mut dom, "Script", sss, server);
    let starter = service(&dom, "StarterPlayer");
    let scripts = dom.get(starter).unwrap().children()[0];
    script(&mut dom, "LocalScript", scripts, client);
    dom.take_changes();
    dom
}

/// One way of the link: reliable parcels in order, datagrams as they may.
#[derive(Default)]
struct Way {
    reliable: Vec<Vec<u8>>,
    datagrams: Vec<(u64, Vec<u8>)>,
}

struct Link {
    down: Way,
    up: Way,
    seed: u32,
    /// Of ten datagrams, how many are lost; the rest take 1 to 6 frames.
    loss: u32,
    frame: u64,
}

impl Link {
    fn new(loss: u32) -> Link {
        Link {
            down: Way::default(),
            up: Way::default(),
            seed: 77,
            loss,
            frame: 0,
        }
    }

    fn roll(&mut self) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed
    }

    fn send(&mut self, down: bool, parcel: Parcel) {
        let lost = self.loss > 0 && self.roll() % 10 < self.loss;
        let due = match self.loss {
            0 => self.frame,
            _ => self.frame + u64::from(1 + self.roll() % 6),
        };
        let way = if down { &mut self.down } else { &mut self.up };
        match parcel.reliable {
            true => way.reliable.push(parcel.bytes),
            false if lost => {}
            false => way.datagrams.push((due, parcel.bytes)),
        }
    }

    fn arrived(&mut self, down: bool) -> Vec<Vec<u8>> {
        let frame = self.frame;
        let way = if down { &mut self.down } else { &mut self.up };
        let mut out = std::mem::take(&mut way.reliable);
        way.datagrams.retain(|(due, bytes)| {
            let here = *due <= frame;
            if here {
                out.push(bytes.clone());
            }
            !here
        });
        out
    }
}

struct Room {
    session: Session,
    guests: Vec<(GuestId, Guest, Link)>,
    place: WeakDom,
    loss: u32,
}

impl Room {
    fn new(server: &str, client: &str, loss: u32) -> Room {
        Room::on(place(server, client), loss)
    }

    fn on(place: WeakDom, loss: u32) -> Room {
        let mut session = Session::new(place.clone()).unwrap();
        session.open_to_guests(Shelf::of(&place), Limits::default());
        session.start();
        Room {
            session,
            guests: Vec::new(),
            place,
            loss,
        }
    }

    fn join(&mut self, name: &str, id: i64) {
        let (number, welcome) = self.session.admit(name, id, None).unwrap();
        let shelf = Shelf::of(&self.place);
        let guest = Guest::enter(&welcome, shelf, GuestSetup::default()).unwrap();
        self.guests.push((number, guest, Link::new(self.loss)));
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            for (id, _, link) in &mut self.guests {
                for bytes in link.arrived(false) {
                    self.session.hear(*id, &bytes);
                }
            }
            self.session.step();
            for (id, parcel) in self.session.take_parcels() {
                if let Some((_, _, link)) = self.guests.iter_mut().find(|g| g.0 == id) {
                    link.send(true, parcel);
                }
            }
            for (_, guest, link) in &mut self.guests {
                link.frame += 1;
                for bytes in link.arrived(true) {
                    guest.hear(&bytes).unwrap();
                }
                guest.step();
                for parcel in guest.take_parcels() {
                    link.send(false, parcel);
                }
            }
        }
    }

    fn server_lines(&mut self) -> Vec<String> {
        (self.session.take_output().into_iter())
            .filter(|(peer, _)| *peer == Peer::Server)
            .flat_map(|(_, output)| output.lines().to_vec())
            .collect()
    }

    fn guest_lines(&mut self, at: usize) -> Vec<String> {
        self.guests[at].1.take_output().lines().to_vec()
    }
}

fn root_x(dom: &WeakDom, name: &str) -> Option<f32> {
    let workspace = service(dom, "Workspace");
    let model = (dom.get(workspace)?.children().iter())
        .find(|r| dom.get(**r).is_some_and(|i| i.name() == name))?;
    let root = (dom.get(*model)?.children().iter())
        .find(|r| dom.get(**r).is_some_and(|i| i.name() == "HumanoidRootPart"))?;
    match dom.get(*root)?.properties().get("CFrame") {
        Some(Variant::CFrame(cf)) => Some(cf.position.x),
        _ => None,
    }
}

const TALK: &str = "local rs = game:GetService('ReplicatedStorage') \
    rs.Event.OnServerEvent:Connect(function(p, n, what) \
        print('heard', p.Name, n, tostring(what)) \
        rs.Event:FireAllClients('all', p.Name) end) \
    rs.Ask.OnServerInvoke = function(p, n) return n * 2 end \
    game:GetService('Players').PlayerAdded:Connect(function(p) \
        print('added', p.Name, p.UserId) \
        local s = Instance.new('Folder') s.Name = 'leaderstats' s.Parent = p \
        local c = Instance.new('IntValue') c.Name = 'Coins' c.Value = 5 c.Parent = s \
        task.wait(1) c.Value = 9 end) \
    game:GetService('Players').PlayerRemoving:Connect(function(p) print('gone', p.Name) end)";

const ANSWER: &str = "local rs = game:GetService('ReplicatedStorage') \
    local me = game:GetService('Players').LocalPlayer \
    rs.Event.OnClientEvent:Connect(function(a, b) print('told', a, b) end) \
    rs.Event:FireServer(7, workspace) \
    print('twice', rs.Ask:InvokeServer(21)) \
    local c = me:WaitForChild('leaderstats'):WaitForChild('Coins') \
    c.Changed:Connect(function(v) print('coins', v) end)";

#[test]
fn a_guest_joins_talks_and_leaves() {
    let mut room = Room::new(TALK, ANSWER, 0);
    room.run(30);
    room.join("Ana", 101);
    room.run(180);
    let lines = room.server_lines();
    assert!(lines.contains(&"added Ana 101".to_owned()), "{lines:?}");
    assert!(
        lines.contains(&"heard Ana 7 Workspace".to_owned()),
        "{lines:?}"
    );
    let mine = room.guest_lines(0);
    for line in ["told all Ana", "twice 42", "coins 9"] {
        assert!(mine.contains(&line.to_owned()), "{line}: {mine:?}");
    }
    assert!(room.guests[0].1.loaded());
    let id = room.guests[0].0;
    room.guests.clear();
    room.session.guest_left(id);
    room.run(5);
    assert!(room.server_lines().contains(&"gone Ana".to_owned()));
    assert_eq!(room.session.guests().count(), 0);
}

/// Ana walks away from Ben, who may have spawned right beside her.
#[test]
fn both_guests_and_the_server_see_one_walk_over_a_bad_link() {
    let walk = "local me = game:GetService('Players').LocalPlayer \
        if me.Name == 'Ana' then task.spawn(function() \
        local h = (me.Character or me.CharacterAdded:Wait()):WaitForChild('Humanoid') \
        local run = game:GetService('RunService') task.wait(1) \
        local ben = workspace:WaitForChild('Ben'):WaitForChild('HumanoidRootPart') \
        local away = if h.RootPart.Position.X < ben.Position.X then -1 else 1 \
        run:BindToRenderStep('walk', Enum.RenderPriority.Character.Value + 1, \
            function() h:Move(Vector3.new(away, 0, 0)) end) \
        task.wait(1.5) run:UnbindFromRenderStep('walk') end) end";
    let mut room = Room::new("", walk, 2);
    room.run(10);
    room.join("Ana", 101);
    room.join("Ben", 102);
    room.run(60);
    let before = root_x(&room.session.server.dom(), "Ana").unwrap();
    room.run(300);
    let at_home = root_x(&room.guests[0].1.sim().dom(), "Ana").unwrap();
    let at_server = root_x(&room.session.server.dom(), "Ana").unwrap();
    let at_other = root_x(&room.guests[1].1.sim().dom(), "Ana").unwrap();
    assert!((at_home - before).abs() > 10.0, "{before} to {at_home}");
    // The last pose is reliable: nobody is left behind by a lost datagram.
    assert!((at_server - at_home).abs() < 0.2, "{at_server} {at_home}");
    assert!((at_other - at_home).abs() < 0.2, "{at_other} {at_home}");
}

#[test]
fn a_kick_reaches_the_transport_with_its_message() {
    let kick = "game:GetService('Players').PlayerAdded:Connect(function(p) \
        task.wait(0.5) p:Kick('no') end)";
    let mut room = Room::new(kick, "", 0);
    room.join("Ana", 101);
    let id = room.guests[0].0;
    room.run(60);
    let dropped = room.session.take_dropped();
    let [(who, GuestDropped::Kicked(message))] = dropped.as_slice() else {
        panic!("{dropped:?}");
    };
    assert_eq!(*who, id);
    assert!(message.contains("no"), "{message}");
}

#[test]
fn a_guest_that_sends_nonsense_goes_and_the_others_stay() {
    let mut room = Room::new(TALK, ANSWER, 0);
    room.join("Ana", 101);
    room.join("Ben", 102);
    room.run(30);
    let (ana, ben) = (room.guests[0].0, room.guests[1].0);
    room.session.hear(ana, &[0, 200, 1, 2]);
    room.run(2);
    assert_eq!(
        room.session.take_dropped(),
        [(ana, GuestDropped::BadMessage)]
    );
    for _ in 0..100_000 {
        // A frame with nothing in it: fine by itself.
        room.session.hear(ben, &[0; 11]);
    }
    assert_eq!(room.session.take_dropped(), [(ben, GuestDropped::TooMuch)]);
    room.guests.clear();
    room.run(10);
    room.join("Cam", 103);
    room.run(60);
    assert_eq!(room.session.guests().count(), 1);
}

#[test]
fn a_guest_never_gets_what_the_server_keeps() {
    let mut place = place("print('the secret')", "");
    let workspace = service(&place, "Workspace");
    script(&mut place, "Script", workspace, "print('hidden')");
    let mut room = Room::on(place, 0);
    room.join("Ana", 101);
    room.run(30);
    let dom = room.guests[0].1.sim().dom();
    let sss = service(&dom, "ServerScriptService");
    assert!(dom.get(sss).unwrap().children().is_empty());
    let sources = (dom.root_refs().iter())
        .flat_map(|root| dom.get(*root).unwrap().children().to_vec())
        .filter_map(|r| dom.get(r)?.properties().get("Source").cloned());
    for source in sources {
        assert!(!format!("{source:?}").contains("hidden"));
    }
}

#[test]
fn another_game_is_told_apart() {
    let mut room = Room::new("", "print('one')", 0);
    let (_, welcome) = room.session.admit("Ana", 101, None).unwrap();
    let other = Shelf::of(&place("", "print('two')"));
    assert!(Guest::enter(&welcome, other, GuestSetup::default()).is_err());
}

/// A players' copy, which has none of the server's things, plays with a
/// server that has them all: what is made, changed and destroyed there
/// follows, over a link that loses a third of its datagrams.
#[test]
fn what_the_server_changes_follows_to_a_copy_without_its_scripts() {
    let server = "local part = Instance.new('Part') part.Name = 'Door' part.Anchored = true \
        part:SetAttribute('Locked', true) part.Parent = workspace \
        local old = Instance.new('Folder') old.Name = 'Old' old.Parent = workspace \
        task.wait(2) part.Name = 'Gate' part.Transparency = 0.5 \
        part:SetAttribute('Locked', false) part.CFrame = CFrame.new(3, 4, 5) old:Destroy()";
    let whole = place(server, "print('mine')");
    let mut copy = whole.clone();
    keep_for_clients(&mut copy);
    let mut room = Room::on(whole, 3);
    room.place = copy;
    room.join("Ana", 101);
    room.run(240);
    assert!(room.guest_lines(0).contains(&"mine".to_owned()));

    let dom = room.guests[0].1.sim().dom();
    let workspace = service(&dom, "Workspace");
    let named = |name: &str| {
        let mut children = dom.get(workspace).unwrap().children().iter();
        children.find_map(|r| dom.get(*r).filter(|i| i.name() == name))
    };
    assert!(named("Old").is_none() && named("Door").is_none());
    let gate = named("Gate").unwrap();
    let has = |name: &str| gate.properties().get(name).cloned();
    assert_eq!(has("Transparency"), Some(Variant::Float32(0.5)));
    assert_eq!(
        gate.attributes().get("Locked").cloned(),
        Some(Variant::Bool(false))
    );
    let Some(Variant::CFrame(at)) = has("CFrame") else {
        panic!("no CFrame");
    };
    assert_eq!((at.position.x, at.position.z), (3.0, 5.0));
}

/// A guest walks and idles like anybody: the engine's own scripts are its to
/// run, though no place has them.
#[test]
fn a_guests_character_has_the_engines_scripts_to_run() {
    let mut room = Room::new("", "", 0);
    room.join("Ana", 101);
    room.run(120);
    let dom = room.guests[0].1.sim().dom();
    let workspace = service(&dom, "Workspace");
    let named = |parent: Ref, name: &str| {
        let mut children = dom.get(parent).unwrap().children().iter().copied();
        children.find(|r| dom.get(*r).is_some_and(|i| i.name() == name))
    };
    let ana = named(workspace, "Ana").expect("in the world");
    let animate = named(ana, "Animate").expect("Animate");
    let source = dom
        .get(animate)
        .unwrap()
        .properties()
        .get("Source")
        .cloned();
    assert!(matches!(source, Some(Variant::String(text)) if !text.is_empty()));
}

/// With no character and nothing to say, the server still hears that the
/// place got there.
#[test]
fn a_guest_is_connected_once_the_place_is_there() {
    let server = "local Players = game:GetService('Players') \
        Players.CharacterAutoLoads = false \
        Players.PlayerAdded:Connect(function(p) \
            print(p.Name, p.Presence) \
            p:GetPropertyChangedSignal('Presence'):Connect(function() \
                print(p.Name, p.Presence) end) end)";
    let mut room = Room::new(server, "", 3);
    room.run(30);
    room.join("Ana", 101);
    room.run(180);
    assert_eq!(
        room.server_lines(),
        [
            "Ana Enum.PlayerPresence.Loading",
            "Ana Enum.PlayerPresence.Connected"
        ]
    );
}
