// md-store — which items of which projects the markdown cleanup (md-census.mjs, md-apply.mjs) reads and writes (KIT-D188).
// A project is a registry name; its store is the .ai folder the registry resolves (a repo's own or the central data repo's).
//
//   selectProjects(selector)        -> [{ name, aiDir }]: one registry project, or every project for `--all`
//   projectItems({ name, aiDir })   -> [{ project, id, type, store, archived, path }]: every ticket, decision, question, note, epic and request
//   findItem(id, project?)          -> { project, aiDir, root, id, path }: the item that carries the id, in the named project or the one whose id key fits
//   storeRoot(name, aiDir)          -> the repo root that hydrates the web cache for that store, '' when none is known
//   readRegion(path)                -> { region, tail } | null: the body between the frontmatter and `## History`, and History on

import { readFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { projectAiDir, projectAiDirs, readRegistry } from '../hooks/lib/registry.mjs';
import { fileForId, readIdConfig, scanStores } from './id-utils.mjs';
import { splitFrontmatter } from './frontmatter.mjs';
import { splitHistory } from './md-body.mjs';

export const ITEM_TYPES = { tickets: 'ticket', decisions: 'decision', questions: 'question', notes: 'note', epics: 'epic', requests: 'request' };
const ALL = '--all';

export function selectProjects(selector) {
  if (selector === ALL) return projectAiDirs();
  const aiDir = projectAiDir(selector, readRegistry());
  if (!aiDir) throw new Error(`md: '${selector}' is not a registered project with a store (registered: ${Object.keys(readRegistry().projects).join(', ')})`);
  return [{ name: selector, aiDir }];
}

export function projectItems({ name, aiDir }) {
  return scanStores(null, aiDir)
    .filter((it) => ITEM_TYPES[it.store])
    .map((it) => ({ project: name, id: it.id, type: ITEM_TYPES[it.store], store: it.store, archived: it.sub.endsWith('/archive'), path: join(aiDir, it.sub, it.file) }));
}

export function findItem(id, project) {
  const candidates = project ? selectProjects(project) : projectAiDirs().filter((p) => id.startsWith(`${readIdConfig(null, p.aiDir).key}-`));
  const hits = candidates.filter((p) => fileForId(p.aiDir, id));
  if (hits.length !== 1) throw new Error(hits.length ? `md: ${id} is in several projects (${hits.map((h) => h.name).join(', ')}); name one with --project` : `md: no item ${id}${project ? ` in ${project}` : ' in any registered project'}`);
  const { name, aiDir } = hits[0];
  return { project: name, aiDir, root: storeRoot(name, aiDir), id, path: join(aiDir, fileForId(aiDir, id)) };
}

// The repo root the web cache is hydrated by: the registry's repo for the project, else the folder holding a `.ai` store.
export function storeRoot(name, aiDir) {
  const repo = readRegistry().projects[name];
  if (repo) return repo;
  return basename(aiDir) === '.ai' ? dirname(aiDir) : '';
}

export function readRegion(path) {
  const parts = splitFrontmatter(readFileSync(path, 'utf8'));
  return parts ? splitHistory(parts.rest) : null;
}
