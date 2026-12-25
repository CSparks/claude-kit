// framework-drift.mjs — every framework checkout on this machine that holds uncommitted, unpushed or stashed work (KIT-D202,
// KIT-D203), with its age. Work set aside in a checkout nobody reads is how a framework drifts apart; the census is read only.
// A census over many large checkouts costs seconds, so one taken in the last CACHE_FRESH_MS is reused by every session start.
//
//   frameworkDriftSection(ctx) -> pushes the block onto ctx.out; silent when every checkout is on its origin/main

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { driftCensus, driftLines } from '../framework-drift/census.mjs';
import { cacheDir } from '../../../lib/stat-cache.mjs';

const CACHE_FRESH_MS = 5 * 60 * 1000;
const CACHE_FILE = 'framework-drift.json';

function cachedCensus(now) {
  try {
    const saved = JSON.parse(readFileSync(join(cacheDir(), CACHE_FILE), 'utf8'));
    return now - saved.at < CACHE_FRESH_MS ? saved.census : null;
  } catch {
    return null;
  }
}

function saveCensus(census, now) {
  try {
    mkdirSync(cacheDir(), { recursive: true });
    writeFileSync(join(cacheDir(), CACHE_FILE), JSON.stringify({ at: now, census }));
  } catch {
    /* an unwritten cache only costs the next start a census */
  }
}

export function frameworkDriftSection({ out }) {
  try {
    const now = Date.now();
    let census = cachedCensus(now);
    if (!census) {
      census = driftCensus();
      saveCensus(census, now);
    }
    const lines = driftLines(census, { now });
    if (lines.length) out.push('', '--- FRAMEWORK DRIFT ---', ...lines);
  } catch {
    /* the census is best-effort */
  }
}
