// q-gap.mjs — q capability misses become kit-bug tickets (KIT-T286): an unknown query verb or a
// flag the verb does not take is a gap in q, not a reason to fall back to grep. The caller gets
// the ticket id to print.

import { fileKitBug } from './kit-bug.mjs';
import { SCOPED_VERBS } from './q-scope-flag.mjs';

const GLOBAL_FLAGS = new Set(['--json', '--no-db', '--root', '--topic', '--help']);
const VERB_FLAGS = {
  fts: ['--scope', '--project', '--limit', '--any'], inbox: ['--older-than'], confirmations: ['--older-than'], similar: ['--store', '--scopes'],
  sessions: ['--project'], recent: ['--limit'],open: ['--status', '--limit'], trail: [], orphans: [], rundown: [], governing: [], drift: [], mentions: [],
  children: [], backlinks: [], 'by-commit': [], 'doc-trail': [], topics: [], topic: [], 'next-id': [], regressions: [],
  supersedes: [], integrity: [], verify: [], session: [], said: [], show: ['--scope', '--project'], sql: [], lines: ['--rev', '--range', '--count', '--limit', '--clean-room'],
};

// A flag a caller reaches for on the wrong verb: the hint names the verb that takes it, so no gap is filed (KIT-T1304).
const FLAG_HINTS = {
  'fts:--path': 'q fts searches the work store (tickets, decisions, notes) and has no path scope; to search files under a path use `q code <text> --path <dir>`.',
  'code:--head-limit': 'q code caps its hits with --limit N (--limit 0 for all); there is no --head-limit.',
  'code:--ignore-case': 'For a search that ignores case use -i.',
  'code:--word-regexp': 'For whole words only use -w.',
  'code:--extended-regexp': 'For a regular expression use --regex.',
  'code:--files-with-matches': 'For file names only use -l.',
  'code:--count': 'For hit counts use -c.',
  'code:--only-matching': 'For the matched text only use -o.',
  'code:--context': 'For lines around each hit use -C N.',
};

/** The one-line hint for a flag on the wrong verb or in another tool's spelling, or ''. */
export const flagHint = (cmd, flag) => FLAG_HINTS[`${cmd}:${flag.split('=')[0]}`] || '';

/**
 * The hint for a flag the verb takes, written with `=value`, or ''. `formOf(name)` says what the verb's parser makes of
 * the bare name: 'switch', 'value' or ''.
 */
export function valueFormHint(flag, formOf) {
  const [name, ...rest] = flag.split('=');
  const form = rest.length ? formOf(name) : '';
  if (form === 'switch') return `${name} is a switch and takes no value: write ${name} alone to turn it on, leave it out to keep it off.`;
  return form ? `Separate the value with a space: write \`${name} ${rest.join('=')}\`.` : '';
}

/** Flags on `args` that `cmd` does not take ([] for verbs that parse their own flags). */
export function unsupportedFlags(cmd, args) {
  const base = VERB_FLAGS[cmd];
  if (!base) return [];
  const known = SCOPED_VERBS.has(cmd) ? [...base, '--scope', '--project'] : base;
  return args.filter((a) => /^--[a-z][a-z-]*$/.test(String(a)) && !GLOBAL_FLAGS.has(a) && !known.includes(a));
}

const INDEX_VERBS = ['code', 'sym', 'file'];

/** `word` when it is a verb of q, else ''. Another first word may be a search term. */
export const knownVerb = (word) => (INDEX_VERBS.includes(word) || Object.hasOwn(VERB_FLAGS, word) ? word : '');

/** What every gap ticket says of the query: kit tickets are public. */
export const UNSAID = "What was typed is not in this public ticket: see the project's search log on that machine.";

/** Files (or recurs) a flag `verb` does not take, or with no verb a verb q does not have; returns { id } or null. */
export function reportGap({ verb = '', project }) {
  const known = knownVerb(verb);
  const [shape, title] = known ? [`flag:${known}`, `'${known}' was given a flag it does not take`] : ['verb', 'a query verb q does not have'];
  return fileKitBug({ shape: `q-gap:${shape}`, title: `q gap: ${title}`, detail: UNSAID, project });
}
