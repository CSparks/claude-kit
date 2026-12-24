// Answers a list of [function, ...arguments] read from stdin with the JavaScript the Rust modules of this folder port.

import { field, frontmatterBlock, listField, splitFrontmatter, stripComment } from '../../../../../../scripts/frontmatter.mjs';
import { appendParagraph, appendUnderSection, replaceSection, splitHistory, stamp } from '../../../../../../scripts/md-body.mjs';
import { lapseVerdict } from '../../../../../../scripts/t/lapse-rule.mjs';
import { checkIds, compareIds, maxStoreNum, readIdConfig, regressionRemedy, scanStores } from '../../../../../../scripts/id-utils.mjs';
import { capabilityFreshness, readLadder } from '../../../../../../scripts/dispatch-ladder.mjs';
import { isKnownModel, modelDisplay, stripModelTag } from '../../../../../../hooks/model-tag.mjs';
import { TOKENS } from '../../../../../../hooks/lib/gate-tokens.mjs';
import { predictedHashes, toolWriteProves, holdsLastToolWrite, contentHashVariants, lastSaveWasToolWrite, cleanWriters } from '../../../../../../hooks/lib/tool-writes.mjs';
import { readAgents } from '../../../../../../hooks/lib/agent-roster.mjs';
import { takePendingFaults } from '../../../../../../hooks/lib/check-fault.mjs';

const ops = {
  frontmatter: (text, keys) => {
    const fm = frontmatterBlock(text);
    return { split: splitFrontmatter(text), comment: stripComment(text), fields: keys.map((k) => field(fm, k)), lists: keys.map((k) => listField(fm, k)) };
  },
  stamp: () => stamp().length,
  under: (body, heading, line) => appendUnderSection(body, heading, line),
  paragraph: (body, heading, text) => appendParagraph(body, heading, text),
  history: (body) => { const { region, tail } = splitHistory(body); return [region, tail]; },
  replace: (body, heading, text) => replaceSection(body, heading, text),
  lapse: (text, now, humans) => lapseVerdict(text, { now, humans: new Set(humans) }),
  sortIds: (ids) => [...ids].sort(compareIds),
  ids: (root) => {
    const found = checkIds(root);
    return {
      items: scanStores(root).map((i) => [i.id, i.sub, i.file, i.fmId, i.fileId]),
      duplicates: found.duplicates,
      mismatches: found.mismatches.map((m) => [m.file, m.fmId, m.fileId]),
      gaps: found.regressionGaps.map((g) => [g.id, g.file, g.rel, g.reason]),
      remedy: regressionRemedy(found.regressionGaps),
      config: readIdConfig(root),
      max: ['tickets', 'decisions', 'notes'].map((s) => maxStoreNum(root, s)),
    };
  },
  ladder: (root, now) => {
    const l = readLadder(root);
    return { jobs: l.jobs, defaultJob: l.defaultJob, aliases: l.aliases, refreshDays: l.refreshDays, fresh: capabilityFreshness(root, now) };
  },
  model: (raw) => [modelDisplay(raw), isKnownModel(raw), stripModelTag(raw)],
  tokens: (texts) => Object.entries(TOKENS).map(([key, t]) => [key, t.name, t.form, t.meaning, texts.map((x) => t.pattern.test(x))]),
  predicted: (current, input) => predictedHashes(current ?? undefined, input),
  ledger: (root, rel, since, hashes, writer) => [
    toolWriteProves(root, rel, since, hashes, writer),
    toolWriteProves(root, rel, since, hashes, writer, { ownConfirmed: true }),
    holdsLastToolWrite(root, rel),
    lastSaveWasToolWrite(root, rel),
    contentHashVariants(root, rel),
    cleanWriters(root, rel, hashes[0] || ''),
  ],
  roster: (root) => readAgents(root, 400, { reconcile: false }),
  pending: (session) => takePendingFaults(session),
};

const chunks = [];
for await (const chunk of process.stdin) chunks.push(chunk);
const answers = JSON.parse(Buffer.concat(chunks).toString('utf8')).map(([name, ...args]) => {
  try {
    return ops[name](...args);
  } catch (error) {
    return { threw: error.message };
  }
});
process.stdout.write(JSON.stringify(answers));
