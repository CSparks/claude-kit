// build-slot-dir.mjs — where the machine build budget lives on disk (KIT-D135): one directory under the user's `.claude`
// shared by every checkout, broker and build runner.
//
//   slotDir()      -> directory (CLAUDE_KIT_BUILD_SLOT_DIR moves it, tests)
//   queueDir(dir?) -> arrival-order tickets `<time>-<pid>-<rand>`

import { homedir } from 'node:os';
import { join } from 'node:path';

export const slotDir = () => process.env.CLAUDE_KIT_BUILD_SLOT_DIR || join(homedir(), '.claude', 'claude-kit-build-slots');
export const queueDir = (dir = slotDir()) => join(dir, 'queue');
