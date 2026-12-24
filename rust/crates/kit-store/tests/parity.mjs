// Runs the JavaScript twins of kit-store on one list of inputs (stdin) and prints their answers. parity.rs points the
// registry, turn-state and holder variables at its fixture folder before this starts.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as difficulty from '../../../../hooks/lib/difficulty.mjs';
import * as exclusions from '../../../../hooks/lib/exclusions.mjs';
import * as config from '../../../../hooks/lib/config.mjs';
import * as triage from '../../../../hooks/lib/block-triage.mjs';
import { loadWritePolicy } from '../../../../hooks/lib/write-policy.mjs';
import { identityBlock, normalizeTopic, writeIdentity } from '../../../../hooks/lib/session-identity.mjs';
import * as turns from '../../../../hooks/lib/turn-state.mjs';
import * as holder from '../../../../hooks/lib/checkout-holder.mjs';
import { readRegistry, recordProject, recordUnbounded } from '../../../../hooks/lib/registry.mjs';
import { formatWip } from '../../../../hooks/lib/git-state.mjs';
import { scanReminders } from '../../../../hooks/lib/reminders.mjs';

const input = JSON.parse(readFileSync(0, 'utf8'));
const { root, tree, now } = input;

const signals = config.loadCaptureConfig(root, ['default']);
const out = {
  parsed: input.tags.map((t) => difficulty.parseDifficulty(t)),
  accepted: difficulty.acceptedValueLines(),
  bands: difficulty.tierBands(),
  split: input.tags.map((t) => difficulty.splitReason(difficulty.parseDifficulty(t), input.prompt)),
  globs: input.globs.map(([g, p]) => exclusions.globToRegExp(g).test(p)),
  rels: input.rels.map(([r, f]) => exclusions.relForGlob(r, f)),
  marks: input.sources.map((s) => {
    const r = exclusions.markerExcludedLines(s, 'magic');
    return [r.wholeFile, [...r.lines].sort((a, b) => a - b)];
  }),
  ignore: Object.entries(exclusions.loadIgnoreConfig(root)),
  footer: exclusions.excludeFooter('magic'),
  triage: [triage.TRIAGE_LINE, triage.TRIAGE_SHORT],
  capture: [signals.enabled, signals.mode, input.probes.map((p) => signals.signals.map((s) => s.test(p)))],
  legacy: config.legacyDir(root),
  watch: config.watchRepos(root),
  lineage: config.readLineage(root),
  uat: config.uatDefault(root),
  policy: loadWritePolicy(root),
  topics: input.topics.map(normalizeTopic),
  block: identityBlock({ topic: 't', session: 's' }),
  wip: formatWip('repo', root, 1, 1, input.wip),
  reminders: scanReminders(root),
};

turns.writeTurnState(tree, input.state);
turns.writeTurnState(tree, input.state, 'slot');
turns.appendTurnRecord(tree, 'rec', input.state);
turns.appendTurnRecord(tree, 'rec', input.state);
out.slots = turns.turnSlotNames(tree, '');
out.records = turns.readTurnRecords(tree, 'rec');
out.readSlots = [...turns.readTurnSlots(tree, 's')];

const who = { tree, session: 'sess:1' };
holder.beatHolder({ ...who, label: 'first', agent: 'agent-aaaaaaaa', now });
holder.refuseEdit({ ...who, path: 'a.rs', now });
holder.refuseEdit({ ...who, path: 'b.rs', now });
holder.noteLegacyClaims({ ...who, files: ['z.rs', 'y.rs'], now });
holder.beatHolder({ ...who, origin: 'D:/x', edited: 'a.rs', now: now + 5 });
for (const rel of ['one', 'two', 'one']) holder.claimFile({ ...who, agent: 'agent-aaaaaaaa', rel, head: 'abc', now });
out.holders = holder.liveHolders(tree, now + 10).map(({ file, ...e }) => e);
out.claimants = holder.liveClaimants(tree, now + 10);
out.entries = holder.agentEntries('agent-aa');

recordProject('alpha', root);
recordUnbounded('/u/.ai');
out.registry = readRegistry();

writeIdentity(join(root, '.ai'), { session: 's1', topic: 'topic' });
writeFileSync(join(root, 'done'), '');
process.stdout.write(JSON.stringify(out));
