// Extra details from parzivail/SWGalacticMap `planets.json` (Legends): suns,
// moons, orbit slot, diameter, gravity, day and year lengths, and a position
// inside the grid square. The GM supplies the file; nothing of it ships with
// the module. Its grid uses the same convention as the official appendix
// (letters are columns), e.g. Coruscant L-9, Tatooine R-16.
//
// No Foundry dependency (also runs under Node for tests).

import { slugify } from './appendix.js';

const num = (v, min, max) => (typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max ? v : null);

/** The details of one planets.json entry, without values out of range. */
function details(p) {
  const sw = {
    su: num(p.Suns, 1, 3),
    mo: num(p.Moons, 0, 100),
    po: num(p.Position, 0, 30),
    di: num(p.Diameter, 100, 500000),
    gr: num(p.Gravity, 0.05, 10),
    ld: num(p.LengthDay, 1, 10000),
    ly: num(p.LengthYear, 1, 100000),
  };
  // The data fills unknown values with Standard ones: a 24-hour day with a
  // 365-day year (and gravity 1 alongside), no moons on orbit slot 0.
  if (sw.ld === 24 && sw.ly === 365) {
    sw.ld = sw.ly = null;
    if (sw.gr === 1) sw.gr = null;
  }
  if (sw.mo === 0 && sw.po === 0) sw.mo = sw.po = null;
  for (const k of Object.keys(sw)) if (sw[k] == null) delete sw[k];
  return sw;
}

/**
 * Adds `sw` (details) to appendix entries whose name matches, and `sub`
 * ({x, y} in 0..1, inside the grid square) when the grid square matches too.
 *
 * planets.json gives every planet of a system the system's position, main
 * world first (Corellia, then Duro, Drall, Selonia…). When the appendix
 * lists several of them as systems, only the one listed first in planets.json
 * takes the position; the others keep their details and are spread in their
 * square like systems without data. Mutates the entries; returns counts.
 */
export function enrichFromSWGalacticMap(entries, planets) {
  const byName = new Map();
  const spot = (p) => `${p.Coord}|${p.SubGridX}|${p.SubGridY}`;
  const firstAt = new Map(); // position -> index of the first planet there
  (planets ?? []).forEach((p, i) => {
    if (!p?.Name) return;
    const key = slugify(p.Name);
    if (!byName.has(key)) byName.set(key, []);
    byName.get(key).push({ p, i });
  });
  let matched = 0;
  let placed = 0;
  const found = [];
  for (const e of entries) {
    const candidates = byName.get(slugify(e.name));
    if (!candidates?.length) continue;
    // Same name in several places: only trust the one in the same square.
    const same = candidates.find((c) => c.p.Coord === e.grid);
    const c = same ?? (candidates.length === 1 ? candidates[0] : null);
    if (!c) continue;
    found.push({ e, p: c.p, i: c.i, same: !!same });
    if (same) {
      const k = spot(c.p);
      if (!firstAt.has(k) || c.i < firstAt.get(k)) firstAt.set(k, c.i);
    }
  }
  for (const { e, p, i, same } of found) {
    const sw = details(p);
    if (Object.keys(sw).length) e.sw = sw;
    matched++;
    const sx = num(p.SubGridX, 0, 1);
    const sy = num(p.SubGridY, 0, 1);
    if (same && sx != null && sy != null && firstAt.get(spot(p)) === i) {
      e.sub = { x: sx, y: sy };
      placed++;
    }
  }
  return { matched, placed };
}
