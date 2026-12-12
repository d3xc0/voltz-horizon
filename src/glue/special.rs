//! The machines that do more than process: explosives, the force field projector, the quarry,
//! the turret, the missile launcher and the IC2 reactor.

use super::{nbt, queue, world};
use mod_api::{BlockUpdateFlags, Compound, Host, Identifier, ItemStack, LevelRef, ModBlockEntityView, ServerHost, Tag};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use voltz_core_engine::explosives::{self, Blast};
use voltz_core_engine::forcefield::{self, Shape};
use voltz_core_engine::ic2reactor::{self, Cell};
use voltz_core_engine::machines::{FUEL, INPUT, Kind, State};
use voltz_core_engine::{buildcraft, ids, weapons};

fn update_all() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [pos[0] as f64 + 0.5, pos[1] as f64 + 0.5, pos[2] as f64 + 0.5]
}

fn item_stack(host: &dyn Host, id: &str, n: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, n)
}

fn set_property(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], key: &str, value: &str) {
    if level.block_property(&*host, pos, key).is_some_and(|v| v != value) {
        host.set_block_property(pos, key, value);
    }
}

/// An explosive's tick: a redstone signal arms it (`lit` shows it), and when its fuse runs out
/// the block goes and the blast takes its place.
pub fn explosive_tick(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    entity: &mut ModBlockEntityView<'_>,
    blast: Blast,
) {
    let fuse = nbt::int(&entity.nbt, "fuse");
    let powered = fuse == 0 && level.has_neighbor_signal(&*host, pos);
    let (fuse, boom) = explosives::tick(fuse, powered);
    nbt::set_int(&mut entity.nbt, "fuse", fuse);
    if fuse > 0 {
        set_property(host, level, pos, "lit", "true");
    }
    if boom {
        detonate(host, level, pos, blast);
    }
}

/// Removes the block at `pos` and sets off `blast` in its place (at the end of the tick).
pub fn detonate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], blast: Blast) {
    if let Some(air) = host.block_state_id("minecraft:air") {
        let _ = level.set_block(host, pos, air, update_all());
    }
    queue::push(queue::Action::Blast { dimension: host.dimension().to_string(), center: center(pos), blast });
}

const SHAPES: [Shape; 4] = [Shape::Cube, Shape::Sphere, Shape::Wall, Shape::Tube];

/// A force field projector's tick: raise its field while it has a redstone signal, a shape
/// module and the energy to hold it; drop it otherwise.
pub fn project(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    entity: &mut ModBlockEntityView<'_>,
    state: &mut State,
) {
    let shape = match entity.items.get(INPUT) {
        Some(Some(s)) => Shape::of_module(&s.item().id(&*host)),
        _ => None,
    };
    let scale = match entity.items.get(FUEL) {
        Some(Some(s)) if s.item().id(&*host) == forcefield::SCALE_MODULE => s.count(),
        _ => 0,
    };
    let radius = forcefield::radius(scale);
    let powered = level.has_neighbor_signal(&*host, pos);
    let field = host.block_state_id(forcefield::FIELD);
    let air = host.block_state_id("minecraft:air");

    // The field it held last tick: dropped when the shape or size changed.
    let last = nbt::int(&entity.nbt, "field_shape");
    let last_r = nbt::int(&entity.nbt, "field_radius");
    let wanted = shape
        .filter(|_| powered)
        .map(|s| (SHAPES.iter().position(|x| *x == s).unwrap_or(0) as i32 + 1, radius));
    if last > 0 && wanted != Some((last, last_r)) {
        let (Some(air),) = (air,) else { return };
        let old = forcefield::shell(SHAPES[(last - 1).clamp(0, 3) as usize], pos, last_r);
        let mut left = false;
        let mut cleared = 0;
        for p in old {
            if world::block_name(&*host, level, p).as_deref() != Some(forcefield::FIELD) {
                continue;
            }
            if cleared >= forcefield::BLOCKS_PER_TICK {
                left = true;
                break;
            }
            let _ = level.set_block(host, p, air, BlockUpdateFlags::CLIENTS);
            cleared += 1;
        }
        if !left {
            nbt::set_int(&mut entity.nbt, "field_shape", 0);
        }
        return;
    }
    let (Some((code, r)), Some(field)) = (wanted, field) else { return };
    let shell = forcefield::shell(SHAPES[(code - 1) as usize], pos, r);
    let cost = forcefield::upkeep(shell.len());
    if state.energy < cost {
        // Out of energy: next tick drops the field.
        nbt::set_int(&mut entity.nbt, "field_radius", -1);
        return;
    }
    state.energy -= cost;
    let mut placed = 0;
    for p in shell {
        if placed >= forcefield::BLOCKS_PER_TICK {
            break;
        }
        if matches!(world::block_name(&*host, level, p).as_deref(), Some("minecraft:air" | "minecraft:cave_air")) {
            let _ = level.set_block(host, p, field, BlockUpdateFlags::CLIENTS);
            placed += 1;
        }
    }
    nbt::set_int(&mut entity.nbt, "field_shape", code);
    nbt::set_int(&mut entity.nbt, "field_radius", r);
}

/// A quarry's tick: dig the next block of its shaft into its own slots.
pub fn quarry(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    entity: &mut ModBlockEntityView<'_>,
    state: &mut State,
) {
    let t = nbt::int(&entity.nbt, "t") + 1;
    nbt::set_int(&mut entity.nbt, "t", t % buildcraft::QUARRY_TICKS);
    if t < buildcraft::QUARRY_TICKS || state.energy < buildcraft::QUARRY_JOULES {
        return;
    }
    let bottom = level.height(&*host).map_or(-64, |(low, _)| low);
    let Some(air) = host.block_state_id("minecraft:air") else { return };
    let id = entity.id().to_owned();
    let mut cursor = nbt::int(&entity.nbt, "cursor");
    // Skip what it leaves (air, fluids, bedrock) without spending a turn on it.
    for _ in 0..256 {
        let radius = buildcraft::quarry_radius(&id);
        let Some(p) = buildcraft::quarry_target_r(pos, cursor, bottom, radius) else { break };
        let block = world::block_name(&*host, level, p).unwrap_or_default();
        let max = if buildcraft::quarry_skips(&block) {
            None
        } else {
            Identifier::parse(&block).ok().and_then(|i| host.item_key(&i)).and_then(|k| host.max_stack_size(k))
        };
        let Some(max) = max else {
            cursor += 1;
            continue;
        };
        // Into a slot holding the same item, else an empty one; a full quarry waits.
        let slot = entity
            .items
            .iter()
            .position(|s| s.as_ref().is_some_and(|s| s.item().id(&*host) == block && s.count() < max))
            .or_else(|| entity.items.iter().position(|s| s.is_none()));
        let Some(slot) = slot else { break };
        match entity.items[slot].as_mut() {
            Some(s) => {
                let _ = s.grow(1);
            }
            None => entity.items[slot] = item_stack(&*host, &block, 1),
        }
        let _ = level.set_block(host, p, air, update_all());
        state.energy -= buildcraft::QUARRY_JOULES;
        cursor += 1;
        break;
    }
    nbt::set_int(&mut entity.nbt, "cursor", cursor);
}

/// A turret with energy shoots the nearest hostile mob in range now and then.
pub fn turret(pos: [i32; 3], entity: &mut ModBlockEntityView<'_>, state: &mut State) {
    let Some((range, damage, cost, interval, kind)) = weapons::turret(entity.id()) else { return };
    let t = nbt::int(&entity.nbt, "t") + 1;
    nbt::set_int(&mut entity.nbt, "t", t % interval);
    if t < interval || state.energy < cost {
        return;
    }
    state.energy -= cost;
    let (x, y, z) = (pos[0] as f64 + 0.5, pos[1] as f64 + 1.0, pos[2] as f64 + 0.5);
    let target = weapons::target_selector(range as f64);
    queue::commands([
        format!("execute positioned {x} {y} {z} run damage {target} {damage} {kind}"),
        format!("execute positioned {x} {y} {z} at {target} run particle minecraft:crit ~ ~1 ~ 0.2 0.4 0.2 0.3 8"),
        format!("particle minecraft:smoke {x} {y} {z} 0.1 0.1 0.1 0.01 3"),
    ]);
}

/// A reactor's tick: with a redstone signal, once a second run its grid (`ic2reactor::step`),
/// and every tick add the energy that second makes. Returns true when it melts down.
pub fn reactor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    entity: &mut ModBlockEntityView<'_>,
    state: &mut State,
) -> bool {
    let powered = level.has_neighbor_signal(&*host, pos);
    if !powered {
        nbt::set_int(&mut entity.nbt, "eu", 0);
        return false;
    }
    let t = nbt::int(&entity.nbt, "t") + 1;
    nbt::set_int(&mut entity.nbt, "t", t % ic2reactor::TICKS);
    if t >= ic2reactor::TICKS {
        // The grid, with each slot's heat and use kept by item id.
        let saved = match entity.nbt.get(&"cells".into()) {
            Some(Tag::Compound(c)) => c.clone(),
            _ => Compound::new(),
        };
        let mut grid: Vec<Option<Cell>> = vec![None; ic2reactor::SLOTS];
        for (i, slot) in entity.items.iter().enumerate().take(ic2reactor::SLOTS) {
            let Some(stack) = slot else { continue };
            let item = stack.item().id(&*host);
            let Some(part) = ic2reactor::part(&item) else { continue };
            let (mut heat, mut used) = (0, 0);
            if let Some(Tag::Compound(c)) = saved.get(&i.to_string().as_str().into()) {
                if matches!(c.get(&"id".into()), Some(Tag::String(s)) if s.to_string_lossy() == item) {
                    heat = nbt::int(c, "heat");
                    used = nbt::int(c, "used");
                }
            }
            grid[i] = Some(Cell { part, heat, used });
        }
        let mut hull = nbt::int(&entity.nbt, "hull");
        let out = ic2reactor::step(&mut grid, &mut hull);
        for i in &out.destroyed {
            entity.items[*i] = None;
        }
        for i in &out.spent {
            let next = entity.items[*i].as_ref().and_then(|s| ic2reactor::depleted(&s.item().id(&*host)));
            entity.items[*i] = next.and_then(|id| item_stack(&*host, id, 1));
            grid[*i] = None;
        }
        let mut cells = Compound::new();
        for (i, c) in grid.iter().enumerate() {
            let (Some(c), Some(Some(stack))) = (c, entity.items.get(i)) else { continue };
            let mut e = Compound::new();
            e.insert("id".into(), Tag::String(stack.item().id(&*host).as_str().into()));
            e.insert("heat".into(), Tag::Int(c.heat));
            e.insert("used".into(), Tag::Int(c.used));
            cells.insert(i.to_string().as_str().into(), Tag::Compound(e));
        }
        entity.nbt.insert("cells".into(), Tag::Compound(cells));
        nbt::set_int(&mut entity.nbt, "hull", hull);
        nbt::set_int(&mut entity.nbt, "eu", out.eu_per_tick.min(i32::MAX as i64) as i32);
        if out.meltdown {
            return true;
        }
    }
    let eu = nbt::int(&entity.nbt, "eu") as i64;
    state.energy = (state.energy + eu * ic2reactor::JOULES_PER_EU).min(Kind::Ic2Reactor.capacity());
    false
}

/// The nuclear blast of a meltdown at `pos`.
pub fn meltdown(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if let Some(blast) = explosives::blast(ids::NUCLEAR_EXPLOSIVE) {
        detonate(host, level, pos, blast);
    }
}

// ---- Missiles ----

struct Flight {
    id: u64,
    dimension: String,
    from: [f64; 3],
    to: [f64; 3],
    t: i32,
    total: i32,
    warhead: &'static str,
}

static FLIGHTS: Mutex<Vec<Flight>> = Mutex::new(Vec::new());
static NEXT_FLIGHT: AtomicU64 = AtomicU64::new(1);

/// A launcher fires the missile in its slot at its target on a rising redstone signal.
pub fn launcher(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], entity: &mut ModBlockEntityView<'_>) {
    if entity.items.len() < 5 {
        entity.items.resize(5, None);
    }
    let powered = level.has_neighbor_signal(&*host, pos);
    let was = nbt::int(&entity.nbt, "powered") == 1;
    nbt::set_int(&mut entity.nbt, "powered", powered as i32);
    if !powered || was || nbt::int(&entity.nbt, "armed") != 1 {
        return;
    }
    let Some(missile) = entity.items[0].as_ref().map(|s| s.item().id(&*host)) else { return };
    let Some(warhead) = weapons::warhead(&missile) else { return };
    if let Some(s) = entity.items[0].take() {
        entity.items[0] = s.shrink(1);
    }
    let from = [pos[0] as f64 + 0.5, pos[1] as f64 + 1.5, pos[2] as f64 + 0.5];
    let to = [
        nbt::int(&entity.nbt, "tx") as f64 + 0.5,
        nbt::int(&entity.nbt, "ty") as f64 + 0.5,
        nbt::int(&entity.nbt, "tz") as f64 + 0.5,
    ];
    let dist = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    let id = NEXT_FLIGHT.fetch_add(1, Ordering::Relaxed);
    queue::commands([
        format!(
            "summon minecraft:item_display {} {} {} {{item:{{id:\"{missile}\",count:1}},Tags:[\"voltz_missile\",\"voltz_m{id}\"]}}",
            from[0], from[1], from[2]
        ),
        format!("playsound minecraft:entity.firework_rocket.launch block @a {} {} {} 4 0.6", from[0], from[1], from[2]),
    ]);
    if let Ok(mut f) = FLIGHTS.lock() {
        f.push(Flight {
            id,
            dimension: host.dimension().to_string(),
            from,
            to,
            t: 0,
            total: weapons::flight_ticks(dist),
            warhead,
        });
    }
}

/// Moves every missile in flight one tick and lands the ones that arrived (end of the server tick).
pub fn fly_missiles() {
    let mut landed = Vec::new();
    let mut lines = Vec::new();
    {
        let Ok(mut flights) = FLIGHTS.lock() else { return };
        if flights.is_empty() {
            return;
        }
        for f in flights.iter_mut() {
            f.t += 1;
            let p = weapons::missile_pos(f.from, f.to, f.t, f.total);
            lines.push(format!("tp @e[tag=voltz_m{},limit=1] {:.2} {:.2} {:.2}", f.id, p[0], p[1], p[2]));
            lines.push(format!("particle minecraft:flame {:.2} {:.2} {:.2} 0.1 0.1 0.1 0.01 4 force", p[0], p[1] - 0.5, p[2]));
            if f.t >= f.total {
                lines.push(format!("kill @e[tag=voltz_m{}]", f.id));
                landed.push((f.dimension.clone(), f.to, f.warhead));
            }
        }
        flights.retain(|f| f.t < f.total);
    }
    queue::commands(lines);
    for (dimension, to, warhead) in landed {
        if let Some(blast) = explosives::blast(warhead) {
            queue::push(queue::Action::Blast { dimension, center: to, blast });
        }
    }
}
