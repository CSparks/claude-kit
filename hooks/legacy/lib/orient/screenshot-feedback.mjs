// screenshot-feedback.mjs — where the maintainer's F12 screenshot feedback lies in a rapid-game project, and the newest notes
// in it (KIT-T2202). The F12 tool writes `<shot>.png` with a `<shot>.png.json` sidecar holding the written `note`. Nothing
// on disk marks a shot handled, so the list is the newest noted ones by time. Sidecars are stat'ed; only the newest are read.
//
//   screenshotFeedbackLines(root, { read }) -> the block's lines; [] for a project without rapid-game and without the folder

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { consumesFramework } from '../../../lib/framework-scope.mjs';
import { clip } from './common.mjs';

const INTAKE = 'target/shots/specimens';
const SIDECAR = '.png.json';
const NOTED_SHOWN = 5;
const SIDECARS_READ_MAX = 40;
const NOTE_MAX = 110;
const STAMP = /(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})\d{2}Z/;

function sidecars(dir) {
  if (!existsSync(dir)) return [];
  const found = [];
  for (const name of readdirSync(dir)) {
    if (!name.endsWith(SIDECAR)) continue;
    const stat = statSync(join(dir, name), { throwIfNoEntry: false });
    if (stat) found.push({ name, at: stat.mtimeMs });
  }
  return found.sort((a, b) => b.at - a.at);
}

function when({ name, at }) {
  const stamped = STAMP.exec(name);
  const [, year, month, day, hour, minute] = stamped || STAMP.exec(new Date(at).toISOString().replace(/[-:]|\.\d+/g, ''));
  return `${year}-${month}-${day} ${hour}:${minute}Z`;
}

/** The note of one sidecar on one line, '' when it has none or cannot be read. */
function noteOf(file, read) {
  try {
    const { note } = JSON.parse(read(file, 'utf8').replace(/^\uFEFF/, ''));
    return typeof note === 'string' ? note.replace(/\s+/g, ' ').trim() : '';
  } catch {
    return '';
  }
}

function notedLines(dir, shots, read) {
  const lines = [];
  for (const shot of shots.slice(0, SIDECARS_READ_MAX)) {
    const note = noteOf(join(dir, shot.name), read);
    if (note) lines.push(`  ${when(shot)} ${shot.name.slice(0, -'.json'.length)} — ${clip(note, NOTE_MAX)}`);
    if (lines.length === NOTED_SHOWN) break;
  }
  return lines;
}

export function screenshotFeedbackLines(root, { read = readFileSync } = {}) {
  const dir = join(root, INTAKE);
  if (!existsSync(dir) && !consumesFramework(root)) return [];
  const shots = sidecars(dir);
  const newest = shots.length ? `, newest ${when(shots[0])}` : '';
  const noted = notedLines(dir, shots, read);
  return [
    `--- SCREENSHOT FEEDBACK (F12): ${dir.replace(/\\/g, '/')} — ${shots.length} shots${newest} ---`,
    '  He says "screenshot feedback": read that folder first (each .png has its note in .png.json).',
    ...(noted.length ? ['  Newest noted shots (nothing marks one handled):', ...noted] : []),
    '',
  ];
}
