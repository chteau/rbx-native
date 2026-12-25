//! `Random` datatype: Luau's own PCG32 (the generator behind
//! `math.random`), seeded the same way, so `Random.new(42)` gives
//! Roblox's sequence value for value.

use mlua::{Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods};

use crate::datatypes::vector3::LuaVector3;

#[derive(Clone)]
pub(crate) struct LuaRandom {
    state: u64,
}

impl LuaRandom {
    fn seeded(seed: u64) -> Self {
        let mut random = LuaRandom { state: 0 };
        random.next_u32();
        random.state = random.state.wrapping_add(seed);
        random.next_u32();
        random
    }

    fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(105);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        xorshifted.rotate_right((old >> 59) as u32)
    }

    /// Two draws, low word first.
    fn next_u64(&mut self) -> u64 {
        let low = u64::from(self.next_u32());
        low | (u64::from(self.next_u32()) << 32)
    }

    fn next_f64(&mut self) -> f64 {
        self.next_u64() as f64 / 2f64.powi(64)
    }
}

impl LuaRandom {
    /// An integer in `[0, span)`, as `math.random`'s range: one 32-bit
    /// draw scaled by the span (two for a span past 32 bits).
    fn below(&mut self, span: u128) -> u128 {
        if span <= 1 << 32 {
            (u128::from(self.next_u32()) * span) >> 32
        } else {
            (u128::from(self.next_u64()) * span) >> 64
        }
    }
}

impl UserData for LuaRandom {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field(MetaMethod::Type, "Random");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method_mut(
            "NextNumber",
            |_, this, range: (Option<f64>, Option<f64>)| {
                let (min, max) = match range {
                    (Some(min), Some(max)) => (min, max),
                    (None, None) => (0.0, 1.0),
                    _ => {
                        return Err(mlua::Error::runtime(
                            "Random:NextNumber expects both min and max, or neither",
                        ))
                    }
                };
                // Reversed bounds are swapped, like Roblox's
                // (`Random.new(1):NextNumber(5, 1)` is 4.79374).
                let (min, max) = (min.min(max), min.max(max));
                Ok(min + (max - min) * this.next_f64())
            },
        );
        methods.add_method_mut("NextInteger", |_, this, (min, max): (i64, i64)| {
            // Reversed bounds are swapped rather than refused, like Roblox's
            // (`Random.new(1):NextInteger(5, 1)` is 5); only `math.random`
            // calls that interval empty.
            let (min, max) = (min.min(max), min.max(max));
            let span = (max as i128 - min as i128 + 1) as u128;
            Ok((min as i128 + this.below(span) as i128) as i64)
        });
        // One 64-bit draw: its height picks z, its low word the angle.
        methods.add_method_mut("NextUnitVector", |_, this, ()| {
            let bits = this.next_u64();
            let z = 2.0 * (bits as f64 / 2f64.powi(64)) - 1.0;
            let angle = std::f64::consts::TAU * ((bits & 0xFFFF_FFFF) as f64 / 2f64.powi(32));
            let ring = (1.0 - z * z).max(0.0).sqrt();
            Ok(LuaVector3::new(
                (ring * angle.cos()) as f32,
                (ring * angle.sin()) as f32,
                z as f32,
            ))
        });
        methods.add_method_mut("Shuffle", |_, this, table: Table| {
            let len = table.raw_len();
            for i in (2..=len).rev() {
                let j = 1 + this.below(i as u128) as usize;
                let a: mlua::Value = table.raw_get(i)?;
                let b: mlua::Value = table.raw_get(j)?;
                table.raw_set(i, b)?;
                table.raw_set(j, a)?;
            }
            Ok(())
        });
        methods.add_method("Clone", |_, this, ()| Ok(this.clone()));
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Random"));
    }
}

pub(super) fn constructors(lua: &Lua) -> Result<Table> {
    let table = lua.create_table()?;
    table.set(
        "new",
        lua.create_function(|lua, seed: Option<f64>| {
            let seed = match seed {
                Some(seed) => seed as i64 as u64,
                None => crate::tape::entropy(lua, || {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64)
                        .unwrap_or(1)
                }),
            };
            Ok(LuaRandom::seeded(seed))
        })?,
    )?;
    Ok(table)
}
