// publish-agent-dates.mjs — a published kit is no repository, so the publish writes down when each agent definition was
// first committed; the dispatch guard reads that list and starts no git.
//
//   AGENT_DATES_FILE               -> the list's name at the root of a published copy
//   agentDates(repo)               -> { <agent>: seconds of the commit that added agents/<agent>.md }
//   writeAgentDates(repo, dest)    -> writes that map into `dest`

import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const AGENT_DATES_FILE = 'agents-added.json';
const DEFINITION = /^agents\/([\w-]+)\.md$/;
const COMMITTED_AT = /^\d+$/;

export function agentDates(repo) {
  const log = execFileSync('git', ['-C', repo, 'log', '--diff-filter=A', '--no-renames', '--format=%ct', '--name-only', '--', 'agents'], { encoding: 'utf8', windowsHide: true });
  const dates = {};
  let at = 0;
  // Newest first: the last addition seen of a name is its first.
  for (const line of log.split('\n')) {
    if (COMMITTED_AT.test(line)) at = Number(line);
    const agent = line.match(DEFINITION)?.[1];
    if (agent) dates[agent] = at;
  }
  return dates;
}

export function writeAgentDates(repo, dest) {
  writeFileSync(join(dest, AGENT_DATES_FILE), `${JSON.stringify(agentDates(repo))}\n`);
}
