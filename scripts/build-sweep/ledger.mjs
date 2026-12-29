// ledger.mjs — what the machine's build folders held when last measured, so no build has to walk them (KIT-T2267).
//
//   ledgerDir()                     -> <sweepHome>/claude-kit-build-storage
//   rememberFolder(dir) / knownFolders() / forgetFolder(dir)   the build folders seen so far, by a walk or by a build
//   readMeasure(profile) / writeMeasure(profile, record) / allMeasures()   survey.mjs's record of one profile folder
//   readSizes(profile) / readItems(profile)   the record's `sizes` and `items` (inventory.mjs), kept in files of their own because they
//                                             are large; no items on record = undefined
//     allMeasures drops the record of a profile folder that is gone
//   readDrive(id) / patchDrive(id, patch)     { lastClearing, exhaustedAt, accessTimes } of one drive
//   readNote(name) / writeNote(name, value)   one small JSON value of the sweep itself (when it last walked everything)
//   claimSweep() -> release() | null           one sweep at a time on this machine; a dead holder's claim is taken over
//
// One file per folder, profile and drive, each replaced whole: parallel builds never lose each other's entry, and a file that
// cannot be read counts as absent.

import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join, relative, resolve } from 'node:path';
import { pathKey } from '../../hooks/lib/stat-cache.mjs';
import { pidAlive } from '../broker/lock.mjs';
import { sweepHome } from './receipt.mjs';

const FOLDER = 'folder';
const MEASURE = 'measure';
const SIZES = 'sizes';
const ITEMS = 'items';
const DRIVE = 'drive';
const NOTE = 'note';
const CLAIM = 'sweep.lock';

export const ledgerDir = () => join(sweepHome(), 'claude-kit-build-storage');

const fileOf = (kind, key) => join(ledgerDir(), `${kind}-${pathKey(key)}.json`);
const readJson = (file) => {
  try {
    return JSON.parse(readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
};

function writeJson(file, value) {
  mkdirSync(ledgerDir(), { recursive: true });
  const temporary = `${file}.${process.pid}.tmp`;
  writeFileSync(temporary, JSON.stringify(value));
  renameSync(temporary, file);
}

function readAll(kind) {
  let names = [];
  try {
    names = readdirSync(ledgerDir());
  } catch {
    return [];
  }
  return names.filter((n) => n.startsWith(`${kind}-`) && n.endsWith('.json')).map((n) => readJson(join(ledgerDir(), n))).filter(Boolean);
}

export const rememberFolder = (dir) => {
  const file = fileOf(FOLDER, resolve(dir));
  if (!existsSync(file)) writeJson(file, { dir: resolve(dir) });
};
export const forgetFolder = (dir) => rmSync(fileOf(FOLDER, resolve(dir)), { force: true });
export const knownFolders = () => readAll(FOLDER).map((r) => r.dir).filter(Boolean);

export const readMeasure = (profile) => readJson(fileOf(MEASURE, profile));
export const readSizes = (profile) => readJson(fileOf(SIZES, profile)) || {};
export function readItems(profile) {
  const items = readJson(fileOf(ITEMS, profile));
  return Array.isArray(items) ? items.map((it) => ({ ...it, paths: it.paths.map((p) => join(profile, p)) })) : undefined;
}

export function writeMeasure(profile, { sizes, items, ...record }) {
  writeJson(fileOf(MEASURE, profile), { ...record, profile });
  if (sizes) writeJson(fileOf(SIZES, profile), sizes);
  if (items) writeJson(fileOf(ITEMS, profile), items.map((it) => ({ ...it, paths: it.paths.map((p) => relative(profile, p)) })));
}

function dropMeasure(profile) {
  for (const kind of [MEASURE, SIZES, ITEMS]) rmSync(fileOf(kind, profile), { force: true });
}

export function allMeasures() {
  return readAll(MEASURE).filter((r) => {
    if (!r.profile || !Number.isFinite(r.total)) return false;
    if (existsSync(r.profile)) return true;
    dropMeasure(r.profile);
    return false;
  });
}

export const readDrive = (id) => readJson(fileOf(DRIVE, id)) || {};
export const patchDrive = (id, patch) => writeJson(fileOf(DRIVE, id), { ...readDrive(id), id, ...patch });

export const readNote = (name) => readJson(fileOf(NOTE, name));
export const writeNote = (name, value) => writeJson(fileOf(NOTE, name), value);

export function claimSweep() {
  const file = join(ledgerDir(), CLAIM);
  mkdirSync(ledgerDir(), { recursive: true });
  const claim = () => {
    try {
      writeFileSync(file, JSON.stringify({ pid: process.pid, host: hostname() }), { flag: 'wx' });
      return true;
    } catch {
      return false;
    }
  };
  if (!claim()) {
    const holder = readJson(file);
    if (holder && holder.host === hostname() && pidAlive(holder.pid)) return null;
    rmSync(file, { force: true });
    if (!claim()) return null;
  }
  return () => rmSync(file, { force: true });
}
