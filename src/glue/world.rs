//! Small reads of the world the glue shares.

use mod_api::{BlockKey, Host, LevelRef, ServerHost};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The id of each block of the content half, by the key `Registrar::block_key` gave it.
static IDS: OnceLock<HashMap<BlockKey, &'static str>> = OnceLock::new();

pub fn set_block_ids(ids: HashMap<BlockKey, &'static str>) {
    let _ = IDS.set(ids);
}

/// The Voltz block id of `key`, or None for any other block.
pub fn voltz_id(key: BlockKey) -> Option<&'static str> {
    IDS.get()?.get(&key).copied()
}

/// The level the server is ticking now.
pub fn current_level(host: &dyn ServerHost) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// The id of the block at `pos`: Voltz's from the table, any other from the game.
pub fn block_name(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let key = level.block(host, pos)?;
    Some(match voltz_id(key) {
        Some(id) => id.to_owned(),
        None => key.id(host),
    })
}
