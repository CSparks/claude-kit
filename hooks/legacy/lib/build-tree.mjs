// build-tree.mjs — the session-start view of cargo build output (KIT-T273, KIT-T2267).
//
//   buildStorageLines() -> [line]   empty while every drive has room and the limits are enforced; else what is wrong, plus one alert
//                          per large unverified build folder the last full pass found on a drive near its limit (KIT-T911)
//
// It reads the sweep's ledger and never walks a build folder.

import { lastReceipt, unverifiedAlerts } from '../../../scripts/build-sweep/receipt.mjs';
import { driveStatus, sessionLines } from '../../../scripts/build-sweep/status.mjs';

export function buildStorageLines() {
  const near = new Set(driveStatus().filter((d) => d.near).map((d) => d.id));
  const last = lastReceipt();
  const unverifiedDirs = (last?.unverifiedDirs || []).filter((u) => near.has(u.drive));
  return [...sessionLines(), ...unverifiedAlerts({ unverifiedDirs })];
}
