// Every editable setting, as data for fields.js. Paths and meanings follow
// the config (README / system.rs / planet.rs); ranges are the useful ones,
// typed values may go beyond them.
//
// Every field has a dice button that re-rolls it alone. `rand: [lo, hi]`
// narrows the roll to good-looking values (default: the slider's range);
// `rand: false` removes the dice; `keep: true` keeps the field out of a
// whole-section roll.

const S = (p, l, min, max, o = {}) => ({ t: 'slider', p, l, min, max, ...o });
const C = (p, l, o = {}) => ({ t: 'color', p, l, ...o });
const T = (p, l, o = {}) => ({ t: 'toggle', p, l, ...o });
const G = (p, l, o = {}) => ({ t: 'gradient', p, l, ...o });
const H = (l) => ({ t: 'heading', l });

const rocky = (o) => o.surface?.style !== 'banded';
const banded = (o) => o.surface?.style === 'banded';
const wet = (o) => o.surface?.ocean_coverage > 0 || (rocky(o) && o.surface?.lakes > 0);
const glowing = (o) => wet(o) || banded(o);
const cracked = (o) => rocky(o) && o.surface?.cracks > 0;
const stormy = (o) => banded(o) && o.surface?.storms > 0;

// ---- planets and moons --------------------------------------------------------

export const ORIENTATION = [
  S('tilt', 'Axis roll', -90, 90, { step: 0.5, unit: '°', rand: [-25, 25], help: 'Roll of the rotation axis in the image plane' }),
  S('inclination', 'Pole tilt', -90, 90, { step: 0.5, unit: '°', rand: [-25, 25], help: 'Tilt of the north pole toward the viewer (also opens the rings)' }),
  S('rotation', 'Rotation', 0, 360, { step: 1, unit: '°', help: 'Longitude facing the viewer' }),
];

export const COLOR = [
  S('hue_shift', 'Hue shift', -180, 180, { step: 1, unit: '°', help: 'Rotates every color of the body' }),
  S('saturation', 'Saturation', 0, 2, { step: 0.01, rand: [0.6, 1.5] }),
  S('brightness', 'Brightness', 0, 2, { step: 0.01, rand: [0.75, 1.25] }),
];

export const SURFACE = [
  { t: 'segmented', p: 'surface.style', l: 'Style', keep: true, options: [['rocky', 'Terrain'], ['banded', 'Bands']], help: 'Height-field terrain, or latitude bands (giants, cloud worlds)' },
  G('surface.gradient', 'Colors', { help: 'Land from lowlands (left) to peaks (right); band colors for banded worlds' }),
  S('surface.scale', 'Feature scale', 0.3, 10, { step: 0.01, log: true, rand: [0.8, 4], help: 'Higher means smaller continents and features' }),
  S('surface.warp', 'Warp', 0, 2, { step: 0.01, rand: [0, 1.2], help: 'Swirlier, more organic shapes' }),
  S('surface.ridged', 'Ridges', 0, 1, { step: 0.01, help: 'Mountain chains, ice cracks', when: rocky }),
  S('surface.bands', 'Bands', 1, 40, { step: 0.5, rand: [3, 16], help: 'Band features from pole to pole', when: banded }),
  S('surface.turbulence', 'Turbulence', 0, 2, { step: 0.01, rand: [0.1, 1.5], help: 'Band-edge turbulence', when: banded }),
  S('surface.storms', 'Storms', 0, 1, { step: 0.01, rand: [0, 0.8], help: 'Oval storms swirling the bands (0 = none)', when: banded }),
  S('surface.storm_size', 'Storm size', 0.2, 3, { step: 0.01, log: true, rand: [0.5, 1.6], when: stormy }),
  C('surface.storm_color', 'Storm color', { when: stormy }),
  S('surface.bump', 'Relief', 0, 2, { step: 0.01, rand: [0.2, 1.2], help: 'Relief shading from the height field' }),
  S('surface.octaves', 'Detail', 1, 10, { step: 1, int: true, rand: [5, 8], help: 'Noise octaves' }),
  S('surface.lacunarity', 'Lacunarity', 1.5, 3, { step: 0.01, rand: [1.9, 2.3] }),
  S('surface.persistence', 'Roughness', 0.2, 0.8, { step: 0.01, rand: [0.4, 0.6], help: 'Noise persistence' }),
];

export const BIOMES = [
  G('surface.biome_gradient', 'Biome colors', { help: 'Secondary land colors blended in by a low-frequency noise' }),
  S('surface.biome_mix', 'Biome mix', 0, 1, { step: 0.01 }),
  S('surface.biome_scale', 'Biome scale', 0.3, 8, { step: 0.01, log: true, rand: [0.8, 5] }),
  S('surface.zones', 'Climate zones', 0, 1, { step: 0.01, help: 'Gathers the biome colors around the equator', when: rocky }),
  S('surface.land_specular', 'Land shine', 0, 1, { step: 0.01, rand: [0, 0.3] }),
];

export const WATER = [
  S('surface.ocean_coverage', 'Seas', 0, 1, { step: 0.01, help: 'Fraction of the surface covered by liquid' }),
  S('surface.lakes', 'Lakes', 0, 0.5, { step: 0.005, rand: [0, 0.2], help: 'Share of the land dotted with lakes, in its hollows', when: rocky }),
  S('surface.lake_scale', 'Lake size', 1, 30, { step: 0.1, log: true, rand: [3, 14], help: 'Higher means more, smaller lakes', when: (o) => rocky(o) && o.surface?.lakes > 0 }),
  G('surface.ocean_gradient', 'Colors', { help: 'Deep (left) to shallow (right)', when: wet }),
  S('surface.specular', 'Shine', 0, 1, { step: 0.01, rand: [0, 0.5], when: wet }),
  S('surface.emission', 'Glow', 0, 2, { step: 0.01, rand: [0, 1.2], help: 'Self-illumination: lava seas and lakes, the bright bands of hot giants', when: glowing }),
];

export const RELIEF = [
  S('surface.terraces', 'Terraces', 0, 1, { step: 0.01, help: 'Flat steps and steep risers: mesas, plateaus, quarries', when: rocky }),
  S('surface.dunes', 'Dunes', 0, 1, { step: 0.01, help: 'Wind-blown ripples over the lowlands (sand seas)', when: rocky }),
  S('surface.dune_scale', 'Dune size', 0.2, 4, { step: 0.01, log: true, rand: [0.6, 2], help: 'Higher means finer ripples', when: (o) => rocky(o) && o.surface?.dunes > 0 }),
  S('surface.cracks', 'Cracks', 0, 1, { step: 0.01, help: 'Canyons, rivers, ice cracks, lava rivers, glowing veins', when: rocky }),
  S('surface.crack_scale', 'Crack spacing', 0.5, 12, { step: 0.01, log: true, rand: [1.5, 6], help: 'Higher means a denser network', when: cracked }),
  S('surface.crack_width', 'Crack width', 0, 1, { step: 0.01, rand: [0.05, 0.7], when: cracked }),
  C('surface.crack_color', 'Crack color', { when: cracked }),
  S('surface.crack_glow', 'Crack glow', 0, 3, { step: 0.01, rand: [0, 1.5], help: 'Lava rivers and veins shine on the night side', when: cracked }),
  S('surface.crack_depth', 'Crack depth', 0, 1, { step: 0.01, when: cracked }),
];

export const ICE = [
  S('surface.ice_caps', 'Polar caps', 0, 1, { step: 0.01, rand: [0, 0.4], help: 'Fraction of latitude from the poles' }),
  S('surface.snow_line', 'Snow line', 0, 2, { step: 0.01, rand: [0.5, 2], help: 'Elevation above which land is snowy (1 and up: none)' }),
  C('surface.ice_color', 'Ice color'),
  H('Craters'),
  S('surface.craters', 'Density', 0, 1, { step: 0.01 }),
  S('surface.crater_scale', 'Size', 1, 12, { step: 0.1, rand: [2, 9], help: 'Higher means smaller craters' }),
  S('surface.crater_depth', 'Depth', 0, 1, { step: 0.01, rand: [0.1, 0.8] }),
];

/** Shapes of the main cloud layer: [value, label, what it looks like]. */
const CLOUD_PATTERNS = [
  ['billows', 'Billows', 'rolling cloud masses'],
  ['streaks', 'Streaks', 'long wisps along the winds (cirrus, blizzards, dust)'],
  ['cells', 'Cells', 'clusters of puffy convection cells'],
  ['belts', 'Belts', 'cloudy and clear belts along the parallels'],
  ['swirls', 'Swirls', 'turbulent eddies'],
];
const weathered = (o) => o.clouds?.cyclones > 0 || o.clouds?.tempests > 0;
const tempestuous = (o) => o.clouds?.tempests > 0;
const veiled = (o) => o.clouds?.veil > 0;

export const CLOUDS = [
  S('clouds.opacity', 'Opacity', 0, 1, { step: 0.01, rand: [0.3, 1], help: '0 disables clouds' }),
  S('clouds.coverage', 'Coverage', 0, 1, { step: 0.01, rand: [0.1, 0.8] }),
  C('clouds.color', 'Color'),
  {
    t: 'select', p: 'clouds.pattern', l: 'Pattern',
    options: CLOUD_PATTERNS.map(([v, l]) => [v, l]),
    help: CLOUD_PATTERNS.map(([, l, d]) => `${l}: ${d}`).join(' · '),
  },
  S('clouds.scale', 'Scale', 0.5, 12, { step: 0.01, log: true, rand: [1.5, 6] }),
  S('clouds.sharpness', 'Sharpness', 0, 1, { step: 0.01, help: '0 = wispy, 1 = hard-edged' }),
  S('clouds.stretch', 'Stretch', 0.5, 6, { step: 0.01, rand: [0.8, 4], help: 'Above 1, clouds follow latitude lines (wind bands)' }),
  S('clouds.warp', 'Warp', 0, 2, { step: 0.01, rand: [0.2, 1.6] }),
  S('clouds.octaves', 'Detail', 1, 10, { step: 1, int: true, rand: [5, 8] }),
  H('Storms'),
  S('clouds.cyclones', 'Cyclones', 0, 1, { step: 0.01, rand: [0, 0.75], help: 'Spiral storms with a clear eye, turning with their hemisphere (0 = none)' }),
  S('clouds.tempests', 'Tempests', 0, 1, { step: 0.01, rand: [0, 0.6], help: 'Towering thunderstorm clusters (0 = none)' }),
  S('clouds.storm_size', 'Storm size', 0.4, 2.5, { step: 0.01, log: true, rand: [0.7, 1.4], when: weathered }),
  S('clouds.lightning', 'Lightning', 0, 1, { step: 0.01, rand: [0.3, 1], when: tempestuous, help: 'Flashes in the tempests, seen on the night side' }),
  H('Veil'),
  S('clouds.veil', 'Veil', 0, 1, { step: 0.01, rand: [0, 0.45], help: 'A thin second layer above the clouds: high haze, cirrus, mist or smog (0 = none)' }),
  S('clouds.veil_coverage', 'Veil coverage', 0, 1, { step: 0.01, rand: [0.35, 0.85], when: veiled }),
  S('clouds.veil_scale', 'Veil scale', 0.5, 12, { step: 0.01, log: true, rand: [2.5, 7], when: veiled, help: 'Higher means finer wisps' }),
  C('clouds.veil_color', 'Veil color', { when: veiled }),
];

export const ATMOSPHERE = [
  S('atmosphere.intensity', 'Intensity', 0, 3, { step: 0.01, rand: [0.3, 1.2], help: 'Brightness of the sunlit air (0 = airless)' }),
  C('atmosphere.color', 'Color'),
  S('atmosphere.thickness', 'Height', 0.005, 0.2, { step: 0.001, log: true, rand: [0.015, 0.06], help: 'How far the air reaches above the surface (planet radii)' }),
  S('atmosphere.density', 'Density', 0, 1, { step: 0.005, rand: [0.02, 0.2], help: 'Thin air lights the limb, dense air veils the disk' }),
  S('atmosphere.haze', 'Haze', 0, 1, { step: 0.01, rand: [0, 0.25], help: 'Tint of the lit surface by the air' }),
  S('atmosphere.glow', 'Glow', 0, 1, { step: 0.01, rand: [0, 0.15], help: 'Soft glow around the lit limb' }),
  S('atmosphere.glow_size', 'Glow reach', 0.02, 0.6, { step: 0.005, rand: [0.04, 0.14] }),
];

/** City light patterns: [value, label, what it looks like]. */
const LIGHT_PATTERNS = [
  ['filigree', 'Filigree', 'a tangle of curling streets (Coruscant)'],
  ['sprawl', 'Sprawl', 'towns and roads'],
  ['arcs', 'Arcs', 'rings, broken arcs and chains of circles'],
  ['rings', 'Rings', 'round districts'],
  ['grid', 'Grid', 'street blocks'],
  ['web', 'Web', 'highways between hubs'],
  ['lanes', 'Lanes', 'traffic lanes circling the world'],
  ['radial', 'Radial', 'star-shaped capitals'],
  ['clusters', 'Clusters', 'metropolises of points'],
  ['dots', 'Dots', 'scattered outposts'],
  ['hive', 'Hive', 'a honeycomb of walled cells'],
  ['veins', 'Veins', 'branching glowing veins'],
  ['circuit', 'Circuit', 'circuit-board traces (factory worlds)'],
  ['contours', 'Contours', 'terraces along the elevation lines'],
  ['bands', 'Bands', 'belts along the parallels'],
  ['spirals', 'Spirals', 'spiral districts'],
];
const PATTERN_OPTIONS = LIGHT_PATTERNS.map(([v, l]) => [v, l]);
const PATTERN_HELP = LIGHT_PATTERNS.map(([, l, d]) => `${l}: ${d}`).join(' · ');
const overlaid = (o) => o.lights?.overlay_mix > 0;
const twoColors = (o) => o.lights?.color_mix > 0;

export const LIGHTS = [
  S('lights.coverage', 'Cities', 0, 1, { step: 0.01, help: 'Share of the land that is settled (1 = an ecumenopolis)' }),
  S('lights.sea', 'Over the sea', 0, 1, { step: 0.01, rand: [0, 1], help: 'Floating cities at first; at 1 the cities cover the sea like the land' }),
  { t: 'select', p: 'lights.pattern', l: 'Pattern', options: PATTERN_OPTIONS, help: PATTERN_HELP },
  S('lights.pattern_scale', 'Pattern size', 0.3, 3, { step: 0.01, log: true, rand: [0.6, 1.6], help: 'Higher means smaller districts and blocks' }),
  S('lights.overlay_mix', 'Overlay', 0, 1, { step: 0.01, rand: [0, 0.9], help: 'Strength of a second pattern drawn over the first, finer (0 = none)' }),
  { t: 'select', p: 'lights.overlay', l: 'Overlay pattern', options: PATTERN_OPTIONS, help: PATTERN_HELP, when: overlaid },
  C('lights.color', 'Color'),
  S('lights.color_mix', 'Color mix', 0, 1, { step: 0.01, rand: [0, 0.5], help: 'Share of the districts lit in the second color (0 = none)' }),
  C('lights.color2', 'Second color', { when: twoColors }),
  S('lights.intensity', 'Intensity', 0, 4, { step: 0.01, rand: [0.5, 1.8] }),
  S('lights.spot_size', 'Point size', 0.4, 3, { step: 0.01, log: true, rand: [0.7, 1.4], help: 'Size of the points of light the cities are made of (smaller = more of them)' }),
  S('lights.variation', 'Point variation', 0, 1, { step: 0.01, rand: [0.4, 0.95], help: '0 = all points alike, 1 = a few bright points among many faint ones' }),
  S('lights.day', 'By day', 0, 1, { step: 0.01, rand: [0, 0.6], help: 'How much the lights show on the day side (0 = only at night): the brightest points first' }),
  S('lights.scale', 'Region scale', 0.5, 10, { step: 0.01, log: true, rand: [1.5, 5], help: 'Higher means more, smaller settled regions' }),
];

export const RINGS = [
  S('rings.inner', 'Inner edge', 1.02, 4, { step: 0.01, rand: [1.2, 1.6], help: 'Planet radii' }),
  S('rings.outer', 'Outer edge', 1.1, 5, { step: 0.01, rand: [1.8, 2.6], help: 'Planet radii' }),
  G('rings.gradient', 'Colors', { help: 'Inner (left) to outer (right) edge' }),
  S('rings.opacity', 'Opacity', 0, 1, { step: 0.01, rand: [0.4, 0.9] }),
  S('rings.bands', 'Ringlets', 0, 80, { step: 0.5, rand: [8, 40] }),
  S('rings.gaps', 'Divisions', 0, 8, { step: 1, int: true, rand: [0, 4] }),
];

/** The planet editor's sections: [id, title, specs, open]. */
export const LOOK_SECTIONS = [
  ['color', 'Color', COLOR, true],
  ['surface', 'Surface', SURFACE, true],
  ['water', 'Seas, lakes & lava', WATER, false],
  ['biomes', 'Biomes & climate', BIOMES, false],
  ['relief', 'Terraces, dunes & cracks', RELIEF, false],
  ['ice', 'Ice & craters', ICE, false],
  ['clouds', 'Clouds', CLOUDS, false],
  ['atmosphere', 'Atmosphere', ATMOSPHERE, false],
  ['lights', 'City lights', LIGHTS, false],
  ['orientation', 'Orientation', ORIENTATION, false],
];

// ---- system --------------------------------------------------------------------

export const MAP_SIZES = [
  ['2784x1920', 'Small (2784 × 1920)'],
  ['4176x2880', 'Standard (4176 × 2880)'],
  ['5568x3840', 'Large (5568 × 3840)'],
  ['8352x5760', 'Huge (8352 × 5760)'],
  ['4096x2304', 'Wide 16:9 (4096 × 2304)'],
  ['6000x2400', 'Panorama 5:2 (6000 × 2400)'],
];

export const SYSTEM = [
  S('width', 'Width', 512, 16383, { step: 1, int: true, log: true, unit: 'px', hardMin: 64, hardMax: 16383, rand: false }),
  S('height', 'Height', 512, 16383, { step: 1, int: true, log: true, unit: 'px', hardMin: 64, hardMax: 16383, rand: false }),
  S('supersample', 'Supersampling', 1, 4, { step: 1, int: true, rand: false, help: 'Planet antialiasing at export (small bodies get more)' }),
  T('dither', 'Dither', { rand: false, help: 'Prevents banding in dark gradients' }),
];

export const ORBITS = [
  { t: 'segmented', p: 'orbit.spacing', l: 'Spacing', options: [['even', 'Even'], ['linear', 'Linear'], ['sqrt', 'Sqrt'], ['log', 'Log']], help: 'How gaps follow the bodies\' distances (even ignores them)' },
  S('orbit.padding', 'Padding', 0, 400, { step: 1, rand: [60, 250], help: 'Space after the star and before the right edge (units)' }),
  S('orbit.clearance', 'Clearance', 0, 200, { step: 1, rand: [20, 90], help: 'Minimum space between neighbors (units)' }),
  { t: 'optional', p: 'orbit.evenness', l: 'Evenness', min: 0, max: 1, step: 0.01, help: '0 follows the orbits, 1 makes every gap equal', auto: () => 0.3 },
  { t: 'optional', p: 'orbit.ends', l: 'Room at the ends', min: 0, max: 1, step: 0.01, help: 'Space kept before the first body and after the last: 0 puts them at the edges, 1 as much as between two bodies (few bodies spread across the map)', auto: () => 1 },
  { t: 'optional', p: 'orbit.y', l: 'Line height', min: 100, max: 900, step: 1, rand: [350, 650], help: 'Orbit line position from the top (units)', auto: () => 500 },
  S('orbit.aspect', 'Orbit shape', 0.2, 2, { step: 0.01, rand: [0.5, 1.5], help: 'Vertical/horizontal ratio of orbits: shapes belts, arcs and moon positions' }),
  H('Orbit line'),
  T('orbit.visible', 'Visible'),
  C('orbit.color', 'Color'),
  S('orbit.opacity', 'Opacity', 0, 1, { step: 0.01, rand: [0.3, 1] }),
  S('orbit.width', 'Width', 0.1, 6, { step: 0.05, rand: [0.5, 3] }),
  S('orbit.dash', 'Dash', 0, 60, { step: 0.5, rand: [0, 20] }),
  S('orbit.gap', 'Gap', 0, 60, { step: 0.5, rand: [0, 20] }),
  S('orbit.margin', 'Margin', 0, 60, { step: 0.5, rand: [5, 30], help: 'Lines stop this far from bodies' }),
  H('Moons'),
  S('orbit.moon_line_width', 'Line width', 0, 6, { step: 0.05, rand: [0.3, 2] }),
  S('orbit.moon_spacing', 'Spacing', 20, 300, { step: 1, rand: [40, 120], help: 'Default distance between a body and the next moon' }),
  H('Orbital arcs'),
  T('orbit.arcs.visible', 'Visible'),
  C('orbit.arcs.color', 'Color'),
  S('orbit.arcs.opacity', 'Opacity', 0, 1, { step: 0.01, rand: [0.1, 0.6] }),
  S('orbit.arcs.dot', 'Dot size', 0.2, 6, { step: 0.05, rand: [0.5, 2.5] }),
  S('orbit.arcs.spacing', 'Dot spacing', 1, 30, { step: 0.5, rand: [3, 12] }),
  S('orbit.arcs.length', 'Length', 20, 1500, { step: 5, rand: [100, 800], help: 'Fade-out length on each side of a planet' }),
];

export const LIGHT = [
  S('lighting.phase', 'Phase', 0, 180, { step: 0.5, unit: '°', rand: [40, 110], help: '0 = fully lit, 90 = half, 180 = unlit' }),
  S('lighting.direction', 'Direction', 0, 360, { step: 1, unit: '°', rand: [150, 210], help: '180 = from the left (the star)' }),
  S('lighting.softness', 'Terminator', 0, 1, { step: 0.01, rand: [0.05, 0.4], help: 'Width of the day/night transition' }),
  S('lighting.shading', 'Shading', 0, 1, { step: 0.01, help: '0 = flat lit side, 1 = full falloff' }),
  S('lighting.ambient', 'Night side', 0, 0.1, { step: 0.001, rand: [0, 0.02], help: 'Light reaching the night side' }),
  C('lighting.color', 'Light color'),
];

export const ADJUST = [
  S('adjust.planet_size', 'Planet size', 0.25, 3, { step: 0.01, log: true, unit: '×', rand: [0.8, 1.8] }),
  S('adjust.moon_size', 'Moon size', 0.25, 3, { step: 0.01, log: true, unit: '×', rand: [1, 2] }),
  S('adjust.hue_shift', 'Hue shift', -180, 180, { step: 1, unit: '°' }),
  S('adjust.saturation', 'Saturation', 0, 2, { step: 0.01, unit: '×', rand: [0.6, 1.4] }),
  S('adjust.brightness', 'Brightness', 0, 2, { step: 0.01, unit: '×', rand: [0.8, 1.2] }),
  S('adjust.clouds', 'Clouds', 0, 2, { step: 0.01, unit: '×', rand: [0.5, 1.5] }),
  S('adjust.atmosphere', 'Atmosphere', 0, 3, { step: 0.01, unit: '×', rand: [0.5, 1.5] }),
  S('adjust.lights', 'City lights', 0, 3, { step: 0.01, unit: '×', rand: [0.5, 2] }),
  S('adjust.relief', 'Relief', 0, 3, { step: 0.01, unit: '×', rand: [0.2, 0.6], help: "Multiplies every body's relief shading (×0.33 by default: subtle from afar)" }),
];

export const TEXT = [
  { t: 'text', p: 'title', l: 'Title', placeholder: 'None' },
  { t: 'text', p: 'subtitle', l: 'Subtitle', placeholder: 'None' },
  C('text.color', 'Color'),
  H('Title'),
  S('text.title_size', 'Size', 8, 200, { step: 1, rand: [30, 90] }),
  S('text.title_weight', 'Weight', 100, 900, { step: 50, rand: [300, 800] }),
  S('text.title_x', 'Left', 0, 1500, { step: 1, rand: [40, 300] }),
  S('text.title_y', 'Baseline', 0, 1000, { step: 1, rand: [60, 200] }),
  S('text.tracking', 'Letter spacing', -0.05, 0.4, { step: 0.005, unit: 'em', rand: [0, 0.2] }),
  H('Subtitle'),
  S('text.subtitle_size', 'Size', 6, 150, { step: 1, rand: [16, 50] }),
  S('text.subtitle_weight', 'Weight', 100, 900, { step: 50, rand: [300, 700] }),
  S('text.subtitle_gap', 'Gap', 0, 300, { step: 1, rand: [10, 60] }),
  { t: 'segmented', p: 'text.subtitle_align', l: 'Align', options: [['left', 'Left'], ['right', 'Right']] },
  H('Labels'),
  S('text.label_size', 'Size', 6, 120, { step: 1, rand: [14, 40] }),
  S('text.label_weight', 'Weight', 100, 900, { step: 50, rand: [300, 700] }),
  C('text.marker_color', 'Marker'),
  S('text.marker_width', 'Marker width', 4, 200, { step: 1, rand: [20, 120] }),
  S('text.marker_height', 'Marker height', 1, 40, { step: 0.5, rand: [2, 8] }),
];

export const STAR = [
  C('sun.color', 'Color'),
  S('sun.radius', 'Radius', 2, 1000, { step: 0.5, log: true, rand: [250, 320], help: 'A black hole: its shadow, the disk reaching four times as far' }),
  // Rolled around −radius/2: three quarters of the star off the left edge.
  S('sun.x', 'Center', -900, 600, { step: 1, rand: (c) => [-0.54 * c.sun.radius, -0.46 * c.sun.radius], help: 'Horizontal center (units; negative is off the left edge). At −radius/2, three quarters of the star are off the map' }),
  S('sun.luminosity', 'Luminosity', 0.001, 1000, { step: 0.001, log: true, unit: 'L☉', rand: [0.1, 10], help: 'Sets orbit temperatures: which worlds belong where' }),
  H('Surface'),
  S('sun.limb_darkening', 'Limb darkening', 0, 1, { step: 0.01, rand: [0.3, 0.9] }),
  S('sun.granulation', 'Granulation', 0, 0.4, { step: 0.005, rand: [0, 0.15] }),
  S('sun.granulation_scale', 'Grain scale', 10, 300, { step: 1, rand: [40, 160] }),
  S('sun.spots', 'Spots', 0, 1, { step: 0.01, rand: [0, 0.4] }),
  H('Light'),
  S('sun.glow', 'Glow', 0, 1, { step: 0.01, rand: [0.1, 0.6] }),
  S('sun.glow_size', 'Glow size', 0, 20, { step: 0.1, rand: [1, 8] }),
  S('sun.corona', 'Corona', 0, 0.3, { step: 0.005, rand: [0, 0.1] }),
  S('sun.corona_size', 'Corona size', 0, 200, { step: 1, rand: [10, 100] }),
  { t: 'seed', p: 'sun.seed', l: 'Seed' },
];

export const BACKGROUND = [
  C('background.color', 'Color'),
  H('Stars'),
  S('background.stars.density', 'Density', 0, 40000, { step: 10, rand: [6000, 20000], help: 'Stars per square of the image height' }),
  S('background.stars.brightness', 'Brightness', 0, 2, { step: 0.01, rand: [0.6, 1.3], help: 'Peak brightness of ordinary stars' }),
  S('background.stars.variation', 'Intensity variety', 0, 1, { step: 0.01, help: '0 = every star alike; higher means most stars are faint and a few stand out' }),
  S('background.stars.bright_fraction', 'Bright stars', 0, 0.01, { step: 0.0001, rand: [0, 0.003], help: 'Share of stars that shine with a halo' }),
  S('background.stars.bright_intensity', 'Bright intensity', 0, 3, { step: 0.01, rand: [0.3, 1.5], help: 'Brightness of the bright stars' }),
  S('background.stars.size', 'Size', 0.3, 3, { step: 0.01, rand: [0.5, 1.2], help: 'Star size (light spreads, total brightness stays)' }),
  S('background.stars.color_variation', 'Color variety', 0, 1, { step: 0.01 }),
  { t: 'seed', p: 'background.stars.seed', l: 'Seed', help: 'Every map shares one sky; change it for another' },
  H('Zodiacal band'),
  S('background.band.intensity', 'Intensity', 0, 0.03, { step: 0.0005, rand: [0, 0.008] }),
  S('background.band.width', 'Width', 10, 600, { step: 1, rand: [80, 300] }),
  C('background.band.color', 'Color'),
];

export const NEBULA = [
  G('gradient', 'Colors'),
  S('intensity', 'Intensity', 0, 0.12, { step: 0.001, rand: [0.005, 0.04] }),
  S('coverage', 'Coverage', 0, 1, { step: 0.01, rand: [0.3, 0.8] }),
  S('scale', 'Scale', 0.3, 8, { step: 0.01, log: true, rand: [1, 4] }),
  S('warp', 'Warp', 0, 3, { step: 0.01, rand: [0.4, 2] }),
  S('sharpness', 'Sharpness', 0.3, 4, { step: 0.01, rand: [1, 2.5] }),
  S('filaments', 'Filaments', 0, 1, { step: 0.01 }),
  S('octaves', 'Detail', 1, 10, { step: 1, int: true, rand: [5, 8] }),
  S('resolution', 'Resolution', 0.1, 1, { step: 0.05, rand: false, help: 'Render resolution of the nebula (it is soft: low is fine and fast)' }),
  { t: 'seed', p: 'seed', l: 'Seed' },
];

export const BELT = [
  S('count', 'Rocks', 10, 1500, { step: 1, int: true, log: true, rand: [100, 500] }),
  S('spread_x', 'Width', 0, 80, { step: 0.5, rand: [4, 30], help: 'Spread across the orbit (units)' }),
  S('spread_y', 'Arc length', 20, 1400, { step: 1, rand: [200, 600], help: 'Spread along the orbit (units)' }),
  S('core', 'Core', 0, 1, { step: 0.01, help: 'Concentration toward the orbit line' }),
  S('size_min', 'Smallest', 0.5, 30, { step: 0.1, rand: [1, 3] }),
  S('size_max', 'Largest', 1, 50, { step: 0.1, rand: [5, 14] }),
  S('brightness_variation', 'Brightness variety', 0, 1, { step: 0.01, rand: [0, 0.6] }),
  S('phase', 'Light phase', 0, 180, { step: 1, unit: '°', rand: [40, 110] }),
  S('variants', 'Shapes', 1, 48, { step: 1, int: true, rand: [8, 32] }),
  H('Rocks'),
  C('asteroid.color', 'Color'),
  S('asteroid.color_variation', 'Color variety', 0, 1, { step: 0.01 }),
  S('asteroid.lumpiness', 'Lumpiness', 0, 1, { step: 0.01 }),
  S('asteroid.roughness', 'Roughness', 0, 0.3, { step: 0.005, rand: [0, 0.12] }),
  S('asteroid.elongation', 'Elongation', 1, 3, { step: 0.01, rand: [1, 2] }),
  S('asteroid.craters', 'Craters', 0, 1, { step: 0.01 }),
  S('asteroid.shadows', 'Shadows', 0, 1, { step: 0.01, help: 'Shadows the rocks cast on themselves' }),
  { t: 'seed', p: 'seed', l: 'Seed' },
];
