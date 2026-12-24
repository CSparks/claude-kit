#!/usr/bin/env node
// Builds a copy of the plugin in which the hook service answers the events of served.json, to try with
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
const INDENT = 2;

/** The wiring with each served line taken out, the module in its place and the command that confirms it loaded. */
export function withModule(wiring, served) {
  const isServed = (event, matcher, command) => served.some((row) => (
    row.event === event && row.matcher === (matcher ?? '') && command.endsWith(`compat-run.mjs" ${[row.script, ...row.args].join(' ')}`)));
  const events = Object.entries(wiring.hooks).map(([event, groups]) => {
    const kept = groups.map((group) => ({ ...group, hooks: group.hooks.filter((line) => !isServed(event, group.matcher, line.command)) }));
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
  const served = JSON.parse(readFileSync(join(folder, 'hooks', 'service-module', 'served.json'), 'utf8'));
  writeFileSync(file, `${JSON.stringify(withModule(JSON.parse(readFileSync(file, 'utf8')), served), null, INDENT)}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const [folder, program] = process.argv.slice(2);
  if (!folder || !program) throw new Error('usage: trial.mjs <folder> <built hook-service program>');
  build(resolve(folder), resolve(program));
  console.log(`claude --plugin-dir "${resolve(folder)}"`);
}
