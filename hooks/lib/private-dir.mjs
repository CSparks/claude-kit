// private-dir — a folder only this user can write, for kit state that another local user must never plant into or rewrite
// (KIT-T1875: refused drafts, kept questionnaire summaries). Never the shared temp folder.
//
// Base: CLAUDE_KIT_TURN_STATE when it passes the checks, else ~/.claude/claude-kit-state. The base and the named folder under
// it are each created 0700 and used only when lstat shows a real directory (not a link or junction), owned by this user and
// not writable by group or others (mode & 0o022 === 0); where the platform has O_DIRECTORY and O_NOFOLLOW the folder is also
// opened and its handle fstat'ed, and it must be the same directory the path names. Windows has no uid or mode bits and no
// O_NOFOLLOW: there the not-a-link and is-a-directory checks run, and the default base lies in the user's profile, which the
// Windows ACLs restrict to that user.
//
//   privateDir(name)              -> the folder, '' when no safe base exists
//   writeExclusive(file, text)    -> true when a new file was created (wx, 0600) and written; false when anything stood there
//   writeReplacing(dir, name, t)  -> writes a fresh random file in `dir` exclusively, then renames it over `name`; true on success
//   readPrivate(file)             -> the text of a regular file (never through a link), '' otherwise

import { closeSync, constants, fstatSync, lstatSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeSync } from 'node:fs';
import { randomBytes } from 'node:crypto';
import { homedir } from 'node:os';
import { join } from 'node:path';

const STATE_ENV = 'CLAUDE_KIT_TURN_STATE';
const HOME_BASE = ['.claude', 'claude-kit-state'];
const FOLDER_MODE = 0o700;
const FILE_MODE = 0o600;
const SHARED_WRITE_BITS = 0o022;
const TEMP_RANDOM_BYTES = 6;
const POSIX = typeof process.getuid === 'function';

const ownedAndClosed = (stat) => !POSIX || (stat.uid === process.getuid() && (stat.mode & SHARED_WRITE_BITS) === 0);

function handleMatches(dir, stat) {
  const { O_DIRECTORY, O_NOFOLLOW, O_RDONLY } = constants;
  if (!POSIX || O_DIRECTORY === undefined || O_NOFOLLOW === undefined) return true;
  let fd;
  try {
    fd = openSync(dir, O_RDONLY | O_DIRECTORY | O_NOFOLLOW);
    const opened = fstatSync(fd);
    return opened.dev === stat.dev && opened.ino === stat.ino && ownedAndClosed(opened);
  } catch {
    return false;
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

function safeFolder(dir) {
  try {
    mkdirSync(dir, { recursive: true, mode: FOLDER_MODE });
    const stat = lstatSync(dir);
    return stat.isDirectory() && !stat.isSymbolicLink() && ownedAndClosed(stat) && handleMatches(dir, stat);
  } catch {
    return false;
  }
}

function base() {
  const fromEnv = process.env[STATE_ENV];
  if (fromEnv && safeFolder(fromEnv)) return fromEnv;
  const home = join(homedir(), ...HOME_BASE);
  return safeFolder(join(homedir(), HOME_BASE[0])) && safeFolder(home) ? home : '';
}

export function privateDir(name) {
  const root = base();
  if (!root) return '';
  const dir = join(root, name);
  return safeFolder(dir) ? dir : '';
}

export function writeExclusive(file, text) {
  let fd;
  try {
    fd = openSync(file, 'wx', FILE_MODE);
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.nlink !== 1 || !ownedAndClosed(stat)) return false;
    writeSync(fd, text);
    return true;
  } catch {
    return false;
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

export function writeReplacing(dir, name, text) {
  const temp = join(dir, `.${name}.${randomBytes(TEMP_RANDOM_BYTES).toString('hex')}.tmp`);
  if (!writeExclusive(temp, text)) return false;
  try {
    renameSync(temp, join(dir, name));
    return true;
  } catch {
    rmSync(temp, { force: true });
    return false;
  }
}

export function readPrivate(file) {
  try {
    const stat = lstatSync(file);
    return stat.isFile() && !stat.isSymbolicLink() ? readFileSync(file, 'utf8') : '';
  } catch {
    return '';
  }
}
