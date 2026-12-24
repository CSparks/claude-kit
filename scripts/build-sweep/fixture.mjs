// fixture.mjs — cargo build folders of any age for the build-sweep tests, in a scratch tree with a private ledger.
//
//   scratch(name)      -> { root, home, at(...parts), remove() }   `home` is CLAUDE_KIT_SWEEP_HOME from then on
//   put(path, ageDays, bytes?)                                    a file last written and read `ageDays` ago
//   unit(profile, { pkg, unit, hash, ageDays, readDays?, bytes?, files? })   one compiled unit: its record and its files in deps/
//   session(profile, name, ageDays, bytes?)                      one crate's incremental folder
//   buildFolder(dir, profile?) -> the profile folder             a signed cargo target folder with cargo's lock file
//   listing(dir) -> [relative path]                              every file under dir
//   QUIET              the operating-system reads of a machine where nothing builds; the lock is always had
//   limits(capBytes, floorBytes?) -> an enforcing configuration

import { mkdirSync, mkdtempSync, readdirSync, realpathSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, sep } from 'node:path';
import { ENFORCE, GIB } from './storage-config.mjs';

export const DAY = 24 * 60 * 60 * 1000;
const SIZE = 100;
const IDLE_DAYS = 14;
const NO_FLOOR = 1;
const SIGNATURE = 'Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n';

export function scratch(name) {
  const base = realpathSync.native(mkdtempSync(join(tmpdir(), `${name}-`)));
  const root = join(base, 'dev');
  const home = join(base, 'home');
  for (const dir of [root, home]) mkdirSync(dir, { recursive: true });
  process.env.CLAUDE_KIT_SWEEP_HOME = home;
  return { root, home, at: (...parts) => join(root, ...parts), remove: () => rmSync(base, { recursive: true, force: true }) };
}

export const aged = (path, ageDays, readDays = ageDays) => utimesSync(path, new Date(Date.now() - readDays * DAY), new Date(Date.now() - ageDays * DAY));

export function put(path, ageDays, bytes = SIZE) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, typeof bytes === 'string' ? bytes : 'x'.repeat(bytes));
  aged(path, ageDays);
}

export function unit(profile, { pkg, unit: name, hash, ageDays, readDays = ageDays, bytes = SIZE, files = [`lib${pkg}-${hash}.rlib`] }) {
  const record = join(profile, '.fingerprint', `${pkg}-${hash}`);
  put(join(record, name), ageDays, hash);
  aged(join(record, name), ageDays, readDays);
  put(join(record, 'invoked.timestamp'), ageDays);
  for (const file of files) put(join(profile, 'deps', file), ageDays, bytes);
}

export function session(profile, name, ageDays, bytes = SIZE) {
  const dir = join(profile, 'incremental', name);
  put(join(dir, 's-1-abc', 'dep-graph.bin'), ageDays, bytes);
  for (const d of [join(dir, 's-1-abc'), dir]) aged(d, ageDays);
}

export function buildFolder(dir, profile = 'debug') {
  put(join(dir, 'CACHEDIR.TAG'), 1, SIGNATURE);
  const path = join(dir, profile);
  put(join(path, '.cargo-lock'), 1, 0);
  mkdirSync(join(path, 'deps'), { recursive: true });
  return path;
}

export const listing = (dir) => readdirSync(dir, { withFileTypes: true, recursive: true })
  .filter((e) => !e.isDirectory()).map((e) => relative(dir, join(e.parentPath, e.name)).split(sep).join('/')).sort();

const quietProcess = { pid: 1, name: 'explorer.exe', exe: '', cmd: '' };
export const QUIET = { processes: () => [quietProcess], budgetHolds: () => [], lock: async () => ({ release: async () => {} }), lockedNow: () => false };

export const limits = (capBytes, floorBytes = NO_FLOOR) => ({ mode: ENFORCE, idleDays: IDLE_DAYS, capGb: capBytes / GIB, floorGb: floorBytes / GIB, drives: {} });
