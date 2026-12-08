// asked-notify — an optional desktop notification when an answer to a recorded question is ready (KIT-T1821). Off until
// `asked notify on`. The notifier is detached and silent: a missing tool or a refusal never reaches the session.
//
//   notifyAnswered(dir, record, notifier?) -> true when notifications are on and one was sent
//   desktopNotify(title, body)             -> a balloon on Windows, osascript on macOS, notify-send elsewhere

import { spawn } from 'node:child_process';
import { readConfig } from './asked-store.mjs';

const BODY_CHARS = 140;
const BALLOON_MS = 8000;
const WINDOWS_SCRIPT = [
  'Add-Type -AssemblyName System.Windows.Forms,System.Drawing',
  '$n = New-Object System.Windows.Forms.NotifyIcon',
  '$n.Icon = [System.Drawing.SystemIcons]::Information',
  '$n.Visible = $true',
  `$n.ShowBalloonTip(${BALLOON_MS}, $env:ASKED_TITLE, $env:ASKED_BODY, [System.Windows.Forms.ToolTipIcon]::Info)`,
  `Start-Sleep -Milliseconds ${BALLOON_MS + 1000}`,
  '$n.Dispose()',
].join('; ');
const MAC_SCRIPT = 'display notification (system attribute "ASKED_BODY") with title (system attribute "ASKED_TITLE")';

function launch(command, args, env) {
  try {
    const child = spawn(command, args, { detached: true, stdio: 'ignore', windowsHide: true, env: { ...process.env, ...env } });
    child.on('error', () => {});
    child.unref();
  } catch { /* a notification is never worth a failure */ }
}

export function desktopNotify(title, body) {
  const env = { ASKED_TITLE: title, ASKED_BODY: body };
  if (process.platform === 'win32') launch('powershell', ['-NoProfile', '-WindowStyle', 'Hidden', '-Command', WINDOWS_SCRIPT], env);
  else if (process.platform === 'darwin') launch('osascript', ['-e', MAC_SCRIPT], env);
  else launch('notify-send', [title, body], env);
}

export function notifyAnswered(dir, record, notifier = desktopNotify) {
  if (!readConfig(dir).notify) return false;
  notifier('Answer ready', String(record.words).slice(0, BODY_CHARS));
  return true;
}
