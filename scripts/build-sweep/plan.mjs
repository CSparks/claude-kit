// plan.mjs — what may go from one drive, planned from the ledger so that few folders are read from the disk (KIT-T2267).
//
//   drivePlan(profiles, ctx) -> Plan     ctx = drive-pass.mjs's
//     list                    [Folder]   survey.mjs's folders on this drive
//     readTotals(deadline)    the size of every profile folder, read again only where something was built since it was recorded
//     readItems()             the items of every profile folder that may be cleared, from the ledger; read only where it has none
//     unread()                how many of those have no items yet because the deadline came first
//     stale()                 how many sizes are out of date because the deadline came first
//     kept(folder) / busyFolders()   what stays: how much cargo did not make, and the folders found in use
//     output(folder?)        bytes of the drive's build output, or of one folder
//     busy(folder)            why it is in use, or null; the process list is taken once, when first asked
//     idleFolders()           whole folders the idle rule takes: not a primary target, made by cargo alone, unused since ctx.idleSince
//     items(taken)            the clearable items, minus the keys in `taken` and the folders in `taken`. A folder in use gives only its
//                             compile cache, marked `between` (clear.mjs takes it between two builds), and nothing while the process
//                             list or the build budget cannot be read
//     refresh(profile)        reads one profile folder now -> Map item key -> item
//     confirm(choose)         calls choose() until every profile folder it chose from was read in this run: a preview's true ages
//   attempt(item) -> the key items() leaves out once an item was tried; a later use of the same item makes a new one
//
// A last use in the ledger is never later than the real one, and a unit built since is newer than all of them. So the oldest items by
// the ledger are the oldest there are, once the folders they were chosen from are read again. A clearing does that under cargo's lock.

import { sep } from 'node:path';
import { itemKey } from './clear.mjs';
import { inUse } from './guard.mjs';
import { KIND } from './inventory.mjs';
import { touchedSince, treeSize } from './prune.mjs';
import { READ, measure } from './survey.mjs';

export const attempt = (item) => `${item.paths[0]}|${item.lastUse}`;

export function drivePlan(profiles, { state, os, now, deadline, idleSince }) {
  const reads = new Map();
  const busyWhy = new Map();
  const list = [...new Set(profiles.map((p) => p.folder))];
  const of = (folder) => profiles.filter((p) => p.folder === folder);
  const open = (folder) => folder.verified && !folder.hold;
  const late = () => Date.now() > deadline;

  const read = (profile, level, until = deadline) => {
    const got = measure(profile, { level, now, deadline: until });
    reads.set(profile, got);
    return got;
  };
  const refresh = (profile) => new Map(read(profile, READ.fresh, Infinity).items.map((it) => [itemKey(it), it]));
  const busy = (folder) => {
    if (!busyWhy.has(folder)) busyWhy.set(folder, inUse(folder, state()) || (folder.profiles.some((p) => os.lockedNow(p.path)) ? 'cargo is compiling in it' : null));
    return busyWhy.get(folder);
  };

  const usedOrForeign = (profile) => reads.get(profile).foreign || reads.get(profile).newest >= idleSince;
  function idleFolder(folder) {
    if (folder.build.primary) return null;
    const inside = list.filter((f) => f === folder || f.dir.startsWith(folder.dir + sep));
    const own = inside.flatMap(of);
    if (!inside.every(open) || own.some(usedOrForeign) || inside.some(busy)) return null;
    for (const profile of own.filter((p) => !reads.get(p).fresh)) {
      if (late()) return null;
      read(profile, READ.fresh);
    }
    if (own.some(usedOrForeign) || folder.wholeBlocker() || touchedSince(folder.dir, idleSince)) return null;
    return { kind: KIND.folder, name: folder.dir, paths: [folder.dir], bytes: treeSize(folder.dir), lastUse: Math.max(0, ...own.map((p) => reads.get(p).newest)), folder, idleSince };
  }

  return {
    list,
    busy,
    refresh,
    readTotals(until) {
      const known = (p) => measure(p, { level: READ.known }).at;
      for (const { p } of profiles.map((profile) => ({ p: profile, at: known(profile) })).sort((a, b) => a.at - b.at)) read(p, READ.total, until);
    },
    readItems() {
      for (const p of profiles.filter((x) => open(x.folder))) if (!reads.get(p).items) read(p, READ.items);
    },
    unread: () => profiles.filter((p) => open(p.folder) && !reads.get(p).items).length,
    stale: () => profiles.filter((p) => reads.get(p).stale).length,
    output: (folder) => (folder ? of(folder) : profiles).reduce((n, p) => n + reads.get(p).total, 0),
    kept: (folder) => of(folder).map((p) => reads.get(p).kept).filter(Boolean),
    busyFolders: () => [...busyWhy].filter(([, why]) => why).map(([folder, reason]) => ({ folder, reason })),
    idleFolders() {
      const whole = [];
      for (const folder of list.filter(open)) {
        const item = idleFolder(folder);
        if (item) whole.push(item);
      }
      return whole.filter((w) => !whole.some((o) => w.name.startsWith(o.name + sep)));
    },
    items(taken = new Set()) {
      const gone = (dir) => [...taken].some((t) => dir === t || dir.startsWith(t + sep));
      const readable = () => Boolean(state().processes && state().holds);
      const cache = (items) => (readable() ? items.filter((it) => it.kind === KIND.incremental).map((it) => ({ ...it, between: true })) : []);
      const from = (f) => {
        const items = of(f).flatMap((p) => reads.get(p).items || []);
        return busy(f) ? cache(items) : items;
      };
      return list.filter((f) => open(f) && !gone(f.dir)).flatMap(from).filter((it) => !taken.has(attempt(it)));
    },
    confirm(choose) {
      for (;;) {
        const chosen = choose();
        const next = chosen.map((it) => it.owner).find((p) => p && !reads.get(p).fresh);
        if (!next || late()) return chosen;
        refresh(next);
      }
    },
  };
}
