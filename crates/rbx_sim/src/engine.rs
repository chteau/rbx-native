//! The engine methods, signals and live properties the VM asks the
//! simulation for (`rbx_lua::server::Physics::call` and friends): Humanoid,
//! seats, and (see `players.rs`) the Players service.

use std::cell::RefCell;
use std::rc::Rc;

use rbx_dom::Ref;
use rbx_lua::server::{Arg, CallReply};

use crate::physics::Shared;

const HUMANOID_METHODS: &[&str] = &[
    "Move",
    "MoveTo",
    "TakeDamage",
    "ChangeState",
    "GetState",
    "SetStateEnabled",
    "GetStateEnabled",
    "GetCanCollideOnDeath",
    "GetMoveVelocity",
    "GetRelativeVelocityAtFloor",
];

const HUMANOID_SIGNALS: &[&str] = &[
    "StateChanged",
    "Died",
    "HealthChanged",
    "MoveToFinished",
    "Running",
    "Jumping",
    "FreeFalling",
    "Climbing",
    "Seated",
    "PlatformStanding",
    "GettingUp",
    "FallingDown",
    "Ragdoll",
    "Swimming",
    "StateEnabledChanged",
];

fn is_seat(class: &str) -> bool {
    matches!(class, "Seat" | "VehicleSeat")
}

pub(crate) fn is_method(class: &str, key: &str) -> bool {
    crate::animation::is_method(class, key)
        || (class == "Humanoid" && HUMANOID_METHODS.contains(&key))
        || (is_seat(class) && key == "Sit")
        || crate::players::is_method(class, key)
        || crate::gui::is_method(class, key)
        || (class == "Humanoid" && key == crate::accessories::HOLD)
        || crate::tools::is_method(class, key)
        || crate::sound::is_method(class, key)
        || crate::audio_api::is_method(class, key)
        || crate::video::is_method(class, key)
        || crate::teams::is_method(class, key)
        || (matches!(class, "ParticleEmitter" | "ParticleEmitter2D")
            && matches!(key, "Emit" | "Clear"))
        || (class == "SoundService" && matches!(key, "PlayLocalSound" | "GetMixerTime"))
        || crate::joints::is_method(class, key)
        || (class == "Model" && key == "MoveTo")
        || (class == "RocketPropulsion" && matches!(key, "Fire" | "fire" | "Abort"))
}

pub(crate) fn is_signal(class: &str, key: &str) -> bool {
    (class == "Humanoid" && HUMANOID_SIGNALS.contains(&key))
        || crate::players::is_signal(class, key)
        || crate::animation::is_signal(class, key)
        || crate::gui::is_signal(class, key)
        || crate::tools::is_signal(class, key)
        || crate::sound::is_signal(class, key)
        || crate::audio_api::is_signal(class, key)
        || crate::video::is_signal(class, key)
        || crate::teams::is_signal(class, key)
        || (class == "Explosion" && key == "Hit")
        || (class == "RocketPropulsion" && key == "ReachedTarget")
}

pub(crate) fn call(
    shared: &Rc<RefCell<Shared>>,
    referent: Ref,
    class: &str,
    method: &str,
    args: Vec<Arg>,
) -> Result<CallReply, String> {
    let (dom, db) = shared.borrow().dom_and_db().ok_or("not running")?;
    if class == crate::modules::CLASS && method == crate::modules::METHOD {
        let mut shared = shared.borrow_mut();
        return crate::modules::load(&mut shared, &mut dom.borrow_mut(), &args);
    }
    if crate::joints::is_method(class, method) {
        let bridge = crate::physics::Bridge(shared.clone());
        let dom = dom.borrow();
        return crate::joints::call(&bridge, &dom, db, referent, method, &args);
    }
    // Fired or not is the simulation's own state, out of scripts' sight.
    if class == "RocketPropulsion" {
        let rockets = &mut shared.borrow_mut().rockets;
        if method == "Abort" {
            rockets.remove(&referent);
        } else {
            rockets.insert(referent, false);
        }
        return Ok(CallReply::default());
    }
    let mut dom = dom.borrow_mut();
    if class == "Model" && method == "MoveTo" {
        return crate::players::model_move_to(&mut dom, db, referent, &args);
    }
    if method == crate::accessories::MOVED {
        if !shared.borrow().players.client {
            let old = args.first().and_then(|arg| match arg {
                Arg::Instance(old) => Some(*old),
                _ => None,
            });
            crate::accessories::let_go(&mut dom, db, referent, old);
            crate::accessories::hold(&mut dom, db, referent, true);
        }
        return Ok(CallReply::default());
    }
    if method == crate::accessories::HOLD {
        if let Some(Arg::Instance(accessory)) = args.first() {
            crate::accessories::hold(&mut dom, db, *accessory, true);
        }
        return Ok(CallReply::default());
    }
    let mut shared = shared.borrow_mut();
    if crate::gui::is_method(class, method) {
        let client = shared.players.client;
        return crate::gui::call(
            &mut shared.gui,
            client,
            &mut dom,
            referent,
            class,
            method,
            &args,
        );
    }
    if crate::tools::is_method(class, method) {
        let client = shared.players.client;
        return shared.tools.call(&mut dom, client, referent, method, &args);
    }
    if crate::sound::is_method(class, method) {
        let (playing, reply) = shared.sounds.call(&mut dom, referent, method);
        if shared.players.client && crate::sound::replicates(&dom, db) {
            shared
                .tools
                .ops
                .push(crate::tools::ClientOp::Sound(referent, playing));
        }
        return Ok(reply);
    }
    if crate::audio_api::is_method(class, method) {
        let shared = &mut *shared;
        return shared.audio.call(
            &mut shared.sounds,
            &mut dom,
            db,
            referent,
            class,
            method,
            &args,
        );
    }
    if crate::video::is_method(class, method) {
        return shared.videos.call(&mut dom, referent, class, method);
    }
    // A sound played for this client alone: never replicated, wherever it
    // is.
    if class == "SoundService" {
        if method == "GetMixerTime" {
            return Ok(CallReply::value(Arg::Number(shared.audio.clock)));
        }
        return match args.first() {
            Some(Arg::Instance(sound)) if dom.get(*sound).is_some_and(|i| i.class() == "Sound") => {
                Ok(shared.sounds.call(&mut dom, *sound, "Play").1)
            }
            _ => Err("Unable to cast value to Object".into()),
        };
    }
    if crate::teams::is_method(class, method) {
        return Ok(crate::teams::call(&dom, db, referent));
    }
    // `Emit(count)` (16 when not given) and `Clear()`, for the renderer.
    if matches!(class, "ParticleEmitter" | "ParticleEmitter2D") {
        let burst = match (method, args.first()) {
            ("Emit", Some(Arg::Number(n))) => crate::Burst::Emit(n.max(0.0) as u32),
            ("Emit", _) => crate::Burst::Emit(16),
            _ => crate::Burst::Clear,
        };
        if class == "ParticleEmitter" {
            shared.bursts.push((referent, burst));
        } else {
            shared.gui_bursts.push((referent, burst));
        }
        return Ok(CallReply::default());
    }
    if method.ends_with("Async#fetch") && crate::animation::is_method(class, method) {
        return crate::animation::fetched(&mut shared, &mut dom, method, &args);
    }
    if crate::animation::is_method(class, method) {
        return shared
            .animations
            .call(&mut dom, db, referent, class, method, &args);
    }
    // Walking a humanoid another peer simulates: its owner does it.
    if class == "Humanoid" && matches!(method, "Move" | "MoveTo") {
        let root = shared.humanoids.characters.get(&referent).map(|c| c.root);
        if root.is_some_and(|r| shared.ownership.remote(&[r])) {
            shared.forwarded.push((referent, method.to_owned(), args));
            return Ok(CallReply::default());
        }
    }
    if class == "Humanoid" && !crate::players::is_method(class, method) {
        return shared.humanoids.call(&mut dom, db, referent, method, &args);
    }
    if is_seat(class) && method == "Sit" {
        if let Some(Arg::Instance(humanoid)) = args.first() {
            shared.humanoids.sit(&mut dom, db, *humanoid, referent);
        }
        let fire = std::mem::take(&mut shared.humanoids.events)
            .into_iter()
            .filter_map(|e| match e {
                rbx_lua::server::Event::Signal { owner, name, args } => Some((owner, name, args)),
                _ => None,
            })
            .collect();
        return Ok(CallReply {
            fire,
            ..CallReply::default()
        });
    }
    crate::players::call(&mut shared, &mut dom, db, referent, class, method, args)
}

pub(crate) fn property(
    shared: &Rc<RefCell<Shared>>,
    referent: Ref,
    class: &str,
    key: &str,
) -> Option<Arg> {
    if crate::video::is_property(class, key) {
        let (dom, _) = shared.borrow().dom_and_db()?;
        let dom = dom.try_borrow().ok()?;
        return shared
            .try_borrow_mut()
            .ok()?
            .videos
            .property(&dom, referent, key);
    }
    if crate::images::is_property(class, key) {
        let (dom, _) = shared.borrow().dom_and_db()?;
        let dom = dom.try_borrow().ok()?;
        return shared
            .try_borrow_mut()
            .ok()?
            .images
            .property(&dom, referent);
    }
    if class == "Sound" || crate::audio_api::is_property(class, key) {
        let (dom, db) = shared.borrow().dom_and_db()?;
        let dom = dom.try_borrow().ok()?;
        let mut shared = shared.try_borrow_mut().ok()?;
        let shared = &mut *shared;
        if class == "Sound" {
            return shared.sounds.property(&dom, db, referent, key);
        }
        return shared
            .audio
            .property(&mut shared.sounds, &dom, db, referent, key);
    }
    // Never stored: the `HumanoidRootPart` beside the humanoid, as it stands.
    if class == "Humanoid" && key == "RootPart" {
        let (dom, db) = shared.borrow().dom_and_db()?;
        let dom = dom.try_borrow().ok()?;
        let root = dom.parent(referent).and_then(|model| {
            dom.get(model)?.children().iter().copied().find(|c| {
                dom.get(*c).is_some_and(|i| {
                    i.name() == "HumanoidRootPart" && db.is_subclass_of(i.class(), "BasePart")
                })
            })
        });
        return Some(root.map_or(Arg::Nil, Arg::Instance));
    }
    if crate::joints::is_property(class, key) {
        let (dom, db) = shared.borrow().dom_and_db()?;
        let dom = dom.try_borrow().ok()?;
        return Some(crate::joints::property(&dom, db, referent, key));
    }
    let shared = shared.borrow();
    match class {
        "AnimationTrack" => shared.animations.property(referent, key),
        _ => crate::players::property(&shared, referent, class, key),
    }
}

/// `Health` above `MaxHealth` is stored as `MaxHealth` (HumanoidHealth
/// `over_max`) and below zero as 0; lowering `MaxHealth` leaves `Health` alone (`max_lowered`).
/// Either write queues its `HealthChanged`.
pub(crate) fn write(
    shared: &Rc<RefCell<Shared>>,
    referent: Ref,
    class: &str,
    key: &str,
    value: &Arg,
) -> Option<Arg> {
    if class == "AnimationTrack" {
        return shared.borrow_mut().animations.write(referent, key, value);
    }
    if class == "Sound" {
        return shared.borrow_mut().sounds.write(referent, key, value);
    }
    if crate::video::watches(class) && matches!(key, "TimePosition" | "Playing") {
        let (dom, _) = shared.borrow().dom_and_db()?;
        let dom = dom.borrow();
        shared.borrow_mut().videos.write(&dom, referent, key, value);
        return None;
    }
    if matches!(class, "AudioPlayer" | "AudioTextToSpeech") && key == "TimePosition" {
        let (dom, db) = shared.borrow().dom_and_db()?;
        let dom = dom.borrow();
        shared.borrow_mut().audio.write(&dom, db, referent, value);
        return None;
    }
    if class != "Humanoid" {
        return None;
    }
    let Arg::Number(written) = value else {
        return None;
    };
    // A negative speed or jump reads back 0 (Studio 0.751); `HipHeight`
    // keeps its sign.
    if matches!(key, "WalkSpeed" | "JumpPower" | "JumpHeight") {
        return (*written < 0.0).then_some(Arg::Number(0.0));
    }
    // Studio holds the slope under vertical (120 reads 89.9).
    if key == "MaxSlopeAngle" {
        return (*written > 89.9).then_some(Arg::Number(89.9));
    }
    if !matches!(key, "Health" | "MaxHealth") {
        return None;
    }
    let (dom, db) = shared.borrow().dom_and_db()?;
    let dom = dom.borrow();
    let mut shared = shared.borrow_mut();
    if key == "MaxHealth" {
        if *written < 0.0 {
            return Some(Arg::Number(0.0));
        }
        let health = crate::humanoid::number(&dom, db, referent, "Health");
        shared.humanoids.health_changed(referent, key, health);
        return None;
    }
    let max = crate::humanoid::number(&dom, db, referent, "MaxHealth");
    // Below zero is stored as 0, as Studio reads it back.
    let health = written.min(max).max(0.0);
    shared.humanoids.health_changed(referent, key, health);
    (health != *written).then_some(Arg::Number(health))
}
