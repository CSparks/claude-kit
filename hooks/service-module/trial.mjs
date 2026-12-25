#!/usr/bin/env node
// Builds a copy of the plugin in which the hook service answers the events of `ANSWERED`, to try with
// `claude --plugin-dir <folder>`: it replaces the installed plugin of the same name in that session only.
//
//   node hooks/service-module/trial.mjs <folder> <built hook-service program>
//
// The copy is the commit HEAD names. hooks/hooks.json of the repo stays as it is; `withModule` is the one change to it.

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const ARCHIVE_MAX_BYTES = 1 << 30;
const MODULE = './service-module/module.js';
const GUARD = 'node "${CLAUDE_PLUGIN_ROOT}/hooks/service-module/loaded.mjs"';
const LAUNCHER = 'compat-run.mjs"';
const INDENT = 2;

/** The groups of hooks.json whose events the module sends to the service, which knows their hooks. */
export const ANSWERED = [{ event: 'PreToolUse', matcher: 'Workflow' }, { event: 'SubagentStart', matcher: '' }];

/** The wiring with the module in the place of the lines it answers for, and the command that confirms it loaded. */
export function withModule(wiring) {
  const isAnswered = (event, matcher = '') => ANSWERED.some((row) => row.event === event && row.matcher === matcher);
  const events = Object.entries(wiring.hooks).map(([event, groups]) => {
    const kept = groups.map((group) => (isAnswered(event, group.matcher) ? { ...group, hooks: group.hooks.filter((line) => !line.command.includes(LAUNCHER)) } : group));
    return [event, kept.filter((group) => group.hooks.length)];
  });
  const hooks = Object.fromEntries(events.filter(([, groups]) => groups.length));
  hooks.SessionStart = [...(hooks.SessionStart ?? []), { hooks: [{ type: 'command', command: GUARD }] }];
  return { ...wiring, modules: [MODULE], hooks };
}

function build(folder, program) {
  mkdirSync(join(folder, 'bin'), { recursive: true });
  const tar = execFileSync('git', ['-C', ROOT, 'archive', '--format=tar', 'HEAD', '--', '.', ':(exclude)rust'], { maxBuffer: ARCHIVE_MAX_BYTES });
  execFileSync('tar', ['-x'], { cwd: folder, input: tar });
  copyFileSync(program, join(folder, 'bin', basename(program)));
  const file = join(folder, 'hooks', 'hooks.json');
  writeFileSync(file, `${JSON.stringify(withModule(JSON.parse(readFileSync(file, 'utf8'))), null, INDENT)}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const [folder, program] = process.argv.slice(2);
  if (!folder || !program) throw new Error('usage: trial.mjs <folder> <built hook-service program>');
  build(resolve(folder), resolve(program));
  console.log(`claude --plugin-dir "${resolve(folder)}"`);
}
