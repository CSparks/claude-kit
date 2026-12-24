// framework-pin/trusted-origin.mjs — whether a project's framework submodule comes from the framework's own origin
// (KIT-T2246). The trusted URL is the origin of the checkout the machine registry records under the framework's name; a
// checkout recorded inside the opened project is never read, since that project's content would then vouch for itself.
// Both URLs are each repository's own stored value: no `insteadOf` rewrite, include or second URL is accepted.
//
//   isTrustedSubmodule(root, subPath) -> true only when both origins are read and equal; false on anything else, never throws
//   normalOrigin(url) -> `url` without one trailing slash or `.git`, its host in lower case; all else as written

import { spawnSync } from 'node:child_process';
import { existsSync, realpathSync } from 'node:fs';
import { isAbsolute, join, relative, sep } from 'node:path';
import { frameworksFor } from '../frameworks.mjs';
import { readRegistry } from '../registry.mjs';
import { submodulePath } from './submodule.mjs';

const SCHEME_URL = /^([A-Za-z][A-Za-z0-9+.-]*:\/\/)([^/]*)(.*)$/;
// `[user@]host:path`; a host of two characters or more, so a drive letter stays a path.
const SCP_URL = /^([^@/\\:]+@)?([^@/\\:]{2,}):(?!\/\/)(.*)$/;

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

/** The one origin URL in the repository's own config, or '' when it has none, several, or `dir` is no checkout. */
function storedOrigin(dir) {
  if (!existsSync(join(dir, '.git'))) return '';
  const read = spawnSync('git', ['config', '--local', '--no-includes', '-z', '--get-all', 'remote.origin.url'], { cwd: dir, encoding: 'utf8', windowsHide: true });
  if (read.status !== 0) return '';
  const urls = read.stdout.split('\0').filter(Boolean);
  return urls.length === 1 ? normalOrigin(urls[0]) : '';
}

function isWithin(root, dir) {
  const path = relative(realpathSync.native(root), realpathSync.native(dir));
  return !isAbsolute(path) && path.split(sep)[0] !== '..';
}

export function isTrustedSubmodule(root, subPath) {
  try {
    const framework = frameworksFor(root).find((f) => submodulePath(root, f) === subPath);
    const registered = framework && readRegistry().projects[framework.submodule];
    if (!registered || isWithin(root, registered)) return false;
    const trusted = storedOrigin(registered);
    return trusted !== '' && storedOrigin(join(root, subPath)) === trusted;
  } catch {
    return false;
  }
}
