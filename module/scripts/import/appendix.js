// Reads the official "Appendix of Star Systems" PDF (StarWars.com, "The Star
// Wars Galaxy" page): a table of SYSTEM, SECTOR, REGION, GRID, two tables
// side by side on each page. The GM supplies the file; nothing of it ships
// with the module.
//
// No Foundry dependency: `pdfjs` is the PDF.js module (Foundry serves it at
// scripts/pdfjs/build/pdf.mjs), so the parser also runs under Node for tests.

const GRID_RE = /^([A-Z])-(\d{1,2})$/;

/** Region names as printed, and the codes the galaxy uses. */
export const REGIONS = {
  'Deep Core': 'deep',
  'Core Worlds': 'core',
  Colonies: 'colonies',
  'Inner Rim': 'inner',
  'Expansion Region': 'expansion',
  'Mid Rim': 'mid',
  'Outer Rim Territories': 'outer',
  'Hutt Space': 'hutt',
  'Wild Space': 'wild',
  'Unknown Regions': 'unknown',
};

/** "L-9" -> {col: 11, row: 8} (A is column 0, row 1 is row 0), or null. */
export function gridToCell(grid) {
  const m = GRID_RE.exec(grid ?? '');
  if (!m) return null;
  return { col: m[1].charCodeAt(0) - 65, row: Number(m[2]) - 1 };
}

/** A lowercase id from a name: "Ord Mantell" -> "ord-mantell". */
export function slugify(s) {
  return (
    String(s ?? '')
      .normalize('NFKD')
      .replace(/[\u0300-\u036f]/g, '')
      .toLowerCase()
      .replace(/['’]/g, '')
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-|-$/g, '') || 'system'
  );
}

const clean = (s) => s.replace(/\s+/g, ' ').trim();

/**
 * Parses the appendix. `data`: the PDF bytes (Uint8Array or ArrayBuffer).
 * Returns {entries: [{name, sector, regionLabel, grid}], problems: [string]};
 * pass the entries to `normalizeEntries`.
 */
export async function parseAppendix(pdfjs, data, { onProgress } = {}) {
  // A plain Uint8Array (PDF.js refuses subclasses such as Node's Buffer).
  const bytes = new Uint8Array(data);
  const doc = await pdfjs.getDocument({ data: bytes, isEvalSupported: false }).promise;
  const entries = [];
  const problems = [];
  try {
    for (let p = 1; p <= doc.numPages; p++) {
      const page = await doc.getPage(p);
      const { items } = await page.getTextContent();
      parsePage(items, p, entries, problems);
      page.cleanup();
      onProgress?.(p, doc.numPages);
    }
  } finally {
    await doc.destroy();
  }
  return { entries, problems };
}

function parsePage(rawItems, pageNo, entries, problems) {
  const items = rawItems
    .filter((it) => it.str && it.str.trim())
    .map((it) => ({ s: it.str, x: it.transform[4], y: it.transform[5], w: it.width }));

  // The header row gives the columns of both tables.
  const heads = items.filter((it) => it.s.trim() === 'SYSTEM').sort((a, b) => a.x - b.x);
  if (!heads.length) return;
  const headY = heads[0].y;
  const near = (label, from) =>
    items
      .filter((it) => it.s.trim() === label && Math.abs(it.y - headY) < 1 && it.x > from)
      .sort((a, b) => a.x - b.x)[0]?.x;
  const tables = heads.map((h) => ({
    system: h.x,
    sector: near('SECTOR', h.x),
    region: near('REGION', h.x),
    grid: near('GRID', h.x),
  }));
  if (tables.some((t) => t.sector == null || t.region == null || t.grid == null)) {
    problems.push(`page ${pageNo}: incomplete header`);
    return;
  }

  // Rows: items of the same table at the same height.
  const rows = new Map();
  for (const it of items) {
    if (it.y >= headY - 1) continue; // the header and anything above it
    let t = 0;
    for (let i = 1; i < tables.length; i++) if (it.x >= tables[i].system - 2) t = i;
    const key = `${t}:${Math.round(it.y * 2) / 2}`;
    if (!rows.has(key)) rows.set(key, { t, y: it.y, items: [] });
    rows.get(key).items.push(it);
  }

  const ordered = [...rows.values()].sort((a, b) => a.t - b.t || b.y - a.y);
  for (const row of ordered) {
    const tb = tables[row.t];
    const f = { system: [], sector: [], region: [], grid: [] };
    for (const it of row.items.sort((a, b) => a.x - b.x)) {
      const s = it.s.trim();
      if (GRID_RE.test(s) && it.x >= tb.region + 40) f.grid.push(s);
      else if (it.x < tb.sector - 2) f.system.push(it.s);
      else if (it.x < tb.region - 2) f.sector.push(it.s);
      else f.region.push(it.s);
    }
    const name = clean(f.system.join(' '));
    const grid = f.grid[0];
    if (!grid) {
      // A line without a grid square: the end of a name that wrapped, or text
      // that is not part of the table.
      const prev = entries[entries.length - 1];
      if (prev && prev._page === pageNo && prev._t === row.t && Math.abs(prev._y - row.y) < 9) {
        if (name) prev.name = clean(`${prev.name} ${name}`);
        if (f.sector.length) prev.sector = clean(`${prev.sector} ${f.sector.join(' ')}`);
        if (f.region.length) prev.regionLabel = clean(`${prev.regionLabel} ${f.region.join(' ')}`);
      } else if (name || f.sector.length) {
        problems.push(`page ${pageNo}: line without a grid square: "${clean([name, ...f.sector, ...f.region].join(' '))}"`);
      }
      continue;
    }
    entries.push({
      name,
      sector: clean(f.sector.join(' ')),
      regionLabel: clean(f.region.join(' ')),
      grid,
      _page: pageNo,
      _t: row.t,
      _y: row.y,
    });
  }
}

/**
 * Final shape of the entries: asterisks become `independent`, subsectors in
 * parentheses are split, regions get their code. Mutates and returns the
 * list; problems are appended.
 */
export function normalizeEntries(entries, problems = []) {
  for (const e of entries) {
    delete e._page;
    delete e._t;
    delete e._y;
    e.independent = /\*/.test(e.name) || /\*/.test(e.sector);
    e.name = clean(e.name.replace(/\*/g, ''));
    e.sector = clean(e.sector.replace(/\*/g, ''));
    const sub = /^(.*?)\s*\(([^)]*)\)\s*$/.exec(e.sector);
    e.subsector = sub ? sub[2] : '';
    if (sub) e.sector = sub[1];
    e.region = REGIONS[e.regionLabel] ?? null;
    if (!e.region) problems.push(`${e.name}: unknown region "${e.regionLabel}"`);
    const cell = gridToCell(e.grid);
    e.col = cell.col;
    e.row = cell.row;
  }
  return entries;
}
