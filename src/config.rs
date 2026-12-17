//! Config loading: TOML parsing with preset expansion.
//!
//! Planet and moon tables are merged over the preset of their `kind` before
//! deserialization, so configs only list what differs from the preset.
//! Missing seeds are derived from the master `seed`, so every body differs
//! while the whole image stays reproducible.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::color::Color;
use crate::nebula::NebulaParams;
use crate::planet::{Lighting, PlanetParams};
use crate::presets::{self, PlanetKind};
use crate::rng::derive_seed;
use crate::starfield::StarfieldParams;
use crate::system::SystemConfig;

/// Parses a system config. `seed_override` replaces the master seed before
/// sub-seeds are derived.
pub fn parse_system(text: &str, seed_override: Option<u64>) -> Result<SystemConfig> {
    let mut root: Table = text.parse().context("invalid TOML")?;
    if let Some(seed) = seed_override {
        root.insert("seed".into(), Value::Integer(seed_to_toml(seed)?));
    }
    expand_system(&mut root)?;
    let cfg: SystemConfig = Value::Table(root).try_into().context("invalid system configuration")?;
    cfg.validate()?;
    Ok(cfg)
}

/// Parses a stand-alone planet config: a planet table with an optional
/// `[lighting]` table. `kind` applies only when the file does not set one.
pub fn parse_planet(text: &str, seed: Option<u64>, kind: Option<PlanetKind>) -> Result<(PlanetParams, Lighting)> {
    let mut root: Table = text.parse().context("invalid TOML")?;
    let lighting = match root.remove("lighting") {
        Some(v) => v.try_into().context("invalid [lighting]")?,
        None => Lighting::default(),
    };
    if let Some(k) = kind {
        root.entry("kind").or_insert_with(|| Value::String(k.name().into()));
    }
    if let Some(s) = seed {
        root.insert("seed".into(), Value::Integer(seed_to_toml(s)?));
    }
    expand_planet(&mut root, 0)?;
    let params = Value::Table(root).try_into().context("invalid planet configuration")?;
    Ok((params, lighting))
}

/// A preset planet with the given seed.
pub fn planet_from_kind(kind: PlanetKind, seed: u64) -> PlanetParams {
    let mut p = presets::planet(kind);
    p.seed = seed;
    p
}

/// A stand-alone nebula image: background, stars and nebula layers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct NebulaScene {
    pub seed: u64,
    pub background: Color,
    pub stars: StarfieldParams,
    pub nebulas: Vec<NebulaParams>,
}

impl Default for NebulaScene {
    fn default() -> Self {
        Self {
            seed: 0,
            background: Color::hex("#020306").expect("valid color"),
            stars: StarfieldParams::default(),
            nebulas: Vec::new(),
        }
    }
}

pub fn parse_nebula_scene(text: &str, seed_override: Option<u64>) -> Result<NebulaScene> {
    let mut root: Table = text.parse().context("invalid TOML")?;
    if let Some(seed) = seed_override {
        root.insert("seed".into(), Value::Integer(seed_to_toml(seed)?));
    }
    let seed = root_seed(&root)?;
    ensure_seed(table_at(&mut root, "stars")?, derive_seed(seed, 2));
    if let Some(nebulas) = root.get_mut("nebulas") {
        let nebulas = nebulas.as_array_mut().context("nebulas must be an array of tables ([[nebulas]])")?;
        for (i, n) in nebulas.iter_mut().enumerate() {
            let t = n.as_table_mut().with_context(|| format!("nebulas[{i}] must be a table"))?;
            ensure_seed(t, derive_seed(seed, 10 + i as u64));
        }
    }
    Value::Table(root).try_into().context("invalid nebula configuration")
}

/// Serializes a config to pretty TOML with tidy float formatting.
pub fn to_toml<T: Serialize>(value: &T) -> Result<String> {
    let mut v = Value::try_from(value).context("serializing configuration")?;
    tidy_floats(&mut v);
    Ok(toml::to_string_pretty(&v)?)
}

/// `f32` values widened to `f64` print as `0.10000000149011612`; round-trip
/// them through the shortest `f32` representation instead.
fn tidy_floats(v: &mut Value) {
    match v {
        Value::Float(f) => {
            if let Ok(t) = format!("{}", *f as f32).parse::<f64>() {
                *f = t;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(tidy_floats),
        Value::Table(t) => t.iter_mut().for_each(|(_, v)| tidy_floats(v)),
        _ => {}
    }
}

fn seed_to_toml(seed: u64) -> Result<i64> {
    i64::try_from(seed).context("seed must be below 2^63")
}

fn root_seed(root: &Table) -> Result<u64> {
    match root.get("seed") {
        Some(Value::Integer(i)) if *i >= 0 => Ok(*i as u64),
        Some(_) => bail!("seed must be a non-negative integer"),
        None => Ok(0),
    }
}

fn table_at<'a>(parent: &'a mut Table, key: &str) -> Result<&'a mut Table> {
    parent
        .entry(key)
        .or_insert_with(|| Value::Table(Table::new()))
        .as_table_mut()
        .with_context(|| format!("'{key}' must be a table"))
}

fn ensure_seed(table: &mut Table, seed: u64) {
    if !table.contains_key("seed") {
        table.insert("seed".into(), Value::Integer(seed as i64));
    }
}

/// Recursive merge: tables merge key by key, anything else is replaced.
fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Table(b), Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(existing) => merge(existing, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (b, o) => *b = o,
    }
}

/// Replaces a planet table by its preset merged with the table's own values,
/// and gives it `default_seed` when it has no seed.
pub fn expand_planet(table: &mut Table, default_seed: u64) -> Result<()> {
    let kind: PlanetKind = match table.get("kind") {
        Some(Value::String(s)) => s.parse().map_err(anyhow::Error::msg)?,
        Some(_) => bail!("kind must be a string"),
        None => PlanetKind::default(),
    };
    let user = std::mem::take(table);
    let has_seed = user.contains_key("seed");
    let mut merged = Value::try_from(presets::planet(kind)).context("serializing preset")?;
    merge(&mut merged, Value::Table(user));
    let Value::Table(mut merged) = merged else {
        bail!("internal error: preset is not a table");
    };
    if !has_seed {
        merged.insert("seed".into(), Value::Integer(default_seed as i64));
    }
    merged.insert("kind".into(), Value::String(kind.name().into()));
    *table = merged;
    Ok(())
}

fn expand_system(root: &mut Table) -> Result<()> {
    let seed = root_seed(root)?;
    ensure_seed(table_at(root, "sun")?, derive_seed(seed, 1));

    let bg = table_at(root, "background")?;
    ensure_seed(table_at(bg, "stars")?, derive_seed(seed, 2));
    if !bg.contains_key("nebulas") {
        let default = NebulaParams {
            seed: derive_seed(seed, 10),
            ..NebulaParams::default()
        };
        bg.insert("nebulas".into(), Value::try_from(vec![default])?);
    }
    if let Some(nebulas) = bg.get_mut("nebulas") {
        let nebulas = nebulas
            .as_array_mut()
            .context("background.nebulas must be an array of tables ([[background.nebulas]])")?;
        for (i, n) in nebulas.iter_mut().enumerate() {
            let t = n.as_table_mut().with_context(|| format!("background.nebulas[{i}] must be a table"))?;
            ensure_seed(t, derive_seed(seed, 10 + i as u64));
        }
    }

    let Some(bodies) = root.get_mut("bodies") else {
        return Ok(());
    };
    let bodies = bodies.as_array_mut().context("bodies must be an array of tables ([[bodies]])")?;
    for (i, body) in bodies.iter_mut().enumerate() {
        let t = body.as_table_mut().with_context(|| format!("bodies[{i}] must be a table"))?;
        let ty = t
            .entry("type")
            .or_insert_with(|| Value::String("planet".into()))
            .as_str()
            .with_context(|| format!("bodies[{i}].type must be a string"))?
            .to_owned();
        match ty.as_str() {
            "planet" => {
                expand_planet(t, derive_seed(seed, 1000 + i as u64)).with_context(|| format!("bodies[{i}]"))?;
                if let Some(moons) = t.get_mut("moons") {
                    let moons = moons
                        .as_array_mut()
                        .with_context(|| format!("bodies[{i}].moons must be an array of tables"))?;
                    for (j, m) in moons.iter_mut().enumerate() {
                        let mt = m
                            .as_table_mut()
                            .with_context(|| format!("bodies[{i}].moons[{j}] must be a table"))?;
                        mt.entry("kind").or_insert_with(|| Value::String("moon".into()));
                        let moon_seed = derive_seed(seed, 100_000 + (i * 1000 + j) as u64);
                        expand_planet(mt, moon_seed).with_context(|| format!("bodies[{i}].moons[{j}]"))?;
                    }
                }
            }
            "belt" => ensure_seed(t, derive_seed(seed, 2000 + i as u64)),
            other => bail!("bodies[{i}]: unknown type '{other}' (expected \"planet\" or \"belt\")"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{placement_warnings, Body};

    const ERIADU: &str = include_str!("../examples/eriadu.toml");

    #[test]
    fn example_system_parses() {
        let cfg = parse_system(ERIADU, None).unwrap();
        assert_eq!(cfg.name, "Eriadu");
        assert_eq!(cfg.sector, "Seswenna");
        assert!(cfg.title.is_empty(), "the example writes nothing on the image");
        assert!(cfg.bodies.len() >= 7);
        assert!(cfg.bodies.iter().any(|b| matches!(b, Body::Belt(_))));
        assert!(placement_warnings(&cfg).is_empty());
    }

    #[test]
    fn user_values_override_presets() {
        let text = r#"
            seed = 5
            [[bodies]]
            kind = "desert"
            radius = 12
            surface.ice_caps = 0.3
            [[bodies.moons]]
            radius = 4
        "#;
        let cfg = parse_system(text, None).unwrap();
        let Body::Planet(p) = &cfg.bodies[0] else { panic!("expected a planet") };
        let preset = presets::planet(PlanetKind::Desert);
        assert_eq!(p.look.kind, PlanetKind::Desert);
        assert_eq!(p.look.surface.ice_caps, 0.3);
        // Untouched values come from the preset.
        assert_eq!(p.look.surface.gradient, preset.surface.gradient);
        assert_eq!(p.moons[0].look.kind, PlanetKind::Moon);
        // Seeds are derived and distinct.
        assert_ne!(p.look.seed, 0);
        assert_ne!(p.look.seed, p.moons[0].look.seed);
    }

    #[test]
    fn seed_override_changes_derived_seeds() {
        let a = parse_system(ERIADU, Some(1)).unwrap();
        let b = parse_system(ERIADU, Some(2)).unwrap();
        assert_ne!(a.sun.seed, b.sun.seed);
    }

    #[test]
    fn dump_roundtrip() {
        let cfg = parse_system(ERIADU, None).unwrap();
        let text = to_toml(&cfg).unwrap();
        assert!(!text.contains("0000000"), "floats should be tidy");
        let again = parse_system(&text, None).unwrap();
        assert_eq!(cfg, again);
    }

    #[test]
    fn unknown_kind_is_reported() {
        let err = parse_system("[[bodies]]\nkind = \"plasma\"", None).unwrap_err();
        assert!(format!("{err:#}").contains("plasma"));
    }

    #[test]
    fn planet_file_with_lighting() {
        let (p, l) = parse_planet(include_str!("../examples/planet.toml"), None, None).unwrap();
        assert_eq!(p.kind, PlanetKind::GasGiant);
        assert!(p.rings.is_some());
        assert_eq!(l.phase, 70.0);
    }

    #[test]
    fn nebula_scene_parses() {
        let s = parse_nebula_scene(include_str!("../examples/nebula.toml"), None).unwrap();
        assert_eq!(s.nebulas.len(), 2);
        assert_ne!(s.nebulas[0].seed, s.nebulas[1].seed);
    }
}
