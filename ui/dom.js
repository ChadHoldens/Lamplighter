// Tiny DOM builders. Text always goes in as text nodes and attributes through setAttribute,
// so nothing from Azure is ever parsed as HTML (no innerHTML anywhere in the app).

const SVG_NS = 'http://www.w3.org/2000/svg';

function append(el, children) {
  for (const child of children.flat(Infinity)) {
    if (child == null || child === false) continue;
    el.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
}

/**
 * The one listener each element has per event type. The handler itself is kept on the element
 * (`__on`), so a redraw can hand a kept element the new tree's handler (see morph.js).
 */
export function dispatch(e) {
  const fn = this.__on?.[e.type];
  if (fn) return fn.call(this, e);
  return undefined;
}

/** h('button', { class: 'x', onClick: fn, 'aria-label': 'Close' }, 'text', otherNode) */
export function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props ?? {})) {
    if (value == null || value === false) continue;
    if (key === 'class') el.className = value;
    else if (key === 'style') Object.assign(el.style, value);
    else if (key === 'value') el.value = value;
    else if (key.startsWith('on') && typeof value === 'function') {
      const type = key.slice(2).toLowerCase();
      (el.__on ??= {})[type] = value;
      el.addEventListener(type, dispatch);
    }
    // A title becomes Lamplighter's own tooltip (tips.js): it shows sooner, on keyboard focus
    // too, above dialogs, and in the app's own look.
    else if (key === 'title' && tag !== 'option') el.setAttribute('data-tip', String(value));
    else el.setAttribute(key, value === true ? '' : String(value));
  }
  append(el, children);
  const tip = el.getAttribute('data-tip');
  if (tip != null) {
    // A disabled control gets no pointer events, so it keeps the system's tooltip.
    if (el.disabled) el.setAttribute('title', tip);
    // What a title told screen readers, they're still told.
    const name = el.getAttribute('aria-label') ?? el.textContent.trim();
    if (!name && !el.hasAttribute('aria-labelledby')) el.setAttribute('aria-label', tip);
    else if (name !== tip && !el.hasAttribute('aria-describedby')) el.setAttribute('aria-description', tip);
  }
  return el;
}

/** The same for SVG elements. */
export function s(tag, attrs = {}, ...children) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attrs ?? {})) {
    if (value == null || value === false) continue;
    el.setAttribute(key, String(value));
  }
  append(el, children);
  return el;
}
