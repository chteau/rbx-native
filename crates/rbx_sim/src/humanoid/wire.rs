//! A humanoid's state and controller on the wire, for players on other
//! machines (`session::net`). Every number read is checked: a bad one is
//! an error, never a NaN in the physics.

use std::sync::Arc;

use super::{Character, HashSet, Rig, State, WalkTo, STATES};
use crate::replay::format::{In, Out, R};
use rbx_dom::Ref;

pub(crate) fn write_state(w: &mut Out, state: State) {
    w.0.push(state.index() as u8);
}

pub(crate) fn read_state(r: &mut In) -> R<State> {
    let at = usize::from(r.take(1)?[0]);
    (STATES.get(at).copied()).ok_or_else(|| "a bad humanoid state".into())
}

fn read_ref(r: &mut In) -> R<Ref> {
    let n = u32::try_from(r.u()?).map_err(|_| "a bad instance")?;
    Ok(Ref::new(n))
}

pub(crate) fn finite(r: &mut In) -> R<f64> {
    let v = r.f64()?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err("a number that isn't one".into())
    }
}

fn numbers<const N: usize>(r: &mut In) -> R<[f64; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = finite(r)?;
    }
    Ok(out)
}

/// A count of frames: far under where adding to it would overflow.
fn frames(r: &mut In) -> R<u64> {
    let n = r.u()?;
    if n < 1 << 30 {
        Ok(n)
    } else {
        Err("a frame out of range".into())
    }
}

/// `c` without the parts list its model already says.
pub(crate) fn write_character(w: &mut Out, c: &Character) {
    let all = |w: &mut Out, vs: &[f64]| vs.iter().for_each(|v| w.f64(*v));
    w.u(c.humanoid.value().into());
    w.u(c.model.value().into());
    w.u(c.root.value().into());
    write_state(w, c.state);
    w.b(c.rig == Rig::R15);
    w.u(c.age.into());
    w.u(c.no_floor.into());
    w.u(c.disabled.into());
    for flag in [
        c.fresh,
        c.surfacing,
        c.rising,
        c.wading,
        c.had_neck,
        c.limp,
        c.seated_here,
    ] {
        w.b(flag);
    }
    all(w, &[c.yaw, c.spin, c.depth, c.running, c.speed]);
    all(w, &[c.stand, c.hip, c.approach]);
    all(w, &c.move_dir);
    all(w, &c.walk_dir);
    all(w, &c.tilt);
    all(w, &c.floor_velocity);
    all(w, &c.plane);
    all(w, &c.half);
    w.opt(c.walk_to.as_ref(), |w, to| {
        to.point.iter().for_each(|v| w.f64(*v));
        w.opt(to.part, |w, part| w.u(part.value().into()));
        w.u(to.started);
    });
    w.opt(c.launch, |w, launch| launch.iter().for_each(|v| w.f64(*v)));
    w.opt(c.died_at, Out::u);
    w.opt(c.left_seat, Out::u);
}

pub(crate) fn read_character(r: &mut In) -> R<Character> {
    let (humanoid, model, root) = (read_ref(r)?, read_ref(r)?, read_ref(r)?);
    let state = read_state(r)?;
    let rig = if r.b()? { Rig::R15 } else { Rig::R6 };
    let (age, no_floor) = (frames(r)? as u32, frames(r)? as u32);
    let disabled = u32::try_from(r.u()?).map_err(|_| "a bad humanoid")?;
    let mut flags = [false; 7];
    for flag in &mut flags {
        *flag = r.b()?;
    }
    let [fresh, surfacing, rising, wading, had_neck, limp, seated_here] = flags;
    let [yaw, spin, depth, running, speed] = numbers(r)?;
    let [stand, hip, approach] = numbers(r)?;
    Ok(Character {
        humanoid,
        model,
        own: Arc::new(HashSet::default()),
        own_stale: true,
        neck: None,
        root,
        state,
        rig,
        age,
        no_floor,
        fresh,
        yaw,
        spin,
        move_dir: numbers(r)?,
        walk_dir: numbers(r)?,
        tilt: numbers(r)?,
        depth,
        surfacing,
        rising,
        wading,
        floor_velocity: numbers(r)?,
        plane: numbers(r)?,
        half: numbers(r)?,
        walk_to: r.opt(|r| {
            Ok(WalkTo {
                point: numbers(r)?,
                part: r.opt(read_ref)?,
                started: frames(r)?,
            })
        })?,
        running,
        speed,
        had_neck,
        disabled,
        stand,
        hip,
        launch: r.opt(numbers)?,
        approach,
        died_at: r.opt(frames)?,
        limp,
        left_seat: r.opt(frames)?,
        seated_here,
    })
}
