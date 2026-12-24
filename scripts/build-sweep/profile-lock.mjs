// profile-lock.mjs — cargo's own lock on a profile folder (KIT-T2267).
//
// Cargo holds an operating-system lock on `<profile>/.cargo-lock` (newer versions also `.cargo-build-lock` and `.cargo-artifact-lock`)
// while it compiles, whoever started it, and waits for it before it starts. Clearing a folder under the same lock keeps every cargo
// out of it. Node has no file locks, so a small helper process holds them: PowerShell on Windows, perl on macOS and Linux.
//
//   lockFiles(profile)      -> the lock files present
//   heldByCargo(profile)    -> true when one is locked now; Windows only, elsewhere a lock does not show and the answer is false
//   holdProfile(profile)    -> { release() } | null   null when cargo holds it, when there is no lock file or when the helper fails:
//                              the folder must then be left alone. The lock ends with this process whatever happens.

import { spawn } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const LOCK_FILE = /^\.cargo.*lock$/;
const LOCKED = 'locked';
const LOCK_WAIT_MS = 20000;
const FILES_ENV = 'CLAUDE_KIT_LOCK_FILES';
const SEPARATOR = '|';

const WINDOWS_HELPER = `$ErrorActionPreference = 'Stop'
$open = foreach ($f in $env:${FILES_ENV} -split '\\${SEPARATOR}') { $s = [IO.File]::Open($f, 'Open', 'ReadWrite', 'ReadWrite'); $s.Lock(0, [long]::MaxValue); $s }
[Console]::Out.WriteLine('${LOCKED}')
[void][Console]::In.ReadLine()`;

const POSIX_HELPER = `use Fcntl ':flock'; $| = 1; my @open;
for (@ARGV) { open(my $f, '+<', $_) or exit 1; flock($f, LOCK_EX | LOCK_NB) or exit 1; push @open, $f; }
print "${LOCKED}\\n"; <STDIN>;`;

export function lockFiles(profile) {
  try {
    return readdirSync(profile).filter((n) => LOCK_FILE.test(n)).map((n) => join(profile, n));
  } catch {
    return [];
  }
}

export function heldByCargo(profile) {
  return lockFiles(profile).some((file) => {
    try {
      readFileSync(file);
      return false;
    } catch (e) {
      return e.code === 'EBUSY';
    }
  });
}

function startHelper(files, platform) {
  const options = { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true };
  if (platform !== 'win32') return spawn('perl', ['-e', POSIX_HELPER, ...files], options);
  return spawn('powershell', ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_HELPER], { ...options, env: { ...process.env, [FILES_ENV]: files.join(SEPARATOR) } });
}

export function holdProfile(profile, platform = process.platform) {
  const files = lockFiles(profile);
  if (!files.length) return Promise.resolve(null);
  return new Promise((done) => {
    const helper = startHelper(files, platform);
    const ended = new Promise((over) => { helper.on('exit', over); helper.on('error', over); });
    const release = () => {
      helper.stdin.end('\n');
      return ended;
    };
    const timer = setTimeout(() => { helper.kill(); done(null); }, LOCK_WAIT_MS);
    const settle = (value) => { clearTimeout(timer); done(value); };
    helper.stdin.on('error', () => {});
    helper.stdout.once('data', (text) => settle(String(text).startsWith(LOCKED) ? { release } : null));
    ended.then(() => settle(null));
  });
}
