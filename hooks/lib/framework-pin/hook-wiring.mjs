// framework-pin/hook-wiring.mjs — wires a framework submodule's pre-push gate and says so in one line of the pin block
// (KIT-T1300, KIT-T2230). The framework tracks its gate in `.githooks/pre-push`; git runs it only once `core.hooksPath` points
// there, and a new submodule checkout never has that set. It is wired here only when trusted-origin.mjs verifies the submodule
// as the framework's (KIT-T2246). An unverified one is reported without a command, since wiring it would run unreviewed hooks;
// the command is printed only for a verified one whose own hooks setup is left as it is.
//
//   hookWiringLine(root, subPath) -> 'pre-push gate: wired[ ...]' | 'pre-push gate: none tracked' |
//                                    '!! pre-push gate ...' (not wired, or not checkable)

import { join } from 'node:path';
import { pushHookStatus, wireCommand, wirePushHook } from '../push-hooks.mjs';
import { frameworkTrust } from './trusted-origin.mjs';

const NOT_WIRED = '!! pre-push gate NOT wired:';

export function hookWiringLine(root, subPath) {
  const subDir = join(root, subPath);
  try {
    const found = pushHookStatus(subDir);
    if (found.status === 'wired') return 'pre-push gate: wired';
    if (found.status === 'none') return 'pre-push gate: none tracked';
    const trust = frameworkTrust(root, subPath);
    const skipped = `${found.hookDir}/pre-push is tracked but git skips it, so a push goes out ungated.`;
    if (trust.unlisted) return `${NOT_WIRED} ${skipped} The framework checkout ${JSON.stringify(trust.unlisted)} is not listed as trusted; the maintainer lists it with registry-set.mjs trust-scripts.`;
    if (!trust.trusted) return `${NOT_WIRED} ${skipped} Its hooks are not verified as the framework's (${trust.doubt}): review ${found.hookDir} before anything is wired.`;
    if (wirePushHook(subDir)) return 'pre-push gate: wired (core.hooksPath set at this session start)';
    return `${NOT_WIRED} ${skipped} Wire it: ${wireCommand(found.top, found.hookDir)}`;
  } catch (e) {
    return `!! pre-push gate could not be checked (${e.message})`;
  }
}
