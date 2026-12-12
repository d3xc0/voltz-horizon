//! The game glue: reads a block entity into the engine's types, ticks it, writes it back and
//! moves energy over the wire. Everything it decides is in `voltz_core_engine`.

pub mod blocks;
pub mod containers;
pub mod guns;
pub mod machine;
pub mod me;
pub mod pipes;
pub mod nbt;
pub mod network;
pub mod queue;
pub mod register;
pub mod special;
pub mod worldgen;
pub mod world;
