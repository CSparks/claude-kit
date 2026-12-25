// framework-pin/trusted-origin.mjs — whether a project's framework submodule is verifiably the framework (KIT-T2246), before
// its tracked hooks are switched on. The yardstick is the checkout the machine registry records under the framework's name:
// it must lie outside the opened project and, since a project's own content can record that name, be listed by the maintainer
// (`registry-set.mjs trust-scripts`). The submodule's stored origin URL must equal that checkout's (no `insteadOf` rewrite,
// include or second URL), its HEAD must be on that checkout's origin/main, and its hooks folder must be exactly that HEAD's.
//
//   frameworkTrust(root, subPath) -> { trusted: true } | { unlisted: checkout } | { doubt }   never throws
//     unlisted  everything else matches and only the maintainer's listing is missing
//     doubt     what could not be verified, in words; any failed git call is a doubt
//   normalOrigin(url) -> `url` without one trailing slash or `.git`, its host in lower case; all else as written

import { spawnSync } from 'node:child_process';
import { existsSync, realpathSync } from 'node:fs';
import { isAbsolute, join, relative, sep } from 'node:path';
import { isSubmoduleOf } from '../framework-drift/discover.mjs';
import { frameworksFor } from '../../../lib/frameworks.mjs';
import { HOOK_DIRS } from '../push-hooks.mjs';
import { isTrustedScriptRoot, readRegistry } from '../../../lib/registry.mjs';
import { submodulePath } from './submodule.mjs';

const SCHEME_URL = /^([A-Za-z][A-Za-z0-9+.-]*:\/\/)([^/]*)(.*)$/;
// `[user@]host:path`; a host of two characters or more, so a drive letter stays a path.
const SCP_URL = /^([^@/\\:]+@)?([^@/\\:]{2,}):(?!\/\/)(.*)$/;
const GIT_TIMEOUT_MS = 2000;
const FRAMEWORK_MAIN = 'refs/remotes/origin/main';
// Reads only: no lock, no replacement objects, no file-watcher program named by the repository.
const GIT_READ = ['--no-optional-locks', '--no-replace-objects', '-c', 'core.fsmonitor=false'];

export function normalOrigin(url) {
  const bare = url.replace(/\/$/, '').replace(/(?<=[^/\\])\.git$/, '');
  const full = SCHEME_URL.exec(bare);
  if (full) {
    const [, scheme, authority, path] = full;
    const host = authority.lastIndexOf('@') + 1;
    return `${scheme}${authority.slice(0, host)}${authority.slice(host).toLowerCase()}${path}`;
  }
  const scp = SCP_URL.exec(bare);
  return scp ? `${scp[1] || ''}${scp[2].toLowerCase()}:${scp[3]}` : bare;
}

/** The command's output, or null when git did not finish with success. */
function read(dir, ...args) {
  const run = spawnSync('git', [...GIT_READ, ...args], { cwd: dir, encoding: 'utf8', windowsHide: true, timeout: GIT_TIMEOUT_MS });
  return run.status === 0 ? run.stdout : null;
}

/** The one origin URL in the repository's own config, or '' when it has none, several, or `dir` is no checkout. */
function storedOrigin(dir) {
  if (!existsSync(join(dir, '.git'))) return '';
  const out = read(dir, 'config', '--local', '--no-includes', '-z', '--get-all', 'remote.origin.url');
  const urls = (out || '').split('\0').filter(Boolean);
  return urls.length === 1 ? normalOrigin(urls[0]) : '';
}

function isWithin(root, dir) {
  const path = relative(realpathSync.native(root), realpathSync.native(dir));
  return !isAbsolute(path) && path.split(sep)[0] !== '..';
}

/** Whether the hooks folders hold exactly what HEAD tracks: nothing staged, edited, added, ignored or hidden from status. */
function hooksUnchanged(sub) {
  const changes = read(sub, 'status', '--porcelain', '-z', '--untracked-files=all', '--ignored', '--', ...HOOK_DIRS);
  // `ls-files -v` tags a plain tracked entry `H`; any other tag is one whose edits status may not report.
  const tagged = read(sub, 'ls-files', '-v', '-z', '--', ...HOOK_DIRS);
  return changes === '' && tagged !== null && tagged.split('\0').filter(Boolean).every((line) => line.startsWith('H '));
}

function contentDoubt(checkout, sub) {
  const head = read(sub, 'rev-parse', '--verify', 'HEAD^{commit}')?.trim();
  if (!head || read(checkout, 'merge-base', '--is-ancestor', head, FRAMEWORK_MAIN) === null) return 'its HEAD is not on the framework\'s origin/main';
  return hooksUnchanged(sub) ? '' : 'its hooks folder differs from its HEAD';
}

function judge(root, subPath) {
  if (!isSubmoduleOf(root, subPath)) return { doubt: 'it is no real submodule of this project' };
  const framework = frameworksFor(root).find((f) => submodulePath(root, f) === subPath);
  const registry = readRegistry();
  const checkout = framework && registry.projects[framework.submodule];
  if (!checkout || isWithin(root, checkout)) return { doubt: 'no framework checkout is registered outside this project' };
  const origin = storedOrigin(checkout);
  const sub = join(root, subPath);
  if (!origin || storedOrigin(sub) !== origin) return { doubt: 'its origin is not the registered framework\'s' };
  const doubt = contentDoubt(checkout, sub);
  if (doubt) return { doubt };
  return isTrustedScriptRoot(checkout, registry) ? { trusted: true } : { unlisted: checkout };
}

export function frameworkTrust(root, subPath) {
  try {
    return judge(root, subPath);
  } catch (e) {
    return { doubt: `the check failed: ${e.message}` };
  }
}
