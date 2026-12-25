#!/usr/bin/env node
// hydrate-fill.mjs — reads into the cache what an older kit version sharing it left out: the frontmatter rows and the
// links added since (KIT-T2283). The service's watcher runs it in the background after a full comparison.
//
//   node scripts/hydrate-fill.mjs [--db <path>]
//   fill({ dbPath, sources }) -> how many files were read; 0 for no database, or one of another schema version
//
// It never builds or rebuilds the database. Files are written a few at a time, each group in a transaction of its own,
// so another writer waits for one group at most and an interrupted run keeps what it has done.

import { existsSync } from 'node:fs';
import { resolveEngine } from './db-engine.mjs';
import { SCHEMA_VERSION, defaultDbPath, hydrationSources } from './hydrate-db.mjs';
import { applyPlan, fillPlans } from './hydrate-sync.mjs';
import { isMain } from './is-main.mjs';
import { lockTimeoutMs } from './q-lock.mjs';

const FILES_AT_ONCE = 100;

export async function fill({ dbPath = defaultDbPath(), sources = hydrationSources() } = {}) {
  const open = await resolveEngine();
  if (!open || !existsSync(dbPath)) return 0;
  const db = open(dbPath, { busyTimeoutMs: lockTimeoutMs() });
  let read = 0;
  try {
    if (db.all("SELECT value FROM meta WHERE key = 'schema_version'")[0]?.value !== SCHEMA_VERSION) return 0;
    for (const plan of fillPlans(db, sources, FILES_AT_ONCE)) {
      db.exec('BEGIN IMMEDIATE');
      try {
        read += applyPlan(db, plan).reparsed;
        db.exec('COMMIT');
      } catch (e) {
        db.exec('ROLLBACK');
        throw e;
      }
    }
    return read;
  } finally {
    db.close();
  }
}

if (isMain(import.meta.url)) {
  const at = process.argv.indexOf('--db');
  fill(at > 0 ? { dbPath: process.argv[at + 1] } : {}).then(
    (read) => process.stdout.write(`hydrate-fill: ${read} files read\n`),
    (e) => {
      process.stderr.write(`hydrate-fill: ${e && e.message ? e.message : e}\n`);
      process.exitCode = 1;
    },
  );
}
