// project-name — the name a project is called to the maintainer: never its letter code. Order: the `display_name` in the
// project's config.yml, else the folder's name made readable ("road-generator" -> "Road Generator", "stiletto-2349" ->
// "Stiletto 2349"), else the README's own title when it spells the same letters ("Jolly's Vinyl"). A folder name that says
// nothing ("src", "app") gives way to the folder above it; two projects with one name are told apart by their parent folder.
//
//   readableName(folder)                 -> the folder name made readable
//   meaningfulFolder(path)               -> the nearest folder name on `path` that is not generic ("src", "app", "code", "repo", ...)
//   projectNameFor(cwd, registry?)       -> the folder name a session in `cwd` is filed under: the registered project that contains it, else meaningfulFolder
//   properName({ name, root, aiDir })    -> the proper name of one project
//   properNames(projects)                -> Map(key -> proper name), unique across the list

import { existsSync, readFileSync } from 'node:fs';
import { basename, dirname, join, resolve, sep } from 'node:path';
import { readRegistry } from './registry.mjs';

const GENERIC = new Set(['src', 'app', 'apps', 'code', 'repo', 'repos', 'project', 'projects', 'source', 'main', 'web', 'lib', 'packages', 'crates', 'server', 'client']);
const README_FILES = ['README.md', 'readme.md', 'Readme.md'];
const TITLE_MAX = 60;
const TAGLINE = /\s[-—–:|]\s/;

const letters = (text) => String(text).toLowerCase().replace(/[^a-z0-9]/g, '');
const ACRONYM = /^[b-df-hj-np-tv-xz]{3,5}$/i; // a short word with no vowel is an abbreviation: "llm", "gpu"
const capitalized = (word) => (ACRONYM.test(word) ? word.toUpperCase() : word.charAt(0).toUpperCase() + word.slice(1));

export function readableName(folder) {
  return String(folder).split(/[-_\s]+/).filter(Boolean).map(capitalized).join(' ');
}

export function meaningfulFolder(path) {
  let current = resolve(String(path || ''));
  for (let guard = 0; guard < TITLE_MAX; guard += 1) {
    const name = basename(current);
    if (name && !GENERIC.has(name.toLowerCase())) return name;
    const parent = dirname(current);
    if (parent === current) return name;
    current = parent;
  }
  return basename(current);
}

const inside = (path, root) => {
  const a = resolve(path).toLowerCase();
  const b = resolve(root).toLowerCase();
  return a === b || a.startsWith(b.endsWith(sep) ? b : b + sep);
};

export function projectNameFor(cwd, registry = readRegistry()) {
  const hits = Object.entries(registry.projects || {}).filter(([, root]) => root && inside(cwd, root));
  if (hits.length) return hits.sort((a, b) => b[1].length - a[1].length)[0][0];
  return meaningfulFolder(cwd);
}

function readmeTitle(root) {
  for (const file of README_FILES) {
    const path = join(root, file);
    if (!existsSync(path)) continue;
    try {
      const heading = (readFileSync(path, 'utf8').match(/^#\s+(.+)$/m) || [])[1] || '';
      return heading.split(TAGLINE)[0].replace(/[^\p{L}\p{N} '’-]/gu, '').replace(/\s+/g, ' ').trim();
    } catch { return ''; }
  }
  return '';
}

function displayNameIn(aiDir) {
  try {
    const m = readFileSync(join(aiDir, 'config.yml'), 'utf8').match(/^[ \t]*display_name:[ \t]*(.+?)[ \t]*$/m);
    return m ? m[1].replace(/[ \t]+#.*$/, '').replace(/^["']|["']$/g, '').replace(/\\(["\\])/g, '$1').trim() : '';
  } catch { return ''; }
}

export function properName({ name, root, aiDir }) {
  const explicit = displayNameIn(aiDir);
  if (explicit) return explicit;
  const folder = root ? meaningfulFolder(root) : name;
  const readable = readableName(folder);
  const title = root ? readmeTitle(root) : '';
  const spelledAlike = title && letters(title) === letters(folder) && /[A-Z]/.test(title) && title !== title.toUpperCase() && title.length <= TITLE_MAX;
  return spelledAlike ? title : readable;
}

export function properNames(projects) {
  const names = projects.map((p) => [p, properName(p)]);
  const counts = new Map();
  for (const [, n] of names) counts.set(n.toLowerCase(), (counts.get(n.toLowerCase()) || 0) + 1);
  return new Map(names.map(([p, n]) => [p.key, counts.get(n.toLowerCase()) > 1 ? `${n} (${readableName(basename(dirname(p.root || p.aiDir)))})` : n]));
}
