// orient-harness — runs orientation for the orient test files the way the registered SessionStart entry does
// (`--rules-apart`: the standing rules are their own message), with no kit store (the live kit decisions it would
// replay are kit-decisions.test.mjs's) and no machine-level data-sync alert. The test harness reads process.env
// once at import, so these go to each spawn.
//
//   orient(payload, cwd, env) -> { code, out }
//   MS_PER_MINUTE, MS_PER_HOUR

import { join } from 'node:path';
import { RULES_APART_ENV } from './lib/rule-block.mjs';
import { hook, tmpDir } from './test-harness.mjs';

const ISOLATED = {
  [RULES_APART_ENV]: '1',
  CLAUDE_KIT_BUG_STORE: join(tmpDir('orient-no-kit-'), 'none'),
  CLAUDE_KIT_DATA_SYNC_HOME: tmpDir('orient-no-sync-alert-'),
};

export const orient = (payload, cwd, env) => hook('orient.mjs', payload, cwd, { ...ISOLATED, ...env });

export const MS_PER_MINUTE = 60 * 1000;
export const MS_PER_HOUR = 60 * MS_PER_MINUTE;
