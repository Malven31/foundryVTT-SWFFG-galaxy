//! A system's layout as plain data, for editors: where every body and moon
//! sits, the cartography as vectors, the rocks of each belt and each orbit's
//! temperature.
//!
//! An editor draws the lines and belts itself from a [`Scene`] (cheap, crisp
//! at any zoom, recomputed on every drag) and only asks for pixels for the
//! bodies and the backdrop. All lengths are in units (1/1000 of the image
//! height), on the [adjusted](SystemConfig::adjusted) config.

use serde::Serialize;

use crate::asteroid::{self, BeltParams, Rock};
use crate::math::lerp;
use crate::planet::RingParams;
use crate::random::equilibrium_temperature;
use crate::ruin::{self, Ruin};
use crate::system::{self, Body, Cartography, Layout, SystemConfig, UNITS_PER_HEIGHT};

#[derive(Serialize, Clone, Debug)]
pub struct Scene {
    /// Image size (units): the height is always 1000.
    pub width: f32,
    pub height: f32,
    /// Height of the orbit line.
    pub line_y: f32,
    /// The span bodies are laid out in.
    pub span: [f32; 2],
    pub sun: SceneSun,
    /// One entry per config body, in order.
    pub bodies: Vec<SceneBody>,
    pub cartography: Cartography,
    /// Placement-rule and crowding warnings.
    pub warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct SceneSun {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

#[derive(Serialize, Clone, Debug)]
pub struct SceneBody {
    /// `"planet"` or `"belt"`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub x: f32,
    pub y: f32,
    /// Visible half-width along the orbit line, as the layout uses it.
    pub half_width: f32,
    /// Equilibrium temperature of the orbit (K), see [`orbit_temperatures`].
    pub kelvin: f32,
    /// Planets: radius, visual half extents (in radii, atmosphere and rings
    /// included) and the sprite's half size (in radii). Zero for belts.
    pub radius: f32,
    pub extents: [f32; 2],
    pub sprite_extent: f32,
    pub moons: Vec<SceneMoon>,
    /// Belts, and planets spread into a belt: their rocks, smallest first.
    pub rocks: Vec<Rock>,
    /// A planet spread into a belt: that belt (its rocks are `rocks`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub belt: Option<BeltParams>,
    /// The debris ring a planet wears for a moon spread around it, which its
    /// own look does not have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debris_ring: Option<RingParams>,
}

#[derive(Serialize, Clone, Debug)]
pub struct SceneMoon {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
    pub extents: [f32; 2],
    pub sprite_extent: f32,
    /// Signed arc length from the planet along its orbit (positive = below).
    pub arc: f32,
}

/// Lays out a system.
pub fn scene(raw: &SystemConfig) -> Scene {
    let cfg = &*raw.adjusted();
    let layout = Layout::new(cfg);
    let mut warnings = system::placement_warnings_at(cfg, &layout.xs);
    warnings.extend(system::crowding_warning(cfg, &layout.xs));
    let kelvins = orbit_temperatures(cfg, &layout.xs);
    let (start, end) = cfg.placement_span();
    let bodies = cfg
        .bodies
        .iter()
        .zip(&raw.bodies)
        .enumerate()
        .map(|(i, (body, raw_body))| {
            let x = layout.xs[i];
            let base = SceneBody {
                kind: "planet",
                x,
                y: layout.line_y,
                half_width: body.half_width(),
                kelvin: kelvins[i],
                radius: 0.0,
                extents: [0.0, 0.0],
                sprite_extent: 0.0,
                moons: Vec::new(),
                rocks: Vec::new(),
                belt: None,
                debris_ring: None,
            };
            match body {
                Body::Planet(p) => {
                    let (ex, ey) = p.look.extents();
                    // A moon spread into a ring sits on that ring, right of the planet.
                    let ring_edge = p.look.rings.as_ref().map_or(1.6, |r| r.outer) * 0.92;
                    let moons = p
                        .moons
                        .iter()
                        .zip(&layout.moons[i])
                        .map(|(m, &arc)| {
                            let (mx, my) = if m.look.ruin == Ruin::Spread {
                                (x + p.radius * ring_edge, layout.line_y)
                            } else {
                                layout.moon_center(i, arc)
                            };
                            let (ex, ey) = m.look.extents();
                            SceneMoon {
                                x: mx,
                                y: my,
                                radius: m.radius,
                                extents: [ex, ey],
                                sprite_extent: m.look.sprite_extent(),
                                arc,
                            }
                        })
                        .collect();
                    let belt = (p.look.ruin == Ruin::Spread).then(|| ruin::debris_belt(p));
                    SceneBody {
                        radius: p.radius,
                        extents: [ex, ey],
                        sprite_extent: p.look.sprite_extent(),
                        moons,
                        rocks: belt.as_ref().map(|b| asteroid::belt_rocks(b, &layout.orbit(x))).unwrap_or_default(),
                        belt,
                        debris_ring: match raw_body {
                            Body::Planet(rp) => ruin::debris_ring_for(rp),
                            Body::Belt(_) => None,
                        },
                        ..base
                    }
                }
                Body::Belt(b) => SceneBody {
                    kind: "belt",
                    rocks: asteroid::belt_rocks(&b.belt, &layout.orbit(x)),
                    ..base
                },
            }
        })
        .collect();
    Scene {
        width: layout.width,
        height: UNITS_PER_HEIGHT,
        line_y: layout.line_y,
        span: [start, end],
        sun: SceneSun {
            x: layout.sun_x,
            y: layout.sun_y,
            // What is drawn of it (a black hole's disk), and never too
            // small to pick (a white dwarf, a pulsar).
            radius: cfg.sun.reach().max(30.0),
        },
        bodies,
        cartography: system::cartography(cfg, &layout),
        warnings,
    }
}

/// Each body's orbit temperature (K), from its `distance` (AU) and the star's
/// luminosity. A body without a distance gets one from its place on the map:
/// log-scaled from a scorched inner orbit at the start of the span to the
/// cold outskirts at its end.
pub fn orbit_temperatures(cfg: &SystemConfig, xs: &[f32]) -> Vec<f32> {
    let lum = cfg.sun.luminosity.max(1e-4);
    let habitable = lum.sqrt();
    let (start, end) = cfg.placement_span();
    cfg.bodies
        .iter()
        .zip(xs)
        .map(|(b, &x)| {
            let d = b.distance().filter(|&d| d > 0.0).unwrap_or_else(|| {
                let t = ((x - start) / (end - start).max(1.0)).clamp(0.0, 1.0);
                habitable * lerp(0.25f32.ln(), 30.0f32.ln(), t).exp()
            });
            equilibrium_temperature(lum, d)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::random_system;

    #[test]
    fn scene_matches_the_config() {
        let cfg = random_system(11);
        let s = scene(&cfg);
        assert_eq!(s.bodies.len(), cfg.bodies.len());
        assert!(!s.cartography.dashes.is_empty());
        for (b, body) in s.bodies.iter().zip(&cfg.bodies) {
            match body {
                Body::Planet(p) => {
                    assert_eq!(b.kind, "planet");
                    assert_eq!(b.moons.len(), p.moons.len());
                    // Drawn size: the global size adjustment applies.
                    assert!((b.radius - p.radius * cfg.adjust.planet_size).abs() < 1e-4);
                }
                Body::Belt(belt) => {
                    assert_eq!(b.kind, "belt");
                    assert_eq!(b.rocks.len(), belt.belt.count);
                }
            }
        }
        // Temperatures fall outward.
        assert!(s.bodies.windows(2).all(|w| w[0].kelvin >= w[1].kelvin));
    }

    #[test]
    fn adjustments_scale_bodies_but_not_the_config() {
        let mut cfg = random_system(3);
        let before = scene(&cfg);
        cfg.adjust.planet_size *= 0.5;
        let after = scene(&cfg);
        for (x, y) in before.bodies.iter().zip(&after.bodies) {
            if x.kind == "planet" {
                assert!((y.radius - x.radius * 0.5).abs() < 1e-4);
            }
        }
        // The bodies themselves keep their size.
        let original = random_system(3);
        assert_eq!(cfg.bodies, original.bodies);
    }

    #[test]
    fn relief_scales_every_body_but_not_the_config() {
        let mut cfg = random_system(3);
        cfg.adjust.relief = 0.5;
        let drawn = cfg.adjusted();
        for (a, b) in cfg.bodies.iter().zip(&drawn.bodies) {
            if let (Body::Planet(p), Body::Planet(q)) = (a, b) {
                assert!((q.look.surface.bump - p.look.surface.bump * 0.5).abs() < 1e-6);
                for (m, n) in p.moons.iter().zip(&q.moons) {
                    assert!((n.look.surface.bump - m.look.surface.bump * 0.5).abs() < 1e-6);
                }
            }
        }
        assert_eq!(cfg.bodies, random_system(3).bodies);
    }
}
