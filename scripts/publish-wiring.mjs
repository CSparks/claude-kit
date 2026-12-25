// publish-wiring.mjs — whether an export's hooks.json loads the hook service's module and names only files it holds
// (KIT-T2283). A copy that fails this would be published with its service never started and nothing saying so.
//
//   wiringFaults(tree) -> one line per fault; none for a tree without the module

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const HOOKS = 'hooks';
const WIRING = 'hooks.json';
/** As hooks.json names it: relative to the hooks folder. */
const MODULE = './service-module/module.js';
const ROOTED = /\$\{CLAUDE_PLUGIN_ROOT\}\/([^"'\s]+)/g;
/** The hook scripts a launcher line runs, named after the launcher: `compat-run.mjs" pre-write.mjs`. */
const LAUNCHED = /compat-run\.mjs"?((?:\s+[^\s"']+)+)/;

function named(wiring) {
  const commands = Object.values(wiring.hooks ?? {}).flat().flatMap((group) => group.hooks ?? []).map((line) => line.command ?? '');
  const rooted = commands.flatMap((command) => [...command.matchAll(ROOTED)].map((found) => found[1]));
  const launched = commands.flatMap((command) => (LAUNCHED.exec(command)?.[1].trim().split(/\s+/) ?? [])
    .filter((word) => word.endsWith('.mjs')).map((word) => `${HOOKS}/${word}`));
  const modules = (wiring.modules ?? []).map((path) => join(HOOKS, path).replace(/\\/g, '/'));
  return [...new Set([...modules, ...rooted, ...launched])];
}

export function wiringFaults(tree) {
  if (!existsSync(join(tree, HOOKS, MODULE))) return [];
  let wiring;
  try {
    wiring = JSON.parse(readFileSync(join(tree, HOOKS, WIRING), 'utf8'));
  } catch (error) {
    return [`${HOOKS}/${WIRING} cannot be read (${error.message})`];
  }
  const unloaded = (wiring.modules ?? []).includes(MODULE) ? [] : [`${HOOKS}/${WIRING} does not load ${MODULE} in \`modules\``];
  return [...unloaded, ...named(wiring).filter((path) => !existsSync(join(tree, path))).map((path) => `${HOOKS}/${WIRING} names ${path}, which the copy does not hold`)];
}
