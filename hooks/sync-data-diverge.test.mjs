#!/usr/bin/env node
// sync-data divergence tests (KIT-T1880): two machines write one data repo. A moved remote rebases clean around other
// sessions' uncommitted edits; append-only *.jsonl files union; a real conflict, an overlap with an uncommitted edit
// and a rejected push stop and raise the pending alert. exit 0 = all pass.

import { mkdirSync, writeFileSync, readFileSync, rmSync, chmodSync } from 'node:fs';
import { join } from 'node:path';
import { newBase, cleanup, sh, clone, runHook, world, remoteHead, alertText, commitAll, appendLines } from './lib/sync-data-fixture.mjs';
import { clearDataSyncAlert } from './lib/data-sync-alert.mjs';
import { unionLines, rebaseOntoUpstream } from './lib/data-sync.mjs';

let pass = 0;
let fail = 0;
function ok(name, cond, detail = '') {
  if (cond) { pass++; console.log('PASS  ' + name); }
  else { fail++; console.log('FAIL  ' + name + (detail ? `  (${detail})` : '')); }
}
const seedTicket = (w) => join(w.a, 'projects', 'projX', 'tickets', 'X-T001-seed.md');
const edit = (w, status) => writeFileSync(seedTicket(w), `---\nid: X-T001\ntitle: seed\nstatus: ${status}\n---\n`);
const show = (repo, ref, path) => sh(['show', `${ref}:${path}`], repo);

try {
  const base = newBase();

  ok('unionLines keeps the first side, adds the second side\'s new lines once, in order',
    unionLines('a\nb\n', 'a\nc\nc\nd\n') === 'a\nb\nc\nd\n');

  // 1. the live fault: the remote moved while another project's tracked file sits modified in the tree
  {
    mkdirSync(join(base, 'w1'));
    const w = world(join(base, 'w1'));
    const sibling = join(w.a, 'projects', 'projY', 'note.md');
    mkdirSync(join(w.a, 'projects', 'projY'), { recursive: true });
    writeFileSync(sibling, 'v1\n');
    commitAll(w.a, 'projY');
    sh(['push', '-q'], w.a);
    const b = clone(w.bare, 'dataB', join(base, 'w1'));
    writeFileSync(join(b, 'other.md'), 'machine B\n');
    commitAll(b, 'B');
    sh(['push', '-q'], b);
    writeFileSync(sibling, 'v1\nsibling in-flight edit\n');
    edit(w, 'doing');
    const r = runHook(w.proj);
    ok('moved remote + a sibling\'s dirty tracked file: committed + pushed', r.code === 0 && r.out.includes('committed + pushed'), r.out.trim());
    ok('the remote holds the other machine\'s commit and ours', sh(['log', '--format=%s'], w.bare).includes('B') && show(w.bare, 'HEAD', 'projects/projX/tickets/X-T001-seed.md').includes('doing'));
    ok('the sibling\'s uncommitted edit is untouched', readFileSync(sibling, 'utf8') === 'v1\nsibling in-flight edit\n');
    ok('the other machine\'s file reached the working tree', readFileSync(join(w.a, 'other.md'), 'utf8').trim() === 'machine B');
  }

  // 2. append-only jsonl appended on both machines: union, no loss, no duplicate, several local commits replayed
  {
    mkdirSync(join(base, 'w2'));
    const w = world(join(base, 'w2'));
    const rel = 'projects/projX/agents.jsonl';
    const mine = join(w.a, rel);
    appendLines(mine, '{"n":1}\n{"n":2}\n');
    commitAll(w.a, 'seed jsonl');
    sh(['push', '-q'], w.a);
    const b = clone(w.bare, 'dataB', join(base, 'w2'));
    appendLines(join(b, rel), '{"n":"b1"}\n{"n":"both"}\n');
    commitAll(b, 'B appends');
    sh(['push', '-q'], b);
    appendLines(mine, '{"n":"a1"}\n{"n":"both"}\n');
    commitAll(w.a, 'A local 1');
    appendLines(mine, '{"n":"a2"}\n');
    commitAll(w.a, 'A local 2');
    edit(w, 'doing');
    const r = runHook(w.proj);
    const remote = show(w.bare, 'HEAD', rel).trim().split('\n');
    ok('diverged jsonl: committed + pushed after the union', r.code === 0 && r.out.includes('committed + pushed'), r.out.trim());
    ok('the union holds every line once, the remote\'s first',
      JSON.stringify(remote) === JSON.stringify(['{"n":1}', '{"n":2}', '{"n":"b1"}', '{"n":"both"}', '{"n":"a1"}', '{"n":"a2"}']), remote.join(' '));
    ok('every local commit survived the replay', ['A local 1', 'A local 2', 'sync: workflow data'].every((m) => sh(['log', '--format=%s'], w.bare).includes(m)));
    ok('the local branch equals the remote', sh(['rev-parse', 'HEAD'], w.a).trim() === remoteHead(w.bare));
  }

  // 3. a real conflict stops: nothing moves, the alert names the file, a repeat only warns
  {
    mkdirSync(join(base, 'w3'));
    const w = world(join(base, 'w3'));
    const b = clone(w.bare, 'dataB', join(base, 'w3'));
    writeFileSync(join(b, 'projects', 'projX', 'tickets', 'X-T001-seed.md'), '---\nid: X-T001\ntitle: seed\nstatus: done\n---\n');
    commitAll(b, 'B-conflict');
    sh(['push', '-q'], b);
    const remoteBefore = remoteHead(w.bare);
    edit(w, 'doing');
    const r = runHook(w.proj);
    const localAfter = sh(['rev-parse', 'HEAD'], w.a).trim();
    ok('a real conflict blocks the Stop and names the file', r.code === 2 && r.out.includes('DATA SYNC FAILED (conflict)') && r.out.includes('X-T001-seed.md'), r.out.trim());
    ok('the conflict raised the pending alert naming the file', alertText().includes('DATA SYNC FAILED (conflict)') && alertText().includes('X-T001-seed.md'), alertText());
    ok('nothing moved: remote unchanged, local commit kept, no rebase in progress',
      remoteHead(w.bare) === remoteBefore && sh(['log', '--format=%s', '-1'], w.a).includes('sync: workflow data') && !sh(['status'], w.a).includes('rebase') && localAfter.length > 0);
    ok('the working tree holds no conflict markers', !readFileSync(seedTicket(w), 'utf8').includes('<<<<<<<'));
    const again = runHook(w.proj);
    ok('the same failure on the next Stop prints the line without blocking again', again.code === 0 && again.out.includes('DATA SYNC FAILED (conflict)'), again.out.trim());
  }

  // 4. an incoming file overlapping an uncommitted edit stops without touching the edit
  {
    mkdirSync(join(base, 'w4'));
    const w = world(join(base, 'w4'));
    const note = join(w.a, 'projects', 'projY', 'note.md');
    mkdirSync(join(w.a, 'projects', 'projY'), { recursive: true });
    writeFileSync(note, 'v1\n');
    commitAll(w.a, 'projY');
    sh(['push', '-q'], w.a);
    const b = clone(w.bare, 'dataB', join(base, 'w4'));
    writeFileSync(join(b, 'projects', 'projY', 'note.md'), 'v1\nfrom B\n');
    commitAll(b, 'B edits projY');
    sh(['push', '-q'], b);
    writeFileSync(note, 'v1\nmine, uncommitted\n');
    edit(w, 'doing');
    const r = runHook(w.proj);
    ok('overlap with an uncommitted edit blocks and alerts', r.code === 2 && r.out.includes('DATA SYNC FAILED (blocked)'), r.out.trim());
    ok('the uncommitted edit is intact', readFileSync(note, 'utf8') === 'v1\nmine, uncommitted\n');
  }

  // 5. a rejected push alerts; once the remote accepts, the next Stop pushes the earlier commit and clears the alert
  {
    mkdirSync(join(base, 'w5'));
    const w = world(join(base, 'w5'));
    clearDataSyncAlert();
    const gate = join(w.bare, 'hooks', 'pre-receive');
    writeFileSync(gate, '#!/bin/sh\necho refused-by-test >&2\nexit 1\n');
    chmodSync(gate, 0o755);
    edit(w, 'doing');
    const r = runHook(w.proj);
    ok('a rejected push blocks the Stop with the remote\'s reason', r.code === 2 && r.out.includes('DATA SYNC FAILED (push)') && r.out.includes('refused-by-test'), r.out.trim());
    ok('the rejected push raised the pending alert', alertText().includes('DATA SYNC FAILED (push)'), alertText());
    ok('the local commit is kept', sh(['log', '--format=%s', '-1'], w.a).includes('sync: workflow data'));
    rmSync(gate);
    const before = remoteHead(w.bare);
    const retry = runHook(w.proj);
    ok('with no new edits the next Stop pushes the earlier commit', retry.code === 0 && retry.out.includes('earlier unpushed') && remoteHead(w.bare) !== before, retry.out.trim());
    ok('a landed push clears the pending alert', alertText() === '', alertText());
  }
  // 6. a commit another session lands while the replay runs is kept, not dropped by the branch move
  {
    mkdirSync(join(base, 'w6'));
    const w = world(join(base, 'w6'));
    const b = clone(w.bare, 'dataB', join(base, 'w6'));
    writeFileSync(join(b, 'other.md'), 'B\n');
    commitAll(b, 'B');
    sh(['push', '-q'], b);
    writeFileSync(join(w.a, 'mine.md'), 'mine\n');
    commitAll(w.a, 'A local');
    sh(['fetch', '-q'], w.a);
    let landed = false;
    const result = rebaseOntoUpstream(w.a, 'origin/main', {
      afterReplay: () => {
        if (landed) return;
        landed = true;
        writeFileSync(join(w.a, 'concurrent.md'), 'other session\n');
        commitAll(w.a, 'concurrent session commit');
      },
    });
    const subjects = sh(['log', '--format=%s'], w.a);
    ok('the replay reruns when the branch moved, and the result is ok', result.ok === true, JSON.stringify(result));
    ok('the concurrent commit, ours and the remote\'s are all in the history',
      ['concurrent session commit', 'A local', 'B'].every((m) => subjects.includes(m)), subjects.trim());
  }
} finally {
  cleanup();
}

console.log(fail === 0 ? `\nall pass (${pass})` : `\n${fail} FAILED, ${pass} passed`);
process.exit(fail === 0 ? 0 : 1);
