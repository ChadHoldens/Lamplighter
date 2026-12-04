// The loading picture: a lighthouse on a rock, its beam sweeping round while the waves roll by.
// Decorative only (hidden from screen readers; the heading next to it says what's happening).
// Colours come from the theme, so it suits light and dark; with Reduce Motion it stands still.

import { s } from './dom.js';

// The lamp, which the beam turns around and the glow pulses from (viewBox units).
const LAMP = [80, 36];
const TOWER = '70,46 90,46 96,98 64,98';

/** One edge of a band across the tower, which narrows from 64–96 at the foot to 70–90 at the top. */
function towerEdge(y) {
  const t = (y - 46) / 52;
  return [70 - 6 * t, 90 + 6 * t];
}

function band(top, bottom) {
  const [l1, r1] = towerEdge(top);
  const [l2, r2] = towerEdge(bottom);
  return s('polygon', { class: 'lh-stripe', points: `${l1},${top} ${r1},${top} ${r2},${bottom} ${l2},${bottom}` });
}

/** A wave line wider than the picture; sliding it one wavelength (40) loops without a seam. */
function wave(y, className) {
  let d = `M-40 ${y} q10 -4 20 0`;
  for (let x = -20; x < 200; x += 20) d += ' t20 0';
  return s('path', { class: `lh-wave ${className}`, d });
}

export function lighthouse() {
  const [x, y] = LAMP;
  return s('svg', { class: 'lighthouse', viewBox: '0 0 160 120', width: 160, height: 120, 'aria-hidden': 'true', focusable: 'false' },
    s('defs', {},
      s('linearGradient', { id: 'lh-beam-fade', x1: '0', x2: '1', y1: '0', y2: '0' },
        s('stop', { offset: '0', class: 'lh-beam-start' }),
        s('stop', { offset: '1', class: 'lh-beam-end' }))),
    // The beam points right; flipping it to the left and back reads as the light going round.
    s('polygon', { class: 'lh-beam', points: `${x},${y - 3} 158,14 158,58 ${x},${y + 3}`, fill: 'url(#lh-beam-fade)' }),
    s('path', { class: 'lh-rock', d: 'M54 98 H106 L114 106 H46 Z' }),
    s('polygon', { class: 'lh-tower', points: TOWER }),
    band(56, 66),
    band(76, 86),
    s('polygon', { class: 'lh-outline', points: TOWER }),
    s('path', { class: 'lh-door', d: 'M77 98 V91 a3 3 0 0 1 6 0 V98 Z' }),
    s('rect', { class: 'lh-metal', x: 65, y: 43, width: 30, height: 3.5, rx: 1 }),
    s('rect', { class: 'lh-glass', x: 72, y: 29, width: 16, height: 14, rx: 1.5 }),
    s('circle', { class: 'lh-glow', cx: x, cy: y, r: 8 }),
    s('circle', { class: 'lh-lamp', cx: x, cy: y, r: 3.2 }),
    s('polygon', { class: 'lh-roof', points: '69,29 91,29 80,19' }),
    s('circle', { class: 'lh-metal', cx: 80, cy: 18, r: 1.6 }),
    wave(110, 'near'),
    wave(116, 'far'));
}
