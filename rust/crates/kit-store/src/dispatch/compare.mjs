// Answers each { fn, args } of the list on stdin with what the JavaScript twin returns (compare.rs).
import { readFileSync } from 'node:fs';
import { claimMessage } from '../../../../../hooks/lib/agent-claims.mjs';
import { GATE_GUIDE, linesRange, readRange } from '../../../../../hooks/lib/agent-gate-guide.mjs';
import { handoffCount, hasHandoff, wasteFlag } from '../../../../../hooks/lib/agent-context.mjs';
import { claimConflicts } from '../../../../../hooks/lib/agent-claims.mjs';
import { unpromotedRulings } from '../../../../../hooks/lib/inbox-rulings.mjs';
import { overlappingHolders } from '../../../../../hooks/lib/live-claims.mjs';
import { ticketMeta } from '../../../../../hooks/lib/ticket-store.mjs';
import { handoffBlock, wasteWarning } from '../../../../../hooks/dispatch-context.mjs';
import { contextBreakdown, wasteOf } from '../../../../../hooks/lib/context-breakdown.mjs';
import { harnessFrame, ownWords } from '../../../../../hooks/lib/harness-frames.mjs';
import { isRuling } from '../../../../../hooks/lib/inbox-rulings.mjs';
import { jobsSection } from '../../../../../hooks/lib/gate-jobs.mjs';
import { fileLengthVerdict } from '../../../../../hooks/lib/limits.mjs';
import { planBlock, rulingDemand } from '../../../../../hooks/lib/ruling-messages.mjs';
import { replacedClauses, supersededIds, wholeSupersededIds } from '../../../../../hooks/lib/superseded-decisions.mjs';
import { turnCalls, turnText } from '../../../../../hooks/lib/turn-text.mjs';
import { brokerOwnedMessage, declaredPaths } from '../../../../../hooks/dispatch-broker.mjs';
import { jobBlock } from '../../../../../hooks/dispatch-job.mjs';
import { ticketsCited } from '../../../../../hooks/dispatch-context.mjs';
import { classify } from '../../../../../scripts/code-index-extract.mjs';
import { familyOf } from '../../../../../scripts/dispatch-outcomes.mjs';

import { hookLimitMs } from '../../../../../hooks/lib/hook-limits.mjs';

const functions = {
  hookLimitMs,
  claimMessage, linesRange, readRange, handoffCount, hasHandoff, contextBreakdown, wasteOf, harnessFrame, ownWords, isRuling,
  fileLengthVerdict, rulingDemand, planBlock, wholeSupersededIds, turnText, brokerOwnedMessage, declaredPaths, jobBlock,
  ticketsCited, classify, familyOf,
  gateGuide: () => GATE_GUIDE,
  wasteFlag, wasteWarning, handoffBlock,
  ticketMeta: (root, ticket) => ticketMeta(root, ticket, []),
  unpromoted: (root, now) => unpromotedRulings(root, { now, user: 'Chris' }).map((r) => [r.id, r.age, r.title]),
  overlapping: (args) => overlappingHolders(args).map(({ holder, files }) => [holder.session, files]),
  claimants: (args) => claimConflicts(args).map((c) => c.session),
  jobsSection: (root) => jobsSection({ root }),
  supersededIds: (texts) => [...supersededIds(texts)].sort(),
  replacedClauses: (texts) => [...replacedClauses(texts)].map(([id, numbers]) => [id, [...numbers]]),
  turnCalls: (file, names) => turnCalls(file, new Set(names)),
};

const cases = JSON.parse(readFileSync(0, 'utf8'));
process.stdout.write(JSON.stringify(cases.map(({ fn, args }) => functions[fn](...args) ?? null)));
