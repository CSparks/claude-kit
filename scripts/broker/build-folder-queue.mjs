// build-folder-queue.mjs — `cmake --build` runs of one build folder take turns, whoever starts them (KIT-T2312). Two of them at
// once fail on each other's locked object, symbol and link files. A folder's queue lives in the machine build slot directory:
// one ticket per waiting run in arrival order and a `holder` file the oldest live ticket creates.
//
//   buildFolders(command, cwd)      -> the folders the command's `cmake --build` calls write, as [{ key, dir }] sorted by key
//   queueFor(folders, owner, root?) -> { take() -> null once every folder is held, else { dir, holder }, release() }
//   folderHolders(root?)            -> [{ dir, run, pid, command, ts }] the folders held by a live process

import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { commandName, leadIndex } from '../../hooks/lib/command-lead.mjs';
import { commandCwd } from '../../hooks/lib/shell-cwd.mjs';
import { segments, shellArgs, toPath } from '../../hooks/lib/shell-segments.mjs';
import { slotDir } from './build-slot-dir.mjs';
import { stillBeingWritten } from './half-written.mjs';
import { pidAlive } from './run-waiting.mjs';

const SHELL_WRAPPER = /^(?:bash|sh|zsh|dash|cmd|pwsh|powershell|eval)$/i;
const WRAP_DEPTH = 4;
const KEY_LENGTH = 16;
const HOLDER = 'holder';
const TICKET = /^\d/;
const STAMP_WIDTH = 15;

function folder(path) {
  let dir = path;
  try { dir = realpathSync.native(path); } catch { /* not configured yet: the path as written */ }
  const plain = dir.replace(/\\/g, '/').replace(/\/+$/, '');
  return { key: process.platform === 'win32' ? plain.toLowerCase() : plain, dir: plain };
}

// The folder of one `cmake --build`: the named directory, or for `--preset <name>` the source folder and that preset.
function builtBy(args, cwd) {
  const at = args.indexOf('--build');
  if (at < 0) return null;
  const named = args[at + 1];
  if (named && !named.startsWith('-')) return folder(resolve(cwd, toPath(named)));
  const preset = args.find((a) => a.startsWith('--preset='))?.slice('--preset='.length) ?? args[args.indexOf('--preset') + 1];
  const source = folder(cwd);
  return { key: `${source.key}::${preset}`, dir: `${source.dir} (preset ${preset})` };
}

function walk(command, start, depth, found) {
  segments(command).forEach(({ text }, index) => {
    const words = shellArgs(text);
    const cwd = commandCwd(command, start, { upto: index });
    const cmake = leadIndex(words, (name) => name.toLowerCase() === 'cmake');
    if (cmake >= 0) {
      const built = builtBy(words.slice(cmake + 1), cwd);
      if (built) found.set(built.key, built);
      return;
    }
    const shell = leadIndex(words, (name) => SHELL_WRAPPER.test(commandName(name)));
    if (shell < 0 || depth >= WRAP_DEPTH) return;
    for (const word of words.slice(shell + 1)) if (/\s/.test(word)) walk(word, cwd, depth + 1, found);
  });
  return found;
}

export const buildFolders = (command, cwd) => [...walk(String(command || ''), cwd, 0, new Map()).values()].sort((a, b) => a.key.localeCompare(b.key));

const foldersRoot = (root) => join(root, 'folders');
const read = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };
const names = (dir) => { try { return readdirSync(dir); } catch { return []; } };

// The record of a live owner, or null after removing what a dead one left. A file still being written counts as live.
function liveRecord(file) {
  const record = read(file);
  if (record && pidAlive(record.pid)) return record;
  if (!record && stillBeingWritten(file)) return {};
  rmSync(file, { force: true });
  return null;
}

export function queueFor(folders, owner, root = slotDir()) {
  const ticket = `${String(Date.now()).padStart(STAMP_WIDTH, '0')}-${process.pid}-${Math.random().toString(36).slice(2, 6)}`;
  const record = JSON.stringify({ pid: process.pid, ...owner, ts: new Date().toISOString() });
  const queues = folders.map(({ key, dir }) => ({ dir, path: join(foldersRoot(root), createHash('sha1').update(key).digest('hex').slice(0, KEY_LENGTH)) }));
  for (const { path, dir } of queues) {
    mkdirSync(path, { recursive: true });
    writeFileSync(join(path, `staging-${ticket}`), JSON.stringify({ ...JSON.parse(record), dir }));
    renameSync(join(path, `staging-${ticket}`), join(path, ticket));
  }
  const held = [];
  const drop = () => { for (const file of held.splice(0)) rmSync(file, { force: true }); };
  const tryOne = ({ path, dir }) => {
    const file = join(path, HOLDER);
    const holder = liveRecord(file);
    if (holder) return holder;
    for (const name of names(path).filter((n) => TICKET.test(n)).sort()) {
      if (name === ticket) break;
      const ahead = liveRecord(join(path, name));
      if (ahead) return ahead;
    }
    try { writeFileSync(file, JSON.stringify({ ...JSON.parse(record), dir }), { flag: 'wx' }); } catch (e) {
      if (e.code !== 'EEXIST') throw e;
      return read(file) || {};
    }
    held.push(file);
    return null;
  };
  return {
    // Every folder or none: a run never holds one folder while it waits for another.
    take() {
      for (const queue of queues) {
        const holder = tryOne(queue);
        if (holder) {
          drop();
          return { dir: queue.dir, holder };
        }
      }
      for (const { path } of queues) rmSync(join(path, ticket), { force: true });
      return null;
    },
    release: drop,
  };
}

export function folderHolders(root = slotDir()) {
  return names(foldersRoot(root)).map((key) => liveRecord(join(foldersRoot(root), key, HOLDER))).filter((h) => h?.pid);
}
