// asked-page — the local page listing every recorded question and its answer, with no server (KIT-T1821).
// index.html is a fixed shell that renders and refreshes itself; data.js holds the records and is reloaded as a script every
// few seconds (a file:// page cannot fetch, but it can load a script). "New" marks are kept per answer in the browser.
//
//   pagePath(dir)     -> the page's fixed path, `<store>/index.html`
//   writePage(dir)    -> rewrites data.js (always) and index.html (when it differs); returns the page path

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readState, recordStatus } from './asked-store.mjs';

const REFRESH_MS = 6000;
export const pagePath = (dir) => join(dir, 'index.html');

const SHELL = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Questions you asked</title>
<style>
:root{color-scheme:light dark;--line:#8884;--dim:#888;--accent:#2b7cd6}
body{font:15px/1.5 system-ui,sans-serif;max-width:52rem;margin:0 auto;padding:1rem 1.2rem 3rem}
h1{font-size:1.3rem;margin:.2rem 0}h2{font-size:1rem;margin:1.6rem 0 .4rem;border-bottom:1px solid var(--line);padding-bottom:.2rem}
.note{color:var(--dim);font-size:.85rem}.bar{display:flex;gap:.6rem;align-items:center;margin:.6rem 0;flex-wrap:wrap}
.card{border:1px solid var(--line);border-radius:6px;padding:.6rem .8rem;margin:.5rem 0}.card.new{border-color:var(--accent);box-shadow:0 0 0 1px var(--accent)}
.words{font-weight:600;white-space:pre-wrap}.meta{color:var(--dim);font-size:.8rem;margin:.1rem 0 .3rem}
.answer{white-space:pre-wrap;margin:.3rem 0}.waiting .words{color:#c47a00}
.badge{background:var(--accent);color:#fff;border-radius:3px;font-size:.7rem;padding:0 .35rem;margin-right:.4rem}
details{margin:.3rem 0;color:var(--dim)}button,select{font:inherit}
</style></head><body>
<h1>Questions you asked</h1>
<div class="note">Every question you ask in any session lands here with its answer. This page is local; nothing leaves this machine.
Questions Claude asks you are different: they come as a questionnaire in the session and in each project's .ai/questions.</div>
<div class="bar"><label>Project <select id="project"></select></label><button id="seen">Mark all seen</button><span class="note" id="stamp"></span></div>
<div id="list"></div>
<script>
(function () {
  var SEEN_KEY = 'askedSeen', REFRESH = ${REFRESH_MS}, data = window.ASKED_DATA || { questions: [] };
  var seen = {}; try { seen = JSON.parse(localStorage.getItem(SEEN_KEY) || '{}'); } catch (e) {}
  var $ = function (id) { return document.getElementById(id); };
  function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text !== undefined) n.textContent = text; return n; }
  function when(iso) { return new Date(iso).toLocaleString(); }
  function latest(q) { return q.answers.length ? q.answers[q.answers.length - 1].at : ''; }
  function isNew(q) { return q.answers.length > 0 && seen[q.id] !== latest(q); }
  function save() { try { localStorage.setItem(SEEN_KEY, JSON.stringify(seen)); } catch (e) {} }
  function card(q, state) {
    var c = el('div', 'card ' + state + (isNew(q) ? ' new' : ''));
    c.appendChild(el('div', 'words', q.words));
    var meta = el('div', 'meta');
    if (isNew(q)) meta.appendChild(el('span', 'badge', 'NEW'));
    meta.appendChild(document.createTextNode(q.project + ' · asked ' + when(q.asked)));
    c.appendChild(meta);
    if (q.answers.length) {
      c.appendChild(el('div', 'answer', q.answers[q.answers.length - 1].text));
      if (q.answers.length > 1) {
        var d = el('details'); d.appendChild(el('summary', '', 'Earlier answers (' + (q.answers.length - 1) + ')'));
        q.answers.slice(0, -1).reverse().forEach(function (a) { d.appendChild(el('div', 'meta', when(a.at))); d.appendChild(el('div', 'answer', a.text)); });
        c.appendChild(d);
      }
    } else if (state === 'waiting') c.appendChild(el('div', 'meta', 'Waiting for an answer'));
    else if (q.dismissed) c.appendChild(el('div', 'meta', 'Not a question: ' + q.dismissed.reason));
    if (q.message && q.message !== q.words) { var m = el('details'); m.appendChild(el('summary', '', 'Your whole message')); m.appendChild(el('div', 'answer', q.message)); c.appendChild(m); }
    c.addEventListener('click', function () { if (q.answers.length) { seen[q.id] = latest(q); save(); render(); } });
    return c;
  }
  function section(title, items, state, host) {
    if (!items.length) return;
    host.appendChild(el('h2', '', title + ' (' + items.length + ')'));
    items.forEach(function (q) { host.appendChild(card(q, state)); });
  }
  function render() {
    var sel = $('project'), chosen = sel.value, projects = [];
    data.questions.forEach(function (q) { if (projects.indexOf(q.project) < 0) projects.push(q.project); });
    projects.sort(); sel.textContent = '';
    ['All projects'].concat(projects).forEach(function (p, i) { var o = el('option', '', p); o.value = i ? p : ''; sel.appendChild(o); });
    sel.value = projects.indexOf(chosen) >= 0 ? chosen : '';
    var qs = data.questions.filter(function (q) { return !sel.value || q.project === sel.value; });
    var by = function (status) { return qs.filter(function (q) { return q.status === status; }); };
    var host = $('list'); host.textContent = '';
    section('Waiting for an answer', by('open'), 'waiting', host);
    section('Answered, newest first', by('answered'), 'answered', host);
    section('Not questions', by('dismissed'), 'dismissed', host);
    if (!qs.length) host.appendChild(el('p', 'note', 'Nothing asked yet.'));
    var fresh = data.questions.filter(isNew).length, waiting = data.questions.filter(function (q) { return q.status === 'open'; }).length;
    document.title = (fresh || waiting ? '(' + waiting + ' waiting, ' + fresh + ' new) ' : '') + 'Questions you asked';
    $('stamp').textContent = 'updated ' + when(data.generatedAt || new Date().toISOString());
  }
  $('project').addEventListener('change', render);
  $('seen').addEventListener('click', function () { data.questions.forEach(function (q) { if (q.answers.length) seen[q.id] = latest(q); }); save(); render(); });
  function reload() {
    var s = document.createElement('script'); s.src = 'data.js?t=' + Date.now();
    s.onload = function () { data = window.ASKED_DATA || data; render(); s.remove(); };
    s.onerror = function () { s.remove(); };
    document.head.appendChild(s);
  }
  render(); setInterval(reload, REFRESH); reload();
}());
</script></body></html>
`;

function dataScript(dir) {
  const { records, seenUpTo } = readState(dir);
  const questions = records.map((r) => ({
    id: r.id, project: r.project, asked: r.asked, words: r.words, message: r.message,
    answers: r.answers, dismissed: r.dismissed, status: recordStatus(r),
  }));
  const body = JSON.stringify({ generatedAt: new Date().toISOString(), seenUpTo, questions }).replace(/</g, '\\u003c');
  return `window.ASKED_DATA = ${body};\n`;
}

export function writePage(dir) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'data.js'), dataScript(dir));
  const page = pagePath(dir);
  let current = '';
  try { current = readFileSync(page, 'utf8'); } catch { /* first write */ }
  if (current !== SHELL) writeFileSync(page, SHELL);
  return page;
}
