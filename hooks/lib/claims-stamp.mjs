// claims-stamp.mjs — the main-thread stamp that lets `claims --release` run (KIT-T1288).
// The PreToolUse hook hooks/claims-release-gate.mjs sees which caller made a Bash or PowerShell call (the payload carries the
// subagent id). For a MAIN-THREAD call that runs `claims --release <id>` it issues a one-use stamp bound to <id> and exports its
// nonce to that command in CLAUDE_KIT_CLAIMS_STAMP. scripts/claims.mjs (releaseDead) consumes it: no stamp, an unknown or spent
// nonce, a stamp for another id or one older than STAMP_TTL_MS refuses. A subagent's call is never stamped.
//
//   issueStamp(id, now?)                          -> nonce   (a file under <turn state>/claims-stamps)
//   consumeStamp(nonce, id, now?)                 -> true once for a fresh stamp of `id`, false otherwise
//   stampedCommand(command, toolName, nonce)      -> the command with the nonce exported in that shell's syntax
//
// Limit: the stamp proves "the hook saw a main-thread call for this id", not who holds the nonce. Every file under the user's
// temp dir is readable by every process of that user, so a subagent that finds a live stamp inside its 60 s window can spend it
// for the SAME id the main thread asked to release. It cannot mint one, name another id, or reuse one.

import { randomBytes } from 'node:crypto';
import { lstatSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DIR_MODE, FILE_MODE, privateStateDir } from './turn-state.mjs';

export const STAMP_ENV = 'CLAUDE_KIT_CLAIMS_STAMP';
export const STAMP_TTL_MS = 60000;
const STAMP_DIR = 'claims-stamps';
const NONCE_BYTES = 16;
const NONCE = new RegExp(`^[0-9a-f]{${NONCE_BYTES * 2}}$`);

// The stamps folder inside the verified private state folder; null when that folder is not the user's own real directory.
function stampDir(create) {
  const base = privateStateDir(create);
  if (!base) return null;
  const dir = join(base, STAMP_DIR);
  try {
    if (create) mkdirSync(dir, { recursive: true, mode: DIR_MODE });
    const entry = lstatSync(dir);
    const mine = typeof process.getuid !== 'function' || entry.uid === process.getuid();
    return entry.isDirectory() && mine ? dir : null;
  } catch {
    return null;
  }
}

function sweep(dir, now) {
  try {
    for (const name of readdirSync(dir)) {
      const file = join(dir, name);
      if (now - statSync(file).mtimeMs > STAMP_TTL_MS) rmSync(file, { force: true });
    }
  } catch { /* nothing to sweep */ }
}

/** A one-use nonce for `id`; throws when no private state folder exists, so no stamp is issued and the release stays refused. */
export function issueStamp(id, now = Date.now()) {
  const dir = stampDir(true);
  if (!dir) throw new Error('claims stamp: the turn state folder is not a private directory of this user');
  sweep(dir, now);
  const nonce = randomBytes(NONCE_BYTES).toString('hex');
  writeFileSync(join(dir, `${nonce}.json`), JSON.stringify({ id: String(id), at: now }), { flag: 'wx', mode: FILE_MODE });
  return nonce;
}

// The stamp under `nonce`, spent by the read; null when there is none or it is too old.
function spend(nonce, now) {
  if (!NONCE.test(String(nonce || ''))) return null;
  const dir = stampDir(false);
  if (!dir) return null;
  const file = join(dir, `${nonce}.json`);
  let stamp;
  try {
    stamp = JSON.parse(readFileSync(file, 'utf8'));
    rmSync(file);
  } catch { return null; }
  return stamp.at <= now && now - stamp.at <= STAMP_TTL_MS ? stamp : null;
}

export function consumeStamp(nonce, id, now = Date.now()) {
  return spend(nonce, now)?.id === String(id);
}

/** What the stamp of a `claims --done` call opens with: `done <session>|<agent>`, the caller as the hook saw it. */
export const DONE_PREFIX = 'done ';

/** The writer a `claims --done` stamp names, `{ session, agent }`, once; null without such a stamp. */
export function consumeDoneStamp(nonce, now = Date.now()) {
  const id = String(spend(nonce, now)?.id || '');
  if (!id.startsWith(DONE_PREFIX)) return null;
  const [session, agent = ''] = id.slice(DONE_PREFIX.length).split('|');
  return session ? { session, agent } : null;
}

export function stampedCommand(command, toolName, nonce) {
  return toolName === 'PowerShell' ? `$env:${STAMP_ENV} = '${nonce}'; ${command}` : `export ${STAMP_ENV}='${nonce}'; ${command}`;
}
