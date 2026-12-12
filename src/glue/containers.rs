//! The item slots and energy buffers the game's own handlers serve for Voltz's block entities.

use mod_api::{ModContainer, ModEnergyBuffer};
use voltz_core_engine::machines::{FUEL, INPUT, Kind, OUTPUT};
use voltz_core_engine::{ae2, buildcraft, ic2reactor, ids, weapons};

fn all(slots: usize) -> Vec<usize> {
    (0..slots).collect()
}

fn every(slots: &[usize]) -> [Vec<usize>; 6] {
    std::array::from_fn(|_| slots.to_vec())
}

/// The container of `block`'s block entity, if it has slots (the old glue's `container`).
pub fn container(block: &str) -> Option<ModContainer> {
    if let Some(n) = ids::chest_slots(block) {
        let slots = all(n);
        return Some(ModContainer {
            slots: n,
            faces: every(&slots),
            inputs: slots.clone(),
            outputs: slots,
            menu: Some(format!("minecraft:generic_9x{}", n / 9)),
        });
    }
    if block == ae2::DRIVE {
        return Some(ModContainer {
            slots: ae2::DRIVE_SLOTS,
            faces: Default::default(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            menu: Some("minecraft:generic_3x3".to_owned()),
        });
    }
    if block == weapons::LAUNCHER {
        return Some(ModContainer {
            slots: 5,
            faces: every(&[0]),
            inputs: vec![0],
            outputs: Vec::new(),
            menu: Some("minecraft:hopper".to_owned()),
        });
    }
    if block == ic2reactor::REACTOR {
        let slots = all(ic2reactor::SLOTS);
        return Some(ModContainer {
            slots: ic2reactor::SLOTS,
            faces: every(&slots),
            inputs: slots.clone(),
            outputs: slots,
            menu: Some("minecraft:generic_9x6".to_owned()),
        });
    }
    if buildcraft::is_quarry(block) {
        let slots = all(buildcraft::QUARRY_SLOTS);
        return Some(ModContainer {
            slots: buildcraft::QUARRY_SLOTS,
            faces: every(&slots),
            inputs: Vec::new(),
            outputs: slots,
            menu: Some("minecraft:generic_9x3".to_owned()),
        });
    }
    if !Kind::of(block).is_some_and(Kind::has_slots) {
        return None;
    }
    // As vanilla's furnace: the top reaches the input, the sides the fuel, the bottom the output
    // (and the fuel slot, for an empty bucket).
    let side = vec![FUEL];
    Some(ModContainer {
        slots: 3,
        faces: [vec![OUTPUT, FUEL], vec![INPUT], side.clone(), side.clone(), side.clone(), side],
        inputs: vec![INPUT, FUEL],
        outputs: vec![OUTPUT],
        menu: Some("minecraft:furnace".to_owned()),
    })
}

/// How many item slots `block`'s block entity has (0 without a container).
pub fn slot_count(block: &str) -> usize {
    container(block).map_or(0, |c| c.slots)
}

/// The energy buffer of `block`: its capacity, and what one insert and one extract moves. The
/// amount is the int `energy` of the block entity's compound, which the machine's tick reads.
pub fn energy_buffer(block: &str) -> Option<ModEnergyBuffer> {
    let kind = Kind::of(block)?;
    let capacity = kind.capacity().min(i32::MAX as i64);
    let rate = kind.rate().min(capacity) as i32;
    let (max_insert, max_extract) = if kind.is_generator() {
        (0, rate)
    } else if kind.is_storage() {
        (rate, rate)
    } else {
        (rate, 0)
    };
    Some(ModEnergyBuffer {
        capacity: capacity as i32,
        max_insert,
        max_extract,
        insert_faces: [max_insert > 0; 6],
        extract_faces: [max_extract > 0; 6],
    })
}
