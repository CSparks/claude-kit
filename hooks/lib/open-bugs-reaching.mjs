// open-bugs-reaching — open bug tickets a landing touches (KIT-T1759). A feature handed to the maintainer while a crash or
// high-priority bug sits open on the code it changed is a hand-off he should not receive unwarned.
//
//   openBugsReaching(root, shas)   -> [{ id, title, priority, matched: [changed path] }] open bug tickets of `<root>/.ai/tickets`
//                                      that are priority high or critical, or carry "crash" in the title, and whose text names a
//                                      source file that one of the commits changed: named by its full repo path or a unique suffix
//                                      holding a directory (any change to it reaches), or by a `Name::member` symbol read as the file
//                                      stem `Name` (reaches only when a commit changes that member there, KIT-T1790); never a bare
//                                      basename; a binary or crate entry file (main.rs, entry.rs, lib.rs) is matched only when the
//                                      ticket's `files:` list names it, never by a mention in the text (KIT-T1792). A bug any of the commits cites by id (KIT-T1762) is work on it, never listed
//   waivedIn(reply, id)            -> true when the reply carries `[open-bug-waived: <id> "<the maintainer's words>"]`
//   waiverForm(id)                 -> that tag with its placeholders, for the block text
//
// A path named only in the ticket text reaches a file only as evidence (lib/shared-file-evidence.mjs, KIT-T1862): never a hub file
// many tickets touched, and, once the bug has landed work of its own, only a file that work changed; a `files:` entry always does.
// A file the commits changed only by the value of a version constant (lib/version-bump-only.mjs, KIT-T1770) is never matched.
// A path named only in a Handoff note's list of changed files is never matched; a cause a Handoff states still is
// (lib/handoff-lists.mjs, KIT-T1815).
//
// Only ticket text can name the code: a bug whose text names no source file the commits touched (a crash seen from the
// outside, a file list left empty) is never matched.

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { git } from './exec.mjs';
import { changesMember } from './changed-members.mjs';
import { withoutHandoffLists } from './handoff-lists.mjs';
import { CODE } from './landed-commits.mjs';
import { hubTester, ownPaths, textMentionReaches } from './shared-file-evidence.mjs';
import { versionBumpOnly } from './version-bump-only.mjs';

const URGENT = new Set(['high', 'critical']);
const CRASH_TITLE = /crash/i;
const SETTLED = /^status:\s*(?:review|done|superseded|wontfix|rejected)\b/m;
const IS_BUG = /^type:\s*bug\b/m;
const PATH_IN_TEXT = new RegExp(String.raw`(?:[\w.-]+/)*[\w.-]+\.(?:${[...CODE].join('|')})\b`, 'g');
const SYMBOL_STEM = /\b([A-Z][A-Za-z0-9_]{3,})::(\w+)/g;
const GENERIC_NAMES = new Set(['CMakeLists.txt']);
const ENTRY_FILE = /^(?:main|entry|lib)\.\w+$/i;
const MIN_QUOTE_CHARS = 3;

const stem = (name) => name.replace(/\.[^.]+$/, '');
const line = (text, key) => (new RegExp(`^${key}:[ \\t]*(.*)$`, 'm').exec(text) || [, ''])[1].trim();

function changedPaths(root, shas) {
  const paths = new Set();
  for (const sha of shas) for (const p of git(['-C', root, 'diff-tree', '--no-commit-id', '--name-only', '-r', '--root', sha]).split('\n')) if (p.trim()) paths.add(p.trim());
  return [...paths];
}

const messagesOf = (root, shas) => shas.map((sha) => git(['-C', root, 'log', '-1', '--format=%B', sha])).join('\n');

const repoFiles = (root, changed) => new Set([...git(['-C', root, 'ls-files']).split('\n').map((p) => p.trim()).filter(Boolean), ...changed]);

// A named path reaches a changed file when it is that file's full repo path, or a suffix of it holding a directory that no
// other file of the repo shares; a bare basename never matches.
const reaches = (named, p, known) => p === named || (named.includes('/') && p.endsWith(`/${named}`) && [...known].filter((k) => k === named || k.endsWith(`/${named}`)).length === 1);

// A `Name::member` mention reaches the file stemmed `Name` only when the commits change that member there (changed-members.mjs).
function namedMembers(text) {
  const members = new Map();
  for (const [, name, member] of text.matchAll(SYMBOL_STEM)) members.set(name, (members.get(name) || new Set()).add(member));
  return members;
}

// The paths the ticket's `files:` frontmatter lists, inline (`[a, b]`) or as `- a` lines below the key.
function listedFiles(text) {
  const front = /^---\n([\s\S]*?)\n---/.exec(text)?.[1] || '';
  const block = /^files:[ \t]*(.*)\n((?:[ \t]*-[ \t]+.*\n?)*)/m.exec(`${front}\n`);
  if (!block) return [];
  return [...block[1].replace(/^\[|\]$/g, '').split(','), ...block[2].split('\n').map((l) => l.replace(/^[ \t]*-[ \t]+/, ''))]
    .map((f) => f.trim().replace(/^["']|["']$/g, '')).filter(Boolean);
}

// A binary or crate entry file (main.rs, entry.rs, lib.rs) is shared wiring: a bug's text names it as a place to run from or
// edit, so a mention in passing never reaches a landing; only the ticket's `files:` list does.
const isEntryFile = (p) => ENTRY_FILE.test(basename(p));

function namedBy(text, changed, known, root, shas, shared) {
  const files = new Set([...text.matchAll(PATH_IN_TEXT)].map((m) => m[0].replace(/^(?:\.\/)+/, '')).filter((n) => !GENERIC_NAMES.has(basename(n))));
  const listed = listedFiles(text);
  const members = namedMembers(text);
  const byListed = (p) => listed.some((f) => reaches(f, p, known));
  const byText = (p) => !isEntryFile(p) && [...files].some((f) => reaches(f, p, known)) && textMentionReaches(p, shared.own(), shared.isHub);
  const byPath = (p) => byListed(p) || byText(p);
  const byMember = (p) => members.has(stem(basename(p))) && changesMember(root, shas, p, members.get(stem(basename(p))));
  return changed.filter((p) => byPath(p) || byMember(p));
}

export function openBugsReaching(root, shas) {
  const dir = join(root, '.ai', 'tickets');
  if (!existsSync(dir) || !shas.length) return [];
  const changed = changedPaths(root, shas);
  const known = repoFiles(root, changed);
  const messages = messagesOf(root, shas);
  const isHub = hubTester(root);
  const bumps = new Map();
  const bumpOnly = (p) => { if (!bumps.has(p)) bumps.set(p, versionBumpOnly(root, shas, p)); return bumps.get(p); };
  const found = [];
  for (const name of readdirSync(dir).filter((n) => n.endsWith('.md') && !n.startsWith('_') && n !== 'INDEX.md')) {
    const text = readFileSync(join(dir, name), 'utf8');
    const title = line(text, 'title');
    const urgent = URGENT.has(line(text, 'priority').toLowerCase()) || CRASH_TITLE.test(title);
    if (!IS_BUG.test(text) || SETTLED.test(text) || !urgent) continue;
    const id = line(text, 'id');
    if (id && new RegExp(String.raw`(?<![\w-])${id}(?![\w-])`).test(messages)) continue;
    let own;
    const shared = { isHub, own: () => (own ??= ownPaths(root, id)) };
    const matched = namedBy(withoutHandoffLists(text), changed, known, root, shas, shared).filter((p) => !bumpOnly(p));
    if (matched.length) found.push({ id, title, priority: line(text, 'priority'), matched });
  }
  return found;
}

export const waiverForm = (id) => `[open-bug-waived: ${id} "<the maintainer's own words>"]`;

export const waivedIn = (reply, id) => new RegExp(String.raw`\[open-bug-waived:\s*${id}\s+["“][^"”\n]{${MIN_QUOTE_CHARS},}["”]\s*\]`).test(String(reply || ''));
