#!/usr/bin/env node
// PreToolUse (Write|Edit) — the write-time guard of a shared checkout (KIT-T811, KIT-D155, KIT-T1114). The kit never limits
// how many writers share a checkout; it refuses exactly three collisions, every one per file or per build:
//   - another live SESSION has uncommitted changes to this file (lib/session-overlap.mjs, the session write ledger);
//   - another live agent of this session has uncommitted changes to this file (lib/agent-claims.mjs, per-writer claims);
//   - another writer's cargo build is compiling the crate this file belongs to (lib/build-write-hold.mjs). A refused edit opens
//     a write window on the file (scripts/broker/write-window.mjs) that the next build start yields to; an edit passing keeps the
//     writer's windows open until it lands (KIT-T1404), and landing (tool-write-record.mjs) shortens them to the edit gap.
//     A refusal names every crate the writer left unchecked or marked broken (lib/broken-crates.mjs, KIT-T1247); an edit by the
//     writer that last edited a crate marked broken is never refused by a build hold: it is the repair (KIT-T1245). A batch lands
//     whole or not at all: once an edit of a crate was refused by a build hold, the writer's later edits to that crate are refused
//     too for BATCH_REFUSAL_S, or until its `builds --wait` returns free (scripts/broker/batch-refusal.mjs, KIT-T1281). The other
//     way round, an edit continuing a batch whose earlier edits already landed in the crate passes a build that started after
//     them: refusing it would leave the crate half edited (lib/batch-continue.mjs, KIT-T1510).
// A passing edit beats the session's checkout-holder entry and records the writer's claim on the file. Store (.ai/) files
// never count. Fails open on any error.

import { payload, gitRoot, gitRootOfFile, isStorePath, pathExcluded, excludeFooter, git } from '../lib.mjs';
import { beatHolder, claimFile, refuseEdit } from '../lib/checkout-holder.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { overlapLines } from '../lib/session-overlap.mjs';
import { overlappingHolders } from '../lib/live-claims.mjs';
import { claimConflicts, claimMessage } from '../lib/agent-claims.mjs';
import { batchRefusalMessage, buildHoldConflict, buildHoldMessage, isHeldKind, noteEditInFlight, noteRefusedEdit } from '../lib/build-write-hold.mjs';
import { batchStartsOver, editKey, noteBatchRefusal, refusedEarlierInBatch } from '../../scripts/broker/batch-refusal.mjs';
import { writerId } from '../lib/tool-writes.mjs';
import { continuesLandedBatch } from './lib/batch-continue.mjs';
import { leftBrokenNote, repairsOwnBrokenCrate } from '../lib/broken-crates.mjs';
import { repoRelative } from '../turn-writes.mjs';
import { checkFault } from '../lib/check-fault.mjs';

// pre-write records the edit it lets through as a predicted write at about this moment; earlier edits are the writer's own history.
const PREDICTED_WRITE_SLACK_MS = 1000;
import { HOLDER_CHECK } from '../dispatch-holder.mjs';

const sessionMessage = (file, found, tree) => [
  `BLOCKED: another live session has uncommitted changes to ${file} (KIT-D155).`,
  `  tree: ${tree}`,
  ...overlapLines(found),
  '',
  'Two sessions writing one file lose work. Wait until that session commits it, or send it the change.',
  'Sessions on other files raise no flag here.',
  excludeFooter(HOLDER_CHECK),
].join('\n');

// The refusal for this write, as { text, session }: `session` marks a refusal the session ledger must disown. A per-agent claim
// is checked first: it names the agent and outlives the 15-minute window of the session ledger.
function refusal({ tree, file, rel, session, agent, edit }) {
  const claimants = claimConflicts({ tree, session, agent, rel });
  if (claimants.length) return { text: claimMessage({ rel, tree, claimants, footer: excludeFooter(HOLDER_CHECK), mainThread: !agent }), session: true };
  const sessions = overlappingHolders({ tree, session, agent, paths: [rel] });
  if (sessions.length) return { text: sessionMessage(rel, sessions, tree), session: true };
  const writer = writerId(session, agent);
  const hold = buildHoldConflict({ file, writer });
  if (repairsOwnBrokenCrate({ absFile: file, writer })) return null;
  if (!hold) {
    const earlier = isHeldKind(file) && !batchStartsOver({ writer, edit }) ? refusedEarlierInBatch({ file, writer }) : null;
    return earlier ? { text: batchRefusalMessage({ file: rel, earlier, writer, footer: excludeFooter(HOLDER_CHECK) }) } : null;
  }
  if (continuesLandedBatch({ tree, absFile: file, writer, hold })) return null;
  const extra = leftBrokenNote({ tree, checksRoot: gitRoot(), absFile: file, writer, notAfter: Date.now() - PREDICTED_WRITE_SLACK_MS });
  return { text: buildHoldMessage({ file: rel, absFile: file, hold, writer, extra, footer: excludeFooter(HOLDER_CHECK) }), build: true, scope: hold.scope };
}

try {
  const p = await payload();
  const file = (p.tool_input && (p.tool_input.file_path || p.tool_input.path)) || '';
  const tree = file && !isStorePath(file) ? gitRootOfFile(file) : '';
  const agent = subagentId(p);
  if (tree && p.session_id) {
    const rel = repoRelative(tree, file);
    const edit = editKey(p.tool_input);
    const refused = rel && !pathExcluded(tree, HOLDER_CHECK, file) ? refusal({ tree, file, rel, session: p.session_id, agent, edit }) : null;
    if (refused) {
      if (refused.session) refuseEdit({ tree, session: p.session_id, path: rel });
      if (refused.build) {
        noteRefusedEdit({ file, writer: writerId(p.session_id, agent) });
        noteBatchRefusal({ file, writer: writerId(p.session_id, agent), scope: refused.scope, edit });
      }
      process.stderr.write(refused.text);
      process.exit(2);
    }
    noteEditInFlight({ file, writer: writerId(p.session_id, agent) });
    const label = agent ? String(p.agent_type || 'subagent') : 'main thread';
    beatHolder({ tree, session: p.session_id, agent, origin: gitRoot(), edited: rel, label });
    claimFile({ tree, session: p.session_id, agent, label, rel, head: git(['rev-parse', 'HEAD'], tree).trim() });
  }
} catch (e) {
  checkFault('holder-beat', HOLDER_CHECK, e);
}
process.exit(0);
