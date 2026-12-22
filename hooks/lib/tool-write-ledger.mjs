// Storage of the accepted-writes ledger (tool-writes.mjs, KIT-T888). One appended record per entry, so the writers of a
// checkout recording at once never drop each other's entries (KIT-T1138); a state file an older hook version wrote is
// read before the records. Every path fails open.
//
//   appendToolWriteEntries(root, entries) -> add `entries`, oldest first
//   toolWriteEntries(root, rel)           -> the newest TOOL_WRITE_ENTRIES_MAX entries of `rel`, oldest first; the cap counts
//                                            that path's entries only, so a busy checkout never evicts another path's owner
//   toolWriteHashes(root)                 -> Map of path -> Set of every hash recorded for it, uncapped, from one read
//   toolWriteEntriesWhere(root, keep)     -> every entry of any path that `keep` accepts, oldest first

import { appendTurnRecord, readTurnRecords, readTurnState } from './turn-state.mjs';

const SLOT = 'toolwrites';
export const TOOL_WRITE_ENTRIES_MAX = 300;

export const appendToolWriteEntries = (root, entries) => {
  for (const entry of entries) appendTurnRecord(root, SLOT, entry);
};

const allEntries = (root) => {
  const legacy = (readTurnState(root, SLOT) || {}).entries;
  return [...(Array.isArray(legacy) ? legacy : []), ...readTurnRecords(root, SLOT)].filter(Boolean);
};

export function toolWriteEntries(root, rel) {
  return allEntries(root).filter((e) => e.p === rel).slice(-TOOL_WRITE_ENTRIES_MAX);
}

export const toolWriteEntriesWhere = (root, keep) => allEntries(root).filter(keep);

export function toolWriteHashes(root) {
  const byPath = new Map();
  for (const { p, h } of allEntries(root)) byPath.set(p, (byPath.get(p) || new Set()).add(h));
  return byPath;
}
