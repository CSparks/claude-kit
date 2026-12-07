// cmake-test-exe.mjs — is a file a test program a CMake build folder produced (KIT-T1802)?
//
//   cmakeTestExe(file) -> { exe, root } | null
//     exe: the absolute path; root: the build folder (the nearest parent that holds CMakeCache.txt).
//
// A test program is the output of a CMake target (its `<target>.dir` folder sits in the target's folder, or under that
// folder's CMakeFiles) that the folder's CTestTestfile.cmake names. A hand copy (`GrooveGrid_Tests-b2.exe`), the runner's
// copy (`.kitrun-`), a file outside a build folder and a target CTest does not name are not.

import { existsSync, readFileSync } from 'node:fs';
import { basename, dirname, extname, join, resolve } from 'node:path';

const CACHE = 'CMakeCache.txt';
const CTEST_FILE = 'CTestTestfile.cmake';
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function namedByCTest(folder, target) {
  try {
    return new RegExp(`(?<![\\w.-])${escaped(target)}(?![\\w.-])|(?<![\\w.])${escaped(target)}-\\w+_(?:include|tests)\\.cmake`).test(readFileSync(join(folder, CTEST_FILE), 'utf8'));
  } catch { return false; }
}

export function cmakeTestExe(file) {
  const exe = resolve(file);
  if (!existsSync(exe)) return null;
  const target = basename(exe, extname(exe));
  const folders = [];
  for (let dir = dirname(exe); ; dir = dirname(dir)) {
    folders.push(dir);
    if (existsSync(join(dir, CACHE))) break;
    if (dirname(dir) === dir) return null;
  }
  const root = folders[folders.length - 1];
  const home = folders.find((dir) => existsSync(join(dir, `${target}.dir`)) || existsSync(join(dir, 'CMakeFiles', `${target}.dir`)));
  return home && namedByCTest(home, target) ? { exe, root } : null;
}
