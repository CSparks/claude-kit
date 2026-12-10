// ui-fixture — writes a small project store for a web UI browser test, with invented titles.
//
//   writeUiStore(base, projects)  -> { projects: { [folder]: repoPath } }, the registry object for startServer
//     FixtureProject = { folder, key, displayName?, uat?: 'required' | 'none', types?: string[], broken?: boolean,   (no `uat`: the kit default, required;
//       `types` become the config's ticket types, none by default)
//       tickets: [{ status, priority?, type?, title?, history?: string[], archived?: boolean, landed?: boolean }] }
//     ticket ids are `<key>-T001`, `<key>-T002`, ... in list order; `history` entries are whole History lines
//     (`- [<stamp>] (status) review → done`); `archived` puts the file in the archive folder; `landed` adds a (landed) line;
//     `broken` adds a ticket file with no front matter
//   stampAgo(ms)                  -> `YYYY-MM-DD HH:MM` in UTC, `ms` ago, the shape scripts/md-body.mjs stamp() writes

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const pad = (n) => String(n).padStart(3, '0');

export const stampAgo = (ms) => new Date(Date.now() - ms).toISOString().slice(0, 16).replace('T', ' ');

const configText = ({ key, displayName, uat, types }) => [
  'statuses:', '  flow: [todo, doing, review, done]', '  human_only: [done]',
  'history:', '  archive_done_to: tickets/archive',
  'ids:', `  key: "${key}"`, `  prefix: "${key}-T"`, '  pad: 3',
  ...(uat ? ['uat:', `  default: ${uat}`] : []),
  ...(displayName ? [`display_name: "${displayName}"`] : []),
  ...(types ? ['classifications:', ...types.map((type) => `  ${type}:`)] : []),
].join('\n') + '\n';

function ticketText({ id, folder, n, ticket }) {
  const { status, priority = 'high', type = 'feature', title = `${folder.split('-')[0]} ticket ${n}`, history = [], landed = false } = ticket;
  const lines = [...history, ...(landed ? [`- [${stampAgo(0)}] (landed) abc1234 landed commit`] : [])];
  const historySection = lines.length ? `\n## History\n${lines.join('\n')}\n` : '';
  return `---\nid: ${id}\ntitle: ${title}\ntype: ${type}\nstatus: ${status}\npriority: ${priority}\n---\n\n## Description\nBody ${n}.\n${historySection}`;
}

function writeProject(base, project) {
  const { folder, key, tickets, broken } = project;
  const repo = join(base, 'repos', folder);
  const open = join(repo, '.ai', 'tickets');
  const archive = join(open, 'archive');
  mkdirSync(archive, { recursive: true });
  writeFileSync(join(repo, '.ai', 'config.yml'), configText(project));
  tickets.forEach((ticket, i) => {
    const id = `${key}-T${pad(i + 1)}`;
    writeFileSync(join(ticket.archived ? archive : open, `${id}-t.md`), ticketText({ id, folder, n: i + 1, ticket }));
  });
  if (broken) writeFileSync(join(open, `${key}-T001-broken.md`), 'no front matter at all, just words\n');
  return repo;
}

export function writeUiStore(base, projects) {
  return { projects: Object.fromEntries(projects.map((p) => [p.folder, writeProject(base, p)])) };
}
