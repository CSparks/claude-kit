// Is a Claude process running on this machine? The web UI stays up while one is (KIT-D185). The Chrome extension's native host
// is also named claude and is not a session. A check that cannot run answers yes, so the UI is never taken down on a guess.
//
//   claudeRunning({ env?, run? })      -> true | false (blocking; the tests inject `run`)
//   claudeRunningAsync({ env? })       -> Promise<true | false>: the same check without holding up the server's requests
//   KIT_WEB_CLAUDE_CHECK=none          -> always false (tests)

import { execFile, spawnSync } from 'node:child_process';

const WINDOWS = process.platform === 'win32';
const CHECK_LIMIT_MS = 20 * 1000;
const NATIVE_HOST = 'chrome-native-host';
const WINDOWS_COUNT = `@(Get-CimInstance Win32_Process -Filter "Name='claude.exe'" | Where-Object { $_.CommandLine -notmatch '${NATIVE_HOST}' }).Count`;

const SESSION_LINE = /^(?:\S*[\\/])?claude(?:\.exe)?(?:\s|$)/;

const command = () => (WINDOWS
  ? { file: 'powershell', args: ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_COUNT] }
  : { file: 'ps', args: ['-eo', 'args='] });

function answer(status, stdout) {
  if (status !== 0) return true;
  if (WINDOWS) {
    const count = Number.parseInt(String(stdout).trim(), 10);
    return Number.isFinite(count) ? count > 0 : true;
  }
  return String(stdout).split('\n').some((line) => SESSION_LINE.test(line.trim()) && !line.includes(NATIVE_HOST));
}

export function claudeRunning({ env = process.env, run = spawnSync } = {}) {
  if (env.KIT_WEB_CLAUDE_CHECK === 'none') return false;
  try {
    const { file, args } = command();
    const r = run(file, args, { encoding: 'utf8', windowsHide: true, timeout: CHECK_LIMIT_MS });
    return answer(r.status, r.stdout);
  } catch {
    return true;
  }
}

export function claudeRunningAsync({ env = process.env } = {}) {
  if (env.KIT_WEB_CLAUDE_CHECK === 'none') return Promise.resolve(false);
  const { file, args } = command();
  return new Promise((resolve) => {
    try {
      execFile(file, args, { encoding: 'utf8', windowsHide: true, timeout: CHECK_LIMIT_MS }, (error, stdout) => resolve(answer(error ? error.code || 1 : 0, stdout)));
    } catch {
      resolve(true);
    }
  });
}
