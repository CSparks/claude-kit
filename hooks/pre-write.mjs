#!/usr/bin/env node
// PreToolUse (Write|Edit) — file-class-aware quality gate. Code gets code checks;
// docs get a broken-link check; license/meta + data/config are skipped. Portable
// (no awk/python). exit 2 = block, 0 = allow. Warnings go to stderr with exit 0.

import { existsSync, readFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, resolve } from 'node:path';
import {
  payload, projectRoot, gitRootOfFile, pathExcluded, markerExcludedLines, excludeFooter, VENDORED, LOCKFILES, fileExt,
  loadWritePolicy, forbiddenBy, globToRegExp, relForGlob, legacyDir,
} from './lib.mjs';
import { underLegacy } from './lib/legacy-paths.mjs';
import { isTempPath } from './lib/source-path.mjs';
import { recordTurnWrite, recordSubmoduleActivity } from './turn-writes.mjs';
import { recordPredictedWrite, writerId } from './lib/tool-writes.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { handEditWarning } from './lib/broker-hand-edit.mjs';
import { newUnitMissingHeader } from './lib/doc-tree-gates.mjs';
import { FILE_HARD, FILE_SOFT, OVERSIZED_NET_GROWTH_ALLOWED, fileLengthVerdict } from './lib/limits.mjs';
import { commentFindings } from './lib/comment-gate.mjs';
import { storeWriteViolation } from './lib/store-write-gate.mjs';
import { isDeadCodeTrace } from './lib/dead-code-trace.mjs';
import { crateFolderViolation } from './lib/crate-folder-gate.mjs';
import { scratchOnlyViolation } from './lib/scratch-only.mjs';
import { uiPixelViolation } from './lib/ui-pixel-gate.mjs';
import { cutNamedLiterals, firstMagicLiteral, isDeclaration, MAGIC_NUMBER_RULE } from './lib/pre-write-numbers.mjs';
import { blankJsxText } from './lib/jsx-text.mjs';
import { seedChoiceWarning } from './lib/seed-choice-gate.mjs';
import { checkFault } from './lib/check-fault.mjs';

// Fail-open guard (KIT-T055): an unexpected throw anywhere below must never wedge a
// write. The HOOK CONTRACT requires EXPLICIT fail-open; before this, an uncaught throw
// exited 1 and was non-blocking only by exit-code accident.
let replaying = false;
const failOpen = (e) => {
  checkFault('pre-write', 'quality', e);
  allowedWrite = null;
  process.exit(replaying ? 1 : 0);
};
// The content this write leaves is recorded for shell-call attribution only when every check passed: exit code 0, not a fail-open.
let allowedWrite = null;
process.on('exit', (code) => { if (code === 0 && allowedWrite) recordPredictedWrite(...allowedWrite); });
process.on('uncaughtException', failOpen);
process.on('unhandledRejection', failOpen);

const MAX_SHOWN = 5;
const MAX_SQL = 3;
const NATIVE_LINTED = new Set(['rs', 'py', 'go', 'sh', 'bash', 'zsh']);
const DOC = new Set(['md', 'markdown', 'mdx', 'txt', 'rst', 'adoc']);
// KIT-T114: `conf`/`properties`/`env` join the config family. An nginx `listen 443 ssl;`
// or a `rsa_key_size=4096` is a required literal, not an extractable constant.
const DATA = new Set(['json', 'jsonl', 'yaml', 'yml', 'toml', 'xml', 'csv', 'tsv', 'tab', 'psv', 'log', 'out', 'ini', 'cfg', 'conf', 'properties', 'env', 'caddy', 'ron']);
// A path token such as `/2018/02/26/post/`: a slash that follows no operand, with path characters straight after it.
// Division (`a/60`, `a / 60`) is left to the magic-number scan.
const URL_PATH_TOKEN = /(?<![\w)\]])\/[\w.~-]*\d[\w.~-]*(?:\/[\w.~-]*)*/g;
// Infra files carrying config in a name rather than an extension — `Dockerfile` has no
// ext at all, so the DATA check above can never reach them. `EXPOSE 3000` takes a literal.
const INFRA_BASENAME = /^(Dockerfile|Containerfile|Makefile|Procfile|Caddyfile|\.env)(\..*)?$/i;
// Shell-family scripts. sh/bash/zsh already skip magic-numbers via NATIVE_LINTED; these
// have the same property (ports, key sizes, retry counts are idiomatic literals) but no
// native linter, so they get the magic-numbers exemption ONLY — rot markers and dead-code
// traces still apply.
const SHELL_LIKE = new Set(['ps1', 'psm1', 'bat', 'cmd']);
// KIT-T231: a patch/diff is a QUOTATION of source, not authored source — its body carries
// the numeric lines it changes, so every tuning-value patch tripped magic-numbers. No check
// here applies to a diff, so the whole file class is skipped.
const PATCH = new Set(['patch', 'diff']);
const MARKUP = new Set(['html', 'htm', 'xhtml', 'svg']); // markup, not logic — numbers in text/attrs aren't magic constants
// Plain CSS has no first-class variables (custom properties are optional), so a one-off
// literal value (font-size: 30px) is idiomatic, not a magic number — exempt it.
const PLAIN_STYLE = new Set(['css']);
// Preprocessors DO have variables. A spacing/color/breakpoint literal reused across the
// file should be a token, and literals inside @if/@for/@function logic are real magic
// numbers — these get a stylesheet-aware check below, not a blanket pass.
const PREPROC_STYLE = new Set(['scss', 'sass', 'less', 'styl']);
const REPEAT_STYLE = 3; // a literal used this many times should become a variable/token
// less variables are `@name:`; these at-rules are NOT variable declarations.
const AT_KEYWORDS = new Set([
  'media', 'import', 'include', 'if', 'else', 'each', 'for', 'while', 'mixin',
  'function', 'return', 'use', 'forward', 'content', 'extend', 'supports',
  'keyframes', 'charset', 'namespace', 'font-face', 'page', 'warn', 'error',
  'debug', 'at-root', 'apply', 'layer', 'container', 'property',
]);

// Blank every NON-CODE span — string/template/char literals and line/block comments —
// to spaces, preserving newlines so line numbers are unchanged. A single forward scan
// (not per-line regex) is what lets it span multi-line template literals/heredocs and
// /* */ blocks, the case that leaked prose numerals into the magic-number scan. Covers
// JS/TS/C-family ("…", '…', `…` w/ \ escapes; // and /* */), shell/python/ruby (# line),
// SQL/Lua/Ada (-- line). Deliberately conservative and self-contained; any throw is
// caught by the caller's fail-open guard so a hook never wedges a write.
function codeOnly(src) {
  const out = Array.from(src);
  const blank = (i) => { if (out[i] !== '\n') out[i] = ' '; };
  // Keywords a regex literal may directly follow (`return /x/`) — after any OTHER
  // identifier, `/` is division.
  const REGEX_AFTER = new Set(['return', 'case', 'typeof', 'in', 'of', 'delete', 'void', 'do', 'else']);
  let i = 0;
  let prev = '('; // last structural char — drives the regex-vs-division call (KIT-T077)
  let word = ''; // trailing identifier, for the keyword check
  const n = src.length;
  while (i < n) {
    const c = src[i];
    const d = src[i + 1];
    if (c === '"' || c === "'" || c === '`') {
      const quote = c;
      i++;
      while (i < n && src[i] !== quote) {
        if (src[i] === '\\') { blank(i); if (i + 1 < n) blank(i + 1); i += 2; continue; }
        blank(i); i++;
      }
      i++; // closing quote (or EOF)
      prev = quote; // a `/` right after a string is division, not a regex
      continue;
    }
    if (c === '/' && d === '/') { while (i < n && src[i] !== '\n') { blank(i); i++; } continue; }
    // Regex literal (KIT-T077): `/` is a regex START only after an operator/opener —
    // after an identifier/number it's division, which must stay visible to the scan.
    // A newline before the closing `/` means we misjudged: bail, blank nothing.
    if (c === '/' && d !== '*' && (/[=(,[{;:!&|?+\-*%<>^~]/.test(prev) || REGEX_AFTER.has(word))) {
      let j = i + 1;
      let inClass = false;
      while (j < n && src[j] !== '\n') {
        const ch = src[j];
        if (ch === '\\') { j += 2; continue; }
        if (ch === '[') inClass = true;
        else if (ch === ']') inClass = false;
        else if (ch === '/' && !inClass) break;
        j++;
      }
      if (j < n && src[j] === '/') {
        while (i <= j) { blank(i); i++; }
        while (i < n && /[a-z]/.test(src[i])) { blank(i); i++; } // flags
        prev = ')'; // a regex VALUE ends like a closing expression
        continue;
      }
    }
    if (c === '#') { while (i < n && src[i] !== '\n') { blank(i); i++; } continue; }
    if (c === '-' && d === '-') { while (i < n && src[i] !== '\n') { blank(i); i++; } continue; }
    if (c === '/' && d === '*') {
      blank(i); blank(i + 1); i += 2;
      while (i < n && !(src[i] === '*' && src[i + 1] === '/')) { blank(i); i++; }
      if (i < n) { blank(i); blank(i + 1); i += 2; }
      continue;
    }
    if (!/\s/.test(c)) prev = c;
    if (/[A-Za-z_$]/.test(c)) word += c;
    else if (!/\s/.test(c)) word = ''; // whitespace keeps the word (`return /x/`)
    i++;
  }
  return out.join('');
}

const p = await payload();
const file = (p.tool_input && p.tool_input.file_path) || '';
const content = (p.tool_input && (p.tool_input.content ?? p.tool_input.new_string)) || '';
if (!file) process.exit(0);
// A replay judges a landed file at commit (lib/unchecked-writes.mjs): the added lines only, against HEAD's length.
replaying = Boolean(p.replay);
const added = p.replay && p.replay.lines ? new Set(p.replay.lines) : null;
const exists = p.replay ? p.replay.existed : undefined; // a replayed file is on disk whether or not the write created it

const scratchOnly = scratchOnlyViolation(p.agent_type, file);
if (scratchOnly) {
  process.stderr.write(`
  BLOCKED: ${scratchOnly.agent} may only Write scratch files (envelopes, drafts), and ${file} is not under ${scratchOnly.tmp}.
    Write the envelope to the session scratchpad, then: node <kit>/scripts/broker/submit.mjs ... < <envelope>
    The broker daemon applies patches to the tree; this agent never does.
  `);
  process.exit(2);
}

const norm = file.replace(/\\/g, '/');
if (VENDORED.test(norm)) process.exit(0);
if (LOCKFILES.test(norm)) process.exit(0);
// Legacy `.claudekit-ignore` (whole-repo, every check silently off) is RETIRED
// (KIT-T057) — a blanket bypass contradicted "halts in anything but exclusions".
// Finding one now WARNS with the .claude-kit-ignore.yaml migration and is not honored.
for (let dir = dirname(norm); ; ) {
  if (existsSync(resolve(dir, '.claudekit-ignore'))) {
    process.stderr.write(
      `WARN [pre-write] legacy .claudekit-ignore found at ${dir} — RETIRED (KIT-T057), no longer honored.\n` +
        'Migrate to .claude-kit-ignore.yaml at the repo root — per-check globs, e.g.:\n' +
        '  magic-numbers:\n    - "src/**"\n' +
        'or, ONLY if every check truly must be off repo-wide:\n' +
        '  "*":\n    - "**"\n' +
        'Then delete .claudekit-ignore. Template: .claude-kit-ignore.yaml.example\n',
    );
    break;
  }
  const parent = dirname(dir);
  if (parent === dir) break;
  dir = parent;
}
const base = basename(norm);
if (/^(LICENSE|COPYING|NOTICE|AUTHORS)(\..*)?$/.test(base)) process.exit(0);

const ext = fileExt(norm);

// Unified exclusion (KIT-T051): a check is skipped for this file when its path matches a
// glob under that check-id (or '*') in .claude-kit-ignore.yaml, OR the whole file is
// excluded by an in-source marker. Line-keyed checks (magic-numbers, file-length) ALSO
// honor block/line markers via excludedAt below. Fail-open throughout.
//
// ROOT uses the nearest git repo root of the edited file so a submodule's own
// .claude-kit-ignore.yaml is found, not the superproject's (KIT-T084).  Falls back to
// projectRoot (package.json / Cargo.toml walk) when git isn't available or the file
// isn't inside a git repo — same fail-open contract.
const _gitRoot = gitRootOfFile(file);
const ROOT = _gitRoot || projectRoot(dirname(file));

// KIT-T106: record the path in the turn's writes ledger BEFORE any quality check can exit, so
// the commit gate knows what this turn authored even when a later gate blocks this write.
// The broker gate is not a turn write. A write inside a submodule also marks its gitlink as this session's.
if (_gitRoot && !process.env.CLAUDE_KIT_BROKER_GATE && !replaying) {
  const rel = recordTurnWrite(_gitRoot, file, p.session_id);
  recordSubmoduleActivity(_gitRoot, p.session_id);
  allowedWrite = [_gitRoot, rel, file, p.tool_input, writerId(p.session_id, subagentId(p))];
  const handEdit = handEditWarning(file, p.session_id, _gitRoot);
  if (handEdit) process.stderr.write(handEdit);
}

// write_policy (KIT: forbidden-path). A project can declare files an agent must never write —
// e.g. a retired TypeScript tree kept only as a port reference. This is the FIRST check and a
// hard block on its own: the file is the thing not to touch, so no other check matters and no
// in-source marker can lift it. The only escape is a per-path glob under `forbidden-path` in
// .claude-kit-ignore.yaml, which is a visible, reviewable carve-out.
{
  const forbidden = forbiddenBy(loadWritePolicy(ROOT), relForGlob(ROOT, norm), globToRegExp);
  if (forbidden && !pathExcluded(ROOT, 'forbidden-path', file)) {
    process.stderr.write(
      `\n${'!'.repeat(78)}\n` +
        `BLOCKED: THIS FILE MUST NOT BE WRITTEN IN THIS PROJECT.\n` +
        `  ${file}\n` +
        `  matches write_policy.forbidden glob "${forbidden.glob}" in .ai/config.yml\n` +
        `  reason: ${forbidden.reason || '(none given)'}\n` +
        `Do not retry, rephrase, or route the change through another tool. If the request needs\n` +
        `this file, STOP and tell the maintainer what was asked and why it lands here.\n` +
        `The only exclusion is a path glob under \`forbidden-path\` in .claude-kit-ignore.yaml at the\n` +
        `repo root (check-id: forbidden-path). No in-source marker lifts this check.\n` +
        `${'!'.repeat(78)}\n`,
    );
    process.exit(2);
  }
}
// Frozen legacy code (KIT-T989) is reference material: the quality checks below do not judge it.
if (underLegacy(ROOT, legacyDir(ROOT), file)) process.exit(0);
//
// KIT-T111/KIT-T155: an Edit payload carries only the replacement FRAGMENT, so markers
// living outside it (a line-1 `ignore-file`, an enclosing start/end block) were invisible
// and the gate blocked lines the file had already excluded. Markers are resolved against
// the POST-EDIT file text, with the fragment's line numbers mapped into it.
//
// The post-edit text also sizes the file-length check (KIT-T121/KIT-T211): an Edit's
// fragment is not the resulting file. String surgery is index-based, never
// String.replace, so a `$&`/`$1` in the replacement is inserted literally. CRLF on disk
// is normalized to LF so an autocrlf checkout still matches the LF payload. `offset` is
// the 0-based line index the fragment starts at in `text`, or null when the fragment
// cannot be located unambiguously (multi-site replace_all, stale match) — callers must
// not map fragment line numbers into `text` then.
let _postEdit = null;
function postEdit() {
  if (_postEdit) return _postEdit;
  _postEdit = { text: content, offset: 0, charAt: 0 };
  const ti = p.tool_input || {};
  if (typeof ti.content === 'string' || typeof ti.old_string !== 'string') return _postEdit;
  try {
    const lf = (s) => s.replace(/\r\n/g, '\n');
    const current = lf(readFileSync(file, 'utf8'));
    const oldStr = lf(ti.old_string);
    const newStr = lf(ti.new_string ?? '');
    const at = current.indexOf(oldStr);
    if (at === -1) return (_postEdit = { text: current, offset: null, charAt: null });
    const lineAt = current.slice(0, at).split('\n').length - 1;
    if (ti.replace_all) {
      const sites = current.split(oldStr).length - 1;
      return (_postEdit = { text: current.split(oldStr).join(newStr), offset: sites === 1 ? lineAt : null, charAt: sites === 1 ? at : null });
    }
    return (_postEdit = { text: current.slice(0, at) + newStr + current.slice(at + oldStr.length), offset: lineAt, charAt: at });
  } catch {
    return _postEdit; // unreadable/new file — the fragment is the best available proxy
  }
}
// The code-only lines of the fragment, blanked against the whole post-edit file so a fragment that starts inside a
// block comment or string is judged in that state (KIT-T966); the fragment alone when its place is unknown.
const JSX_EXT = new Set(['jsx', 'tsx']);
// The rendered text of JSX is copy: blanked with the strings and comments (KIT-T1694).
const codeOfSource = (source) => codeOnly(JSX_EXT.has(ext) ? blankJsxText(source) : source);
function fragmentCodeLines(fragment) {
  const { text, charAt } = postEdit();
  if (charAt === null || text === fragment) return codeOfSource(fragment).split('\n');
  const span = fragment.replace(/\r\n/g, '\n').length;
  return codeOfSource(text).slice(charAt, charAt + span).split('\n');
}
const markersIn = (() => {
  const cache = new Map();
  return (source, id) => {
    const key = id + ' ' + (source === content ? 'f' : 'p');
    if (!cache.has(key)) cache.set(key, markerExcludedLines(source, id));
    return cache.get(key);
  };
})();
const excludedFile = (id) =>
  pathExcluded(ROOT, id, file) ||
  markersIn(content, id).wholeFile ||
  markersIn(postEdit().text, id).wholeFile;
const excludedAt = (id, lineNo) => {
  if (excludedFile(id) || (added && !added.has(lineNo))) return true;
  if (markersIn(content, id).lines.has(lineNo)) return true;
  const { text, offset } = postEdit();
  return offset !== null && markersIn(text, id).lines.has(offset + lineNo);
};

// A member folder of a Cargo workspace with no manifest stops every cargo command in it (KIT-T1275).
if (!excludedFile('crate-folder')) {
  const folder = crateFolderViolation(file, { exists });
  if (folder) {
    process.stderr.write(`
  BLOCKED: ${file} would be the first file of ${folder.rel}, a folder the Cargo workspace ${folder.workspace} takes as a member (members = "${folder.member}") with no Cargo.toml: every cargo command in the workspace would fail to load it, for every writer, until the folder is removed.
    Write the crate's Cargo.toml first (with its src/lib.rs or src/main.rs in the same message), then the rest.
${excludeFooter('crate-folder')}`);
    process.exit(2);
  }
}

// Convention (KIT-T509): store writes go through the t/cap/rem commands, not a hand Write/Edit.
if (!excludedFile('store-write')) {
  const v = storeWriteViolation(file, { toolInput: p.tool_input, exists });
  if (v) {
    const exact = v.exact ? `  This edit changes ${v.exact.part}; run instead: ${v.exact.command}\n` : '';
    process.stderr.write(`
BLOCKED: hand write into the .ai store (${v.rel}): ${v.why}.
${exact}  ${v.exact ? 'Every verb' : 'Use'}: ${v.command}
` + excludeFooter('store-write'));
    process.exit(2);
  }
}

// Game UI is sized by the framework's proportional frame, never by a pixel literal.
if (!excludedFile('ui-pixel-literal')) {
  // It reports one line only, so a replay shows it the added lines alone.
  const px = uiPixelViolation(file, added ? content.split('\n').map((l, i) => (added.has(i + 1) ? l : '')).join('\n') : content, ROOT);
  if (px && !excludedAt('ui-pixel-literal', px.line)) {
    process.stderr.write(`
BLOCKED: pixel UI size in game code (line ${px.line}: ${px.text}).
  Game UI sizes are fractions of the rg-ui frame; a game states intent and the framework scales it
  (rapid-game/docs/UI_MANIFESTO.md). Use the rg-ui token or frame fraction, or add the mechanism to rg-ui.
` + excludeFooter('ui-pixel-literal'));
    process.exit(2);
  }
}

// A new crate/concern folder must carry its header doc (repos that adopted the doc tree, KIT-T284).
if (!excludedFile('doc-tree')) {
  const missing = newUnitMissingHeader(file, (root, abs) => pathExcluded(root, 'doc-tree', abs), { exists });
  if (missing) {
    process.stderr.write(`\nBLOCKED: ${missing}\n` + excludeFooter('doc-tree'));
    process.exit(2);
  }
}

// DOC files: the check that actually rots docs — relative links with no target.
if (DOC.has(ext)) {
  if (excludedFile('broken-doc-links')) process.exit(0);
  const dir = dirname(file);
  const bad = [];
  for (const m of content.matchAll(/\]\(([^)]+)\)/g)) {
    let t = m[1].trim().split(/\s+/)[0];
    if (/^(https?:\/\/|mailto:|tel:|#|\/\/|data:)/.test(t)) continue;
    t = t.split('#')[0];
    if (!t) continue;
    const target = isAbsolute(t) ? t : resolve(dir, t);
    if (!existsSync(target)) bad.push(t);
  }
  if (bad.length) {
    process.stderr.write(
      `WARN broken doc links in ${file}: ${[...new Set(bad)].join('; ')}\n` +
        '(Dead relative links rot the doc web — fix or correct the reference. Edit proceeds.)\n' +
        excludeFooter('broken-doc-links'),
    );
  }
  process.exit(0);
}
if (ext === 'toml') {
  const cf = commentFindings(content, ext, {
    skip: (id, line) => (line ? excludedAt(id, line) : excludedFile(id)),
    wholeFile: typeof (p.tool_input || {}).content === 'string',
  });
  finish(cf.viols, cf.warns);
}
if (DATA.has(ext) || MARKUP.has(ext) || PLAIN_STYLE.has(ext) || PATCH.has(ext) || INFRA_BASENAME.test(base)) process.exit(0); // config/data/markup/plain-css/patch/infra is not logic-source

// Shared reporter: warnings to stderr (exit 0), violations block (exit 2).
// Entries are { id, msg } so every message can name its check for exclusion.
function finish(viols, warns) {
  if (warns.length) {
    process.stderr.write(
      `WARN pre-write (${file}):\n` + warns.map((w) => '-- ' + w.msg + excludeFooter(w.id)).join('\n') + '\n',
    );
  }
  if (viols.length) {
    process.stderr.write(
      `\nBLOCKED: pre-write check failed for ${file}\n\n` +
        viols.map((v) => '-- ' + v.msg + excludeFooter(v.id)).join('\n') +
        '\nFix before the write proceeds; if you believe it is a false positive, exclude it (above) or STOP and discuss.\n',
    );
    process.exit(2);
  }
  process.exit(0);
}

// Preprocessor stylesheets: literals that should be variables/tokens. Same concept,
// same check-id (`magic-numbers`) — exclusions apply uniformly across both flavors.
if (PREPROC_STYLE.has(ext)) {
  if (excludedFile('magic-numbers')) process.exit(0);
  const styleLines = content.split('\n');
  const isVarDecl = (l) => {
    if (/^\s*\$[\w-]+\s*:/.test(l)) return true; // scss  $name:
    if (/^\s*--[\w-]+\s*:/.test(l)) return true; // custom property --name:
    if (ext === 'styl' && /^\s*[\w-]+\s*=\s*[^=]/.test(l)) return true; // stylus name =
    const m = l.match(/^\s*@([\w-]+)\s*:/); // less @name: (but not @media/@include/...)
    return !!m && !AT_KEYWORDS.has(m[1].toLowerCase());
  };
  const tokensOf = (l) => {
    const out = [];
    for (const m of l.matchAll(/#[0-9a-fA-F]{3,8}\b/g)) out.push(m[0].toLowerCase()); // colors
    const cleaned = l.replace(/#[0-9a-fA-F]{3,8}\b/g, '').replace(/"[^"]*"/g, '').replace(/'[^']*'/g, '');
    for (const m of cleaned.matchAll(/(?<![\w.$@#-])(\d+(?:\.\d+)?)(px|em|rem|%|vh|vw|vmin|vmax|ms|deg|fr|pt|ch|ex|rad|turn)?/g)) {
      const num = m[1];
      if (num === '0' || num === '1') continue; // 0 and unitless 1 are not tokens
      out.push(num + (m[2] || ''));
    }
    return out;
  };
  const count = new Map();
  const seenAt = new Map();
  const sViols = [];
  const sWarns = [];
  for (let i = 0; i < styleLines.length; i++) {
    const l = styleLines[i];
    if (/^\s*(\/\/|\*|\/\*)/.test(l)) continue; // comment
    if (excludedAt('magic-numbers', i + 1)) continue;
    // literals inside preprocessor logic are magic numbers regardless of repetition
    if (/^\s*@(if|else|while|for|return|function)\b/.test(l) && /[^A-Za-z0-9_.#-]\d/.test(l)) {
      sWarns.push({ id: 'magic-numbers', msg: `Literal in stylesheet logic (extract a variable):\n${i + 1}: ${l.trim()}` });
    }
    if (isVarDecl(l)) continue; // the declaration line is the literal's rightful home
    for (const tok of tokensOf(l)) {
      count.set(tok, (count.get(tok) || 0) + 1);
      if (!seenAt.has(tok)) seenAt.set(tok, i + 1);
    }
  }
  const repeated = [...count.entries()].filter(([, c]) => c >= REPEAT_STYLE).sort((a, b) => b[1] - a[1]).slice(0, MAX_SHOWN);
  if (repeated.length) {
    sViols.push({
      id: 'magic-numbers',
      msg:
        'Repeated literals — extract a variable/token (spacing, color, breakpoint):\n' +
        repeated.map(([tok, c]) => `  ${tok} used ${c}× (first at line ${seenAt.get(tok)})`).join('\n'),
    });
  }
  finish(sViols, sWarns.slice(0, MAX_SHOWN));
}

const isTest = /(\.test\.|\.spec\.|\/__tests__\/|\/tests?\/)/.test(norm);
const isMig = /\/(migrations|alembic\/versions)\//.test(norm);
const lines = content.split('\n');
const viols = []; // { id, msg } — id names the check so excludeFooter can cite it
const warns = [];
// Line-keyed pick: gathers [lineNo, line] hits, dropping any line excluded for `id`
// (path-glob OR in-source marker), capped at `cap`. `match` is a regex, or (lines, i) => boolean
// for a check that reads the neighbouring lines.
const pick = (id, match, cap = MAX_SHOWN) => {
  if (excludedFile(id)) return [];
  const hit = typeof match === 'function' ? (i) => match(lines, i) : (i) => match.test(lines[i]);
  const out = [];
  for (let i = 0; i < lines.length && out.length < cap; i++) {
    if (hit(i) && !excludedAt(id, i + 1)) out.push([i + 1, lines[i]]);
  }
  return out;
};
const show = (hits) => hits.map(([n, l]) => `${n}: ${l.trim()}`).join('\n');

// claude-kit-ignore-start all
// This gate's OWN check definitions name the very tokens/patterns it flags (the rot
// markers, the dead-code traces, SELECT-shaped SQL). Excluding the block here is the
// canonical dogfood of the KIT-T051 in-source marker — without it the gate blocks its
// own source.
// 1. rot markers
const todo = pick('todo-markers', /\b(TODO|FIXME|XXX|HACK)\b/);
if (todo.length) viols.push({ id: 'todo-markers', msg: 'TODO/FIXME/XXX/HACK markers are not allowed in source:\n' + show(todo) });

// 2. dead-code trace comments
const dead = pick('dead-code', isDeadCodeTrace);
if (dead.length) viols.push({ id: 'dead-code', msg: 'Dead-code trace comments (delete it; git is the record):\n' + show(dead) });

// 3. magic numbers — skip native-linted langs, tests, migrations.
// Scan only EXECUTABLE CODE: numerics inside string/template literals, heredocs, and
// comments are prose, not constants (the KIT-T032 false positive — orient.mjs's prose
// heredoc carried "60-75k"/"70k"/"5-line"). `codeOnly` blanks every non-code span
// (keeping newlines so line numbers stay true) so the scan never sees those. The
// declaration/assignment skips below stay line-keyed against the ORIGINAL line.
// A file in the scratchpad (under the temp directory and in no git repo) is a note or a throwaway, never shipped code: no
// magic-number lint (KIT-T1385). A repo that happens to sit under the temp directory is still linted.
const scratchFile = !_gitRoot && isTempPath(file);
if (!NATIVE_LINTED.has(ext) && !SHELL_LIKE.has(ext) && !isTest && !isMig && !scratchFile && !excludedFile('magic-numbers')) {
  const codeLines = fragmentCodeLines(content);
  const hits = [];
  for (let i = 0; i < lines.length && hits.length < MAX_SHOWN; i++) {
    const raw = lines[i];
    const code = codeLines[i] ?? '';
    if (!/\d/.test(code)) continue; // no numerics survived stripping → all prose/comment
    if (excludedAt('magic-numbers', i + 1)) continue; // glob/marker-excluded line
    if (isDeclaration(raw, code)) continue;
    // KIT-T077 precision: values that are NAMED at the use site, or pure data rows.
    if (/^[\s\d.,;[\]{}()-]+$/.test(raw)) continue; // continuation row of a multi-line initializer
    if (/\b(parseInt|toString)\s*\([^)]*\d+\s*\)/.test(raw)) continue; // radix argument
    const stripped = cutNamedLiterals(code).replace(URL_PATH_TOKEN, '').replace(/\d+(px|em|rem)/g, '');
    if (firstMagicLiteral(stripped)) hits.push(`${i + 1}: ${raw.trim()}`);
  }
  if (hits.length) {
    viols.push({ id: 'magic-numbers', msg: `Magic numbers (${MAGIC_NUMBER_RULE}). Extract named constants:\n` + hits.join('\n') });
  }
}

// 4. SELECT *
const star = pick('select-star', /select\s+\*\s+from/i, MAX_SQL);
if (star.length) viols.push({ id: 'select-star', msg: 'SELECT * detected (enumerate columns):\n' + show(star) });

// 5. string-built SQL (warn — human review)
const sqlStr = pick('sql-injection', /(f"[^"]*\b(SELECT|INSERT|UPDATE|DELETE)\b|`[^`]*\${[^}]+}[^`]*\b(SELECT|INSERT|UPDATE|DELETE)\b)/, MAX_SQL);
if (sqlStr.length) warns.push({ id: 'sql-injection', msg: 'POSSIBLE string-built SQL (injection risk — parameterize/review):\n' + show(sqlStr) });
// claude-kit-ignore-end

// 6. comment prose: oversized blocks and history/conversation narration (KIT-T283, KIT-T207).
{
  const cf = commentFindings(content, ext, {
    skip: (id, line) => (line ? excludedAt(id, line) : excludedFile(id)),
    wholeFile: typeof (p.tool_input || {}).content === 'string',
  });
  viols.push(...cf.viols);
  warns.push(...cf.warns);
}

// 7. file length — file-keyed; a path glob or whole-file marker exempts it.
//
// Measured on the post-edit file (`postEdit`, defined with the exclusion helpers), not on
// an Edit's fragment. Every other check stays fragment-scoped: they are line-keyed at the
// diff, and re-scanning whole files would block an unrelated edit on pre-existing
// violations.
//
// An edit to a file already over the hard limit passes when it adds at most
// OVERSIZED_NET_GROWTH_ALLOWED net lines (KIT-T857); `preEditLength` is the on-disk size.
function preEditLength() {
  if (p.replay) return p.replay.baseLines;
  try {
    return readFileSync(file, 'utf8').replace(/\r\n/g, '\n').split('\n').length;
  } catch {
    return 0;
  }
}

// The block message says which case fired: a file already over the limit (the net lines this
// edit adds against the allowance), or an edit that pushes the file over the limit.
function fileLengthBlockMessage(before, after) {
  if (before > FILE_HARD) {
    const added = after - before;
    return `File length ${after} exceeds hard limit ${FILE_HARD}: the file was already ${before} lines before this edit, ` +
      `which adds ${added} net lines. An edit to a file already over the hard limit may add at most ` +
      `${OVERSIZED_NET_GROWTH_ALLOWED} net lines; an edit adding no more than that passes. Split the new code into its own module.`;
  }
  return `File length ${after} exceeds hard limit ${FILE_HARD}: this edit pushes the file over the hard limit from ${before} lines. ` +
    'Split it into cohesive modules.';
}

if (!excludedFile('file-length')) {
  const before = preEditLength();
  const len = postEdit().text.split('\n').length;
  const verdict = fileLengthVerdict(before, len);
  if (verdict === 'block') viols.push({ id: 'file-length', msg: fileLengthBlockMessage(before, len) });
  else if (verdict === 'warn') warns.push({ id: 'file-length', msg: `File length ${len} exceeds soft limit ${FILE_SOFT} — consider splitting.` });
}

// 8. seed-choice (KIT-D210). Sent as additionalContext: the stderr of an allowed PreToolUse call never reaches the agent.
if (ext === 'rhai' && !excludedFile('seed-choice')) {
  const seeded = seedChoiceWarning({ file, root: ROOT, ...postEdit(), fragment: content, skip: (n) => excludedAt('seed-choice', n) });
  if (seeded) {
    const additionalContext = seeded + excludeFooter('seed-choice');
    process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext } }));
  }
}

finish(viols, warns);
