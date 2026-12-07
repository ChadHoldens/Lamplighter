// Redraws by changing the page to match a freshly built tree, instead of swapping the new tree in.
// Every element that's still there stays put, so focus, text selection, scroll positions, hover
// and CSS transitions all survive a redraw, and screen readers keep their place. The new tree's
// event handlers move onto the kept elements (see `dispatch` in dom.js).
//
// Children are matched by `data-key` or `id` when they have one (so cards that re-sort keep their
// elements), otherwise by position and tag.

import { dispatch } from './dom.js';

function keyOf(node) {
  if (node.nodeType !== 1) return null;
  return node.getAttribute('data-key') || node.getAttribute('id') || null;
}

function sameKind(a, b) {
  return a.nodeType === b.nodeType && a.nodeName === b.nodeName && keyOf(a) === keyOf(b);
}

/** Makes `from` (in the page) match `to` (just built) and returns whichever is in the page afterwards. */
export function morph(from, to) {
  if (!sameKind(from, to)) {
    from.replaceWith(to);
    return to;
  }
  update(from, to);
  return from;
}

function update(from, to) {
  if (from.nodeType !== 1) {
    if (from.nodeValue !== to.nodeValue) from.nodeValue = to.nodeValue;
    return;
  }
  for (const { name, value } of Array.from(to.attributes)) {
    if (from.getAttribute(name) === value) continue;
    // Styles go through the style object: the app's content security policy (style-src 'self')
    // drops a style attribute set with setAttribute, but not one set this way.
    if (name === 'style') from.style.cssText = to.style.cssText;
    else from.setAttribute(name, value);
  }
  for (const { name } of Array.from(from.attributes)) {
    if (!to.hasAttribute(name)) from.removeAttribute(name);
  }
  from.__on = to.__on;
  if (to.__on) for (const type of Object.keys(to.__on)) from.addEventListener(type, dispatch);
  updateChildren(from, to);
  // What the person may have changed, or a property the builder set: after the children, so a
  // select's options are there first. A field being typed in keeps what's in it.
  if (from instanceof HTMLInputElement || from instanceof HTMLTextAreaElement) {
    if (from !== document.activeElement && from.value !== to.value) from.value = to.value;
    if (from.type === 'checkbox' || from.type === 'radio') from.checked = to.checked;
  } else if (from instanceof HTMLOptionElement) {
    from.selected = to.selected;
  } else if (from instanceof HTMLDetailsElement) {
    from.open = to.open;
  }
}

function updateChildren(parent, toParent) {
  const keyed = new Map();
  for (let c = parent.firstChild; c; c = c.nextSibling) {
    const k = keyOf(c);
    if (k) keyed.set(k, c);
  }
  const wanted = new Set();
  for (let n = toParent.firstChild; n; n = n.nextSibling) {
    const k = keyOf(n);
    if (k) wanted.add(k);
  }
  let cur = parent.firstChild;
  for (let next = toParent.firstChild; next; ) {
    const after = next.nextSibling; // `next` may move into the page below
    // Keyed nodes that are gone go first, so the ones after them stay put instead of each being
    // moved in front of them (a move loses focus and restarts transitions).
    while (cur && keyOf(cur) && !wanted.has(keyOf(cur))) {
      const gone = cur;
      cur = cur.nextSibling;
      gone.remove();
    }
    const k = keyOf(next);
    let match = null;
    if (k) {
      const old = keyed.get(k);
      if (old && sameKind(old, next)) {
        match = old;
        keyed.delete(k);
      }
    } else {
      // The next unkeyed node of the same kind, a few places on at most; unkeyed ones skipped are gone.
      let c = cur;
      for (let i = 0; c && i < 6; i++, c = c.nextSibling) {
        if (!keyOf(c) && sameKind(c, next)) {
          match = c;
          break;
        }
      }
      while (match && cur !== match) {
        const skipped = cur;
        cur = cur.nextSibling;
        if (!keyOf(skipped)) skipped.remove();
      }
    }
    if (match) {
      if (match === cur) cur = cur.nextSibling;
      else parent.insertBefore(match, cur);
      update(match, next);
    } else {
      parent.insertBefore(next, cur);
    }
    next = after;
  }
  while (cur) {
    const gone = cur;
    cur = cur.nextSibling;
    gone.remove();
  }
  for (const old of keyed.values()) {
    if (old.parentNode === parent) old.remove();
  }
}
