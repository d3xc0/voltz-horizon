//! A machine's saved state, read from and written to its block entity's compound.
//!
//! The energy is the int `energy`, which the game's own energy buffer (`Registrar::block_energy`)
//! reads and writes; the rest of the engine's `State` is saved beside it under its own names.

use mod_api::{Compound, Tag};
use voltz_core_engine::machines::State;

pub fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        Some(Tag::Long(v)) => (*v).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
        _ => 0,
    }
}

pub fn set_int(nbt: &mut Compound, key: &str, value: i32) {
    if nbt.get(&key.into()) != Some(&Tag::Int(value)) {
        nbt.insert(key.into(), Tag::Int(value));
    }
}

pub fn load(nbt: &Compound) -> State {
    State::load(|k| match nbt.get(&k.into()) {
        Some(Tag::Long(v)) => Some(*v),
        Some(Tag::Int(v)) => Some(*v as i64),
        _ => None,
    })
}

pub fn save(nbt: &mut Compound, state: &State) {
    for (k, v) in state.fields() {
        set_int(nbt, k, v.clamp(0, i32::MAX as i64) as i32);
    }
}
