// framework-pin/hook-wiring.mjs — wires a framework submodule's pre-push gate and says so in one line of the pin block
// (KIT-T1300, KIT-T2230). The framework tracks its gate in `.githooks/pre-push`; git runs it only once `core.hooksPath` points
// there, and a new submodule checkout never has that set. A real submodule of the session's project that comes from the
// framework's own origin (trusted-origin.mjs) is wired here; any other folder, or one with its own hooks setup, is only
// reported, with the command that wires it.
//
//   hookWiringLine(root, subPath) -> 'pre-push gate: wired[ ...]' | 'pre-push gate: none tracked' |
//                                    '!! pre-push gate ...' (not wired, or not checkable)

import { join } from 'node:path';
import { isSubmoduleOf } from '../framework-drift/discover.mjs';
import { pushHookStatus, wireCommand, wirePushHook } from '../push-hooks.mjs';
import { isTrustedSubmodule } from './trusted-origin.mjs';

export function hookWiringLine(root, subPath) {
  const subDir = join(root, subPath);
  try {
    if (isSubmoduleOf(root, subPath) && isTrustedSubmodule(root, subPath) && wirePushHook(subDir)) return 'pre-push gate: wired (core.hooksPath set at this session start)';
    const found = pushHookStatus(subDir);
    if (found.status === 'wired') return 'pre-push gate: wired';
    if (found.status === 'none') return 'pre-push gate: none tracked';
    return `!! pre-push gate NOT wired: ${found.hookDir}/pre-push is tracked but git skips it, so a push goes out ungated. Wire it: ${wireCommand(found.top, found.hookDir)}`;
  } catch (e) {
    return `!! pre-push gate could not be checked (${e.message})`;
  }
}
