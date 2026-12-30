// browser-dom — loads a page in a real headless Chromium-based browser and returns what it shows once a marker has appeared.
// Drives the browser over its debugging socket, so a page that keeps a server-sent event stream open still answers.
//
//   findBrowser()                      -> path of the newest headless shell Playwright downloaded, or undefined: a build of
//                                         Chromium that has no window code (`npx playwright install chromium-headless-shell`)
//   freePort()                         -> an unused local port
//   renderPage(browser, url, opts)     -> { html, text, results, measured } as soon as `until` is in the page's HTML, else the last read
//     opts.until      text that must appear in the HTML
//     opts.beforeLoad script run before the page's own scripts (for example, to set localStorage)
//     opts.actions    run once `until` has appeared, the page is read again 400 ms after the last. A string is evaluated
//                     (promises awaited) and its value lands in `results[i]`; one that throws, or is still unsettled after
//                     limitMs, lands as { error }; { colorScheme } switches the emulated scheme (result null)
//     opts.limitMs    the longest wait for the page, and for each action
//     opts.shot       a path; a PNG of the page is written there after the last read
//     opts.width      viewport width, default 1280 (mobile emulation at 640 or less)
//     opts.height     viewport height, default 900
//     opts.colorScheme  'light' (default) or 'dark', pinned before navigation
//     opts.measure    expression evaluated after the actions and the last read; its value is `measured`
//   renderWidths(browser, url, widths, opts) -> [{ width, html, text, measured }], one browser and one navigation
//     the first width is set before navigation and the actions run at it; each width is then set, settled, read and measured;
//     an empty `widths` throws
//     opts: until, beforeLoad, actions, limitMs, height, colorScheme, measure as above
//   renderedHtml(browser, url, opts)   -> renderPage(...).html
//   Companions: page-actions.mjs (action expressions), layout-probe.mjs (measure expressions and assertions).

import { spawn } from 'node:child_process';
import { mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';

// Playwright's download folder on each system. The installed Edge lists its headless pages in Alt-Tab and leaves them there.
const DOWNLOADS = [process.env.PLAYWRIGHT_BROWSERS_PATH, process.env.LOCALAPPDATA && join(process.env.LOCALAPPDATA, 'ms-playwright'), join(homedir(), 'Library/Caches/ms-playwright'), join(homedir(), '.cache/ms-playwright')];
const SHELL_FOLDER = /^chromium_headless_shell-(\d+)$/;
const SHELL_PROGRAM = /^(?:chrome-headless-shell|headless_shell)(?:\.exe)?$/;
const POLL_MS = 250;
const SETTLE_MS = 400;
const VIEW_WIDTH = 1280;
const VIEW_HEIGHT = 900;
const MOBILE_MAX_WIDTH = 640;
const DEFAULT_LIMIT_MS = 45000;
const READ_HTML = 'document.documentElement.outerHTML';
const READ_TEXT = 'document.body ? document.body.innerText : ""';

const names = (folder) => { try { return readdirSync(folder); } catch { return []; } };

function shellIn(download) {
  const builds = names(download).filter((name) => SHELL_FOLDER.test(name)).sort((a, b) => SHELL_FOLDER.exec(b)[1] - SHELL_FOLDER.exec(a)[1]);
  for (const build of builds) {
    for (const folder of names(join(download, build))) {
      const program = names(join(download, build, folder)).find((name) => SHELL_PROGRAM.test(name));
      if (program) return join(download, build, folder, program);
    }
  }
  return undefined;
}

export const findBrowser = () => DOWNLOADS.filter(Boolean).map(shellIn).find(Boolean);

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function freePort() {
  const probe = http.createServer();
  await new Promise((resolve) => probe.listen(0, '127.0.0.1', resolve));
  const { port } = probe.address();
  await new Promise((resolve) => probe.close(resolve));
  return port;
}

const stopTree = (child) => (process.platform === 'win32' ? spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }) : child.kill());

async function pageSocket(debugPort, deadline) {
  while (Date.now() < deadline) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
      const page = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
      if (page) return page.webSocketDebuggerUrl;
    } catch { /* the browser is still starting */ }
    await pause(POLL_MS);
  }
  throw new Error('the browser never opened a page');
}

function session(socket) {
  let next = 0;
  const waiting = new Map();
  socket.addEventListener('message', (event) => {
    const reply = JSON.parse(String(event.data));
    waiting.get(reply.id)?.(reply.result);
    waiting.delete(reply.id);
  });
  const send = (method, params = {}) => new Promise((resolve) => {
    next += 1;
    waiting.set(next, resolve);
    socket.send(JSON.stringify({ id: next, method, params }));
  });
  const run = (expression) => send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  const evaluate = async (expression) => (await run(expression))?.result?.value ?? null;
  const attempt = async (expression) => {
    const reply = await run(expression);
    const thrown = reply?.exceptionDetails;
    if (thrown) return { error: thrown.exception?.description ?? thrown.text ?? 'the action threw' };
    return reply?.result?.value ?? null;
  };
  return { send, evaluate, attempt };
}

// attempt() or { error } when `ms` pass first, so an action that never settles cannot hold the run.
async function attemptWithin(attempt, expression, ms) {
  let timer;
  const cutOff = new Promise((resolve) => { timer = setTimeout(() => resolve({ error: `the action timed out after ${ms} ms` }), ms); });
  try {
    return await Promise.race([attempt(expression), cutOff]);
  } finally {
    clearTimeout(timer);
  }
}

const setView = (send, width, height) => send('Emulation.setDeviceMetricsOverride', { width, height, screenWidth: width, screenHeight: height, deviceScaleFactor: 1, mobile: width <= MOBILE_MAX_WIDTH });
const setScheme = (send, value) => send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value }] });

async function withPage(browser, limitMs, run) {
  const profile = mkdtempSync(join(tmpdir(), 'kit-browser-'));
  const debugPort = await freePort();
  const child = spawn(browser, ['--disable-gpu', '--no-first-run', `--user-data-dir=${profile}`, `--remote-debugging-port=${debugPort}`, 'about:blank'], { windowsHide: true, stdio: 'ignore' });
  const deadline = Date.now() + limitMs;
  try {
    const socket = new WebSocket(await pageSocket(debugPort, deadline));
    await new Promise((resolve, reject) => { socket.addEventListener('open', resolve); socket.addEventListener('error', reject); });
    const { send, evaluate, attempt } = session(socket);
    const read = async () => ({ html: (await evaluate(READ_HTML)) ?? '', text: (await evaluate(READ_TEXT)) ?? '' });
    try {
      return await run({ send, evaluate, attempt, read, deadline });
    } finally {
      socket.close();
    }
  } finally {
    stopTree(child);
    await pause(POLL_MS);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: POLL_MS });
    } catch { /* a browser process may still hold its scratch profile; the temp folder is cleared later */ }
  }
}

async function openPage({ send, evaluate, attempt, read, deadline }, url, { until, beforeLoad, actions, width, height, colorScheme, limitMs }) {
  await send('Page.enable');
  await setView(send, width, height);
  await setScheme(send, colorScheme);
  if (beforeLoad) await send('Page.addScriptToEvaluateOnNewDocument', { source: beforeLoad });
  await send('Page.navigate', { url });
  let seen = { html: '', text: '' };
  while (Date.now() < deadline && !(until && seen.html.includes(until))) {
    await pause(POLL_MS);
    seen = await read();
  }
  const results = [];
  if (actions.length && seen.html.includes(until)) {
    for (const action of actions) {
      if (typeof action === 'string') results.push(await attemptWithin(attempt, action, limitMs));
      else { await setScheme(send, action.colorScheme); results.push(null); }
      await pause(SETTLE_MS);
    }
    seen = await read();
  }
  return { ...seen, results };
}

export async function renderPage(browser, url, { until, beforeLoad, actions = [], limitMs = DEFAULT_LIMIT_MS, shot, width = VIEW_WIDTH, height = VIEW_HEIGHT, colorScheme = 'light', measure } = {}) {
  return withPage(browser, limitMs, async (ctx) => {
    const page = await openPage(ctx, url, { until, beforeLoad, actions, width, height, colorScheme, limitMs });
    const measured = measure ? await ctx.evaluate(measure) : undefined;
    if (shot) writeFileSync(shot, Buffer.from((await ctx.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    return { ...page, measured };
  });
}

export async function renderWidths(browser, url, widths, { until, beforeLoad, actions = [], limitMs = DEFAULT_LIMIT_MS, height = VIEW_HEIGHT, colorScheme = 'light', measure } = {}) {
  if (!widths?.length) throw new Error('renderWidths needs at least one width');
  return withPage(browser, limitMs, async (ctx) => {
    await openPage(ctx, url, { until, beforeLoad, actions, width: widths[0], height, colorScheme, limitMs });
    const out = [];
    for (const width of widths) {
      await setView(ctx.send, width, height);
      await pause(SETTLE_MS);
      const { html, text } = await ctx.read();
      out.push({ width, html, text, measured: measure ? await ctx.evaluate(measure) : undefined });
    }
    return out;
  });
}

export const renderedHtml = async (browser, url, opts) => (await renderPage(browser, url, opts)).html;
