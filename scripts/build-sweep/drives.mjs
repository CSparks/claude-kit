// drives.mjs — which drive a path really sits on, and how full that drive is (KIT-T2267). Windows, macOS and Linux.
//
//   driveOf(path, sys?) -> { id, total, free } | null   bytes; follows links; a path that does not exist yet is judged by its nearest
//                          existing parent; null when the drive cannot be read
//     id is the drive letter on Windows ("E:") and the mount point elsewhere ("/", "/Volumes/Fast")
//   sys = { platform, realpath, stat, statfs }   the operating-system calls, replaced in tests

import { realpathSync, statSync, statfsSync } from 'node:fs';
import { posix, win32 } from 'node:path';

export const SYSTEM = {
  platform: process.platform,
  realpath: (p) => realpathSync.native(p),
  stat: statSync,
  statfs: statfsSync,
};

const pathsOf = (sys) => (sys.platform === 'win32' ? win32 : posix);

function nearestReal(path, sys) {
  const { dirname, resolve } = pathsOf(sys);
  for (let at = resolve(path); ; at = dirname(at)) {
    try {
      return sys.realpath(at);
    } catch {
      if (dirname(at) === at) return null;
    }
  }
}

// macOS shows its data volume at /Users, /private and others at once; all of them are the startup drive.
const MAC_DATA = '/System/Volumes/Data';
const deviceOf = (path, sys) => {
  try {
    return sys.stat(path).dev;
  } catch {
    return null;
  }
};

// The highest folder still on the same device is the mount point.
function mountOf(real, sys) {
  const device = sys.stat(real).dev;
  if (sys.platform === 'darwin' && deviceOf(MAC_DATA, sys) === device) return '/';
  let at = real;
  for (let up = posix.dirname(at); up !== at && sys.stat(up).dev === device; up = posix.dirname(at)) at = up;
  return at;
}

export function driveOf(path, sys = SYSTEM) {
  try {
    const real = nearestReal(path, sys);
    if (!real) return null;
    const id = sys.platform === 'win32' ? win32.parse(real).root.replace(/[\\/]+$/, '').toUpperCase() : mountOf(real, sys);
    const { bsize, blocks, bavail } = sys.statfs(real);
    return { id, total: blocks * bsize, free: bavail * bsize };
  } catch {
    return null;
  }
}
