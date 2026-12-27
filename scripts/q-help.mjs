// q-help.mjs — the full query surface (printed by --help/-h/help; the query-gate points agents here)
// and one verb's entry of it (`q <verb> --help`, KIT-T338).

import { CONFIRMATION_DAYS } from './q-inbox.mjs';
import { DEFAULT_DAYS as RECENT_DAYS } from './q-recent.mjs';
import { MS_PER_SECOND, SCAN_BUDGET_MS } from './q-scan-dir.mjs';
import { DEFAULT_LINES } from './q-lines.mjs';

const CONTINUATION = /^\s{3,}\S/;

/** The whole usage text. */
export const QUERY_SURFACE = `usage: q.mjs [--json] [--no-db] [--root <dir>] <query> [args]

  SCOPE: every [scope] argument defaults to the CWD project — a query answers about the
  repo you are standing in. Pass \`all\` (case-insensitive) for every project, or a project
  key (KIT, ST, …) for that one. Outside an adopted repo there is no key, so the default
  is every project. Applies to: open, inbox, confirmations, orphans, rundown, recent,
  regressions, supersedes, verify, and fts's --scope.

  open [scope] [--status todo|doing|review[,…]] [--limit N]
                              open items (todo|doing|review); --status narrows them; --limit N keeps the first N (0 = all)
  inbox [scope] [--older-than Nd]
                              untriaged captures — id, age, scope, type, file path
  confirmations [scope]       captures aged past the confirmation threshold
                              (>= ${CONFIRMATION_DAYS}d — they need a human)
  children <id>               items whose parent is <id>
  backlinks <id>              items that link TO <id> (any rel) — walk DOWN
  trail <id>                  walk UP <id>'s ancestry — governing decisions/docs/origin
  orphans [scope]             open tickets/decisions with NO outbound antecedent link
  governing <path...>         OPEN tickets/decisions that GOVERN the given file path(s)
  mentions <agent>            comments @mentioning <agent> across the project, with read state
  drift                       OPEN items naming a structural target path ABSENT from the tree
  by-commit <sha>             tickets caused-by / fixed-by <sha>
  doc-trail <id>              history events for <id>, newest first
  recent [Nd] [scope]         time-windowed digest (default ${RECENT_DAYS}d): decisions,
                              fixed, status moves, created — counts exact, lists capped;
                              --limit N caps every list at N (0 lists all)
  topics                      the generated topic index — slug, first/last date, count, gist
  topic <slug>                one topic's items, oldest first (also: q --topic <slug>)
  show <id> [<id> ...] [--project <name>] print each item in full (ticket, decision, note, question) from any store, after a header line per id; an unknown id among several prints its miss line and exits 1; --project pins one project's store
  code <text> [filters]       SEARCH CODE/DOCS/CONFIG/TICKETS (the grep replacement): ranked, compact, verified
                              filters: --regex -i -w --fuzzy  --kind code|doc|config|ticket  --lang rust
                              --multiline (-U)  a regex over the whole file: . matches a newline, ^ $ per line, \n in the pattern;
                              hits show line ranges (path:12-14), a match spanning over 50 lines is dropped; with -i -w -C -o -l -c
                              --path crates/sim  --not-path <glob|dir> (repeatable; drops matches)
                              --glob <glob> (-g, --include; repeatable; keeps only matching paths; !glob drops)  -C n|-A n|-B n  -l (files) -c (counts) -o (matched text only)  --limit N (0=all)
                              --legacy  include the repo's frozen legacy_dir (.ai/config.yml), left out of every answer by default
                              --clean-room  (code, sym, file, lines) never answer from the project's closed_paths (.ai/config.yml): a named
                              closed target is refused; a brief tagged [clean-room: <reason>] is held to it by clean-room-gate
                              --test | --not-test  keep only test files (tests/ dirs, test_x, x_test, x.test.*, x.spec.*) | drop them
                              --project <name>  search that registered project's checkout (name or id key), e.g. the kit's scripts
                              --repo <project|dir>  --project, or --dir when it is a directory (bare --repo = the cwd repo, a no-op)
                              --dir <path>  another tree: inside a git work tree it is answered from that checkout's index (paths absolute);
                              logs, build output and plain directories are scanned on demand, stopping after ${SCAN_BUDGET_MS / MS_PER_SECOND} s with a notice
                              --rev <rev>  search the files as COMMITTED at a revision (HEAD, HEAD~2, a branch, a sha), read from git with no
                              checkout, e.g. q code ChordBank --rev HEAD --path src/a.cc --path docs (paths read path@rev:line)
                              --registry <crate-version|crate>  search one dependency crate's source (cargo registry or a vendor dir), paths absolute;
                              a bare crate resolves to the one version Cargo.lock pins, e.g. q code force --registry rapier3d-0.25.1 --lang rust
  lines <file...> [--rev <rev>] [--range A-B|A-|N|-N] [--count] [--limit N]
                              read a line range of a file (the working copy, or as committed at --rev) or count its lines (--count); any
                              file, logs outside the index included; no range reads from line 1 up to --limit (default ${DEFAULT_LINES}, 0 = all);
                              -N = the last N lines, e.g. q lines src/a.cc --rev HEAD --range 10-40 | q lines run.log --count
  sym [<name>] [--type fn,struct,impl,use,mod,…] [--fuzzy] [--lang L] [--path P] [--not-path G] [--glob G] [--registry <crate>]
                              definitions, impls, uses and the mod tree (Rust, WGSL, JS/TS, Python, md, toml; Cargo.lock pins as type package, version in the scope column)
  file <substring|glob> [--not-path G]
                              find files by path across the repo and its framework submodule
  fts [--scope <s>|--project <p>] [--limit N] [--any] <q...>
                              full-text search title+body (default: this project + its adopted framework stores;
                              --project takes a registered project's name or id key, as cap does; --limit N caps hits, 0 = all;
                              --any = items holding any term; used automatically when none holds them all, plus doc/config lines);
                              then 'also in code': the few code definitions the terms name
  similar [--store <s>] <t>   likely-duplicate items (dedup, suggest-only) — cross-scope
  next-id <scope> <type>      O(1) next free id (max(num)+1)
  rundown [scope]             per-scope open-item counts (\`rundown all\` = every project)
  regressions [scope]         regression chain data (index-tickets)
  supersedes [scope]          supersede chain data (index-tickets)
  integrity                   orphan parents / dangling links / gaps — cross-scope
  gates [agent|plan|question|source|reply] every requirement and exact accepted tag form of a gated tool (Agent dispatch, ExitPlanMode, AskUserQuestion,
                              a shell call that changes source, the closing reply of a turn), read from the gate code; read it before the first call to that tool (KIT-D147)
  gates agent|question|reply --draft <file>   dry run of every check of that gate on a draft, each failure with its fix (KIT-T1451, KIT-T1733)
  sql 'SELECT ...'            ad-hoc read-only SQL
  verify [scope]              cache staleness self-check (exit 1 = stale)
  sessions [--project <s>]    list Claude Code terminal sessions, newest first (KIT-T100)
  session <id-prefix>         timestamped conversation dump of one session
  said <words...>             full-text search what was SAID across all sessions
`;

/** The entry for `verb` in the surface (its line plus indented continuations), or null when none. */
export function verbHelp(verb) {
  const lines = QUERY_SURFACE.split('\n');
  const at = lines.findIndex((l) => l.startsWith(`  ${verb} `) || l === `  ${verb}`);
  if (at < 0) return null;
  let end = at + 1;
  while (end < lines.length && CONTINUATION.test(lines[end])) end++;
  return `${lines.slice(at, end).join('\n')}\n`;
}
