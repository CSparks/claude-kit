// The JavaScript answers over the fixture folder tests/files.rs builds (argv[2]); the state folder comes by environment.
import { join } from 'node:path';
import { readFileSync } from 'node:fs';
import { parseTranscript } from '../../../../../hooks/lib/turn-transcript.mjs';
import { latestMessage } from '../../../../../hooks/lib/latest-message.mjs';
import { shasNamedBefore } from '../../../../../hooks/lib/announced-landings.mjs';
import { closingLimits, quietHours, loopRulings } from '../../../../../hooks/lib/stop-rules-config.mjs';
import { quietNow, quietLine } from '../../../../../hooks/lib/quiet-advice.mjs';
import { shapeHint, concisionNudge } from '../../../../../hooks/lib/closing-reply.mjs';
import { openLoops } from '../../../../../hooks/legacy/lib/open-work.mjs';
import { meaningfulFolder, projectNameFor, properNames, readableName } from '../../../../../hooks/lib/project-name.mjs';
import * as notice from '../../../../../hooks/lib/asked-notice.mjs';
import { humanMessages } from '../../../../../hooks/legacy/lib/asked-scan.mjs';
import { questionsIn } from '../../../../../hooks/legacy/lib/asked-detect.mjs';
import { auditedCalls, missesSince, recordAudit } from '../../../../../hooks/legacy/lib/question-audits.mjs';
import { readEvents, recordBlock, recordVerdict, reportLines, strictnessReport } from '../../../../../hooks/lib/gate-strictness.mjs';

const dir = process.argv[2];
const spec = JSON.parse(readFileSync(join(dir, 'spec.json'), 'utf8'));
const lines = (file) => readFileSync(file, 'utf8').split('\n').filter(Boolean);
const file = (name) => join(dir, name);

recordAudit({ session: 'js', project: 'p', call: 'call-js', parts: ['cost'], now: spec.now });
recordBlock({ session: 'js', agent: 'a1', check: 'alpha', project: 'p', line: '  blocked   by\nalpha  ', now: spec.now });
recordVerdict({ check: 'beta', stopped: true, note: 'stopped a read', session: 'js', now: spec.now });

const root = file('project');
const records = spec.records;
const quiet = spec.instants.map((at) => {
  process.env.CLAUDE_KIT_NOW = at;
  const hours = quietNow(root);
  return hours ? quietLine(hours) : null;
});
delete process.env.CLAUDE_KIT_NOW;
const limits = closingLimits(root);

process.stdout.write(JSON.stringify({
  turns: spec.transcripts.map((t) => {
    const read = parseTranscript(file(t));
    return { start: read.turnStartMs || 0, last: read.lastAssistant ?? null };
  }),
  latest: spec.transcripts.map((t) => latestMessage(file(t))),
  shas: spec.transcripts.map((t) => { try { return shasNamedBefore(lines(file(t))); } catch { return []; } }),
  human: spec.transcripts.map((t) => {
    try {
      const entries = lines(file(t)).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
      return humanMessages(entries).map((m) => ({ text: m.text, at: m.at ?? null, asked: questionsIn(m.text) }));
    } catch { return []; }
  }),
  limits: [limits.words, limits.lines, limits.bullets, limits.bulletWords],
  hours: quietHours(root),
  rulings: loopRulings(root),
  loops: openLoops(root),
  quiet,
  hint: shapeHint(limits),
  nudge: concisionNudge(['9 lines, over the soft ceiling of 8'], limits),
  nudgeAsked: concisionNudge(['x'], { ...limits, words: Infinity, lines: Infinity }),
  readable: spec.folders.map(readableName),
  meaningful: spec.paths.map((p) => meaningfulFolder(file(p))),
  filed: spec.paths.map((p) => projectNameFor(file(p), { projects: { OUT: file('project'), IN: file('project/inner') } })),
  proper: [...properNames(spec.projects.map((p) => ({ key: p.key, name: p.name, root: p.root && file(p.root), aiDir: file(p.ai) })))],
  notices: [notice.recordedNotice(records), notice.answersLine(records, 'http://page'), notice.answersNotice(records.slice(0, 1), 'http://page'),
    notice.addressNotice('http://page'), notice.pendingNotice(records), notice.answerCommand(records[0]), notice.dismissCommand(records[0])],
  // A record without a call id puts `undefined` in the set, which no caller looks up.
  audited: [...auditedCalls()].filter((call) => call !== undefined).sort(),
  misses: missesSince({ project: 'p', days: 7, now: spec.now }),
  events: readEvents(),
  report: reportLines(strictnessReport({ events: readEvents(), filings: [{ gate: 'alpha' }, { gate: 'gamma' }], minStops: 1 })),
}));
