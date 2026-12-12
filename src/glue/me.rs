//! The ME network (AE2's idea, kept small): cables join a controller, drives and devices; the
//! drives hold the items as counts in their saved data, and the terminal is a chest menu over them.

use super::{nbt, world};
use mod_api::{
    BlockEntityRef, BlockPart, Compound, ENERGY, ENTITY_ITEMS, Direction, Hooks, Host, HostTransaction,
    Identifier, InteractionResult, ItemResource, ItemStack, LevelRef, MenuClickedEvent, MenuClosedEvent,
    MenuReplace, ModBlockEntityView, ServerHost, Tag, Text, UseWithoutItemEvent,
};
use std::collections::HashMap;
use std::sync::Mutex;
use voltz_core_engine::ae2::{self, Store};
use voltz_core_engine::energy::FACES;

pub const DIRECTIONS: [Direction; 6] =
    [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

fn plain(stack: &ItemStack) -> bool {
    stack.components().is_none_or(|c| c.as_nbt().is_empty()) && !stack.is_damaged()
}

fn stack_of(host: &dyn Host, id: &str, n: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, n)
}

fn load_store(host: &dyn Host, be: BlockEntityRef) -> Store {
    let mut store = Store::default();
    for i in 0..ae2::DRIVE_SLOTS {
        if let Ok(Some(s)) = be.item_slot(host, i as u32) {
            store.capacity += ae2::cell_capacity(&s.item().id(host)) * s.count() as u64;
        }
    }
    if let Some(data) = be.data(host) {
        if let Some(Tag::Compound(c)) = data.get(&"store".into()) {
            for (k, v) in c {
                if let Tag::Long(n) = v {
                    if *n > 0 {
                        store.items.insert(k.to_string_lossy(), *n as u64);
                    }
                }
            }
        }
    }
    store
}

fn save_store(host: &mut dyn ServerHost, be: BlockEntityRef, store: &Store) {
    let mut c = Compound::new();
    // What the drive held and no longer does is written as 0: a merge keeps the keys it is not given.
    if let Some(data) = be.data(&*host) {
        if let Some(Tag::Compound(old)) = data.get(&"store".into()) {
            for (k, _) in old {
                c.insert(k.clone(), Tag::Long(0));
            }
        }
    }
    for (k, v) in &store.items {
        c.insert(k.as_str().into(), Tag::Long(*v as i64));
    }
    let mut data = Compound::new();
    data.insert("store".into(), Tag::Compound(c));
    let _ = be.merge_data(host, data);
}

/// The network at `pos`: whether a controller keeps it online, its drives and what they hold.
pub fn network(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> (bool, Vec<[i32; 3]>, Vec<Store>) {
    let net = ae2::walk(pos, |p| world::block_name(&*host, level, p).unwrap_or_default());
    let mut online = false;
    for c in &net.controllers {
        if let Some(cap) = level.capability(host, &ENERGY, *c, Some(Direction::Up)) {
            if cap.amount(host) > 0 {
                online = true;
            }
        }
    }
    let mut drives = Vec::new();
    let mut stores = Vec::new();
    for d in net.drives {
        if let Some(be) = host.block_entity(level, d) {
            stores.push(load_store(&*host, be));
            drives.push(d);
        }
    }
    (online, drives, stores)
}

fn write_stores(host: &mut dyn ServerHost, level: LevelRef, drives: &[[i32; 3]], stores: &[Store]) {
    for (d, s) in drives.iter().zip(stores) {
        if let Some(be) = host.block_entity(level, *d) {
            save_store(host, be, s);
        }
    }
}

/// An import bus pulls a few items at a time from the containers it touches into its network.
pub fn import_tick(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], entity: &mut ModBlockEntityView<'_>) {
    let t = nbt::int(&entity.nbt, "t") + 1;
    nbt::set_int(&mut entity.nbt, "t", t % ae2::IMPORT_TICKS);
    if t < ae2::IMPORT_TICKS {
        return;
    }
    let (online, drives, mut stores) = network(host, level, pos);
    let room: u64 = stores.iter().map(Store::room).sum();
    if !online || room == 0 {
        return;
    }
    for (i, d) in FACES.iter().enumerate() {
        let p = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
        let name = world::block_name(&*host, level, p).unwrap_or_default();
        if ae2::is_device(&name) || name == ae2::CABLE {
            continue;
        }
        let Some(cap) = level.capability(host, &mod_api::ITEMS, p, Some(DIRECTIONS[i ^ 1])) else { continue };
        let mut pick = None;
        for index in 0..cap.size(host) {
            let Some(res) = cap.resource(host, index) else { continue };
            let n = cap.amount(host, index);
            if n > 0 && plain(res.as_stack()) {
                pick = Some((index, res, n));
                break;
            }
        }
        let Some((index, res, n)) = pick else { continue };
        let want = n.min(16).min(room as u32);
        let got = host
            .transaction(|host, tx| Ok::<u32, ()>(cap.extract(host, tx, index, &res, want)))
            .unwrap_or(0);
        if got > 0 {
            let id = res.item().id(&*host);
            let put = ae2::insert(&mut stores, &id, got as u64);
            if put < got as u64 {
                // No room after all: put the rest back.
                let back = (got as u64 - put) as u32;
                let _ = host.transaction(|host, tx| Ok::<u32, ()>(cap.insert(host, tx, index, &res, back)));
            }
            write_stores(host, level, &drives, &stores);
        }
        return;
    }
}

// ---- The terminal ----

struct Session {
    dimension: String,
    pos: [i32; 3],
    window: i32,
    page: usize,
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);

fn button(host: &dyn Host, item: &str, count: u32) -> Option<ItemStack> {
    stack_of(host, item, count.clamp(1, 64))
}

/// The terminal's 54 slots for `page`: 45 items, then prev / info / next.
fn terminal_items(host: &dyn Host, stores: &[Store], online: bool, page: usize) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; 54];
    if online {
        let list = ae2::listing(stores);
        for (i, (id, n)) in list.iter().skip(page * ae2::PAGE).take(ae2::PAGE).enumerate() {
            let max = Identifier::parse(id)
                .ok()
                .and_then(|i| host.item_key(&i))
                .and_then(|k| host.max_stack_size(k))
                .unwrap_or(64) as u64;
            items[i] = stack_of(host, id, (*n).min(max).max(1) as u32);
        }
        items[ae2::PREV_SLOT as usize] = button(host, "minecraft:arrow", 1);
        items[ae2::NEXT_SLOT as usize] = button(host, "minecraft:spectral_arrow", 1);
        items[ae2::INFO_SLOT as usize] = button(host, "minecraft:paper", (page + 1) as u32);
    } else {
        items[ae2::INFO_SLOT as usize] = button(host, "minecraft:barrier", 1);
    }
    items
}

fn open_terminal(host: &mut dyn ServerHost, level: LevelRef, dimension: &str, pos: [i32; 3], uuid: u128) {
    let (online, _, stores) = network(host, level, pos);
    let items = terminal_items(&*host, &stores, online, 0);
    let used: u64 = stores.iter().map(Store::used).sum();
    let cap: u64 = stores.iter().map(|s| s.capacity).sum();
    let title = if online { format!("ME Terminal  {used}/{cap}") } else { "ME Terminal (offline)".to_string() };
    if let Ok(Some(window)) = host.open_menu(uuid, 6, Text::literal(title), items, MenuReplace::CloseFirst) {
        if let Ok(mut s) = SESSIONS.lock() {
            s.get_or_insert_with(HashMap::new)
                .insert(uuid, Session { dimension: dimension.to_owned(), pos, window, page: 0 });
        }
    }
}

/// The terminal block: a click with an empty hand opens its menu.
pub struct Terminal;

#[mod_api::horizon_part]
impl BlockPart for Terminal {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let dimension = click.dimension.key().id().to_owned();
        let level = host.level(&dimension)?;
        open_terminal(host, level, &dimension, click.pos, click.player);
        Some(InteractionResult::Success)
    }
}

pub fn menu_clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent) {
    let uuid = event.uuid;
    let (dimension, pos, window, mut page) = match SESSIONS.lock() {
        Ok(s) => match s.as_ref().and_then(|m| m.get(&uuid)) {
            Some(x) => (x.dimension.clone(), x.pos, x.window, x.page),
            None => return,
        },
        Err(_) => return,
    };
    let Some(level) = host.level(&dimension) else { return };
    let (online, drives, mut stores) = network(host, level, pos);
    if !online {
        return;
    }
    let slot = event.slot;
    let list = ae2::listing(&stores);
    if slot == ae2::PREV_SLOT {
        page = page.saturating_sub(1);
    } else if slot == ae2::NEXT_SLOT {
        page = (page + 1).min(ae2::pages(list.len()) - 1);
    } else if (0..ae2::PAGE as i32).contains(&slot) {
        // Take: a left click a stack, a right click one.
        if let Some((id, _)) = list.get(page * ae2::PAGE + slot as usize) {
            take(host, uuid, &mut stores, id, event.button == 1);
            write_stores(host, level, &drives, &stores);
        }
    } else if slot >= 54 {
        // The chest menu's inventory: 27 main slots (inventory 9..36), then the hotbar (0..9).
        let s = (slot - 54) as u32;
        let inv = if s < 27 { 9 + s } else { s - 27 } as usize;
        if store_from_inventory(host, uuid, &mut stores, inv) {
            write_stores(host, level, &drives, &stores);
        }
    }
    if let Ok(mut s) = SESSIONS.lock() {
        if let Some(x) = s.as_mut().and_then(|m| m.get_mut(&uuid)) {
            x.page = page;
        }
    }
    let items = terminal_items(&*host, &stores, online, page);
    let _ = host.menu_set_items(uuid, window, items);
}

fn take(host: &mut dyn ServerHost, uuid: u128, stores: &mut [Store], id: &str, one: bool) {
    let Some(item) = Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) else { return };
    let max = host.max_stack_size(item).unwrap_or(64) as u64;
    let want = if one { 1 } else { max };
    let got = ae2::take(stores, id, want);
    if got == 0 {
        return;
    }
    let Some(items) = host.player(uuid).and_then(|p| p.entity().capability(host, &ENTITY_ITEMS, ())) else {
        ae2::insert(stores, id, got);
        return;
    };
    let Some(res) = ItemStack::new(item, 1).map(|s| ItemResource::of(&s)) else { return };
    let put = host
        .transaction(|host, tx| Ok::<u32, ()>(items.insert_any(host, tx, &res, got as u32)))
        .unwrap_or(0);
    if (put as u64) < got {
        ae2::insert(stores, id, got - put as u64);
    }
}

fn store_from_inventory(host: &mut dyn ServerHost, uuid: u128, stores: &mut [Store], inv: usize) -> bool {
    let Some(items) = host.player(uuid).and_then(|p| p.entity().capability(host, &ENTITY_ITEMS, ())) else {
        return false;
    };
    let Some(res) = items.resource(host, inv) else { return false };
    if !plain(res.as_stack()) {
        return false;
    }
    let n = items.amount(host, inv);
    let id = res.item().id(&*host);
    let put = ae2::insert(stores, &id, n as u64);
    if put == 0 {
        return false;
    }
    let taken = host
        .transaction(|host, tx| Ok::<u32, ()>(items.extract(host, tx, inv, &res, put as u32)))
        .unwrap_or(0);
    if (taken as u64) < put {
        // It could not leave the inventory: take the surplus back out of the network.
        ae2::take(stores, &id, put - taken as u64);
    }
    taken > 0
}

pub fn menu_closed(_host: &mut dyn ServerHost, event: &MenuClosedEvent) {
    if let Ok(mut s) = SESSIONS.lock() {
        if let Some(m) = s.as_mut() {
            m.remove(&event.uuid);
        }
    }
}

#[allow(dead_code)]
fn _hooks_in_scope<H: Hooks>() {}
