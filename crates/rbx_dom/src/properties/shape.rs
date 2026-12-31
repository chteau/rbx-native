//! What the instances of a class have in common. A place saves every
//! property of every instance, and nearly all of them are what the rest of
//! their class have too: a big map's 140,000 instances hold 8.8 million
//! values, 7.5 million of them the usual one. A [`Shape`] holds the names and
//! those usual values once, and an instance only the values that are its own.

use std::sync::{Arc, Mutex, PoisonError};

use rustc_hash::FxHashMap as HashMap;

use super::{position, tag};
use crate::prop_name::PropName;
use crate::variant::Variant;

/// The most names a shape has: a bit each in [`Own`].
pub(super) const MOST: usize = 128;

/// How many shapes one leads to directly, and how far they go on from the
/// first: a script that writes properties in every order there is must not
/// keep a shape for each.
const NEXT: usize = 32;
const FAR: u8 = 12;

/// Names in name order, each with the value most of its instances have.
pub(super) struct Shape {
    pub(super) tags: Box<[u32]>,
    pub(super) names: Box<[PropName]>,
    pub(super) usual: Box<[Variant]>,
    far: u8,
    /// The shapes one name more or less makes of this one.
    next: Mutex<HashMap<(PropName, bool), Arc<Shape>>>,
}

impl Shape {
    /// `None` when there are too many. `pairs` are in name order.
    pub(super) fn new(pairs: Vec<(PropName, Variant)>) -> Option<Arc<Shape>> {
        Shape::at(pairs, 0)
    }

    fn at(pairs: Vec<(PropName, Variant)>, far: u8) -> Option<Arc<Shape>> {
        debug_assert!(pairs.windows(2).all(|two| two[0].0 < two[1].0));
        if pairs.len() > MOST {
            return None;
        }
        let tags = pairs.iter().map(|(name, _)| tag(name)).collect();
        let (names, usual): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
        Some(Arc::new(Shape {
            tags,
            names: names.into(),
            usual: usual.into(),
            far,
            next: Mutex::default(),
        }))
    }

    /// This one with `name` at `at`, usually `value`.
    fn with(&self, at: usize, name: PropName, value: &Variant) -> Option<Arc<Shape>> {
        self.follow((name, true), |pairs| {
            pairs.insert(at, (name, value.clone()))
        })
    }

    fn without(&self, at: usize) -> Option<Arc<Shape>> {
        self.follow((self.names[at], false), |pairs| {
            pairs.remove(at);
        })
    }

    fn follow(
        &self,
        step: (PropName, bool),
        change: impl FnOnce(&mut Vec<(PropName, Variant)>),
    ) -> Option<Arc<Shape>> {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(there) = next.get(&step) {
            return Some(there.clone());
        }
        if next.len() >= NEXT || self.far >= FAR {
            return None;
        }
        let mut pairs: Vec<_> = (self.names.iter().copied())
            .zip(self.usual.iter().cloned())
            .collect();
        change(&mut pairs);
        let made = Shape::at(pairs, self.far + 1)?;
        next.insert(step, made.clone());
        Some(made)
    }
}

/// Which of a shape's names an instance has a value of its own for.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Own([u64; 2]);

impl Own {
    fn bits(self) -> u128 {
        u128::from(self.0[0]) | u128::from(self.0[1]) << 64
    }

    fn of(bits: u128) -> Own {
        Own([bits as u64, (bits >> 64) as u64])
    }

    #[inline]
    pub(super) fn has(self, at: usize) -> bool {
        self.0[at / 64] >> (at % 64) & 1 != 0
    }

    /// How many are before `at`, which is where its value stands.
    #[inline]
    pub(super) fn before(self, at: usize) -> usize {
        let below = |bits: u64, n: usize| (bits & ((1u64 << n) - 1)).count_ones() as usize;
        match at < 64 {
            true => below(self.0[0], at),
            false => self.0[0].count_ones() as usize + below(self.0[1], at % 64),
        }
    }

    fn set(&mut self, at: usize) {
        self.0[at / 64] |= 1 << (at % 64);
    }

    /// Room for one more at `at`: those from there on move up.
    fn open(self, at: usize) -> Own {
        let low = (1u128 << at) - 1;
        Own::of(self.bits() & low | (self.bits() & !low) << 1)
    }

    /// The one at `at` gone: those after it move down.
    fn close(self, at: usize) -> Own {
        let low = (1u128 << at) - 1;
        Own::of(self.bits() & low | self.bits() >> 1 & !low)
    }
}

/// An instance's properties as what sets it apart from its shape.
#[derive(Clone)]
pub(super) struct Shared {
    pub(super) shape: Arc<Shape>,
    pub(super) own: Own,
    /// One for each bit of `own`, in the same order.
    pub(super) values: Vec<Variant>,
}

impl Shared {
    pub(super) fn new(shape: Arc<Shape>) -> Shared {
        Shared {
            shape,
            own: Own::default(),
            values: Vec::new(),
        }
    }

    #[inline(always)]
    pub(super) fn tagged(&self, wanted: u32, is: impl Fn(&PropName) -> bool) -> Option<usize> {
        let mut from = 0;
        loop {
            let at = from + position(&self.shape.tags[from..], wanted)?;
            if is(&self.shape.names[at]) {
                return Some(at);
            }
            from = at + 1;
        }
    }

    #[inline]
    pub(super) fn value(&self, at: usize) -> &Variant {
        match self.own.has(at) {
            true => &self.values[self.own.before(at)],
            false => &self.shape.usual[at],
        }
    }

    pub(super) fn value_mut(&mut self, at: usize) -> &mut Variant {
        let stands = self.own.before(at);
        if !self.own.has(at) {
            self.values.insert(stands, self.shape.usual[at].clone());
            self.own.set(at);
        }
        &mut self.values[stands]
    }

    /// The value `value` takes the place of.
    pub(super) fn replace(&mut self, at: usize, value: Variant) -> Variant {
        if !self.own.has(at) && identical(&self.shape.usual[at], &value) {
            return value;
        }
        std::mem::replace(self.value_mut(at), value)
    }

    /// The value at `at`, past every one there is so far: how a file's are
    /// read in.
    pub(super) fn push(&mut self, at: usize, value: Variant) {
        if !identical(&self.shape.usual[at], &value) {
            debug_assert_eq!(self.own.before(at), self.values.len());
            self.own.set(at);
            self.values.push(value);
        }
    }

    /// A name the shape doesn't have. The value back when no shape has room
    /// for it.
    pub(super) fn add(&mut self, name: PropName, value: Variant) -> Result<(), Variant> {
        let at = self.shape.names.partition_point(|held| *held < name);
        let Some(shape) = self.shape.with(at, name, &value) else {
            return Err(value);
        };
        self.shape = shape;
        self.own = self.own.open(at);
        self.replace(at, value);
        Ok(())
    }

    /// `None` when no shape is without it.
    pub(super) fn take(&mut self, at: usize) -> Option<Variant> {
        let shape = self.shape.without(at)?;
        let gone = match self.own.has(at) {
            true => self.values.remove(self.own.before(at)),
            false => self.shape.usual[at].clone(),
        };
        self.shape = shape;
        self.own = self.own.close(at);
        Some(gone)
    }

    pub(super) fn pairs(&self) -> impl Iterator<Item = (PropName, Variant)> + '_ {
        (self.shape.names.iter().enumerate()).map(|(at, name)| (*name, self.value(at).clone()))
    }

    /// Whether both hold the same, when that can be told without reading
    /// every value.
    pub(super) fn same_shape(&self, other: &Shared) -> Option<bool> {
        Arc::ptr_eq(&self.shape, &other.shape).then(|| {
            (0..self.shape.names.len())
                .filter(|&at| self.own.has(at) || other.own.has(at))
                .all(|at| self.value(at) == other.value(at))
        })
    }
}

/// Whether the two are the same to the last bit: `0.0` and `-0.0` are equal
/// and saved as different bytes, which a place must keep.
pub(super) fn identical(a: &Variant, b: &Variant) -> bool {
    a == b && {
        let (mut left, mut right) = (0u64, 0u64);
        signs(a, &mut left);
        signs(b, &mut right);
        left == right
    }
}

/// Mixes in the sign of each number in `value`. Two equal values can differ
/// in nothing else.
fn signs(value: &Variant, into: &mut u64) {
    let mut add = |all: &[f32]| {
        for number in all {
            *into = into.wrapping_mul(3) + 1 + u64::from(number.is_sign_negative());
        }
    };
    match value {
        Variant::Float32(x) => add(&[*x]),
        Variant::Float64(x) => add(&[1f32.copysign(if x.is_sign_negative() { -1. } else { 1. })]),
        Variant::Color3(c) => add(&[c.r, c.g, c.b]),
        Variant::Vector2(v) => add(&[v.x, v.y]),
        Variant::Vector3(v) => add(&[v.x, v.y, v.z]),
        Variant::Ray { origin, direction } => {
            add(&[origin.x, origin.y, origin.z]);
            add(&[direction.x, direction.y, direction.z]);
        }
        Variant::CFrame(c) | Variant::OptionalCFrame(Some(c)) => {
            add(&[c.position.x, c.position.y, c.position.z]);
            add(&c.rotation);
        }
        Variant::NumberSequence(s) => {
            for k in &s.keypoints {
                add(&[k.time, k.value, k.envelope]);
            }
        }
        Variant::ColorSequence(s) => {
            for k in &s.keypoints {
                add(&[k.time, k.color.r, k.color.g, k.color.b, k.envelope]);
            }
        }
        Variant::NumberRange(r) => add(&[r.min, r.max]),
        Variant::Rect(r) => add(&[r.min.x, r.min.y, r.max.x, r.max.y]),
        Variant::UDim(d) => add(&[d.scale]),
        Variant::UDim2(d) => add(&[d.x.scale, d.y.scale]),
        Variant::PhysicalProperties(crate::variant::PhysicalProperties::Custom {
            density,
            friction,
            elasticity,
            friction_weight,
            elasticity_weight,
        }) => add(&[
            *density,
            *friction,
            *elasticity,
            *friction_weight,
            *elasticity_weight,
        ]),
        // No number with a sign that equality doesn't see.
        Variant::String(_)
        | Variant::Bool(_)
        | Variant::Int32(_)
        | Variant::Int64(_)
        | Variant::BrickColor(_)
        | Variant::Color3uint8 { .. }
        | Variant::Vector3int16 { .. }
        | Variant::Faces(_)
        | Variant::Axes(_)
        | Variant::OptionalCFrame(None)
        | Variant::Enum(_)
        | Variant::Ref(_)
        | Variant::PhysicalProperties(_)
        | Variant::SharedString(_)
        | Variant::UniqueId(_)
        | Variant::Font(_)
        | Variant::SecurityCapabilities(_)
        | Variant::Content(_)
        | Variant::Unknown { .. } => {}
    }
}
