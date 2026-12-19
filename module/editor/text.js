// Title, subtitle, labels and highlight markers, drawn with the browser's
// fonts: in the map preview, and over browser exports (the WebAssembly build
// cannot read the system's font files). Mirrors `draw_text` in system.rs.
// Draws in units: scale the context so that 1 unit = image height / 1000.

export const FONT_STACK = 'Bahnschrift, "Segoe UI", Signika, Arial, sans-serif';

/** Whether a config writes anything on the image. */
export function wantsText(cfg) {
  if (cfg.title || cfg.subtitle) return true;
  return cfg.bodies.some(
    (b) => b.type === 'planet' && (((b.label || b.highlight) && (b.name || b.highlight)) || (b.moons ?? []).some((m) => m.label && m.name)),
  );
}

/** The config without any text, for renderers that cannot draw it. */
export function withoutText(cfg) {
  const out = structuredClone(cfg);
  out.title = '';
  out.subtitle = '';
  for (const b of out.bodies) {
    if (b.type !== 'planet') continue;
    b.label = false;
    b.highlight = false;
    for (const m of b.moons ?? []) m.label = false;
  }
  return out;
}

function setFont(ctx, t, size, weight) {
  ctx.font = `${Math.round(weight / 50) * 50} ${size}px ${FONT_STACK}`;
  if ('letterSpacing' in ctx) ctx.letterSpacing = `${t.tracking * size}px`;
}

/** The marker above highlighted worlds: flat top, wings tapering to a point. */
function marker(ctx, cx, top, hw, h) {
  ctx.beginPath();
  ctx.moveTo(cx - hw, top);
  ctx.lineTo(cx + hw, top);
  const steps = 32;
  for (let i = 0; i <= steps; i++) {
    const s = 1 - (2 * i) / steps;
    ctx.lineTo(cx + s * hw, top + h * (1 - Math.abs(s)) ** 3);
  }
  ctx.closePath();
  ctx.fill();
}

export function drawText(ctx, cfg, scene) {
  const t = cfg.text;
  ctx.save();
  ctx.fillStyle = t.color;
  ctx.textBaseline = 'alphabetic';
  ctx.textAlign = 'left';
  if (cfg.title) {
    setFont(ctx, t, t.title_size, t.title_weight);
    ctx.fillText(cfg.title, t.title_x, t.title_y);
  }
  if (cfg.subtitle) {
    setFont(ctx, t, t.title_size, t.title_weight);
    const titleW = cfg.title ? ctx.measureText(cfg.title).width : 0;
    setFont(ctx, t, t.subtitle_size, t.subtitle_weight);
    const subW = ctx.measureText(cfg.subtitle).width;
    const x = t.subtitle_align === 'left' ? t.title_x : Math.max(0, t.title_x + titleW - subW);
    ctx.fillText(cfg.subtitle, x, t.title_y + t.subtitle_gap);
  }
  const size = t.label_size;
  cfg.bodies.forEach((b, i) => {
    if (b.type !== 'planet') return;
    const sb = scene.bodies[i];
    if (b.label || b.highlight) {
      const top = scene.line_y - sb.radius * sb.extents[1];
      let baseline = top - 14;
      if (b.highlight) {
        const markerTop = top - (22 + t.marker_height);
        ctx.fillStyle = t.marker_color;
        marker(ctx, sb.x, markerTop, t.marker_width / 2, t.marker_height);
        ctx.fillStyle = t.color;
        baseline = markerTop - 12;
      }
      if (b.name) {
        setFont(ctx, t, size, t.label_weight);
        const w = ctx.measureText(b.name).width;
        ctx.fillText(b.name, sb.x - w / 2, baseline);
      }
    }
    (b.moons ?? []).forEach((m, k) => {
      const sm = sb.moons[k];
      if (!m.label || !m.name || !sm) return;
      setFont(ctx, t, size * 0.75, t.label_weight);
      ctx.fillText(m.name, sm.x + sm.radius + 10, sm.y + size * 0.28);
    });
  });
  ctx.restore();
}
