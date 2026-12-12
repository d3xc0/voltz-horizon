//! Registration: a block entity type for each Voltz block that has one, its Part, its item slots
//! and its energy buffer.

use super::{blocks, containers, machine, world};
use mod_api::{BlockKey, Registrar};
use std::collections::HashMap;
use voltz_core_engine::{ids, weapons};

pub fn register(r: &mut dyn Registrar) {
    let mut table: HashMap<BlockKey, &'static str> = HashMap::new();
    for &id in blocks::BLOCKS {
        let key = r.block_key(id);
        table.insert(key, id);
        if id == weapons::LAUNCHER {
            r.block_part(key, super::guns::Launcher);
        }
        if id == voltz_core_engine::ae2::TERMINAL {
            r.block_part(key, super::me::Terminal);
        }
        if !ids::has_block_entity(id) {
            continue;
        }
        // The block entity type has its block's id, so `entity.id()` names the machine.
        let kind = r.block_entity_type(id).blocks(&[id]).build();
        if ids::ticks(id) {
            if let Err(e) = r.block_entity_part(&kind, machine::Machine) {
                eprintln!("[voltz] the part of {id} was refused: {e:?}");
            }
        }
        if let Some(container) = containers::container(id) {
            r.block_container(&key, container);
        }
        if let Some(buffer) = containers::energy_buffer(id) {
            r.block_energy(&key, buffer);
        }
    }
    let designator = r.item_key(weapons::DESIGNATOR);
    r.item_part(designator, super::guns::Designator);
    for gun in weapons::GUNS.iter() {
        let item = r.item_key(gun.id);
        r.item_part(item, super::guns::GunItem(gun.id));
    }
    world::set_block_ids(table);
}
