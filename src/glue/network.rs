//! The energy network: machines joined by wire, or touching each other.
//!
//! There is no saved network. Each tick a source walks the wire from its own position (the
//! engine's `energy::reachable`) and shares what it offers among the machines it finds, through
//! the game's `ENERGY` capability, each insert in a transaction of its own.

use super::world;
use mod_api::{
    Direction, ENERGY, Host, HostTransaction, LevelRef, ServerHost,
};
use voltz_core_engine::energy::{self, Node};
use voltz_core_engine::ids;
use voltz_core_engine::machines::{Kind, State};

/// Offers `offer` joules from the machine of kind `from` at `pos` to the machines its wire
/// reaches; returns what they took.
pub fn push(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], from: Kind, offer: i64) -> i64 {
    let sinks = {
        let reader: &dyn Host = &*host;
        energy::reachable(pos, |p| match world::block_name(reader, level, p) {
            Some(b) if ids::is_wire(&b) => Node::Wire,
            Some(b) if ids::is_machine(&b) => Node::Machine,
            _ => Node::Other,
        })
    };
    let mut targets = Vec::new();
    let mut accepts = Vec::new();
    for p in sinks {
        let Some(kind) = world::block_name(&*host, level, p).and_then(|b| Kind::of(&b)) else {
            continue;
        };
        if !from.feeds(kind) {
            continue;
        }
        let Some(cap) = level.capability(host, &ENERGY, p, Some(Direction::Up)) else {
            continue;
        };
        let held = cap.amount(host) as i64;
        let want = kind.accepts(&State { energy: held, ..State::default() });
        if want > 0 {
            targets.push(cap);
            accepts.push(want);
        }
    }
    let taken = energy::share(offer, &accepts);
    let mut total = 0;
    for (cap, t) in targets.into_iter().zip(taken) {
        if t == 0 {
            continue;
        }
        let moved = host
            .transaction(|host, tx| Ok::<u32, ()>(cap.insert(host, tx, t.min(u32::MAX as i64) as u32)))
            .unwrap_or(0);
        total += moved as i64;
    }
    total
}
