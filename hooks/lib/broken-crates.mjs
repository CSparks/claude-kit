// broken-crates.mjs — the per-crate "does not compile" marker of a shared checkout (KIT-T1245, KIT-T1247). A finished cargo check
// that failed in a crate's file marks that crate; a later check that passes over it clears it. The marker names the first
// error, the writer whose Edit or Write last touched the crate (read off the accepted-writes ledger, not off a live claim) and
// since when, so a blocked writer's failed check is answered with whom it waits on, `builds` lists every broken crate, and
// the writer that broke it is told once. Machine-local state beside the build slots; every path fails open.
//
//   firstError(output)                                -> "error[E0425]: cannot find value `x` (src/lib.rs:1:15)", or ''
//   packageCrates(output, scope)                      -> crate directories of the packages `could not compile ... due to N previous errors`
//                                                        lines name, matched against the manifests in `scope` (survives an output filtered
//                                                        to error lines); a bare `could not compile` (a compiler that died) names none
//   markBroken({ output, files, crates?, checker, trees, treeOf, now? }) -> the markers this failure wrote or refreshed for the crates
//                                                        of `files` and the crate directories `crates` inside `trees`; treeOf(file)
//                                                        is the git root of a file. `file` and `hash` are the crate's first failing file and its bytes then
//                                                        (scripts/broker/fix-turn.mjs lets an edit of exactly that file go before queued builds)
//   clearCovered(scope)                               -> crates a passing check over `scope` proves compile; their markers go
//   brokenIn(scope)                                   -> live markers whose crate a check over `scope` compiles
//   readBroken(now?)                                 -> live markers, oldest first (a marker no check refreshed in EXPIRES_MS goes)
//   brokenFor(writer)                                 -> markers naming `writer` as last writer that it was not yet told of
//   markTold(marker, writer)                          -> remember `writer` heard of this marker
//   blockedText(markers, now?)                        -> what a writer whose check failed on another's crate sees
//   culpritText(markers, now?)                        -> what the writer that left the crate broken sees
//   brokenLines(markers, now?)                        -> the `builds` section
//   repairsOwnBrokenCrate({ absFile, writer })        -> true when `writer` last edited the crate of `absFile` and it is marked broken
//   leftBrokenNote({ tree, checksRoot, absFile, writer, notAfter }) -> lines for a refused edit naming every crate the writer
//                                                        marked broken, or edited in the last RECENT_EDIT_MS and left unchecked
//                                                        (only while some writer's check was recorded in RECORDER_FRESH_MS), else []

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { slotDir } from '../../scripts/broker/build-slot-store.mjs';
import { inScope } from '../../scripts/broker/cargo-scope-dirs.mjs';
import { readTurnRecords } from './turn-state.mjs';
import { liveClaimants } from './checkout-holder.mjs';
import { crateDirOf, readChecks, uncommittedFiles, unverifiedCrates } from './crate-checks.mjs';
import { contentHashOf } from './shell-snapshot.mjs';
import { writerId } from './tool-writes.mjs';

const DIR_NAME = 'broken-crates';
const EXPIRES_MS = 2 * 60 * 60 * 1000;
const MS_PER_MINUTE = 60000;
const RECENT_EDIT_MS = 30 * MS_PER_MINUTE;
const RECORDER_FRESH_MS = 12 * 60 * MS_PER_MINUTE;
const ERROR_LINE = /^\s*(?:\S+?:\d+:\d+:\s+)?error(?:\[E\d+\])?:\s*(?!aborting|could not compile)(.+)$/;
// A package its own diagnostics failed: cargo counts them (due to N previous errors). A bare could-not-compile line with no
// such count is a compiler that died (a crash, a file locked by a concurrent build), naming no fault of the code (KIT-T1672).
const COULD_NOT_COMPILE = /could not compile `([^`]+)`[^\n]*\bdue to (?:\d+ )?previous errors?/g;
const PACKAGE_NAME = /^\s*name\s*=\s*"([^"]+)"/m;
const SITE_LINE = /^\s*-->\s+(\S+?:\d+:\d+)/;
const slash = (p) => String(p).replace(/\\/g, '/');
const dirPath = () => join(slotDir(), DIR_NAME);
const fileOf = (crate) => join(dirPath(), `${createHash('sha1').update(slash(crate).toLowerCase()).digest('hex').slice(0, 16)}.json`);
const minutesAgo = (iso, now) => Math.max(0, Math.round((now - Date.parse(iso)) / MS_PER_MINUTE));
const clock = (iso) => String(iso).slice(11, 16);

export function firstError(output) {
  const lines = String(output || '').split(/\r?\n/);
  const at = lines.findIndex((l) => ERROR_LINE.test(l));
  if (at < 0) return '';
  const site = lines.slice(at + 1, at + 4).map((l) => l.match(SITE_LINE)).find(Boolean);
  return `${lines[at].trim()}${site ? ` (${site[1]})` : ''}`;
}

/** SHA-1 of a file's bytes, '' when there is none to read. */
export function fileHash(file) {
  try { return createHash('sha1').update(readFileSync(file)).digest('hex'); } catch { return ''; }
}

function readMarker(path) {
  try { return JSON.parse(readFileSync(path, 'utf8')); } catch { return null; }
}

function writeMarker(marker) {
  try {
    mkdirSync(dirPath(), { recursive: true });
    writeFileSync(fileOf(marker.crate), `${JSON.stringify(marker)}\n`);
  } catch { /* a marker is a courtesy */ }
}

export function readBroken(now = Date.now()) {
  let names = [];
  try { names = readdirSync(dirPath()).filter((n) => n.endsWith('.json')); } catch { return []; }
  return names.flatMap((n) => {
    const path = join(dirPath(), n);
    const m = readMarker(path);
    if (m && now - Date.parse(m.checkedAt) < EXPIRES_MS && existsSync(m.crate)) return [m];
    rmSync(path, { force: true });
    return [];
  }).sort((a, b) => String(a.since).localeCompare(String(b.since)));
}

const newest = (list) => list.reduce((a, b) => ((b.ts || 0) >= (a?.ts || 0) ? b : a), null);

/** The crate directories of the packages a check's `could not compile` lines name, found among the manifests of its `scope`. */
export function packageCrates(output, scope) {
  const names = new Set([...String(output || '').matchAll(COULD_NOT_COMPILE)].map((m) => m[1]));
  if (!names.size) return [];
  const manifests = (scope || []).filter((s) => !String(s).startsWith('!')).map((s) => (/Cargo\.toml$/i.test(s) ? s : join(s, 'Cargo.toml')));
  return [...new Set(manifests.flatMap((m) => {
    try { return names.has((readFileSync(m, 'utf8').match(PACKAGE_NAME) || [])[1]) ? [resolve(m, '..')] : []; } catch { return []; }
  }))];
}

// The writer whose edit is on disk in the failing file: an entry of `file` whose recorded content hash is the file's hash now (a
// refused edit's predicted entry never matches), else its newest confirmed entry, else its newest entry. A file no writer edited
// (or none named) is the crate's when exactly one writer holds uncommitted edits in it; with several the failure is
// unattributed, never pinned on the crate's last editor.
function lastWriterOf({ tree, crate, file }) {
  const entries = readTurnRecords(tree, 'toolwrites').filter((e) => e && e.w);
  const rel = file ? slash(relative(tree, file)) : '';
  const own = rel ? entries.filter((e) => e.p === rel) : [];
  if (own.length) {
    const disk = contentHashOf(tree, rel);
    return (newest(own.filter((e) => e.h === disk)) || newest(own.filter((e) => e.c)) || newest(own))?.w || '';
  }
  const prefix = `${slash(relative(tree, crate))}/`;
  const dirty = uncommittedFiles(tree);
  const holders = new Set(entries
    .filter((e) => /\.rs$/i.test(e.p || '') && slash(e.p).startsWith(prefix) && (!dirty || dirty.has(slash(e.p).toLowerCase())))
    .map((e) => e.w));
  return holders.size === 1 ? [...holders][0] : '';
}

function labelOf(tree, writer) {
  const hit = liveClaimants(tree).find((c) => writerId(c.session, c.agent) === writer);
  return hit ? hit.label || '' : '';
}

export function markBroken({ output, files, crates = [], checker, trees, treeOf, now = Date.now() }) {
  const error = firstError(output);
  const at = new Date(now).toISOString();
  const written = [];
  const sites = [...files.map((file) => ({ file, crate: crateDirOf(file) })), ...crates.map((crate) => ({ file: '', crate }))];
  for (const { file, crate } of sites) {
    const tree = treeOf(file || join(crate, 'Cargo.toml'));
    if (!tree || !crate || !trees.some((t) => slash(crate).toLowerCase().startsWith(slash(t).toLowerCase()))) continue;
    if (written.some((m) => m.crate === crate)) continue;
    const before = readMarker(fileOf(crate));
    const writer = lastWriterOf({ tree, crate, file }) || (before && before.writer) || '';
    const kept = before && before.writer === writer && before.error === error ? before.told : [];
    // Output that names no error at all says nothing about where the known one is.
    const site = file || error || !before ? { file: slash(file), hash: fileHash(file) } : { file: before.file || '', hash: before.hash || '' };
    const marker = { crate, tree, error, writer, label: writer ? labelOf(tree, writer) : '', since: (before && before.since) || at, checkedAt: at, checker, told: kept || [], ...site };
    writeMarker(marker);
    written.push(marker);
  }
  return written;
}

/** Clears the markers `scope` covers; with `checkedBefore` (ms) only those whose last failing check was no later (a run that started first proves nothing about a later break). */
export function clearCovered(scope, { checkedBefore = Infinity } = {}) {
  if (!scope || !scope.length) return [];
  return readBroken().filter((m) => inScope(join(m.crate, 'src', 'lib.rs'), scope) && Date.parse(m.checkedAt || m.since || 0) <= checkedBefore).map((m) => { rmSync(fileOf(m.crate), { force: true }); return m; });
}

export const brokenIn = (scope) => readBroken().filter((m) => inScope(join(m.crate, 'src', 'lib.rs'), scope || []));

export const brokenFor = (writer) => (writer ? readBroken().filter((m) => m.writer === writer && !(m.told || []).includes(writer)) : []);

export function markTold(marker, writer) {
  const current = readMarker(fileOf(marker.crate));
  if (current) writeMarker({ ...current, told: [...new Set([...(current.told || []), writer])] });
}

const who = (m) => {
  if (m.candidates?.length) return `which edit broke it cannot be told; it was edited by ${m.candidates.map((c) => `writer ${c}`).join(', ')}`;
  return `last edited by ${m.writer ? `${m.label ? `${m.label}, ` : ''}writer ${m.writer}` : 'unattributed (no recorded edit accounts for it)'}`;
};

export function blockedText(markers, now = Date.now()) {
  return markers.map((m) => [
    `  ${slash(m.crate)} has not compiled since ${clock(m.since)}Z (${minutesAgo(m.since, now)} min): ${m.error || 'an error'}`,
    `    ${who(m)}; it is not your edit: tell ${m.candidates?.length ? 'those writers' : 'that writer'} or your coordinator, and check again once it lands`,
  ].join('\n')).join('\n');
}

export function culpritText(markers, now = Date.now()) {
  return [
    'A crate you edited last does not compile, and every other writer\'s cargo check and launch check fails on it (KIT-T1245):',
    ...markers.map((m) => `  ${slash(m.crate)}: ${m.error || 'an error'} (not compiling since ${clock(m.since)}Z, ${minutesAgo(m.since, now)} min${m.checker && m.checker !== m.writer ? `; the check that failed was run by writer ${m.checker}, which only reports it` : ''})`),
    'Fix it before any other work. An edit of yours waits by itself for a running build that compiles the file; if the wait ends in a refusal, send the edit again at once.',
    ORDER,
  ].join('\n');
}

const ORDER = 'A batch of edits can be cut off part way. To rename, reshape or change the signature of something shared, add the new one beside the old, move the users, then drop the old one.';

export function brokenLines(markers, now = Date.now()) {
  if (!markers.length) return ['broken crates: none'];
  return ['broken crates:', ...markers.map((m) => `  ${slash(m.crate)}  ${minutesAgo(m.since, now)} min  ${who(m)}  ${m.error || ''}`.trimEnd())];
}

const sameCrate = (a, b) => slash(a).toLowerCase() === slash(b).toLowerCase();

/** True when `writer` last edited the crate of `absFile` and a failed check marked it broken: its edit repairs it, so a build hold must not refuse it. */
export function repairsOwnBrokenCrate({ absFile, writer }) {
  try {
    const crate = crateDirOf(resolve(absFile));
    return !!crate && !!writer && readBroken().some((m) => sameCrate(m.crate, crate) && m.writer === writer);
  } catch {
    return false;
  }
}

export function leftBrokenNote({ tree, checksRoot, absFile, writer, notAfter }) {
  try {
    if (!writer) return [];
    const crates = new Map(readBroken().filter((m) => m.writer === writer).map((m) => [slash(m.crate).toLowerCase(), `does not compile (${m.error})`]));
    const checks = readChecks(checksRoot);
    const now = Date.now();
    // Without a recent check record from any writer the recorder is not running in these sessions, and "unchecked" proves nothing.
    const recorderLive = checks.some((c) => now - (c.ts || 0) < RECORDER_FRESH_MS);
    const unchecked = recorderLive ? unverifiedCrates({ trees: [tree], writer, checks, notAfter, since: now - RECENT_EDIT_MS }) : [];
    for (const u of unchecked) {
      if (!crates.has(u.crate)) crates.set(u.crate, u.failed ? 'FAILED your last cargo check' : 'has edits of yours no cargo check has covered');
    }
    if (!crates.size) return [];
    const here = crateDirOf(resolve(absFile));
    return [
      ...[...crates].map(([crate, state]) => `  YOUR CRATE IS LEFT HALF EDITED: ${crate}${here && sameCrate(here, crate) ? ' (the crate of this edit)' : ''} ${state}; every other writer's check of it fails until your change is whole.`),
      `  This refused edit may be the one that completes your change: wait once as below, retry at once, and do nothing else meanwhile. ${ORDER}`,
    ];
  } catch {
    return [];
  }
}
