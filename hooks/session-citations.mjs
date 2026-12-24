// Path-shaped citations in .ai/SESSION.md — the durable anchor must not point at files that
// don't exist (KIT-T215). A delegated agent that writes its deliverable to a cwd-relative /
// session-temp path leaves a citation that dies with the session; this resolves every cited
// path and reports the ones absent from disk.
//
//   citedPaths(text)            -> the repo-checkable path tokens (separator + extension; host/home paths excluded)
//   missingCitations(root, text)-> those that don't resolve on disk, relative paths anchored at root, a tracked
//                                  package folder or its src;
//                                  absolute paths outside root (another project's tree) are skipped; a path
//                                  some line calls stale/renamed/no longer existing is cleared wherever cited
//                                  (a bare file name clears the path ending with it); dated entries past the
//                                  newest ten are history and not checked

import { existsSync } from 'node:fs';
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { git } from './lib/exec.mjs';

// A citation is a token carrying at least one path separator and a trailing file extension:
// `docs/research/x.md`, `D:\dev\p\notes.md`, `../out/report.json`. Bare `SESSION.md` (no
// separator) is deliberately NOT a citation — prose is full of dotted words.
const EXTENSION_MAX_LEN = 6;
// The trailing lookahead rejects a longer extension (`.secrets`) instead of truncating it.
const CITATION_RE = new RegExp(
  `(?:[A-Za-z]:[\\/]|[~.\\w@-]*[\\/])[^\\s\`'"()[\\]<>,;]*\\.[A-Za-z0-9]{1,${EXTENSION_MAX_LEN}}(?![A-Za-z0-9])`,
  'g',
);
// URL-ish and glob-ish tokens are never on-disk citations.
const NOT_A_PATH = /^\w+:\/\/|[*?]/;
// POSIX-absolute and home-relative paths name another host or the user's machine, never a repo
// artifact: `/srv/app/.env`, `~/.ssh/config`.
const HOST_OR_HOME_PATH = /^[\/~]/;

const TOKEN_CHARS = '[^\\s`\'"()[\\]<>,;]';
const EXT = `\\.[A-Za-z0-9]{1,${EXTENSION_MAX_LEN}}(?![A-Za-z0-9])`;
// A drive-rooted path whose directory name holds one space (`C:/Users/Chris Sparks/.claude/x.md`): the first word
// carries no extension, the second word carries a separator and the extension.
const SPACED_DRIVE_PATH = new RegExp(
  `[A-Za-z]:[\\\\/]${TOKEN_CHARS}*(?<!\\.[A-Za-z0-9]{1,${EXTENSION_MAX_LEN}}) ${TOKEN_CHARS}*[\\\\/]${TOKEN_CHARS}*${EXT}`,
  'g',
);
// A clause ends at a newline, a semicolon or a sentence stop.
const CLAUSE_BREAK = /\n|;|\.(?=\s)/;
// A directory on another host or the user's machine (`/root/dev/mesa/build2`, `~/proj/`): a path that follows it in
// the same clause is relative to that directory, not to this repo.
const HOST_DIR = new RegExp(`(?:^|[\\s(=\`'"])((?:~\\/|\\/)${TOKEN_CHARS}*)`, 'g');
const MAX_WORDS_AFTER_HOST_DIR = 3;
const LETTER = /[A-Za-z]/;

function hostDirEnds(clause) {
  const ends = [];
  for (const m of clause.matchAll(HOST_DIR)) {
    const token = m[1].replace(/[.:)]+$/, '');
    const last = token.replace(/\/$/, '').split('/').pop();
    if (token.replace(/\/$/, '').length > 1 && (token.endsWith('/') || !last.includes('.'))) ends.push(m.index + m[0].length);
  }
  return ends;
}

function followsHostDir(clause, index, ends) {
  const end = ends.filter((e) => e <= index).pop();
  if (end === undefined) return false;
  return clause.slice(end, index).split(/\s+/).filter(Boolean).length <= MAX_WORDS_AFTER_HOST_DIR;
}

// A token with a letter before its final extension is a path; `23.6/22.8/22.1` is a run of timings.
const hasLetterStem = (raw) => LETTER.test(raw.slice(0, raw.lastIndexOf('.')));

export function citedPaths(text) {
  const out = new Set();
  const scrubbed = String(text || '')
    .replace(/\w+:\/\/\S+/g, ' ') // URLs are not on-disk paths
    .replace(SPACED_DRIVE_PATH, (m) => { out.add(m); return ' '.repeat(m.length); });
  for (const clause of scrubbed.split(CLAUSE_BREAK)) {
    const hostDirs = hostDirEnds(clause);
    for (const m of clause.matchAll(CITATION_RE)) {
      const raw = m[0].replace(/[.,;:)]+$/, '');
      if (!raw || NOT_A_PATH.test(raw) || HOST_OR_HOME_PATH.test(raw)) continue;
      if (!/[\/]/.test(raw)) continue;
      if (!/^[A-Za-z]:/.test(raw) && !hasLetterStem(raw)) continue;
      if (followsHostDir(clause, m.index, hostDirs)) continue;
      out.add(raw);
    }
  }
  return [...out];
}

// An absolute path outside `root` names another project's tree; this repo's anchor cannot fix it.
function outsideRoot(root, p) {
  if (!isAbsolute(p)) return false;
  const rel = relative(resolve(root), resolve(p));
  return rel === '..' || rel.startsWith('..' + sep) || isAbsolute(rel);
}

// A line that calls a path stale, renamed or no longer existing declares it history: the anchor already says so,
// and `t session` only appends, so the warning must accept that sentence as the answer. A deliverable that "moved"
// to a path that is absent is the lost deliverable the warning exists for, so moved/removed/gone do not clear.
const STALE_MARK = /\b(?:stale|no longer exists?|renam\w*|not re-anchored|historical)\b/i;
const BARE_FILE = /[\w-]+\.[A-Za-z0-9]{1,6}(?![\w])/g;
const DATED_ENTRY = /^- \[\d{4}-\d{2}-\d{2}/;
// Dated entries past the newest few are session history, not live anchors.
const LIVE_DATED_ENTRIES = 10;

function declaredStale(lines) {
  const marked = lines.filter((l) => STALE_MARK.test(l)).join('\n');
  return [...citedPaths(marked), ...(marked.match(BARE_FILE) || [])];
}

function liveText(lines) {
  let dated = 0;
  let history = false;
  return lines.filter((l) => {
    if (DATED_ENTRY.test(l)) history = ++dated > LIVE_DATED_ENTRIES;
    else if (!/^\s/.test(l) && l.trim()) history = false;
    return !history;
  }).join('\n');
}

const isDeclared = (p, declared) => declared.some((d) => p === d || p.endsWith(`/${d}`));

const MANIFESTS = [':(glob)**/Cargo.toml', ':(glob)**/package.json'];

// The folders a relative citation is written from: the root, each tracked package folder and its `src`.
function citationBases(root) {
  const packages = git(['ls-files', '--', ...MANIFESTS], root).split('\n').filter(Boolean).map((file) => dirname(resolve(root, file)));
  return [resolve(root), ...packages, ...packages.map((dir) => join(dir, 'src'))];
}

export function missingCitations(root, text) {
  const lines = String(text || '').split('\n');
  const declared = declaredStale(lines);
  const absent = citedPaths(liveText(lines))
    .filter((p) => !isDeclared(p, declared) && !outsideRoot(root, p) && !existsSync(isAbsolute(p) ? p : resolve(root, p)));
  if (!absent.length) return absent;
  const bases = citationBases(root);
  return absent.filter((p) => isAbsolute(p) || !bases.some((base) => existsSync(resolve(base, p))));
}
