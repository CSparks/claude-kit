// narrow-check.mjs — a cargo command over named packages only (KIT-T2209, KIT-D211): the landing gate, the submit
// precheck and an auto-pin narrow their compile checks here.
//
//   narrowed(command, names, { nested?, lock? }) -> the command with --workspace replaced by one -p per name (appended when
//       it has no --workspace). A nested workspace drops every --features; elsewhere a `package/feature` stays only when a
//       named package is that package or depends on it directly in `lock` (cargo-lock.mjs), which is what cargo accepts.
//   checksOf(check, { crates, workspaces, cwd }) -> `check` over the selected crates, one command per workspace; [] for none

import { join } from 'node:path';
import { readLock } from './cargo-lock.mjs';

const WORKSPACE_FLAGS = new Set(['--workspace', '--all']);
const FEATURE_FLAGS = new Set(['--features', '-F']);
const withoutFeatures = (tokens) => tokens.filter((t, i) => !FEATURE_FLAGS.has(t) && !FEATURE_FLAGS.has(tokens[i - 1]));

function selectedFeatures(tokens, names, lock) {
  const accepted = (feature) => {
    const [pkg, own] = feature.split('/');
    return own === undefined || names.includes(pkg) || names.some((n) => lock?.get(n)?.deps.includes(pkg));
  };
  const out = [];
  for (let i = 0; i < tokens.length; i++) {
    if (!FEATURE_FLAGS.has(tokens[i])) { out.push(tokens[i]); continue; }
    const kept = String(tokens[i + 1]).split(',').filter(accepted);
    if (kept.length) out.push(tokens[i], kept.join(','));
    i++;
  }
  return out;
}

export function narrowed(command, names, { nested = false, lock = null } = {}) {
  const tokens = String(command).trim().split(/\s+/);
  const scope = names.flatMap((n) => ['-p', n]);
  const at = tokens.findIndex((t) => WORKSPACE_FLAGS.has(t));
  const out = at === -1 ? [...tokens, ...scope] : [...tokens.slice(0, at), ...scope, ...tokens.slice(at + 1).filter((t) => !WORKSPACE_FLAGS.has(t))];
  return (nested ? withoutFeatures(out) : selectedFeatures(out, names, lock)).join(' ');
}

/** What a command for a nested workspace starts with; nothing for the root. */
export const inWorkspace = (dir) => (dir ? `cd ${dir} && ` : '');

export function checksOf(check, { crates, workspaces, cwd }) {
  const byWorkspace = new Map();
  for (const name of crates.keys()) {
    const ws = workspaces.get(name) || '';
    byWorkspace.set(ws, [...(byWorkspace.get(ws) || []), name]);
  }
  const lock = byWorkspace.has('') ? readLock(join(cwd, 'Cargo.lock')) : null;
  return [...byWorkspace].map(([ws, names]) => `${inWorkspace(ws)}${narrowed(check, names, ws ? { nested: true } : { lock })}`);
}
