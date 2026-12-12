# VOLTZ for Horizon

The mods of the classic **Voltz** modpack, remade for [Horizon](https://github.com/horizon-rust/horizon)
(Minecraft: Java Edition 26.3 rewritten in Rust): power networks, machines, ore processing, explosives and missiles,
storage networks, pipes and quarries. All code is new and written for Horizon; see [CREDITS.md](CREDITS.md) for the
original mods, their authors and licences. Not affiliated with Mojang, Microsoft, Horizon or the original authors.

## What's in it

| From | What |
|---|---|
| Voltz power | copper wire, coal / geothermal / solar generators, battery box, energy storage units, electric furnace, crusher, compressor, extractor |
| Mekanism | enrichment chamber, crusher, energized smelter, osmium compressor, metallurgic infuser, heat + wind generators, energy cubes, osmium ore, alloys, circuits, tools and armor |
| ICBM Classic | 16 explosive blocks armed by redstone (condensed, incendiary, shrapnel, breaching, nuclear, EMP, endothermic, anvil rain...) |
| Ender IO | alloy smelter, SAG mill, slice'n'splice, soul binder, stirling generator, capacitor banks, energy conduits, dark steel gear |
| Tinkers' Construct | nether cobalt + ardite, smeltery, tool parts and tools |
| BuildCraft | wooden / cobblestone / stone / gold item pipes, quarry |
| Applied Energistics 2 | ME controller, drives + storage cells, terminal (a chest menu of everything stored), cable, import bus |
| Iron Chests | copper, iron, gold, diamond, crystal, obsidian chests |
| Voltz Industrial (our own, inspired by IndustrialCraft 2) | induction furnace, recycler, metal former, plates, scrap, and a 9x6 grid nuclear reactor with fuel rods, vents, heat exchangers, coolant cells, condensers, plating and reflectors |
| Voltz Railworks (our own, inspired by Railcraft) | coke oven, blast furnace (steel), rolling machine |
| Voltz Atomics (our own, inspired by Atomic Science) | uranium ore, chemical extractor, centrifuge, fission reactor cell |
| Voltz Force Fields (our own, inspired by MFFS) | force field projector with cube, sphere, wall and tube modules |
| ICBM Classic | missiles, missile launcher, target designator |
| Voltz Turrets / Arms (our own, inspired by Open Modular Turrets and Techguns) | machine gun, incendiary, laser and rocket turrets; pistol, assault rifle, minigun, rocket launcher and ammo |

One project, one native mod (`voltz_core` 0.4.0, the flat native-mod format for Horizon Nightly 11cd443):

```
horizon-mod.toml   the manifest (id voltz_core, namespace voltz, pins for Horizon 11cd443)
Cargo.toml         depends on the mod API and on the engine below
assets/ data/      the blocks, items, recipes, loot, models and textures (the content of the `voltz` 0.3.0 content mod)
src/engine/        the rules as plain Rust with no game types, unit-tested
src/glue/          what drives the engine through the mod API (blocks, machines, energy, ME, pipes, worldgen...)
src/lib.rs         registration and the hooks
PORT_GAPS.md       what differs from the 0.3.0 glue and what is not yet tested in the game
```

The content now ships inside the native mod, so the separate content mod is no longer needed. Do not enable the
`voltz` content mod beside this one: two mods may not own the namespace `voltz`.

## Build

```sh
cargo test --manifest-path src/engine/Cargo.toml          # engine tests
horizon-launcher native-build . --instance <instance> --trust-native-code
```

`native-build` with a folder builds only the mods in that folder, so to run this next to other native mods put them
in one folder of mod folders and build that. `tools/gen_content.py`, `gen_originals.py` and `public_filter.py` still
generate the content tree (`content/voltz`); `assets/` and `data/` here were taken from it.

## Playing

- Power: generators push energy into copper wire (or conduits); machines, batteries and cubes on the wire share it.
- Every machine opens a furnace menu: input on top, fuel or second ingredient in the middle, output on the right; the
  flame shows stored energy, the arrow progress.
- Explosives go off 4 seconds after a redstone signal. The ME terminal opens with a right click.
- Missiles: right-click a target block with the Target Designator, then open the launcher (it takes your target), put a
  missile in its first slot and give it a redstone signal.
- The nuclear reactor runs while it has a redstone signal; keep its heat down with vents and exchangers or it melts down.
- New ores (osmium, cobalt, ardite) appear in chunks generated after the mod is installed.

## Licence

MIT, see [LICENSE](LICENSE). The ideas and names the remakes follow belong to the original mods' authors.
