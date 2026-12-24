// The JavaScript answers about the repository tests/git.rs builds (argv[2]); argv[3] is the window's start.
import * as landed from '../../../../../hooks/lib/landed-commits.mjs';
import { commitLine } from '../../../../../hooks/lib/receipt-lines.mjs';

const [root, since] = [process.argv[2], Number(process.argv[3])];
const listed = landed.commitsSince(root, { sinceMs: since, skewMs: landed.TURN_SKEW_MS });

process.stdout.write(JSON.stringify({
  commits: listed,
  authored: landed.commitsSince(root, { sinceMs: since, author: 'other@example.com' }).map((c) => c.sha),
  none: landed.commitsSince(root, { sinceMs: since + 3_600_000 }),
  made: [...landed.madeLocally(root, { sinceMs: since, skewMs: landed.TURN_SKEW_MS })].sort(),
  turn: landed.landedThisTurn(root, since).map((c) => c.sha),
  touches: listed.map((c) => landed.touchesProjectFiles(root, c.sha)),
  lines: listed.map((c) => commitLine(root, c)),
  pushed: landed.isPushed(root),
  submodules: landed.submodulesOf(root),
}));
