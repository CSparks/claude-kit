#!/usr/bin/env node
// registry-set.mjs — change the machine registry on purpose. The hooks that record a project from repo content
// never replace the data repo or move a recorded project (hooks/lib/registry.mjs); this is the way to do either.
//
//   node scripts/registry-set.mjs data-root <path>            the central data repo
//   node scripts/registry-set.mjs project <name> <repo path>  where a project's checkout is
//   node scripts/registry-set.mjs exclude <path>              a tree the kit stays out of (KIT-T447): hooks inert, q/cap/t refuse
//   node scripts/registry-set.mjs kit-repo <path>             the kit checkout the web page server (Vite) runs from (KIT-T1896)
//
//   setDataRoot(path) / setProject(name, path) / addExcluded(path) / setKitRepo(path) -> the registry written

import { resolve } from 'node:path';
import { isMain } from './is-main.mjs';
import { readRegistry, registryPath, writeRegistry } from '../hooks/lib/registry.mjs';
import { excludedRoot } from '../hooks/lib/excluded-trees.mjs';
import { isKitCheckout } from '../hooks/lib/kit-checkout.mjs';

export const PROJECT_NAME = /^\w[\w.-]*$/;

export function setDataRoot(path) {
  if (!path) throw new Error('registry-set: data-root needs a path');
  const reg = { ...readRegistry(), dataRoot: resolve(path) };
  writeRegistry(reg);
  return reg;
}

export function setProject(name, path) {
  if (!PROJECT_NAME.test(name || '') || name.includes('..')) throw new Error(`registry-set: "${name}" is not a project name (word characters, dot, hyphen)`);
  if (!path) throw new Error('registry-set: project needs a repo path');
  const reg = readRegistry();
  reg.projects[name] = resolve(path);
  writeRegistry(reg);
  return reg;
}

// The kit checkout the web page server runs from. Only this writer sets it (never recordProject); the folder must be the kit itself.
export function setKitRepo(path) {
  if (!path) throw new Error('registry-set: kit-repo needs the kit checkout path');
  const repo = resolve(path);
  if (!isKitCheckout(repo)) throw new Error(`registry-set: ${repo} is not the claude-kit checkout (its package.json must be named claude-kit)`);
  const reg = { ...readRegistry(), kitRepo: repo.replace(/\\/g, '/') };
  writeRegistry(reg);
  return reg;
}

// A root already under an excluded tree is left as it is.
export function addExcluded(path) {
  if (!path) throw new Error('registry-set: exclude needs a path');
  const reg = readRegistry();
  if (excludedRoot(path)) return reg;
  reg.excluded = [...reg.excluded, resolve(path).replace(/\\/g, '/')];
  writeRegistry(reg);
  return reg;
}

if (isMain(import.meta.url)) {
  const [verb, ...rest] = process.argv.slice(2);
  try {
    if (verb === 'data-root') setDataRoot(rest[0]);
    else if (verb === 'project') setProject(rest[0], rest[1]);
    else if (verb === 'exclude') addExcluded(rest[0]);
    else if (verb === 'kit-repo') setKitRepo(rest[0]);
    else throw new Error('usage: registry-set.mjs data-root <path> | project <name> <repo path> | exclude <path> | kit-repo <kit checkout path>');
    console.log(`registry: updated (${registryPath()})`);
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
