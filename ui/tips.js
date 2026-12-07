// Tooltips for anything with `data-tip` (h() turns a `title` into one). They show after a short
// wait on hover, at once when moving between tips, on keyboard focus, and above dialogs (the
// popover top layer). Escape, a click, scrolling or leaving the window hides them.
// `data-tip-narrow` shows one only while the window is narrow (the sidebar's icon rail);
// `data-tip-side="right"` puts it beside the element instead of below.

const WAIT_MS = 500;
const WARM_MS = 800;
const GAP = 6;
const EDGE = 8;

const narrow = matchMedia('(max-width: 1199px)');
let tipEl = null;
let target = null;
let timer = null;
let warmUntil = 0;

function element() {
  if (tipEl) return tipEl;
  tipEl = document.createElement('div');
  tipEl.className = 'tip';
  tipEl.setAttribute('aria-hidden', 'true'); // screen readers get it from the element itself
  if ('popover' in HTMLElement.prototype) tipEl.popover = 'manual';
  document.body.append(tipEl);
  return tipEl;
}

function tipOf(node) {
  const el = node?.closest?.('[data-tip]');
  if (!el || el.disabled) return null;
  if (el.hasAttribute('data-tip-narrow') && !narrow.matches) return null;
  const text = el.getAttribute('data-tip');
  if (!text?.trim()) return null;
  // A title that only repeats the words on screen is for when they're cut short.
  if (text.trim() === el.textContent.trim() && el.scrollWidth <= el.clientWidth + 1) return null;
  return el;
}

function place(el) {
  const tip = element();
  tip.textContent = el.getAttribute('data-tip');
  tip.classList.remove('shown');
  if (tip.popover && !tip.matches(':popover-open')) tip.showPopover();
  tip.style.left = '0px';
  tip.style.top = '0px';
  tip.classList.add('measuring');
  const r = el.getBoundingClientRect();
  const w = tip.offsetWidth;
  const ht = tip.offsetHeight;
  let top;
  let left;
  if (el.getAttribute('data-tip-side') === 'right') {
    // Beside it, as for the sidebar's icons.
    top = Math.min(Math.max(EDGE, r.top + r.height / 2 - ht / 2), window.innerHeight - ht - EDGE);
    left = Math.min(r.right + GAP + 2, window.innerWidth - w - EDGE);
  } else {
    top = r.bottom + GAP;
    if (top + ht > window.innerHeight - EDGE) top = Math.max(EDGE, r.top - GAP - ht);
    left = Math.min(Math.max(EDGE, r.left + r.width / 2 - w / 2), window.innerWidth - w - EDGE);
  }
  tip.style.left = `${Math.round(left)}px`;
  tip.style.top = `${Math.round(top)}px`;
  tip.classList.remove('measuring');
  tip.classList.add('shown');
}

function show(el, now = false) {
  clearTimeout(timer);
  target = el;
  const go = () => {
    if (!target?.isConnected) return hide();
    place(target);
    return undefined;
  };
  if (now || Date.now() < warmUntil) go();
  else timer = setTimeout(go, WAIT_MS);
}

export function hide() {
  clearTimeout(timer);
  if (target && tipEl?.classList.contains('shown')) warmUntil = Date.now() + WARM_MS;
  target = null;
  if (!tipEl) return;
  tipEl.classList.remove('shown');
  if (tipEl.popover && tipEl.matches(':popover-open')) tipEl.hidePopover();
}

export function setUpTips() {
  document.addEventListener('pointerover', (e) => {
    if (e.pointerType === 'touch') return;
    const el = tipOf(e.target);
    if (el === target) return;
    if (el) show(el);
    else hide();
  });
  // Out of the window altogether (nothing under the pointer any more).
  document.addEventListener('pointerout', (e) => {
    if (!e.relatedTarget) hide();
  });
  document.addEventListener('focusin', (e) => {
    const el = tipOf(e.target);
    if (el && el === e.target && el.matches(':focus-visible')) show(el);
  });
  document.addEventListener('focusout', (e) => {
    if (e.target === target) hide();
  });
  document.addEventListener('pointerdown', hide, true);
  document.addEventListener('keydown', (e) => {
    if (target && (e.key === 'Escape' || e.key === 'Enter' || e.key === ' ')) hide();
  }, true);
  document.addEventListener('scroll', hide, true);
  window.addEventListener('blur', hide);
  window.addEventListener('resize', hide);
}
