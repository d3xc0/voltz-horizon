//! Wooden pipes (BuildCraft's): every few ticks one moves items from a container it touches to
//! another container on its pipe network.

use super::me::DIRECTIONS;
use super::{nbt, world};
use mod_api::{HostTransaction, ITEMS, LevelRef, ModBlockEntityView, ServerHost, move_resources};
use voltz_core_engine::buildcraft::{self, Node as PipeNode};
use voltz_core_engine::energy::FACES;

pub fn pipe_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], entity: &mut ModBlockEntityView<'_>) {
    let t = nbt::int(&entity.nbt, "t") + 1;
    nbt::set_int(&mut entity.nbt, "t", t % buildcraft::PULL_TICKS);
    if t < buildcraft::PULL_TICKS {
        return;
    }
    let turn = nbt::int(&entity.nbt, "turn");
    nbt::set_int(&mut entity.nbt, "turn", turn.wrapping_add(1));
    for (i, d) in FACES.iter().enumerate() {
        let source = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        if world::block_name(&*host, level, source).is_some_and(|b| buildcraft::is_pipe(&b)) {
            continue;
        }
        // The side of the source the pipe touches: the opposite of `i`.
        let source_face = DIRECTIONS[i ^ 1];
        let Some(from) = level.capability(host, &ITEMS, source, Some(source_face)) else { continue };
        let has_items = (0..from.size(host)).any(|k| from.amount(host, k) > 0);
        if !has_items {
            continue;
        }
        let (targets, gold) = buildcraft::targets(pos, source, |p| {
            let b = world::block_name(&*host, level, p).unwrap_or_default();
            if buildcraft::is_pipe(&b) {
                PipeNode::Pipe { gold: b == buildcraft::GOLD_PIPE }
            } else if level.capability(host, &ITEMS, p, Some(mod_api::Direction::Up)).is_some() {
                PipeNode::Container
            } else {
                PipeNode::Other
            }
        });
        if targets.is_empty() {
            continue;
        }
        let n = targets.len();
        for k in 0..n {
            let target = targets[(turn as usize + k) % n];
            let to_face = DIRECTIONS[buildcraft::face_toward(target.pos, target.pipe)];
            let Some(to) = level.capability(host, &ITEMS, target.pos, Some(to_face)) else { continue };
            let max = if gold { 4 } else { 1 };
            let moved = host
                .transaction(|host, tx| Ok::<u32, ()>(move_resources(host, &from, &to, |_| true, max, tx).unwrap_or(0)))
                .unwrap_or(0);
            if moved > 0 {
                return;
            }
        }
    }
}
