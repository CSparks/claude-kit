// browser-dom — loads a page in a real headless Chromium-based browser and returns its rendered HTML once a marker has appeared.
// Drives the browser over its debugging socket, so a page that keeps a server-sent event stream open still answers.
//
//   findBrowser()                                    -> path of Edge or Chrome on this machine, or undefined
//   renderedHtml(browser, url, { until, limitMs })   -> the page's outerHTML as soon as it holds `until`, else the last HTML seen

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const BROWSERS = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/google-chrome', '/usr/bin/chromium'];
const POLL_MS = 250;
const DEFAULT_LIMIT_MS = 45000;
const READ_HTML = 'document.documentElement.outerHTML';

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

function evaluator(socket) {
  let next = 0;
  const waiting = new Map();
  socket.addEventListener('message', (event) => {
    const reply = JSON.parse(String(event.data));
    waiting.get(reply.id)?.(reply.result?.result?.value ?? '');
    waiting.delete(reply.id);
  });
  return (expression) => new Promise((resolve) => {
    next += 1;
    waiting.set(next, resolve);
    socket.send(JSON.stringify({ id: next, method: 'Runtime.evaluate', params: { expression } }));
  });
}

export async function renderedHtml(browser, url, { until, limitMs = DEFAULT_LIMIT_MS } = {}) {
  const profile = mkdtempSync(join(tmpdir(), 'kit-browser-'));
  const debugPort = await freePort();
  const child = spawn(browser, ['--headless=new', '--disable-gpu', '--no-first-run', `--user-data-dir=${profile}`, `--remote-debugging-port=${debugPort}`, url], { windowsHide: true, stdio: 'ignore' });
  const deadline = Date.now() + limitMs;
  let html = '';
  try {
    const socket = new WebSocket(await pageSocket(debugPort, deadline));
    await new Promise((resolve, reject) => { socket.addEventListener('open', resolve); socket.addEventListener('error', reject); });
    const evaluate = evaluator(socket);
    while (Date.now() < deadline && !(until && html.includes(until))) {
      await pause(POLL_MS);
      html = await evaluate(READ_HTML);
    }
    socket.close();
  } finally {
    stopTree(child);
    await pause(POLL_MS);
    try {
      rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: POLL_MS });
    } catch { /* a browser process may still hold its scratch profile; the temp folder is cleared later */ }
  }
  return html;
}
