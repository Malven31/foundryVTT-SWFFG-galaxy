# rust-space-system-generator

Procedural star-system map generator. It renders system maps in the style of
`_references/Eriadu_space_system.webp`: a large star on the left, bodies along a
dashed orbit line, moons strung along their planets' orbits, asteroid belts arcing
around the star, and faint dotted orbits. Output is WebP.

A system belongs to a sector (the wider, economic view of space). The config
records both names, but nothing is written on the image unless you ask for it
(`title`, `subtitle`, or a planet's `label`/`highlight`).

Every component is also available on its own:

- **Planets and moons**: seamless equirectangular textures (3D noise sampled on
  the sphere) rendered onto a lit sphere, with relief, oceans, ice, lava, clouds,
  atmosphere, rings and city lights. Parameters are inspired by PlanetMaker.
- **Asteroids**: ray-marched irregular rocks; belts reuse a small library of them.
- **Nebulas**: domain-warped fractal gas with filaments.
- **Systems**: a sun, a starfield, nebulas, planets, moons and belts, plus
  cartography lines.

## Quick start

```sh
cargo build --release
# The Eriadu layout (4176x2880):
./target/release/spacegen system examples/eriadu.toml -o eriadu.webp
# A random system (prints its seed so you can reproduce it):
./target/release/spacegen system -o random.webp
./target/release/spacegen system --seed 4242 -o random.webp --dump-config random.toml
```

`--dump-config` writes the fully resolved config, with every parameter, so a
random system can be edited and re-rendered.

## Commands

| Command | What it renders |
| --- | --- |
| `spacegen system [CONFIG]` | A system map. Without a config it renders a random one. Options: `--seed --width --height --title --subtitle --supersample --dump-config` |
| `spacegen planet [CONFIG]` | One planet or moon as a transparent WebP (`--opaque` puts it over stars). Options: `--kind --seed --size --rings --phase --texture PATH` |
| `spacegen texture [CONFIG]` | The equirectangular color map (`--width`, height = width/2). `--maps` also writes height, specular, cloud and city-light maps |
| `spacegen asteroid` | One rock. Options: `--seed --size --color --lumpiness --elongation --craters --phase` |
| `spacegen nebula [CONFIG]` | A nebula backdrop with stars (`--width --height --no-stars`) |
| `spacegen example system\|planet\|nebula` | Prints an example config |
| `spacegen presets` | Lists the planet kinds and where each may orbit |

All image commands accept `--quality` (lossy, default 90) or `--lossless`.

## Layout

- **Padding.** The first body sits `orbit.padding` units past the star and the
  last one the same distance before the right edge (measured from the bodies'
  visible edges, rings and atmosphere included).
- **Uneven gaps.** With `orbit.spacing = "log"` (or `linear`, `sqrt`), gaps
  follow the bodies' orbital `distance`: some neighbors sit close, others far
  apart. `even` ignores distances. Neighbors always keep at least
  `orbit.clearance` units of empty space.
- **Evenness.** The more bodies a system has, the more the empty space between
  them evens out, so crowded systems don't pinch close pairs together. It
  never becomes perfectly even. Unset, `orbit.evenness` is 0 up to three
  bodies and rises by 0.1 per extra body, up to 0.6. Set it from 0 (follow
  the orbits) to 1 (equal gaps) to override.
- **Belts** scatter their rocks along their orbit around the star, so they
  curve back toward it above and below the orbit line. `orbit.aspect` flattens
  orbits into ellipses (1 = circles).
- **Orbital arcs** (`[orbit.arcs]`): thin dotted arcs of each planet's orbit,
  fading out away from the planet. They stop short of bodies, moons and moon
  lines.
- **Moons** sit on their planet's orbital arc, `orbit.moon_spacing` apart
  (or at `distance`, measured along the arc), so they curve toward the star
  like the arc does. The **moon line** follows the same arc and leaves the
  same `orbit.margin` of empty space around planets and moons as the dashed
  orbit line does.

### Placement rule

Each kind of world belongs to a range of equilibrium temperatures, and
temperature falls with distance from the star. Hot worlds therefore sit near
the star and cold ones far out:

| Kind | Temperature | Zone |
| --- | --- | --- |
| `lava` | 450 K and up | scorched inner orbits |
| `toxic` | 300-750 K | hot, inside the habitable zone (Venus) |
| `desert` | 200-450 K | warm to cool rock (Mars) |
| `terran`, `forest` | 240-320 K | habitable zone, liquid water |
| `ocean` | 250-340 K | habitable zone, water world |
| `mountain` | 200-320 K | habitable zone and its cold edge |
| `city` | 200-360 K | climate-controlled, around the habitable zone |
| `ice` | up to 210 K | past the frost line |
| `gas_giant` | 40-300 K | past the frost line (Jupiter, Saturn), rarely warm |
| `ice_giant` | up to 110 K | outer system (Uranus, Neptune) |
| `barren`, `moon` | any | airless rock forms everywhere |

Random systems follow the rule. They place orbits from a scorched inner orbit
to the cold outskirts, and most systems get one orbit in the temperate zone.
Each orbit's temperature comes from the star's luminosity, and the generator
picks a kind the rule allows there. Kinds are weighted by temperature:

- Lava worlds take over the hottest orbits; the hotter the orbit, the likelier.
- Earthlike worlds (`terran`, `forest`, `mountain`, `ocean`, rarely `city`)
  make up about 70 % of temperate orbits.
- Giants are common past the frost line but rarely drift into the warm zone,
  where they can hold habitable moons.

The main asteroid belt sits near the frost line (about 170 K), and sometimes an
icy debris belt rings the outskirts.

**Sizes follow the orbit too.** Rocky worlds are largest in the temperate zone.
They shrink toward the star (Mercury) and past the frost line (Mars, icy
dwarfs), and about one in seven is a super-Earth or a dwarf. Gas giants are
largest just past the frost line and shrink outward. Ice giants are mid-sized.
When a system is crowded, planets shrink and their sizes are compressed, so
big worlds give up the most and the order of sizes holds. Every body stays
readable without zooming: planets are never smaller than 14 units in radius,
moons never smaller than 8.

**Moons** follow their planet's zone and can be worlds of their own: Mars-like
deserts, earthlike or ocean moons (most often around warm giants), and lava
moons heated by a giant's tides. Moons with air are a third to a half of their
planet's size; airless moons are smaller. A planet keeps only the moons that
fit inside the image.

**City lights**, by kind of world:

- Settled earthlike worlds glow on their lowlands and coasts.
- Ocean worlds hold floating cities out on the sea, and some terran worlds
  build out over the sea too.
- Deserts, ice worlds and airless rock sometimes hold sparse outposts.
- A `city` world (an ecumenopolis, like Coruscant) is lit everywhere.
- Lava, toxic and giant worlds stay dark.

The world the system is named after is the most likely to be settled.

For hand-written configs, `spacegen system` warns when a planet orbits outside
one whose whole range is colder (for example a lava world beyond an ice giant).

## Configuration

Configs are TOML. Three rules make them short:

- **Units.** System lengths are in units of 1/1000 of the image height, so a
  config renders identically at any resolution.
- **Presets.** Each planet or moon starts from the preset of its `kind`
  (`terran`, `forest`, `mountain`, `ocean`, `city`, `desert`, `lava`, `ice`,
  `barren`, `moon`, `toxic`, `gas_giant`, `ice_giant`), and a table only lists
  what it changes. Moons default to `kind = "moon"`, but any kind works.
- **Seeds.** Anything without a `seed` derives one from the top-level `seed`,
  so the whole image is reproducible and `--seed` re-rolls everything at once.

Colors are `"#rrggbb"` strings. Gradients are either a list of colors or a list
of `[position, "#color"]` pairs.

```toml
seed = 1977
width = 4176
height = 2880
name = "Eriadu"       # metadata, never drawn
sector = "Seswenna"   # the sector the system belongs to, never drawn
# title = "Système Eriadu"      # set these to write text on the image
# subtitle = "Secteur Seswenna"

[lighting]          # shared by all bodies
phase = 68          # 0 = fully lit, 90 = half lit with a straight terminator
direction = 180     # light comes from the left
softness = 0.16     # terminator width
ambient = 0.006     # a hint of the surface on the night side
shading = 0.5       # 0 = flat lit side, 1 = Lambert falloff

[sun]               # color, radius, x, y, limb_darkening, granulation, spots, glow, corona...
radius = 210
x = -10

[background]        # color, stars, band (light along the orbit plane), nebulas
[[background.nebulas]]
intensity = 0.015   # linear light: system nebulas should stay very faint

[orbit]             # line color/opacity/width/dash/gap, margin, moon_spacing...
spacing = "log"     # even | linear | sqrt | log (the last three use body `distance`)
padding = 130       # empty space after the star and before the right edge
clearance = 45      # minimum empty space between neighbors
# evenness = 0.4    # 0 follows the orbits, 1 equal gaps; unset grows with the body count
aspect = 1          # orbit ellipse ratio for belts and arcs

[orbit.arcs]        # visible, color, opacity, dot, spacing, length
opacity = 0.32

[text]              # font (path), color, sizes, weights, positions, marker...

[[bodies]]          # type = "planet" is the default
name = "Eriadu"
kind = "terran"
radius = 44
distance = 1.0      # orbital distance, any unit (AU in random systems)
# highlight = true  # writes the name with a marker (`label = true`: name only)
surface.ocean_coverage = 0.55
lights.coverage = 0.5   # city lights on the night side

  [[bodies.moons]]
  radius = 11       # stacked along the orbital arc below the planet; `side = "above"` and `distance` are optional

[[bodies]]
type = "belt"       # count, spread_x (across), spread_y (along the arc), core, size_min/max, phase, asteroid.*
distance = 1.35
count = 300

[[bodies]]
kind = "ice_giant"
radius = 30
distance = 9.5
inclination = 14    # tilts the pole toward the viewer and opens the rings
rings = { inner = 1.45, outer = 2.3, opacity = 0.7 }
```

### Planet parameters

Top level: `kind`, `seed`, `tilt`, `inclination`, `rotation`, `hue_shift`, `saturation`, `brightness`.

| Table | Fields |
| --- | --- |
| `surface` | `style` (`rocky`/`banded`), `scale`, `octaves`, `lacunarity`, `persistence`, `warp`, `ridged`, `gradient`, `biome_gradient`, `biome_mix`, `biome_scale`, `ocean_coverage`, `ocean_gradient`, `emission`, `specular`, `land_specular`, `ice_caps`, `snow_line`, `ice_color`, `craters`, `crater_scale`, `crater_depth`, `bump`, `bands`, `turbulence` |
| `clouds` | `opacity`, `coverage`, `scale`, `octaves`, `warp`, `sharpness`, `stretch`, `color` |
| `atmosphere` | `color`, `intensity`, `thickness` (scale height, planet radii), `density` (how opaque the air is), `haze`, `glow`, `glow_size` |
| `lights` | `coverage` (share of the land that is settled; 1 = a world-city), `sea` (floating cities, 0..1), `color`, `intensity`, `scale` (size of settled regions) |
| `rings` | `inner`, `outer`, `gradient`, `opacity`, `bands`, `gaps` |

The atmosphere is an exponential shell of air seen through. It lights the
limb inside the disk, shows a bright thin rim just outside it, and adds a soft
glow around the lit side.

City lights show only on the night side, fading in across the terminator, and
clouds veil them. By day, settled land shows as grey sprawl.

`ocean_coverage` and cloud `coverage` are true area fractions of the sphere.
Run `spacegen system --dump-config full.toml` to see every field with its value.

Fonts: by default text uses a system font (Bahnschrift on Windows, then
Segoe UI, Arial or DejaVu). Set `text.font` to a `.ttf`/`.otf` path, resolved
relative to the config file. Weights apply to variable fonts.

## Performance

Rendering is parallel (rayon). Background and bodies render concurrently,
textures are sized to the on-screen resolution, nebulas are computed at reduced
resolution, and belts reuse pre-rendered rocks. The 4176x2880 example renders
in about 0.35 s on a 32-thread CPU; WebP encoding takes about another 0.5 s.

## Modules

| Module | Role |
| --- | --- |
| `texture` | Equirectangular texture generation (height, albedo, specular, emission, city lights, clouds) |
| `planet` | Planet parameters and the sphere/atmosphere/ring renderer |
| `presets` | The planet kinds and the placement rule |
| `asteroid` | Asteroids and belts |
| `nebula`, `starfield`, `sun` | Backgrounds and the star |
| `system` | System config, layout, cartography lines and text |
| `config` | TOML loading with preset merging and seed derivation |
| `random` | Random systems: kind weights, size rules, moons and city lights |
| `canvas`, `color`, `noise`, `math`, `rng`, `text`, `output` | Shared building blocks |
