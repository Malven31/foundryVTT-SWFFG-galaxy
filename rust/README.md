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

## Editor

An interactive editor creates, edits, randomizes and exports systems. The same
editor runs in two places:

- **Standalone**: run `spacegen` (double-click `spacegen.exe`) or
  `spacegen ui`. It serves the editor on `http://127.0.0.1:7878` and opens it in
  an app window (Chrome or Edge, otherwise the default browser). Rendering is
  native, on every core. Saved systems, looks and the last session stay in the
  browser's storage. `--port` picks another port, `--no-open` skips the window.
- **Foundry VTT** (v12): a module, `dist/space-system-generator.zip`. Foundry
  modules run in the browser and cannot load native libraries (a `.dll`), so the
  generator is compiled to WebAssembly and renders in a pool of workers. A **Star
  System** button in the Scenes sidebar opens the editor (GM only). **Export ›
  Create scene** uploads the map to the `star-systems` folder (a module setting)
  and creates a gridless scene that stores the system; right-click that scene and
  choose **Edit star system** to reopen it, then **Export › Update** to refresh
  its map. Saved systems and looks are kept in the world.

What it does:

- **Map**: drag planets, belts and the star along the orbit line, and moons
  along their arcs. A body dropped between two others takes its place in the
  order and, with distance-based spacing, an orbital distance between theirs.
  Hold Alt to pin it at an exact position. Wheel zooms, right-drag pans,
  double-click edits a planet or fits the view.
- **Bodies list**: reorder by dragging, lock bodies (a re-roll of the system
  keeps them), add planets of any kind, belts and moons.
- **Planet editor**: Enter (or double-click) zooms onto the planet and opens
  every setting: 50 kind presets grouped by family (20 of them
  [famous worlds](#famous-worlds)), saved looks, colors,
  surface and storms, seas and lakes, biomes and climate zones, terraces, dunes
  and cracks, ice, clouds, atmosphere, city lights and their pattern, rings. A
  low-resolution draft follows each slider and the sharp render lands when you
  let go. Ctrl+Z and Ctrl+Shift+Z undo and redo inside the editor; Validate
  (Ctrl+Enter) keeps the changes as one undo step; Cancel (Esc) restores the
  planet. Moons are edited the same way.
- **Random values everywhere**: every setting has a dice that re-rolls it
  alone (or Alt+click its name), and every section a dice that re-rolls the
  whole section at once.
- **System settings**: image size, star, sky, orbit lines, lighting, text, and
  **Adjust**: sizes, hues, saturation, brightness, clouds, air, city lights
  and relief of every body at once. Adjustments sit on top of the bodies' own
  settings (`[adjust]` in the config). New maps draw planets ×1.25, moons
  ×1.55 and relief ×0.33; reset to come back to that, or bake the adjustments
  into the bodies.
- **Randomize**: the whole system (locked bodies stay, in the same temperature
  zone), every look, the star, the nebulas, the names, or one body (R). The
  starry sky stays the same on every map.
- **Files**: open TOML or JSON configs (or drop them on the window), download
  them, export WebP, PNG or JPEG at ½ to 2× size. Undo and redo everything.

Building the editor needs the WebAssembly target and wasm-bindgen:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130   # the version pinned in wasm/Cargo.toml
pwsh scripts/build-ui.ps1 -Package                 # wasm + ui/pkg, spacegen.exe, dist/*.zip
```

In VS Code, **Ctrl+Shift+B** runs the *Launch app* task: it rebuilds what
changed (under a second when nothing did) and opens the editor. *Launch app
(live UI)* serves `ui/` from disk instead (reload the window after editing),
*Package app* writes `dist/`.

`ui/` is the editor and the Foundry module (`module.json` at its root). It has
no build step: `ui/pkg` holds the generated WebAssembly and bindings, and
`spacegen` embeds `ui/` when it is compiled. Set `SPACEGEN_UI_DIR=ui` to serve
the files from disk while working on them. Any static web server can also serve
`ui/` (the page then renders with WebAssembly).

## Commands

| Command | What it renders |
| --- | --- |
| `spacegen system [CONFIG]` | A system map. Without a config it renders a random one. Options: `--seed --width --height --title --subtitle --supersample --dump-config` |
| `spacegen planet [CONFIG]` | One planet or moon as a transparent WebP (`--opaque` puts it over stars). Options: `--kind --seed --size --rings --phase --texture PATH` |
| `spacegen texture [CONFIG]` | The equirectangular color map (`--width`, height = width/2). `--maps` also writes height, specular, cloud, veil, lightning and city-light maps |
| `spacegen asteroid` | One rock. Options: `--seed --size --color --lumpiness --elongation --craters --phase` |
| `spacegen nebula [CONFIG]` | A nebula backdrop with stars (`--width --height --no-stars`) |
| `spacegen example system\|planet\|nebula` | Prints an example config |
| `spacegen presets` | Lists the planet kinds and where each may orbit |
| `spacegen ui` (or no command) | Opens the editor (see [Editor](#editor)). Options: `--port --no-open` |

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
| `hot_giant` | 600 K and up | scorched inner orbits (a hot Jupiter) |
| `lava` | 450 K and up | scorched inner orbits |
| `volcanic` | 350-2000 K | hot inner orbits (lava rivers) |
| `toxic` | 300-750 K | hot, inside the habitable zone (Venus) |
| `dune` | 260-480 K | warm sand seas (Jakku) |
| `desert`, `canyon`, `salt` | 200-450 K | warm to cool rock (Mars, Crait) |
| `terran`, `forest` | 240-320 K | habitable zone, liquid water |
| `jungle`, `fungal` | 270-360 K | warm side of the habitable zone (Yavin IV, Felucia) |
| `savanna`, `swamp` | 250-340 K | habitable zone (Lothal) |
| `ocean`, `archipelago` | 250-340 K | habitable zone, water worlds (Scarif) |
| `storm` | 230-330 K | stormy water world |
| `mountain` | 200-320 K | habitable zone and its cold edge |
| `oasis` | 210-320 K | a Mars with lakes, on the cool side |
| `city`, `industrial` | 200-380 K | climate-controlled, around the habitable zone (Corellia) |
| `tundra` | 150-260 K | the cold edge (Kijimi, Jedha) |
| `ice`, `crystal` | up to 220 K | past the frost line (Christophsis) |
| `gas_giant`, `cloud_giant` | 40-320 K | past the frost line (Jupiter), rarely warm |
| `ice_giant` | up to 110 K | outer system (Uranus, Neptune) |
| `barren`, `moon`, `dark` | any | airless or lifeless rock forms everywhere (Exegol) |

`spacegen presets` lists every kind with a description.

### Famous worlds

Twenty kinds are each a take on one iconic planet. Each is built on a family
(the kind it is placed, sized and settled like) and has its own palette,
weather and lights:

| Kind | Model | Family |
| --- | --- | --- |
| `world_city` | Coruscant | `city` |
| `garden` | Naboo | `terran` |
| `forest_moon` | Endor | `forest` |
| `tree_world` | Kashyyyk | `jungle` |
| `rain_jungle` | Rodia | `jungle` |
| `bog` | Dagobah | `swamp` |
| `red_mist` | Dathomir | `forest` |
| `island_sea` | Ahch-To | `ocean` |
| `deep_sea` | Mon Cala | `ocean` |
| `rain_world` | Kamino | `storm` |
| `sand_sea` | Tatooine | `dune` |
| `glass_desert` | Mandalore | `desert` |
| `sinkhole` | Utapau | `desert` |
| `red_rock` | Geonosis (with its ring) | `canyon` |
| `tomb_world` | Moraband | `dark` |
| `fire_world` | Mustafar | `volcanic` |
| `magma_world` | Sullust | `volcanic` |
| `snowball` | Hoth | `ice` |
| `glacier` | Ilum | `ice` |
| `cloud_city` | Bespin | `cloud_giant` |

Random systems include famous worlds now and then, wherever their family
fits, and Endor-like forest moons around giants. A re-roll keeps a famous
world recognizable: only its seed, spin and small shifts of color, scale and
weather change.

Random systems follow the rule. They place orbits from a scorched inner orbit
to the cold outskirts, and most systems get one orbit in the temperate zone.
Each orbit's temperature comes from the star's luminosity, and the generator
picks a kind the rule allows there. Kinds are weighted by temperature:

- Lava, volcanic and hot giant worlds take over the hottest orbits; the hotter
  the orbit, the likelier.
- Earthlike worlds (`terran`, `forest`, `jungle`, `savanna`, `ocean`...,
  rarely `city`) make up about 70 % of temperate orbits; sand seas take over
  the warm side of the dry zone.
- Giants are common past the frost line but rarely drift into the warm zone,
  where they can hold habitable moons.

Each world then varies its preset: other flora, seas or band colors, and the
features of its relatives, such as lakes on deserts, rivers in jungles,
canyons and mesas, glowing veins, storms and cloud decks on giants. Its
weather varies too: another cloud pattern, a veil above the clouds, cyclones
over the seas, tempests with lightning over steamy lands.

The main asteroid belt sits near the frost line (about 170 K), and sometimes an
icy debris belt rings the outskirts.

**Sizes follow the orbit too.** Rocky worlds are largest in the temperate zone.
They shrink toward the star (Mercury) and past the frost line (Mars, icy
dwarfs), and about one in seven is a super-Earth or a dwarf. Gas giants are
largest just past the frost line and shrink outward. Ice giants are mid-sized.
When a system is crowded, planets shrink and their sizes are compressed, so
big worlds give up the most and the order of sizes holds. Every body stays
readable without zooming: as drawn (global size adjustments included),
planets are never smaller than 14 units in radius, moons never smaller than 8.

**Moons** follow their planet's zone and can be worlds of their own: Mars-like
deserts, earthlike, jungle or ocean moons (most often around warm giants), lava
and volcanic moons heated by a giant's tides, tundra and crystal moons out in
the cold. Moons with air are a third to a half of their planet's size; airless
moons are smaller. A planet keeps only the moons that fit inside the image.

**City lights**, by kind of world:

- Settled earthlike worlds glow on their lowlands and coasts.
- Ocean, archipelago and storm worlds hold floating cities out on the sea, and
  some terran worlds build out over the sea too.
- Deserts, ice worlds and airless rock sometimes hold outposts; rugged worlds
  often build in terraces.
- A `city` world (an ecumenopolis, like Coruscant) is lit everywhere, most
  often over its seas too and in any pattern, with surfaces from rust (the
  preset: a filigree of amber lights with rings and arcs over it, seen by day
  too) to steel, sandstone, black glass or marble. `industrial` worlds are
  half covered by grids, circuits and highways.
- A few gas giants hold cities aloft in their clouds.
- Lava, toxic and other giant worlds stay dark.

Settled worlds then vary: one of eleven light colors (sodium to neon), the
size and unevenness of the points of light, a second color among the
districts, a second pattern drawn over the first, and lights that show by day.

Cities are made of many points of light: large bright ones where the pattern
is dense, many small faint ones wherever it is not empty, a few far brighter
than the rest (`variation`). Streets and rings glow faintly between their
points, so they read as threads of light. Points too small for a pixel blend
into a glow of the same brightness, so a planet is as bright on the map as
zoomed in the editor.

Lights take a `pattern`:

| Pattern | Looks like |
| --- | --- |
| `filigree` | a tangle of curling streets around warped cells (Coruscant) |
| `sprawl` | towns and the roads between them |
| `arcs` | rings, broken arcs and chains of circles strung on long lines |
| `rings` | round districts with ring avenues and spokes |
| `grid` | street blocks with bright avenues |
| `web` | highways between bright hubs |
| `lanes` | traffic lanes circling the world, bright where they cross |
| `radial` | star-shaped capitals: avenues radiating from a bright core |
| `clusters` | metropolises: points of light thinning out from a core |
| `dots` | scattered outposts |
| `hive` | a honeycomb of walled cells |
| `veins` | branching glowing veins |
| `circuit` | circuit-board traces and pads (factory worlds) |
| `contours` | terraces along the elevation lines |
| `bands` | city belts along the parallels |
| `spirals` | spiral districts |

The world the system is named after is the most likely to be settled.

For hand-written configs, `spacegen system` warns when a planet orbits outside
one whose whole range is colder (for example a lava world beyond an ice giant).

## Configuration

Configs are TOML. Three rules make them short:

- **Units.** System lengths are in units of 1/1000 of the image height, so a
  config renders identically at any resolution.
- **Presets.** Each planet or moon starts from the preset of its `kind` (see
  the [placement rule](#placement-rule) and [famous worlds](#famous-worlds)
  for the 50 kinds), and a table only
  lists what it changes. Every kind is made of the same settings, so any world
  can be turned into any other. Moons default to `kind = "moon"`, but any kind
  works.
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
radius = 280
x = -140            # -radius/2: three quarters off the left edge, so orbits run nearly straight

[background]        # color, stars, band (light along the orbit plane), nebulas

[background.stars]  # the same sky on every map unless changed here
density = 13000     # stars per (image height)²
brightness = 0.95   # peak of the brightest ordinary stars
variation = 0.72    # 0 = all alike; 1 = most stars faint, a few bright
bright_fraction = 0.0008  # share of bright stars with a soft halo
bright_intensity = 0.8    # their brightness
size = 0.75         # stars keep their light whatever their size or the image size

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

[adjust]            # on top of every planet and moon; bodies keep their own settings
planet_size = 1.25  # radius multipliers, here at their defaults
moon_size = 1.55
hue_shift = 0       # added to each body's hue_shift
saturation = 1      # multiply each body's saturation, brightness, cloud opacity,
brightness = 1      # atmosphere and city-light intensity (clouds, atmosphere, lights)
relief = 0.33       # multiplies each body's relief shading (surface.bump); default 0.33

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
| `surface` | `style` (`rocky`/`banded`), `scale`, `octaves`, `lacunarity`, `persistence`, `warp`, `ridged`, `gradient`, `biome_gradient`, `biome_mix`, `biome_scale`, `zones` (biomes gather at the equator), `ocean_coverage`, `ocean_gradient`, `emission`, `specular`, `land_specular`, `lakes` (share of the land), `lake_scale`, `terraces`, `dunes`, `dune_scale`, `cracks`, `crack_scale`, `crack_width`, `crack_color`, `crack_glow`, `crack_depth`, `ice_caps`, `snow_line`, `ice_color`, `craters`, `crater_scale`, `crater_depth`, `bump`, `bands`, `turbulence`, `storms`, `storm_size`, `storm_color` |
| `clouds` | `opacity`, `coverage`, `scale`, `octaves`, `warp`, `sharpness`, `stretch`, `color`, `pattern` (`billows`, `streaks`, `cells`, `belts`, `swirls`), `cyclones`, `tempests`, `storm_size`, `lightning`, `veil`, `veil_coverage`, `veil_scale`, `veil_color` |
| `atmosphere` | `color`, `intensity`, `thickness` (scale height, planet radii), `density` (how opaque the air is), `haze`, `glow`, `glow_size` |
| `lights` | `coverage` (share of the land that is settled; 1 = a world-city), `sea` (floating cities; at 1 the cities cover the sea like the land), `color`, `intensity`, `day` (how much the lights show by day, 0..1), `color2` and `color_mix` (share of the districts in the second color), `scale` (size of settled regions), `pattern` (see [city lights](#placement-rule)), `pattern_scale`, `overlay` and `overlay_mix` (a second pattern over the first, 0 = none), `spot_size` (size of the points of light; smaller = more of them), `variation` (0 = all points alike, 1 = a few bright among many faint) |
| `rings` | `inner`, `outer`, `gradient`, `opacity`, `bands`, `gaps` |

Lakes fill the land's hollows and take the liquid colors (`ocean_gradient`,
`emission`: lava lakes glow). Cracks are a network of narrow lines: canyons
and rivers, ice cracks, or with `crack_glow` lava rivers and glowing veins.
Storms are oval swirls in the bands of giants. On banded worlds `emission`
makes the bright bands glow (hot giants).

Clouds come in layers. The main deck takes a `pattern`: billows (fair-weather
masses), streaks (wisps along the winds: cirrus, blizzards, dust), cells
(puffy convection), belts (cloudy and clear bands along the parallels) or
swirls (turbulent eddies). `cyclones` adds spiral storms with an eyewall and
a clear eye, turning with their hemisphere. `tempests` adds towering
thunderstorm clusters with anvils, and `lightning` flashes inside them on the
night side. `veil` lays a thin second layer above the deck: high haze,
cirrus, mist over a swamp or city smog, in its own color.

The atmosphere is an exponential shell of air seen through. It lights the
limb inside the disk, shows a bright thin rim just outside it, and adds a soft
glow around the lit side.

City lights shine on the night side, fading in across the terminator, and
clouds veil them. With `day`, their brightest points also show on the day
side, in their own color. By day, settled land shows as grey sprawl, and a
world-city takes the colors of its land. Thin lines stay smooth at any size:
they are never drawn thinner than a pixel (dimmer instead), and they don't
move between resolutions.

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
| `random` | Random systems: kind weights, size rules, moons and city lights; random single bodies, stars and skies for the editor |
| `scene` | A system's layout as data (positions, temperatures, cartography, rocks) for the editor |
| `par` | rayon when the `parallel` feature is on, sequential stand-ins otherwise (WebAssembly) |
| `canvas`, `color`, `noise`, `math`, `rng`, `text`, `output` | Shared building blocks |
| `ui_server` (binary) | The standalone editor's local server: embedded UI and native render API |
| `wasm/` | WebAssembly bindings for the editor (`spacegen-wasm`) |
| `ui/` | The editor and Foundry VTT module (plain JavaScript modules, no build step) |

The library builds without its default features (`default-features = false`)
for WebAssembly: no threads, no WebP encoder, no command line.
