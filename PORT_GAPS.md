# Port gaps and unverified parts

This is the port of Voltz's native half from the old mixin format (`horizon-mixin.toml`, v0.3.0) to
Horizon's flat native-mod format, for Horizon Nightly 11cd443 (`nightly-2026-12-06`).

**Nothing here has been run in the game.** Every stage was checked with `horizon-launcher native-build`
(it compiles and installs), and the engine's 39 unit tests pass on the launcher's Rust. Whether a
block ticks, a menu opens or an explosion goes off in a real world is not verified. The "Unverified"
table says what to look at first.

## What the new API could not express the same way

| Old glue | Now | Difference |
|---|---|---|
| Energy was written straight into the receiving block entity's nbt | The sender walks the wire (`energy::reachable`), then inserts through the game's `ENERGY` capability, one transaction per sink | A machine takes at most its `rate` in one insert (`ModEnergyBuffer::max_insert`); the old code had no such cap. Two sources can still fill one machine in one tick. |
| EMP edited every machine's nbt | Same, through `BlockEntityRef::merge_data` (`energy` = 0) at the end of the tick | None. (The energy capability was not used: a consumer's buffer allows no extract.) |
| Machine "solar" test: `native_weather().0 <= 0.2` | `is_raining` (a boolean) | Light drizzle (rain level below 0.2) now stops a solar panel. |
| `native_light(..).1 == 15` for open sky | `LevelRef::can_see_sky` | Same meaning. |
| ME terminal opened from `right_click_block`, any hand | `BlockPart::use_without_item`: an empty hand | Click with an item in hand and the terminal does not open. |
| Terminal "take" ran `give`, "store" ran `item replace` | `ENTITY_ITEMS` capability in a transaction | A full inventory leaves the surplus in the network; nothing is dropped. |
| Terminal inventory slots: `native_menu_inventory_slot(54, slot)` | Slot numbers worked out from the chest menu layout (main 27, then the hotbar) | **Assumed**, not read from the API. If the wrong item is stored, this is why (`me.rs`, `menu_clicked`). |
| Guns took ammo with `clear <name> <item> 1` | `ENTITY_ITEMS` extract | None expected. |
| Launcher aimed on `right_click_block` | The designator's `use_on`, or an empty-hand click on the launcher | A launcher's block use must let the click through to the template's slots (it returns `None`). |
| Missiles, turrets, guns, ore, ME terminals ran at `server_tick_end` / `level_tick_post` per level | One `server_tick` end hook for all levels | Same order of work; every level's flights move in the same tick. |
| Block entity "ticker" was one native `tick` | One block entity type per block (`voltz:<block>`), a ticking Part on the ones that tick | `entity.id()` is the block id, as before. |

## Not ported

Nothing from the old glue was dropped. These are the places it was *simplified*:

- Missiles in flight are kept in memory (as before): stopping the server loses them. The launcher's
  slot is already used up by then.
- Ore for a chunk is placed from a later tick. A chunk that unloads before then keeps no ore. The old
  code did the same, but this has not been measured on the new hooks.
- `tools/gen_content.py` / `tools/import_textures.py` (named in `CREDITS.md`) belong to the old
  repository. The content in `assets/` and `data/` here is the shipped content of the registry mod
  Voltz 0.3.0, unchanged.

## Unverified (compiled only)

Look at these first when testing in "Voltz Test":

1. A coal generator burns, lights (`lit`), and its energy moves along a copper wire into a crusher.
2. The crusher's recipes (any `voltz:crushing` file) finish and put an item in the output slot. The
   recipe type must be registered, or the whole recipe load is refused; the log would say so.
3. Explosives arm on a redstone signal (`lit`), hiss, then explode; an EMP drains machines nearby.
4. Missile launcher: designator on a block, designator on the launcher, power it: a missile appears,
   flies, lands. (Uses `summon item_display` / `tp` commands queued to the end of the tick.)
5. ME terminal: cable, controller (with energy), drive with a cell, terminal. Opening, paging, taking,
   storing.
6. Pipes, import bus, quarry, force field projector (needs a shape module, a redstone signal, power).
7. IC2 reactor melting down (the nuclear blast).
8. Guns and ammo. Ore in a new world (needs a *new* chunk).

## Namespace

`voltz_core` owns the namespace `voltz` and carries all content. The registry content mod `voltz`
(0.3.0) owns it too. They can never be enabled at the same time. Remove the content mod when you use
this one.
