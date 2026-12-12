//! Work a block entity's tick may not do itself: the server runs it at the end of its tick.
//!
//! The old glue queued console commands the same way (a block entity's tick may not run
//! commands), and explosions and EMP drains wait with them so the world is not changed under a
//! block entity that is out of the world for its own tick.

use mod_api::{Compound, ExplosionInteraction, ExplosionSettings, ServerHost, Tag};
use std::sync::Mutex;
use voltz_core_engine::explosives::{self, After, Blast};
use voltz_core_engine::ids;

pub enum Action {
    Command(String),
    /// A charge goes off at `pos`: its blasts, then its `after`.
    Blast { dimension: String, center: [f64; 3], blast: Blast },
}

static QUEUE: Mutex<Vec<Action>> = Mutex::new(Vec::new());

pub fn push(action: Action) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push(action);
    }
}

pub fn commands(lines: impl IntoIterator<Item = String>) {
    if let Ok(mut q) = QUEUE.lock() {
        q.extend(lines.into_iter().map(Action::Command));
    }
}

/// Runs what the tick left (called at the end of the server's tick).
pub fn drain(host: &mut dyn ServerHost) {
    let actions = match QUEUE.lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => return,
    };
    for action in actions {
        match action {
            Action::Command(line) => {
                host.commands().run_command(&line);
            }
            Action::Blast { dimension, center, blast } => blast_now(host, &dimension, center, blast),
        }
    }
}

fn blast_now(host: &mut dyn ServerHost, dimension: &str, center: [f64; 3], blast: Blast) {
    let Some(level) = host.level(dimension) else { return };
    let interaction = if blast.breaks_blocks { ExplosionInteraction::Tnt } else { ExplosionInteraction::None };
    if blast.radius > 0.0 {
        for d in 0..blast.depth.max(1) {
            let c = [center[0], center[1] - d as f64, center[2]];
            let _ = level.explode(host, None, c, blast.radius, blast.fire, interaction, ExplosionSettings::default());
        }
    }
    let at = [center[0].floor() as i32, center[1].floor() as i32, center[2].floor() as i32];
    if blast.after == After::Emp {
        emp(host, dimension, at);
    }
    for line in explosives::commands(blast.after, at) {
        host.commands().run_command(&line);
    }
}

/// Drains every Voltz machine within the EMP's range.
fn emp(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3]) {
    let Some(level) = host.level(dimension) else { return };
    let r = explosives::EFFECT_RANGE;
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                let Some(name) = super::world::block_name(&*host, level, p) else { continue };
                if !ids::is_machine(&name) {
                    continue;
                }
                // The block entity's own data, not the energy capability: a consumer's buffer gives nothing out.
                let Some(be) = host.block_entity(level, p) else { continue };
                let mut data = Compound::new();
                data.insert("energy".into(), Tag::Int(0));
                let _ = be.merge_data(host, data);
            }
        }
    }
}
