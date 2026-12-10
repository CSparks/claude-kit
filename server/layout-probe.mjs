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
//   AMBER_ALLOWED                the areas amber may appear in: the top bar, the Overview Waiting on you panel and the
//                                Waiting segment of the Overview summary bar

import assert from 'node:assert/strict';

export const AMBER_ALLOWED = ['.top', '.a-wait', '.band .pipe'];

const AMBER = String.raw`rgba?\(242, 169, 0\b`;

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
