// asked-page — the old static question page, kept as a forwarder to the web UI's Questions section (KIT-D185), so a tab or a
// bookmark that still points at it lands on the live list. The tab's own refresh loads data.js as a script, which forwards too.
//
//   pagePath(dir)     -> the page's fixed path, `<store>/index.html`
//   writePage(dir)    -> writes index.html and data.js when they differ; returns the page path
//   questionsUrl(dir) -> the Questions section's address: the Vite page, else the resident server's lease address
//   questionsLine(dir) -> the one line for a session start and `/standup`, or '' when there is nothing to say

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { summaryLine } from './asked-store.mjs';
import { pageUrl } from './vite-dev.mjs';
import { webDir } from './web-ui.mjs';

export const pagePath = (dir) => join(dir, 'index.html');

export const questionsUrl = (dir) => pageUrl(webDir(dirname(dir)), '/questions');

/** The session-start and `/standup` line, pointing at the web UI. */
export const questionsLine = (dir) => summaryLine(dir, questionsUrl(dir));

const shell = (url) => `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Your questions moved</title>
<meta http-equiv="refresh" content="0; url=${url}"></head>
<body><p>Your questions and their answers are in the kit web UI: <a href="${url}">${url}</a></p>
<script>location.replace(${JSON.stringify(url)});</script></body></html>
`;

function writeIfChanged(file, text) {
  let current = '';
  try { current = readFileSync(file, 'utf8'); } catch { /* first write */ }
  if (current !== text) writeFileSync(file, text);
}

export function writePage(dir) {
  mkdirSync(dir, { recursive: true });
  const url = questionsUrl(dir);
  writeIfChanged(join(dir, 'data.js'), `location.replace(${JSON.stringify(url)});\n`);
  writeIfChanged(pagePath(dir), shell(url));
  return pagePath(dir);
}
