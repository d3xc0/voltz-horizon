//! The machines' block entity Part: a tick for every Voltz block entity that has one.

use super::{containers, me, nbt, network, pipes, special, world};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent,
    BlockEntityUpdateTagEvent, BlockPart, Compound, Host, Identifier, ItemKey, ItemStack, LevelRef,
    ModBlockEntityView, ServerHost,
};
use voltz_core_engine::energy::FACES;
use voltz_core_engine::machines::{self, FUEL, Kind, OUTPUT, Surroundings};
use voltz_core_engine::{ae2, buildcraft, explosives, weapons};
use voltz_core_engine::recipes::{self, Recipe, Stack};

pub struct Machine;

#[mod_api::horizon_part]
impl BlockPart for Machine {}

#[mod_api::horizon_part]
impl BlockEntityPart for Machine {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let before = (event.entity.nbt.clone(), event.entity.items.clone(), event.entity.data.clone());
        tick(host, event.pos, &mut event.entity);
        let after = (&event.entity.nbt, &event.entity.items, &event.entity.data);
        if (&before.0, &before.1, &before.2) == after {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }

    /// Clients see the machine's energy and progress (the menu reads its data slots; this keeps a
    /// client's copy of the block entity in step too).
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Kind::of(event.entity.id())?;
        let mut tag = Compound::new();
        nbt::save(&mut tag, &nbt::load(&event.entity.nbt));
        Some(tag)
    }
}

fn stack_of(host: &dyn Host, s: &Option<ItemStack>) -> Stack {
    let s = s.as_ref()?;
    Some((s.item().id(host), s.count()))
}

fn item(host: &dyn Host, id: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(id).ok()?)
}

fn new_stack(host: &dyn Host, id: &str, n: u32) -> Option<ItemStack> {
    ItemStack::new(item(host, id)?, n)
}

/// The recipes of `kind`'s type, as the engine reads them from their files.
fn recipes_for(host: &dyn Host, kind: Kind) -> Vec<Recipe> {
    let Some(t) = kind.recipe_type() else { return Vec::new() };
    host.recipes_of_type(t)
        .iter()
        .filter_map(|r| {
            let j = &*r.json;
            let ingredient = match &j["ingredient"] {
                v if v.is_string() => v.as_str().unwrap_or_default().to_owned(),
                v => v["item"].as_str().unwrap_or_default().to_owned(),
            };
            let result = &j["result"];
            let id = result.as_str().or_else(|| result["id"].as_str()).unwrap_or_default();
            let count = result["count"].as_u64().map(|c| c as u32);
            let secondary = match &j["secondary"] {
                v if v.is_string() => v.as_str(),
                v => v["item"].as_str(),
            };
            recipes::from_fields2(&ingredient, secondary, id, count)
        })
        .collect()
}

/// Open sky straight above the block.
fn open_sky(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.can_see_sky(host, [pos[0], pos[1] + 1, pos[2]]).unwrap_or(false)
}

/// Open sky straight above, daytime, no rain, in the overworld.
fn sunlit(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let time = level.day_time(host).unwrap_or(0).rem_euclid(24_000);
    host.dimension() == "minecraft:overworld"
        && !level.is_raining(host).unwrap_or(false)
        && (time < 12_300 || time > 23_850)
        && open_sky(host, level, pos)
}

fn tick(host: &mut dyn ServerHost, pos: [i32; 3], entity: &mut ModBlockEntityView<'_>) {
    let id = entity.id().to_owned();
    let Some(level) = world::current_level(host) else { return };
    if let Some(blast) = explosives::blast(&id) {
        special::explosive_tick(host, level, pos, entity, blast);
        return;
    }
    if id == buildcraft::WOODEN_PIPE {
        pipes::pipe_tick(host, level, pos, entity);
        return;
    }
    if id == ae2::IMPORT_BUS {
        me::import_tick(host, level, pos, entity);
        return;
    }
    if id == weapons::LAUNCHER {
        special::launcher(host, level, pos, entity);
        return;
    }
    let Some(kind) = Kind::of(&id) else { return };
    let wanted = containers::slot_count(&id);
    if entity.items.len() < wanted {
        entity.items.resize(wanted, None);
    }
    let mut state = nbt::load(&entity.nbt);
    let slots: [Stack; 3] = std::array::from_fn(|i| entity.items.get(i).map_or(None, |s| stack_of(host, s)));
    let recipes = if slots[0].is_some() { recipes_for(host, kind) } else { Vec::new() };
    let around = Surroundings {
        sunlit: kind == Kind::SolarPanel && sunlit(host, level, pos),
        sky: open_sky(host, level, pos),
        height: pos[1],
        cooled: kind.is_reactor()
            && FACES.iter().any(|d| {
                world::block_name(host, level, [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]).as_deref()
                    == Some("minecraft:water")
            }),
    };
    let fx = machines::tick_in(kind, &mut state, &slots, &recipes, |_| 64, around);

    for &slot in &fx.consume {
        if let Some(s) = entity.items[slot].take() {
            entity.items[slot] = s.shrink(1);
        }
    }
    if fx.bucket && entity.items[FUEL].is_none() {
        entity.items[FUEL] = new_stack(host, "minecraft:bucket", 1);
    }
    if let Some((id, n)) = &fx.produce {
        match entity.items[OUTPUT].as_mut() {
            Some(s) if s.item().id(host) == *id => {
                let _ = s.grow(*n);
            }
            Some(_) => {} // something else sits there (a reactor's waste): left out
            None => entity.items[OUTPUT] = new_stack(host, id, *n),
        }
    }

    let offer = kind.offers(&state);
    if offer > 0 {
        state.energy -= network::push(host, level, pos, kind, offer);
    }

    match kind {
        Kind::Projector => special::project(host, level, pos, entity, &mut state),
        Kind::Quarry => special::quarry(host, level, pos, entity, &mut state),
        Kind::Turret => special::turret(pos, entity, &mut state),
        Kind::Ic2Reactor if special::reactor(host, level, pos, entity, &mut state) => {
            nbt::save(&mut entity.nbt, &state);
            special::meltdown(host, level, pos);
            return;
        }
        _ => {}
    }
    if fx.meltdown {
        nbt::save(&mut entity.nbt, &state);
        special::meltdown(host, level, pos);
        return;
    }
    let lit = if fx.lit { "true" } else { "false" };
    if level.block_property(host, pos, "lit").is_some_and(|v| v != lit) {
        host.set_block_property(pos, "lit", lit);
    }
    let data = machines::menu_data(kind, &state).to_vec();
    if entity.data != data {
        entity.data = data;
    }
    nbt::save(&mut entity.nbt, &state);
}
