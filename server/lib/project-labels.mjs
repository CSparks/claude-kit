// project-labels — the proper name of a project from the folder name a question was filed under. The front server reads the
// project list the backend last answered (never waiting on it); with no backend (tests) it asks discovery. A folder that no
// registered project owns is made readable ("road-generator" -> "Road Generator").
//
//   createLabeler(config) -> (folder) => proper name

import { readableName } from '../../hooks/lib/project-name.mjs';

const FOLDER_OF = (p) => (p.root ? p.root.split(/[\\/]/).filter(Boolean).pop() : p.name);

function fromBackend(backend) {
  let seen = '';
  let byFolder = new Map();
  return () => {
    const saved = backend.peek('/api/projects');
    if (saved && saved.cachedAt !== seen) {
      seen = saved.cachedAt;
      try { byFolder = new Map(JSON.parse(saved.body).data.map((p) => [p.name, p.displayName])); } catch { byFolder = new Map(); }
    }
    return byFolder;
  };
}

function fromDiscovery(discovery) {
  return () => new Map(discovery.listProjects().flatMap((p) => [[p.name, p.label], [FOLDER_OF(p), p.label]]));
}

export function createLabeler(config) {
  const names = config.backend ? fromBackend(config.backend) : fromDiscovery(config.discovery);
  return (folder) => names().get(folder) || readableName(folder);
}
