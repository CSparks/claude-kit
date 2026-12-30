// publish-wiring.mjs — whether an export's hooks.json has every tool call judged by the hook service's client and names only
// files it holds (KIT-T2283). A copy that fails this would be published with its service never started and nothing saying so.
//
//   wiringFaults(tree) -> one line per fault, judged once the programs are built; none for a tree that lacks a Rust
//                         workspace or a hooks.json

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const HOOKS = 'hooks';
const WIRING = 'hooks.json';
const CLIENT = '${CLAUDE_PLUGIN_ROOT}/bin/kit-hook';
/** The door of the hook service, which a line of type `http` posts to (rust/crates/hook-service/src/door). */
const DOOR = /^http:\/\/127\.0\.0\.1:\d+\/claude\/PreToolUse$/;
/** A program of the published copy, named from the plugin's data folder. */
const PUBLISHED = /claude-kit-runtime\/current\/([^"'\s]+)/g;
/** The other way to have calls judged, as hooks.json names it: relative to the hooks folder. */
const MODULE = './service-module/module.js';
const ROOTED = /\$\{CLAUDE_PLUGIN_ROOT\}\/([^"'\s]+)/g;
/** The hook scripts a launcher line runs, named after the launcher: `compat-run.mjs" pre-write.mjs`. */
const LAUNCHED = /compat-run\.mjs"?((?:\s+[^\s"']+)+)/;

function named(wiring) {
  const commands = Object.values(wiring.hooks ?? {}).flat().flatMap((group) => group.hooks ?? []).map((line) => line.command ?? '');
  const rooted = commands.flatMap((command) => [ROOTED, PUBLISHED].flatMap((place) => [...command.matchAll(place)]).map((found) => found[1]));
  const launched = commands.flatMap((command) => (LAUNCHED.exec(command)?.[1].trim().split(/\s+/) ?? [])
    .filter((word) => word.endsWith('.mjs')).map((word) => `${HOOKS}/${word}`));
  const modules = (wiring.modules ?? []).map((path) => join(HOOKS, path).replace(/\\/g, '/'));
  return [...new Set([...modules, ...rooted, ...launched])];
}

/** The module, or the line whose failure refuses the call: with neither, a tool call that nothing judged would run. */
const judgesCalls = (wiring) => (wiring.modules ?? []).includes(MODULE) || (wiring.hooks?.PreToolUse ?? []).flatMap((group) => group.hooks ?? [])
  .some((line) => (line.command === CLIENT || DOOR.test(line.url ?? '')) && line.onFailure === 'block');

/** A program is named without the extension its file has on Windows. */
const held = (tree, path) => [path, `${path}.exe`].some((file) => existsSync(join(tree, file)));

export function wiringFaults(tree) {
  if (![join('rust', 'Cargo.toml'), join(HOOKS, WIRING)].every((file) => existsSync(join(tree, file)))) return [];
  let wiring;
  try {
    wiring = JSON.parse(readFileSync(join(tree, HOOKS, WIRING), 'utf8'));
  } catch (error) {
    return [`${HOOKS}/${WIRING} cannot be read (${error.message})`];
  }
  const unjudged = judgesCalls(wiring) ? [] : [`${HOOKS}/${WIRING} does not load ${MODULE}, and has no PreToolUse line that runs ${CLIENT} or posts to the door of the hook service and refuses the call when it fails`];
  return [...unjudged,...named(wiring).filter((path) => !held(tree, path)).map((path) => `${HOOKS}/${WIRING} names ${path}, which the copy does not hold`)];
}
