// chain-pins.mjs — the submodule pointers a superproject push carries when the same command commits them first
// (KIT-T1639): `git add -- sub && git commit -m pin && git push` pushes the commit the chain makes, not the HEAD the
// gate reads before the command runs. Only a chain whose effect on the pointers is certain is read; anything else
// answers null and the push is judged against HEAD, so an unpinned or unpushed pointer is never waved through.
//
//   chainedPins(top, prior, rootOf) -> Map(path -> sha) the last commit of `top` in the chain records, or null when no
//     commit of `top` runs there or the chain cannot be read with certainty
//     prior:  the git calls before the push, in order ({ sub, args, dir }, pushChains); null = unknown
//     rootOf: dir -> the work-tree top of the repo a call there runs in

import { isAbsolute, posix } from 'node:path';
import { gitTry } from './exec.mjs';
import { gitlinkPaths, stagedPin, treePin, worktreePin } from './gitlinks.mjs';

const LEAVES_PINS = new Set(['status', 'diff', 'log', 'show', 'rev-parse', 'ls-files', 'fetch', 'push']);
const UNREAD = Symbol('unread');

const ADD = {
  shortValue: '',
  longValue: new Set(),
  dry: ['n', '--dry-run'],
  every: ['A', '--all', '--no-ignore-removal', 'u', '--update'],
  unreadable: ['p', 'i', 'e', '--patch', '--interactive', '--edit', '--pathspec-from-file'],
};
const COMMIT = {
  shortValue: 'mFCct',
  attachedOnly: 'uS',
  longValue: new Set(['--message', '--file', '--reuse-message', '--reedit-message', '--author', '--date', '--template', '--cleanup', '--fixup', '--squash', '--trailer']),
  dry: ['--dry-run'],
  every: ['a', '--all'],
  include: ['i', '--include'],
  unreadable: ['p', '--patch', '--interactive', '--pathspec-from-file'],
};

/** The flags and pathspecs of one git call's arguments, read by the option table of its subcommand. */
function parseArgs(args, table) {
  const flags = new Set();
  const specs = [];
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '--') { specs.push(...args.slice(i + 1)); break; }
    if (a.startsWith('--')) {
      const [name] = a.split('=');
      flags.add(name);
      if (table.longValue.has(name) && !a.includes('=')) i++;
    } else if (a.startsWith('-') && a.length > 1) {
      for (let c = 1; c < a.length; c++) {
        flags.add(a[c]);
        if ((table.attachedOnly || '').includes(a[c])) break;
        if (table.shortValue.includes(a[c])) { if (c === a.length - 1) i++; break; }
      }
    } else specs.push(a);
  }
  const has = (names = []) => names.some((n) => flags.has(n));
  return { has, specs };
}

const fwd = (p) => p.replace(/\\/g, '/');

/**
 * The gitlink paths a call's pathspecs name, or UNREAD when one is magic, a glob or absolute. A relative spec is read
 * against git's own prefix for the call's directory, so a short (8.3) and a long spelling of one folder agree.
 */
function covered(dir, specs, paths) {
  if (specs.some((s) => /^:|[*?[]/.test(s) || isAbsolute(s) || /^[A-Za-z]:/.test(s))) return UNREAD;
  if (!specs.length) return [];
  const prefix = gitTry(['rev-parse', '--show-prefix'], dir);
  if (!prefix.ok) return UNREAD;
  const rels = specs.map((s) => posix.normalize(posix.join(prefix.out.trim(), fwd(s))).replace(/\/+$/, ''));
  if (rels.some((r) => r === '..' || r.startsWith('../'))) return UNREAD;
  return paths.filter((p) => rels.some((r) => r === '.' || r === p || p.startsWith(`${r}/`)));
}

// A submodule ignore setting can keep `add` or `commit -a` from staging the pointer: such a chain is not read.
const IGNORE_KEYS = '^(diff\\.ignoresubmodules|submodule\\..*\\.ignore)$';
const ignoresSubmodules = (top) => gitTry(['config', '--get-regexp', IGNORE_KEYS], top).ok
  || gitTry(['config', '-f', '.gitmodules', '--get-regexp', '\\.ignore$'], top).ok;

export function chainedPins(top, prior, rootOf) {
  if (!prior || !prior.length) return null;
  const paths = gitlinkPaths(top);
  if (!paths.length || ignoresSubmodules(top)) return null;
  const pinsBy = (read) => new Map(paths.map((p) => [p, read(p)]));
  const checkout = pinsBy((p) => worktreePin(top, p));
  const index = pinsBy((p) => stagedPin(top, p));
  let head = pinsBy((p) => treePin(top, 'HEAD', p));
  let committed = false;
  const stage = (list) => list.forEach((p) => index.set(p, checkout.get(p)));
  for (const call of prior) {
    if (LEAVES_PINS.has(call.sub)) continue;
    if (rootOf(call.dir) !== top || (call.sub !== 'add' && call.sub !== 'commit')) return null;
    const table = call.sub === 'add' ? ADD : COMMIT;
    const { has, specs } = parseArgs(call.args, table);
    if (has(table.unreadable)) return null;
    if (has(table.dry)) continue;
    const named = covered(call.dir, specs, paths);
    if (named === UNREAD) return null;
    if (call.sub === 'add') {
      stage(has(table.every) && !specs.length ? paths : named);
      continue;
    }
    if (has(table.every)) {
      if (specs.length) return null;
      stage(paths);
      head = new Map(index);
    } else if (specs.length && !has(table.include)) {
      stage(named);
      head = new Map(paths.map((p) => [p, named.includes(p) ? checkout.get(p) : head.get(p)]));
    } else {
      stage(named);
      head = new Map(index);
    }
    committed = true;
  }
  return committed ? head : null;
}
