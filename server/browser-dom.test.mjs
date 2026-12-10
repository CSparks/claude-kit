// browser-dom helper: width, colour scheme, actions, measurements, drag and the amber probe, on data: pages (no server).
import assert from 'node:assert/strict';
import test from 'node:test';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, assertInside, assertMinSize, assertNoOverflow, layoutProbe, amberOutside, warmOutside } from './layout-probe.mjs';
import { click, dragTo, typeInto, waitForPath, waitForText } from './page-actions.mjs';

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

test('amberOutside also finds amber in ::before and ::after and translucent amber', { skip: !browser }, async () => {
  const body = page('<style>.pre::before{content:"x";color:rgb(242,169,0)}.tr{background:rgba(242,169,0,.4)}.ok .post::after{content:"y";color:rgb(242,169,0)}</style><div class=pre>p</div><div class=tr>t</div><div class=ok><div class=post>o</div></div><div class=plain>n</div>');
  const r = await renderPage(browser, body, { until: 'class="plain"', measure: amberOutside(['.ok']) });
  assert.deepEqual(r.measured.map((e) => e.text), ['p', 't']);
});

test('AMBER_ALLOWED allows the top bar, the Waiting on you panel and the summary bar, and nothing else', { skip: !browser }, async () => {
  const seg = 'style="display:block;width:9px;height:9px;background:rgb(242,169,0)"';
  const body = page(`<div class=top><i ${seg}></i></div><div class=a-wait><i ${seg}></i></div><div class=band><div class=pipe><i ${seg}></i></div><i class=stray ${seg}></i></div><div class=other style="color:rgb(242,169,0)">out</div>`);
  const r = await renderPage(browser, body, { until: 'class="other"', measure: amberOutside(AMBER_ALLOWED) });
  assert.deepEqual(r.measured.map((e) => e.cls).sort(), ['other', 'stray']);
});

test('warmOutside finds any warm hue outside the allowed areas and stays quiet on blue, green and red', { skip: !browser }, async () => {
  const swatch = (cls, css) => `<div class="${cls}" style="${css}">${cls}</div>`;
  const body = page([
    swatch('legacy', 'color:%23d97706'), swatch('amber', 'background:%23f59e0b'), swatch('edge', 'border:2px solid %23b45309'), swatch('shadow', 'box-shadow:0 0 0 2px %23f59e0b'),
    swatch('blue', 'color:%232d6bff'), swatch('green', 'color:%232e9c6d'), swatch('red', 'color:%23d8453b'), swatch('grey', 'color:%23566474'),
    `<div class=top>${swatch('barlamp', 'background:%23f2a900')}</div>`,
  ].join(''));
  const r = await renderPage(browser, body, { until: 'class="grey"', measure: warmOutside(AMBER_ALLOWED) });
  assert.deepEqual(r.measured.map((e) => e.cls).sort(), ['amber', 'edge', 'legacy', 'shadow']);
});

test('an action that throws is recorded as an error and the next action still runs', { skip: !browser }, async () => {
  const r = await renderPage(browser, PAGE, { until: 'id="m"', actions: ['throw new Error("boom")', click('#absent'), 'Promise.reject(new Error("late"))', '1 + 1'] });
  assert.match(r.results[0].error, /boom/);
  assert.ok(r.results[1].error, 'a click on a missing element is an error');
  assert.match(r.results[2].error, /late/);
  assert.equal(r.results[3], 2);
});

test('an action that never settles is cut off at the time limit and the next action still runs', { skip: !browser }, async () => {
  const r = await renderPage(browser, PAGE, { until: 'id="m"', limitMs: 6000, actions: ['new Promise(() => {})', '3'] });
  assert.match(r.results[0].error, /timed out/);
  assert.equal(r.results[1], 3);
});

test('renderWidths with no widths throws', async () => {
  await assert.rejects(renderWidths(browser, PAGE, []), /at least one width/);
});

test('waitForPath is true on the current path and false when the path never comes', { skip: !browser }, async () => {
  const here = (await renderPage(browser, PAGE, { until: 'id="m"', measure: 'location.pathname' })).measured;
  const r = await renderPage(browser, PAGE, { until: 'id="m"', actions: [waitForPath(here, 2000), waitForPath('/never', 200)] });
  assert.deepEqual(r.results, [true, false]);
});

test('typeInto and waitForText drive an input and read the page', { skip: !browser }, async () => {
  const body = page(`<input id=i><div id=echo></div><script>i.oninput = () => { echo.textContent = 'got ' + i.value; };</script>`);
  const r = await renderPage(browser, body, { until: 'id="i"', actions: [typeInto('#i', 'hello'), waitForText('got hello', 2000), waitForText('never shown', 200)] });
  assert.deepEqual(r.results.slice(1), [true, false]);
});
