// layout-probe — page-side measurements for browser-dom `measure`, and Node-side assertions over their value.
//
//   layoutProbe(selectors)       -> expression: { viewport, viewportHeight, scrollWidth, boxes: { [selector]: [{ left, right, top, bottom, width, height, text }] } }
//                                   boxes cover visible elements only; viewport is the emulated device size, because a mobile
//                                   layout viewport widens to fit overflowing content and innerWidth would hide the overflow
//   assertNoOverflow(measured)   the page is no wider than the viewport
//   assertInside(measured, sel)  every box of `sel` lies within the viewport horizontally
//   assertMinSize(measured, sel, px)   every box of `sel` is at least px wide and px tall
//   amberOutside(allowed)        -> expression: visible elements showing amber (opaque or translucent, on the element or its
//                                   ::before / ::after) outside every `allowed` selector, as { tag, cls, text }
//   warmOutside(allowed)         -> expression: like amberOutside, but any warm hue (amber, orange, brown, cream; hue 20 to 52
//                                degrees, saturation 0.45 and up) in a colour, outline or shadow, so legacy amber such as
//                                #d97706 or #f59e0b is found too; red, green and blue stay quiet
//   AMBER_ALLOWED                the areas amber may appear in: the top bar, the Overview Waiting on you panel and the
//                                Waiting segment of the Overview summary bar

import assert from 'node:assert/strict';

export const AMBER_ALLOWED = ['.top', '.a-wait', '.band .pipe'];

const AMBER = String.raw`rgba?\(242, 169, 0\b`;
const WARM_HUE_MIN = 20;
const WARM_HUE_MAX = 52;
const WARM_SATURATION_MIN = 0.45;
const OPAQUE_MIN = 13;

export const layoutProbe = (selectors) => `(() => {
  const boxes = {};
  for (const selector of ${JSON.stringify(selectors)}) {
    boxes[selector] = [...document.querySelectorAll(selector)].filter((e) => e.getClientRects().length > 0).map((e) => {
      const r = e.getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width, height: r.height, text: (e.textContent || '').trim().slice(0, 60) };
    });
  }
  return { viewport: screen.width, viewportHeight: screen.height, scrollWidth: document.documentElement.scrollWidth, boxes };
})()`;

export const amberOutside = (allowed) => `(() => {
  const props = ['color', 'backgroundColor', 'borderTopColor', 'borderRightColor', 'borderBottomColor', 'borderLeftColor', 'boxShadow'];
  const amber = new RegExp(${JSON.stringify(AMBER)});
  const showsAmber = (s) => props.some((p) => amber.test(s[p]));
  const allowed = ${JSON.stringify(allowed)};
  return [...document.body.querySelectorAll('*')]
    .filter((e) => e.getClientRects().length > 0)
    .filter((e) => showsAmber(getComputedStyle(e)) || ['::before', '::after'].some((p) => { const s = getComputedStyle(e, p); return s.content !== 'none' && s.content !== 'normal' && showsAmber(s); }))
    .filter((e) => !allowed.some((selector) => e.closest(selector)))
    .map((e) => ({ tag: e.tagName.toLowerCase(), cls: String(e.className), text: (e.textContent || '').trim().slice(0, 60) }));
})()`;

// Colours are normalised through a canvas, so a color-mix() result reads the same as a hex one.
export const warmOutside = (allowed) => `(() => {
  const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const memo = new Map();
  const warm = (css) => {
    if (!memo.has(css)) {
      ctx.clearRect(0, 0, 1, 1); ctx.fillStyle = '#000'; ctx.fillStyle = css; ctx.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
      const max = Math.max(r, g, b) / 255, min = Math.min(r, g, b) / 255, l = (max + min) / 2, d = max - min;
      let hot = false;
      if (a >= ${OPAQUE_MIN} && d > 0 && l >= 0.08 && l <= 0.98) {
        const s = d / (1 - Math.abs(2 * l - 1));
        const h = max === r / 255 ? 60 * (((g - b) / 255 / d + 6) % 6) : max === g / 255 ? 60 * ((b - r) / 255 / d + 2) : 60 * ((r - g) / 255 / d + 4);
        hot = s >= ${WARM_SATURATION_MIN} && h >= ${WARM_HUE_MIN} && h <= ${WARM_HUE_MAX};
      }
      memo.set(css, hot);
    }
    return memo.get(css);
  };
  const colours = (s) => [s.color, s.backgroundColor, s.borderTopColor, s.borderRightColor, s.borderBottomColor, s.borderLeftColor, ...(s.outlineStyle === 'none' ? [] : [s.outlineColor]), ...(s.boxShadow.match(/(?:rgba?|color)\\([^)]*\\)/g) ?? [])];
  const shows = (s) => colours(s).some(warm);
  const allowed = ${JSON.stringify(allowed)};
  return [...document.body.querySelectorAll('*')]
    .filter((e) => e.getClientRects().length > 0)
    .filter((e) => shows(getComputedStyle(e)) || ['::before', '::after'].some((p) => { const s = getComputedStyle(e, p); return s.content !== 'none' && s.content !== 'normal' && shows(s); }))
    .filter((e) => !allowed.some((selector) => e.closest(selector)))
    .map((e) => ({ tag: e.tagName.toLowerCase(), cls: String(e.className), text: (e.textContent || '').trim().slice(0, 40) }));
})()`;

export function assertNoOverflow(measured) {
  assert.ok(measured.scrollWidth <= measured.viewport, `page is ${measured.scrollWidth}px wide in a ${measured.viewport}px viewport`);
}

export function assertInside(measured, selector) {
  const boxes = measured.boxes[selector] ?? [];
  assert.ok(boxes.length > 0, `no visible element matches ${selector}`);
  for (const box of boxes) {
    assert.ok(box.left >= 0 && box.right <= measured.viewport, `${selector} "${box.text}" spans ${box.left}..${box.right} in a ${measured.viewport}px viewport`);
  }
}

export function assertMinSize(measured, selector, px) {
  const boxes = measured.boxes[selector] ?? [];
  assert.ok(boxes.length > 0, `no visible element matches ${selector}`);
  for (const box of boxes) {
    assert.ok(box.width >= px && box.height >= px, `${selector} "${box.text}" is ${box.width}x${box.height}, under ${px}px`);
  }
}
