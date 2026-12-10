// browser-dom helper: width, colour scheme, actions, measurements, drag and the amber probe, on data: pages (no server).
import assert from 'node:assert/strict';
import test from 'node:test';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { assertInside, assertMinSize, assertNoOverflow, layoutProbe, amberOutside } from './layout-probe.mjs';
import { dragTo, typeInto, waitForText } from './page-actions.mjs';

const browser = findBrowser();
const page = (body) => `data:text/html,<meta name="viewport" content="width=device-width, initial-scale=1.0">${body}`;
const PAGE = page('<div id=m>m</div>');
const WIDE_PAGE = page('<div id=w style="width:600px;height:50px;background:%23ccc">w</div>');
const DRAG_PAGE = page(`<div id=a draggable=true>a</div><div id=b>b</div><div id=out></div><script>
a.ondragstart = (e) => e.dataTransfer.setData('text/plain', 'a-data');
b.ondragover = (e) => e.preventDefault();
b.ondrop = (e) => { e.preventDefault(); out.textContent = e.dataTransfer.getData('text/plain'); };
</script>`);
const AMBER_PAGE = page('<div class=ok><span style="color:rgb(242,169,0)">ok</span></div><div id=x style="color:rgb(242,169,0)">x</div>');

test('renderPage sets the width and returns what measure computes', { skip: !browser }, async () => {
  const { measured } = await renderPage(browser, PAGE, { until: 'id="m"', width: 390, measure: 'innerWidth' });
  assert.equal(measured, 390);
});

test('an action can wait and return a value', { skip: !browser }, async () => {
  const r = await renderPage(browser, PAGE, { until: 'id="m"', actions: ['new Promise((r) => setTimeout(() => r(7), 50))'] });
  assert.deepEqual(r.results, [7]);
});

test('renderWidths measures one page at each width in one browser', { skip: !browser }, async () => {
  const out = await renderWidths(browser, WIDE_PAGE, [390, 1500], { until: 'id="w"', measure: layoutProbe(['#w']) });
  assert.deepEqual(out.map((o) => o.measured.viewport), [390, 1500]);
  assert.throws(() => assertNoOverflow(out[0].measured));
  assertNoOverflow(out[1].measured);
  assert.throws(() => assertInside(out[0].measured, '#w'));
  assertInside(out[1].measured, '#w');
  assertMinSize(out[1].measured, '#w', 44);
  assert.throws(() => assertMinSize(out[1].measured, '#w', 700));
});

test('dragTo delivers a drop with the dragged data', { skip: !browser }, async () => {
  const r = await renderPage(browser, DRAG_PAGE, { until: 'id="b"', actions: [dragTo('#a', '#b')], measure: "document.getElementById('out').textContent" });
  assert.equal(r.measured, 'a-data');
});

test('colorScheme pins the media query and an object action flips it mid-page', { skip: !browser }, async () => {
  const dark = "matchMedia('(prefers-color-scheme: dark)').matches";
  const r = await renderPage(browser, PAGE, { until: 'id="m"', colorScheme: 'dark', actions: [dark, { colorScheme: 'light' }, dark] });
  assert.deepEqual(r.results, [true, null, false]);
});

test('amberOutside lists amber outside the allowed areas only', { skip: !browser }, async () => {
  const r = await renderPage(browser, AMBER_PAGE, { until: 'id="x"', measure: amberOutside(['.ok']) });
  assert.deepEqual(r.measured.map((e) => e.text), ['x']);
});

test('typeInto and waitForText drive an input and read the page', { skip: !browser }, async () => {
  const body = page(`<input id=i><div id=echo></div><script>i.oninput = () => { echo.textContent = 'got ' + i.value; };</script>`);
  const r = await renderPage(browser, body, { until: 'id="i"', actions: [typeInto('#i', 'hello'), waitForText('got hello', 2000), waitForText('never shown', 200)] });
  assert.deepEqual(r.results.slice(1), [true, false]);
});
