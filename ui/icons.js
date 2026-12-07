// Stroke icons drawn in currentColor, so CSS decides their colour.
import { s } from './dom.js';

const ICONS = {
  lighthouse: [['path', { d: 'M9 21l1.2-11h3.6L15 21z' }], ['path', { d: 'M8 21h8' }], ['path', { d: 'M10 10h4V7h-4z' }], ['path', { d: 'M12 4v3' }], ['path', { d: 'M4 7l4 1M20 7l-4 1' }]],
  grid: [['rect', { x: 4, y: 4, width: 6, height: 6, rx: 1 }], ['rect', { x: 14, y: 4, width: 6, height: 6, rx: 1 }], ['rect', { x: 4, y: 14, width: 6, height: 6, rx: 1 }], ['rect', { x: 14, y: 14, width: 6, height: 6, rx: 1 }]],
  rows: [['rect', { x: 4, y: 4.5, width: 16, height: 6, rx: 1.5 }], ['rect', { x: 4, y: 13.5, width: 16, height: 6, rx: 1.5 }]],
  globe: [['circle', { cx: 12, cy: 12, r: 9 }], ['path', { d: 'M3 12h18' }], ['path', { d: 'M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9s1.3-6.4 3.8-9z' }]],
  layers: [['path', { d: 'M12 2.5l9 5-9 5-9-5z' }], ['path', { d: 'M3 12l9 5 9-5' }], ['path', { d: 'M3 16.5l9 5 9-5' }]],
  database: [['ellipse', { cx: 12, cy: 6, rx: 8, ry: 3 }], ['path', { d: 'M4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6' }], ['path', { d: 'M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3' }]],
  bolt: [['path', { d: 'M13 3L5 14h6l-1 7 8-11h-6z' }]],
  bell: [['path', { d: 'M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15z' }], ['path', { d: 'M10 20.5a2 2 0 0 0 4 0' }]],
  bellOff: [['path', { d: 'M8.6 5.9A6 6 0 0 1 18 11v4.5M17 18H4.5L6 16v-5c0-.9.2-1.8.6-2.6' }], ['path', { d: 'M10 20.5a2 2 0 0 0 4 0' }], ['path', { d: 'M3.5 3.5l17 17' }]],
  flow: [['rect', { x: 3, y: 3, width: 7, height: 7, rx: 1.5 }], ['rect', { x: 14, y: 14, width: 7, height: 7, rx: 1.5 }], ['path', { d: 'M10 6.5h4a3.5 3.5 0 0 1 3.5 3.5v4' }]],
  factory: [['path', { d: 'M3 21V11l6 3.5V11l6 3.5V5h6v16z' }], ['path', { d: 'M7 17h2M12 17h2M17 17h1' }]],
  vault: [['rect', { x: 3, y: 4, width: 18, height: 16, rx: 2.5 }], ['circle', { cx: 12, cy: 11, r: 3 }], ['path', { d: 'M12 14v3' }]],
  certificate: [['rect', { x: 3, y: 4, width: 18, height: 12, rx: 2 }], ['path', { d: 'M7 8h10M7 11.5h5' }], ['circle', { cx: 16.5, cy: 16.5, r: 2.5 }], ['path', { d: 'M15 18.5l-.5 3.5 2-1 2 1-.5-3.5' }]],
  server: [['rect', { x: 3, y: 4, width: 18, height: 7, rx: 1.5 }], ['rect', { x: 3, y: 13, width: 18, height: 7, rx: 1.5 }], ['path', { d: 'M7 7.5h.01M7 16.5h.01' }]],
  cloud: [['path', { d: 'M7 19h10.5a4.5 4.5 0 0 0 .4-8.98A6.5 6.5 0 0 0 5.4 9.6 4.75 4.75 0 0 0 7 19z' }]],
  cloudCheck: [['path', { d: 'M7 19h10.5a4.5 4.5 0 0 0 .4-8.98A6.5 6.5 0 0 0 5.4 9.6 4.75 4.75 0 0 0 7 19z' }], ['path', { d: 'M9.5 14l2 2 3.5-4' }]],
  cloudOff: [['path', { d: 'M7 19h10.5a4.5 4.5 0 0 0 .4-8.98A6.5 6.5 0 0 0 5.4 9.6 4.75 4.75 0 0 0 7 19z' }], ['path', { d: 'M10 11l4 4M14 11l-4 4' }]],
  search: [['circle', { cx: 11, cy: 11, r: 6.5 }], ['path', { d: 'M20 20l-4.2-4.2' }]],
  stethoscope: [['path', { d: 'M5 3v5a4 4 0 0 0 8 0V3' }], ['path', { d: 'M9 12v2.5a5.5 5.5 0 0 0 11 0V12' }], ['circle', { cx: 20, cy: 10, r: 2 }]],
  external: [['path', { d: 'M7 17L17 7' }], ['path', { d: 'M8 7h9v9' }]],
  terminal: [['path', { d: 'M4 6l5 5-5 5' }], ['path', { d: 'M12 18h8' }]],
  metrics: [['path', { d: 'M5 20V11M11 20V5M17 20v-7' }], ['path', { d: 'M3 20h18' }]],
  portal: [['path', { d: 'M14 4h6v6' }], ['path', { d: 'M20 4l-9 9' }], ['path', { d: 'M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5' }]],
  check: [['path', { d: 'M5 12.5l4.5 4.5L19 7.5' }]],
  copy: [['rect', { x: 9, y: 9, width: 11, height: 11, rx: 2 }], ['path', { d: 'M15 9V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h3' }]],
  sun: [['circle', { cx: 12, cy: 12, r: 4 }], ['path', { d: 'M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4' }]],
  moon: [['path', { d: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z' }]],
  contrast: [['circle', { cx: 12, cy: 12, r: 9 }], ['path', { d: 'M12 3a9 9 0 0 1 0 18z', fill: 'currentColor' }]],
  upCircle: [['circle', { cx: 12, cy: 12, r: 9 }], ['path', { d: 'M12 16V8M8.5 11.5L12 8l3.5 3.5' }]],
  refresh: [['path', { d: 'M4 12a8 8 0 0 1 13.7-5.6L20 9' }], ['path', { d: 'M20 4v5h-5' }], ['path', { d: 'M20 12a8 8 0 0 1-13.7 5.6L4 15' }], ['path', { d: 'M4 20v-5h5' }]],
  power: [['path', { d: 'M12 3v8' }], ['path', { d: 'M6.3 6.8a8 8 0 1 0 11.4 0' }]],
  wordpress: [['circle', { cx: 12, cy: 12, r: 9 }], ['path', { d: 'M6.5 8.5l3 8 2.5-6 2.5 6 3-8' }]],
  wrench: [['path', { d: 'M14.5 6.5a4 4 0 0 0 5 5L12 19a2.1 2.1 0 0 1-3-3l7.5-7.5' }], ['path', { d: 'M14.5 6.5L17 4' }]],
  logs: [['path', { d: 'M5 5h14M5 9.5h14M5 14h8' }], ['circle', { cx: 16.5, cy: 17, r: 2.8 }], ['path', { d: 'M18.6 19.1L21 21.5' }]],
  close: [['path', { d: 'M6 6l12 12M18 6L6 18' }]],
  more: [['circle', { cx: 5.5, cy: 12, r: 1.4, fill: 'currentColor', stroke: 'none' }], ['circle', { cx: 12, cy: 12, r: 1.4, fill: 'currentColor', stroke: 'none' }], ['circle', { cx: 18.5, cy: 12, r: 1.4, fill: 'currentColor', stroke: 'none' }]],
  chevronDown: [['path', { d: 'M6 9l6 6 6-6' }]],
  folder: [['path', { d: 'M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z' }]],
  restart: [['path', { d: 'M20 12a8 8 0 1 1-2.34-5.66' }], ['path', { d: 'M20 4v5h-5' }]],
  stop: [['rect', { x: 6, y: 6, width: 12, height: 12, rx: 2 }]],
  play: [['path', { d: 'M7 5l12 7-12 7z' }]],
  pencil: [['path', { d: 'M4 20h4L19 9l-4-4L4 16z' }], ['path', { d: 'M13.5 6.5l4 4' }]],
  key: [['circle', { cx: 8, cy: 15, r: 4 }], ['path', { d: 'M11 12l9-9M17 6l3 3M14.5 8.5l2 2' }]],
  lock: [['rect', { x: 5, y: 11, width: 14, height: 10, rx: 2 }], ['path', { d: 'M8 11V7.5a4 4 0 0 1 8 0V11' }], ['path', { d: 'M12 15v2' }]],
  idCard: [['rect', { x: 3, y: 5, width: 18, height: 14, rx: 2 }], ['circle', { cx: 9, cy: 11, r: 2.2 }], ['path', { d: 'M5.8 16.5a3.5 3.5 0 0 1 6.4 0M14.5 10h4M14.5 13.5h3' }]],
  alert: [['path', { d: 'M12 3.5l9.5 16.5h-19z' }], ['path', { d: 'M12 10v4.5M12 17.5h.01' }]],
  box: [['path', { d: 'M12 2.8l8.5 4.7v9L12 21.2l-8.5-4.7v-9z' }], ['path', { d: 'M3.5 7.5L12 12l8.5-4.5M12 12v9.2' }]],
  eye: [['path', { d: 'M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z' }], ['circle', { cx: 12, cy: 12, r: 3 }]],
  sliders: [['path', { d: 'M4 7h9M17 7h3M4 17h3M11 17h9' }], ['circle', { cx: 15, cy: 7, r: 2 }], ['circle', { cx: 9, cy: 17, r: 2 }]],
  plus: [['path', { d: 'M12 5v14M5 12h14' }]],
  settings: [
    ['path', { d: 'M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z' }],
    ['circle', { cx: 12, cy: 12, r: 3 }],
  ],
};

const GLYPHS = {
  appService: 'globe',
  functionApp: 'bolt',
  appServicePlan: 'layers',
  sqlManagedInstance: 'database',
  logicApp: 'flow',
  dataFactory: 'factory',
  keyVault: 'vault',
  certificate: 'certificate',
  appRegistration: 'idCard',
  other: 'box',
};

export function icon(name, size = 16, strokeWidth = 2) {
  const parts = ICONS[name] ?? [];
  return s(
    'svg',
    { width: size, height: size, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', 'stroke-width': strokeWidth, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true', focusable: 'false' },
    parts.map(([tag, attrs]) => s(tag, attrs)),
  );
}

export function kindIcon(kind, size = 16, strokeWidth = 2) {
  return icon(GLYPHS[kind] ?? 'globe', size, strokeWidth);
}
