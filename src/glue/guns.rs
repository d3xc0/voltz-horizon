//! The weapons a player holds: the target designator, the guns, and the launcher's aiming.

use super::world;
use mod_api::{
    BlockPart, Compound, ENTITY_ITEMS, GameMode, HostSide, HostTransaction, InteractionResult, ItemPart,
    ServerHost, Tag, Text, UseItemEvent, UseOnEvent, UseWithoutItemEvent,
};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use voltz_core_engine::weapons;

/// Each player's last designated target.
static TARGETS: Mutex<Option<HashMap<u128, [i32; 3]>>> = Mutex::new(None);

fn target_of(uuid: u128) -> Option<[i32; 3]> {
    TARGETS.lock().ok().and_then(|t| t.as_ref().and_then(|m| m.get(&uuid).copied()))
}

fn say(host: &mut dyn ServerHost, uuid: u128, line: String) {
    if let Some(p) = host.player(uuid) {
        let _ = p.action_bar(host, Text::literal(line));
    }
}

/// Aims the launcher at `pos` at `t`: its target and armed flag in its saved data.
fn aim(host: &mut dyn ServerHost, dimension: &str, pos: [i32; 3], t: [i32; 3]) -> bool {
    let Some(level) = host.level(dimension) else { return false };
    let Some(be) = host.block_entity(level, pos) else { return false };
    let mut data = Compound::new();
    for (k, v) in [("tx", t[0]), ("ty", t[1]), ("tz", t[2]), ("armed", 1)] {
        data.insert(k.into(), Tag::Int(v));
    }
    be.merge_data(host, data).is_ok()
}

/// The target designator: a click on a block marks a target, or hands it to the launcher it is
/// used on.
pub struct Designator;

#[mod_api::horizon_part]
impl ItemPart for Designator {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        let dimension = player.dimension(&*host)?.to_string();
        let level = host.level(&dimension)?;
        let pos = event.pos;
        let line = if world::block_name(&*host, level, pos).as_deref() == Some(weapons::LAUNCHER) {
            match target_of(event.player) {
                Some(t) if aim(host, &dimension, pos, t) => format!("Launcher aimed at {} {} {}", t[0], t[1], t[2]),
                Some(_) => "The launcher would not take the target".to_string(),
                None => "Mark a target first: right-click a block with the designator".to_string(),
            }
        } else {
            if let Ok(mut t) = TARGETS.lock() {
                t.get_or_insert_with(HashMap::new).insert(event.player, pos);
            }
            format!("Target set: {} {} {}", pos[0], pos[1], pos[2])
        };
        say(host, event.player, line);
        Some(InteractionResult::Success)
    }
}

/// The launcher block: opening it (an empty hand) aims it at its opener's last target, and the
/// template's own use goes on to open its slots.
pub struct Launcher;

#[mod_api::horizon_part]
impl BlockPart for Launcher {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let t = target_of(click.player)?;
        let dimension = click.dimension.key().id().to_owned();
        if aim(host, &dimension, click.pos, t) {
            say(host, click.player, format!("Launcher aimed at {} {} {}", t[0], t[1], t[2]));
        }
        None
    }
}

// ---- Guns ----

struct Shot {
    uuid: u128,
    gun: &'static str,
}

static SHOTS: Mutex<Vec<Shot>> = Mutex::new(Vec::new());
static LAST_SHOT: Mutex<Option<HashMap<u128, u64>>> = Mutex::new(None);
static SERVER_TICKS: AtomicU64 = AtomicU64::new(0);

/// A gun: a right click in the air fires it at the end of the tick.
pub struct GunItem(pub &'static str);

#[mod_api::horizon_part]
impl ItemPart for GunItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(_) = host {
            if let Ok(mut s) = SHOTS.lock() {
                s.push(Shot { uuid: event.player, gun: self.0 });
            }
        }
        Some(InteractionResult::Success)
    }
}

/// Fires the shots of this tick (end of the server tick).
pub fn fire_shots(host: &mut dyn ServerHost) {
    let now = SERVER_TICKS.fetch_add(1, Ordering::Relaxed);
    let shots: Vec<Shot> = match SHOTS.lock() {
        Ok(mut s) if !s.is_empty() => std::mem::take(&mut *s),
        _ => return,
    };
    for shot in shots {
        let Some(gun) = weapons::gun(shot.gun) else { continue };
        let Some(player) = host.player(shot.uuid) else { continue };
        if let Ok(mut l) = LAST_SHOT.lock() {
            let m = l.get_or_insert_with(HashMap::new);
            if m.get(&shot.uuid).is_some_and(|t| now < t + gun.cooldown as u64) {
                continue;
            }
            m.insert(shot.uuid, now);
        }
        // Creative players shoot for free; the rest spend one ammo item.
        if player.game_mode(&*host) != Some(GameMode::Creative) && !spend_ammo(host, shot.uuid, gun.ammo) {
            let _ = player.action_bar(host, Text::literal("Out of ammo"));
            continue;
        }
        let entity = player.entity();
        let (Some([ex, ey, ez]), Some([yaw, pitch])) = (entity.eye_position(&*host), entity.rotation(&*host)) else {
            continue;
        };
        let d = weapons::look(yaw, pitch);
        let commands = host.commands();
        match gun.projectile {
            weapons::Projectile::Arrow => {
                // A bullet: look for a target every couple of blocks along the line of sight.
                let near = weapons::target_selector(1.3);
                let from = format!("execute positioned {ex:.2} {ey:.2} {ez:.2} rotated {yaw:.1} {pitch:.1} positioned");
                for step in (weapons::BULLET_STEP..=weapons::BULLET_RANGE).step_by(weapons::BULLET_STEP as usize) {
                    commands.run_command(&format!("{from} ^ ^ ^{step} run damage {near} {:.1} minecraft:arrow", gun.damage));
                    if step % 6 == 0 {
                        commands.run_command(&format!("{from} ^ ^ ^{step} run particle minecraft:crit ~ ~ ~ 0 0 0 0 1"));
                    }
                }
            }
            weapons::Projectile::Rocket(power) => {
                let m = [d[0] * gun.speed, d[1] * gun.speed, d[2] * gun.speed];
                let (x, y, z) = (ex + d[0] * 1.5, ey + d[1] * 1.5, ez + d[2] * 1.5);
                commands.run_command(&format!(
                    "summon minecraft:fireball {x:.2} {y:.2} {z:.2} {{Motion:[{:.3},{:.3},{:.3}],acceleration_power:0.1d,ExplosionPower:{power}b}}",
                    m[0], m[1], m[2]
                ));
            }
        }
        host.commands().run_command(&format!("playsound minecraft:entity.generic.explode player @a {ex:.1} {ey:.1} {ez:.1} 0.4 2"));
    }
}

/// Takes one `ammo` item from the player's inventory.
fn spend_ammo(host: &mut dyn ServerHost, uuid: u128, ammo: &str) -> bool {
    let Some(items) = host.player(uuid).and_then(|p| p.entity().capability(host, &ENTITY_ITEMS, ())) else {
        return false;
    };
    for i in 0..items.size(host) {
        let Some(res) = items.resource(host, i) else { continue };
        if res.item().id(&*host) != ammo || items.amount(host, i) == 0 {
            continue;
        }
        let taken = host
            .transaction(|host, tx| Ok::<u32, ()>(items.extract(host, tx, i, &res, 1)))
            .unwrap_or(0);
        if taken > 0 {
            return true;
        }
    }
    false
}
