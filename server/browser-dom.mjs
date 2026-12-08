// browser-dom — loads a page in a real headless Chromium-based browser and returns what it shows once a marker has appeared.
// Drives the browser over its debugging socket, so a page that keeps a server-sent event stream open still answers.
//
//   findBrowser()                      -> path of Edge or Chrome on this machine, or undefined
//   freePort()                         -> an unused local port
//   renderPage(browser, url, opts)     -> { html, text } as soon as `until` is in the page's HTML, else the last read
//     opts.until      text that must appear in the HTML
//     opts.beforeLoad script run before the page's own scripts (for example, to set localStorage)
//     opts.actions    scripts run once `until` has appeared; the page is read again 400 ms after the last
//     opts.limitMs    the longest wait
//     opts.shot       a path; a PNG of the page (1280 x 900) is written there after the last read
//   renderedHtml(browser, url, opts)   -> renderPage(...).html

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BROWSERS = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/google-chrome', '/usr/bin/chromium'];
const POLL_MS = 250;
const SETTLE_MS = 400;
const VIEW_WIDTH = 1280;
const VIEW_HEIGHT = 900;
const DEFAULT_LIMIT_MS = 45000;
const READ_HTML = 'document.documentElement.outerHTML';
const READ_TEXT = 'document.body ? document.body.innerText : ""';

export const findBrowser = () => BROWSERS.find(existsSync);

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
  const evaluate = async (expression) => (await send('Runtime.evaluate', { expression }))?.result?.value ?? '';
  return { send, evaluate };
}

export async function renderPage(browser, url, { until, beforeLoad, actions = [], limitMs = DEFAULT_LIMIT_MS, shot } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'kit-browser-'));
  const debugPort = await freePort();
  const child = spawn(browser, ['--headless=new', '--disable-gpu', '--no-first-run', `--user-data-dir=${profile}`, `--remote-debugging-port=${debugPort}`, 'about:blank'], { windowsHide: true, stdio: 'ignore' });
  const deadline = Date.now() + limitMs;
  let html = '';
  let text = '';
  try {
    const socket = new WebSocket(await pageSocket(debugPort, deadline));
    await new Promise((resolve, reject) => { socket.addEventListener('open', resolve); socket.addEventListener('error', reject); });
    const { send, evaluate } = session(socket);
    await send('Page.enable');
    await send('Emulation.setDeviceMetricsOverride', { width: VIEW_WIDTH, height: VIEW_HEIGHT, deviceScaleFactor: 1, mobile: false });
    if (beforeLoad) await send('Page.addScriptToEvaluateOnNewDocument', { source: beforeLoad });
    await send('Page.navigate', { url });
    const read = async () => { html = await evaluate(READ_HTML); text = await evaluate(READ_TEXT); };
    while (Date.now() < deadline && !(until && html.includes(until))) {
      await pause(POLL_MS);
      await read();
    }
    if (actions.length && html.includes(until)) {
      for (const action of actions) { await evaluate(action); await pause(SETTLE_MS); }
      await read();
    }
    if (shot) writeFileSync(shot, Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    socket.close();
  } finally {
    stopTree(child);
    await pause(POLL_MS);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: POLL_MS });
    } catch { /* a browser process may still hold its scratch profile; the temp folder is cleared later */ }
  }
  return { html, text };
}

export const renderedHtml = async (browser, url, opts) => (await renderPage(browser, url, opts)).html;
