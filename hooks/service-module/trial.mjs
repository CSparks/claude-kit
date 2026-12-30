#!/usr/bin/env node
// Builds a copy of the plugin in which the hook service answers every hook event, to try with `claude --plugin-dir <folder>`: it
// replaces the installed plugin of the same name in that session only.
//
//   node hooks/service-module/trial.mjs <folder> <built hook-service program>
//
// The copy is the commit HEAD names. hooks/hooks.json of the repo stays as it is; `WIRING` stands in its place.

import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const ARCHIVE_MAX_BYTES = 1 << 30;
const INDENT = 2;

/** hooks.json with the service: the module for every event, and the command that says when it did not load. */
export const WIRING = {
  $schema: 'https://json.schemastore.org/claude-code-settings.json',
  description: 'Every hook event goes to the hook service through service-module/module.js. loaded.mjs says at session start when that module did not load: no kit hook runs then.',
  modules: ['./service-module/module.js'],
  hooks: { SessionStart: [{ hooks: [{ type: 'command', command: 'node "${CLAUDE_PLUGIN_ROOT}/hooks/service-module/loaded.mjs"' }] }] },
};

function build(folder, program) {
  mkdirSync(join(folder, 'bin'), { recursive: true });
  const tar = execFileSync('git', ['-C', ROOT, 'archive', '--format=tar', 'HEAD', '--', '.', ':(exclude)rust'], { maxBuffer: ARCHIVE_MAX_BYTES, windowsHide: true });
  execFileSync('tar', ['-x'], { cwd: folder, input: tar, windowsHide: true });
  copyFileSync(program, join(folder, 'bin', basename(program)));
  writeFileSync(join(folder, 'hooks', 'hooks.json'), `${JSON.stringify(WIRING, null, INDENT)}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const [folder, program] = process.argv.slice(2);
  if (!folder || !program) throw new Error('usage: trial.mjs <folder> <built hook-service program>');
  build(resolve(folder), resolve(program));
  console.log(`claude --plugin-dir "${resolve(folder)}"`);
}
