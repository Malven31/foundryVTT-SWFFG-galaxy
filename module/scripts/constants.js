/** The module's id, used for flags, settings and paths. */
export const MODULE = 'swffg-galaxy';

/** Path of the module's files, for assets. */
export const MODULE_PATH = `modules/${MODULE}`;

/** What a player knows of a system. */
export const LEVELS = Object.freeze({ UNKNOWN: 0, LOCATED: 1, CHARTED: 2, DETAILED: 3 });
export const LEVEL_KEYS = ['Unknown', 'Located', 'Charted', 'Detailed'];

/**
 * The galaxy scene, in grid squares (one square = 5,000 light-years): x from
 * the left edge of column A, y from the top edge of row 1. The scene shows
 * x 0..24, y -1..23, one square = 500 px.
 */
export const FRAME = Object.freeze({ x0: 0, y0: -1, size: 24, square: 500 });

/** The appendix grid: columns C..W, rows 1..21. */
export const GRID = Object.freeze({ col0: 2, col1: 23, row0: 0, row1: 21 });

/**
 * Where the grid lies on the official 2025 galaxy map (4000 x 4000 px):
 * column A's left edge at x 326, row 1's top edge at y 759, 145.593 px per
 * square. Used to place the GM's reference tile.
 */
export const REFERENCE_MAP = Object.freeze({ x0: 326, y0: 759, step: 145.593, size: 4000 });

/** Region codes, in order from the center. */
export const REGIONS = ['deep', 'core', 'colonies', 'inner', 'expansion', 'mid', 'outer', 'hutt', 'wild', 'unknown'];
