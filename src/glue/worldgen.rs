//! Ore veins in new chunks. A chunk is queued when it is generated and gets its ore from a later
//! tick, when the world is ready to change (its blocks are there, its light may not be).

use super::world;
use mod_api::{BlockUpdateFlags, ServerHost};
use std::sync::Mutex;
use voltz_core_engine::worldgen;

static NEW_CHUNKS: Mutex<Vec<(String, [i32; 2])>> = Mutex::new(Vec::new());

pub fn chunk_load(dimension: &str, chunk: [i32; 2], new: bool) {
    if new && worldgen::ORES.iter().any(|o| o.dimension == dimension) {
        if let Ok(mut q) = NEW_CHUNKS.lock() {
            q.push((dimension.to_string(), chunk));
        }
    }
}

/// Ore veins in up to 32 of the queued chunks (called at the end of the server tick).
pub fn place(host: &mut dyn ServerHost) {
    let work: Vec<(String, [i32; 2])> = match NEW_CHUNKS.lock() {
        Ok(mut q) if !q.is_empty() => {
            let n = q.len().min(32);
            q.drain(..n).collect()
        }
        _ => return,
    };
    for (dimension, chunk) in work {
        let Some(level) = host.level(&dimension) else { continue };
        let seed = level.seed(&*host).unwrap_or(0);
        for spec in worldgen::ORES.iter().filter(|o| o.dimension == dimension) {
            let (Some(ore), Some(deep)) = (host.block_state_id(spec.stone), host.block_state_id(spec.deepslate)) else {
                continue;
            };
            for p in worldgen::positions(spec, seed, chunk) {
                let here = world::block_name(&*host, level, p);
                let state = if here.as_deref() == Some(spec.hosts[0]) {
                    ore
                } else if here.as_deref() == Some(spec.hosts[1]) {
                    deep
                } else {
                    continue;
                };
                let _ = level.set_block(host, p, state, BlockUpdateFlags::CLIENTS);
            }
        }
    }
}
