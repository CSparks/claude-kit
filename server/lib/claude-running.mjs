// Is a Claude process running on this machine? The web UI stays up while one is (KIT-D185). The Chrome extension's native host
// is also named claude and is not a session. A check that cannot run answers yes, so the UI is never taken down on a guess.
//
//   claudeRunning({ env?, run? }) -> true | false
//   KIT_WEB_CLAUDE_CHECK=none     -> always false (tests)

import { spawnSync } from 'node:child_process';

const WINDOWS = process.platform === 'win32';
const CHECK_LIMIT_MS = 20 * 1000;
const NATIVE_HOST = 'chrome-native-host';
const WINDOWS_COUNT = `@(Get-CimInstance Win32_Process -Filter "Name='claude.exe'" | Where-Object { $_.CommandLine -notmatch '${NATIVE_HOST}' }).Count`;

const SESSION_LINE = /^(?:\S*[\\/])?claude(?:\.exe)?(?:\s|$)/;

export function claudeRunning({ env = process.env, run = spawnSync } = {}) {
  if (env.KIT_WEB_CLAUDE_CHECK === 'none') return false;
  try {
    if (WINDOWS) {
      const r = run('powershell', ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_COUNT], { encoding: 'utf8', windowsHide: true, timeout: CHECK_LIMIT_MS });
      const count = Number.parseInt(String(r.stdout).trim(), 10);
      return r.status === 0 && Number.isFinite(count) ? count > 0 : true;
    }
    const r = run('ps', ['-eo', 'args='], { encoding: 'utf8', timeout: CHECK_LIMIT_MS });
    if (r.status !== 0) return true;
    return String(r.stdout).split('\n').some((line) => SESSION_LINE.test(line.trim()) && !line.includes(NATIVE_HOST));
  } catch {
    return true;
  }
}
