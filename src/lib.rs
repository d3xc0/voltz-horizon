//! Voltz for Horizon, as a native mod on the mod SDK.
//!
//! Voltz's rules are the `voltz-core-engine` crate (`src/engine`): plain Rust with no game types,
//! unit-tested on their own. The glue drives them through the mod API.

mod glue;

use mod_api::{Hooks, Registrar, RegistrationContext, ServerHost, ServerTickEvent, ServerTickPhase};
use voltz_core_engine::machines::PROCESSORS;

/// Recipe types the machines read themselves, besides those of the processing table.
const OTHER_RECIPE_TYPES: [&str; 9] = [
    "voltz:electric_smelting",
    "voltz:crushing",
    "voltz:compressing",
    "voltz:extracting",
    "voltz:enriching",
    "voltz:mekanism_crushing",
    "voltz:osmium_compressing",
    "voltz:infusing",
    "voltz:blast_smelting",
];

#[derive(Default)]
struct Voltz;

#[mod_api::horizon_mod]
impl Hooks for Voltz {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // Each machine recipe file names a serializer; an unregistered one refuses the whole
        // recipe load. Each serializer is the plain JSON reader of the recipe type of its name,
        // which the machines then read with `recipes_of_type`.
        let mut types: Vec<&str> = OTHER_RECIPE_TYPES.to_vec();
        types.extend(PROCESSORS.iter().map(|p| p.3));
        types.sort_unstable();
        types.dedup();
        for ty in types {
            r.register_recipe_type(ty);
            r.register_raw_recipe_serializer(ty, ty);
        }
        glue::register::register(r);
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClickedEvent) {
        glue::me::menu_clicked(host, event);
    }

    fn menu_closed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuClosedEvent) {
        glue::me::menu_closed(host, event);
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut mod_api::ChunkLoadEvent<'_>) {
        glue::worldgen::chunk_load(&event.dimension.to_string(), event.chunk, event.new);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        glue::special::fly_missiles();
        glue::guns::fire_shots(host);
        glue::worldgen::place(host);
        glue::queue::drain(host);
    }
}
