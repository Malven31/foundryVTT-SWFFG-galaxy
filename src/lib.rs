//! Procedural star-system map generator.
//!
//! Independent generators (equirectangular planet textures, planet/moon
//! spheres, asteroids, nebulas, stars, the sun) are composed by [`system`]
//! into a full star-system map in the style of classic cartography plates:
//! a large star on the left, bodies along a dashed orbit line, moons hanging
//! below their planets, and asteroid belts arcing around the star.
//!
//! Everything is parametrized through serde structs (TOML configs) and all
//! heavy loops run in parallel with rayon.

pub mod asteroid;
pub mod canvas;
pub mod color;
pub mod config;
pub mod math;
pub mod names;
pub mod nebula;
pub mod noise;
pub mod output;
pub mod planet;
pub mod presets;
pub mod random;
pub mod rng;
pub mod starfield;
pub mod sun;
pub mod system;
pub mod text;
pub mod texture;
