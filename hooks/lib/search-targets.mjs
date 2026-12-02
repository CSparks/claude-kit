// search-targets.mjs — what a grep-family search is pointed at, for the retrieval gate (KIT-T1069).
//
//   searchPaths(args, { git }) -> [path]   the path operands of a search: flags, flag values and the pattern dropped.
//     git: `args` follow `git grep`; the tokens after `--` are the pathspecs, and revisions before it are not paths.
//   targetsOnlyFiles(paths) -> boolean     true when there is at least one path and every one is a concrete file
//
// A short-flag bundle whose last letter takes a value (`-nA 3`) consumes the next word; an attached value (`-nA3`) does not.
// A path is a file or a directory by its entry on disk, by its extension when it does not exist. One named file is a targeted look; a directory, a glob or a mix of files and directories is discovery, so a single
// file operand never launders the rest.

import { statSync } from 'node:fs';
import { resolve } from 'node:path';
import { hasGlob } from './store-search.mjs';

const VALUE_FLAG = new RegExp(
  '^(?:-[A-Za-z]*[ABCmgtTjdO]|--(?:include|exclude|exclude-dir|exclude-from|glob|iglob|type|type-not|type-add|max-count|max-depth|' +
  'max-columns|max-filesize|context|after-context|before-context|threads|ignore-file|colors|color|sort|sortr|pre|pre-glob|' +
  'encoding|engine|path-separator|context-separator|field-match-separator|dfa-size-limit|regex-size-limit|binary-files|devices|directories|label))$');
const PATTERN_FLAG = /^(?:-[A-Za-z]*[ef]|--regexp|--file)$/;
const FILE_NAME = /\.[A-Za-z0-9]{1,6}$/;
const unquote = (a) => a.replace(/^["']|["']$/g, '');

export function searchPaths(args, { git = false } = {}) {
  const dashes = args.indexOf('--');
  if (git && dashes >= 0) return args.slice(dashes + 1).map(unquote);
  const positionals = [];
  let patternByFlag = false;
  let flagsEnded = false;
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (!flagsEnded && a === '--') { flagsEnded = true; continue; }
    if (flagsEnded || !a.startsWith('-') || a === '-') { positionals.push(unquote(a)); continue; }
    if (PATTERN_FLAG.test(a)) { patternByFlag = true; i++; } else if (VALUE_FLAG.test(a)) i++;
  }
  return patternByFlag ? positionals : positionals.slice(1);
}

// A path that exists is judged by what it is on disk (a Dockerfile is a file, `pkg.v1/` a directory); one that does not exist, or
// that resolves against another directory, by its name having an extension.
function onDisk(path) {
  try { return statSync(resolve(process.cwd(), path)).isDirectory() ? 'directory' : 'file'; } catch { return ''; }
}

export const isConcreteFile = (path) => {
  if (hasGlob(path) || /[\\/]$/.test(path)) return false;
  const found = onDisk(path);
  return found ? found === 'file' : FILE_NAME.test(path);
};

export const targetsOnlyFiles = (paths) => paths.length > 0 && paths.every(isConcreteFile);

const RECURSIVE = /^-[A-Za-z]*[rR][A-Za-z]*$|^--(?:dereference-)?recursive$|^--directories=recurse$/;
const UNDER_DIRECTORY = /[\\/][^\\/.][^\\/]*$/;
const isNamedPath = (path) => isConcreteFile(path) || (UNDER_DIRECTORY.test(path) && !hasGlob(path));

/**
 * A grep that does not recurse reads each path it names as a file: one with an extension, or one with no extension under a
 * directory (`target/debug/build-output`); a bare word is no path, since the words of a mis-split quoted pattern are bare (KIT-T1638).
 */
export const grepTargetsOnlyFiles = (paths, args) => (args.some((a) => RECURSIVE.test(a))
  ? targetsOnlyFiles(paths) : paths.length > 0 && paths.every(isNamedPath));
