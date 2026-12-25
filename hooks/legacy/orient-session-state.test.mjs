// orient, machine and session state: the device line (KIT-T406), a data-sync push that did not land (KIT-T1880),
// SESSION staleness (KIT-T062) and the zombie-`doing` banner (KIT-T028).
// Run: node hooks/orient-session-state.test.mjs

import { writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';

import { MS_PER_HOUR, MS_PER_MINUTE, orient } from '../orient-harness.mjs';
import { adopted, ageFile, cleanup, git, project, reporter, tmpDir, TMP_REG } from '../test-harness.mjs';

const { ok, done } = reporter('orient-session-state');

const STALE_SESSION_DAYS = 6; // backdates SESSION before its repo's last commit
const STALE_DOING_HOURS = 4; // past the hook's 2 h threshold
const FRESH_MINUTES = 10;

try {
  const clean = adopted(false);
  {
    // KIT-T406: a project that is a configured game for a machine-level device is told the
    // device exists and which kit script drives it; any other project sees no block.
    const g = adopted(false);
    writeFileSync(join(g, '.ai', 'config.yml'), 'deck:\n  name: Rig Game\n  bin: rig\n  cargo: [--bin, rig]\n');
    writeFileSync(TMP_REG, JSON.stringify({ projects: { [basename(g)]: g } }));
    const deckJson = join(tmpDir('kit-deck-'), 'steamdeck.json');
    writeFileSync(deckJson, JSON.stringify({ host: '10.1.2.3', user: 'deck', key: '~/.ssh/steamdeck' }));
    const env = { CLAUDE_KIT_STEAMDECK: deckJson, CLAUDE_KIT_DECK_HOME: tmpDir('kit-deck-home-') };
    const withDeck = orient({ hook_event_name: 'SessionStart' }, g, env).out;
    const block = (withDeck.split('--- DEVICES / DEPLOY TARGETS')[1] || '').split('\n---')[0];
    ok('orient KIT-T406: a configured game gets the device line with host and deploy command',
      block.includes('deck@10.1.2.3') && block.includes(`deck-deploy.mjs ${basename(g)}`) && block.includes('last-run.log'));
    ok('orient KIT-T406: the device block stays tiny', block.trim().length < 400);
    ok('orient KIT-T406: a project with no deck: block gets no device block',
      !orient({ hook_event_name: 'SessionStart' }, clean, env).out.includes('DEVICES / DEPLOY TARGETS'));
    ok('orient KIT-T406: a missing device config is silent',
      !orient({ hook_event_name: 'SessionStart' }, g, { CLAUDE_KIT_STEAMDECK: join(deckJson, 'nope.json') }).out.includes('DEVICES / DEPLOY TARGETS'));
  }

  {
    // KIT-T1880: a claude-kit-data push that did not land stays visible each session until one lands.
    const alertHome = tmpDir('orient-sync-alert-');
    const env = { CLAUDE_KIT_DATA_SYNC_HOME: alertHome };
    ok('orient KIT-T1880: no pending data-sync alert, no line',
      !orient({ hook_event_name: 'SessionStart' }, clean, env).out.includes('DATA SYNC FAILED'));
    writeFileSync(join(alertHome, 'alert.txt'), '2026-12-09T00:00:00Z DATA SYNC FAILED (conflict): 3 commit(s) NOT on the remote. Files: a.md.\n');
    const shown = orient({ hook_event_name: 'SessionStart' }, clean, env).out;
    ok('orient KIT-T1880: a pending data-sync alert is listed as a warning with its files', shown.includes('!! 2026-12-09T00:00:00Z DATA SYNC FAILED (conflict)') && shown.includes('Files: a.md.'));
  }

  // --- SESSION staleness: one line, only when stale (KIT-T062) --------------------
  {
    const so = project('required');
    writeFileSync(join(so, 'f.txt'), 'x\n');
    git(['add', '-A'], so);
    git(['commit', '-q', '-m', 'KIT-T062 seed'], so);
    const sess = join(so, '.ai', 'SESSION.md');
    writeFileSync(sess, '# SESSION\nfresh\n'); // written AFTER the commit → current
    let r = orient({}, so);
    ok('orient: a SESSION newer than the last commit is NOT flagged stale (KIT-T062)', !r.out.includes('SESSION.md is STALE'));
    ageFile(sess, STALE_SESSION_DAYS);
    r = orient({}, so);
    ok('orient: a SESSION older than the last commit is flagged stale, one line (KIT-T062)',
      r.out.includes('SESSION.md is STALE') && /STALE \(\d+d/.test(r.out));
  }

  // --- zombie `doing` banner (KIT-T028) ------------------------------------------
  {
    const doingFm = (id, updatedIso) => `---\nid: ${id}\ntitle: a doing ticket\nstatus: doing\nupdated: ${updatedIso}\n---\n`;
    const staleTs = new Date(Date.now() - STALE_DOING_HOURS * MS_PER_HOUR).toISOString();
    const freshTs = new Date(Date.now() - FRESH_MINUTES * MS_PER_MINUTE).toISOString();

    const staleProj = project('required');
    writeFileSync(join(staleProj, '.ai', 'tickets', 'KIT-T702-y.md'), doingFm('KIT-T702', staleTs));
    const r = orient({}, staleProj);
    ok('orient: stale `doing` emits !! ZOMBIE DOING banner (KIT-T028)',
      r.code === 0 && r.out.includes('!! ZOMBIE DOING') && r.out.includes('KIT-T702'));

    const freshProj = project('required');
    writeFileSync(join(freshProj, '.ai', 'tickets', 'KIT-T704-w.md'), doingFm('KIT-T704', freshTs));
    const rf = orient({}, freshProj);
    ok('orient: fresh `doing` ticket does NOT emit zombie banner (KIT-T028)',
      rf.code === 0 && !rf.out.includes('ZOMBIE DOING'));
  }
} finally {
  cleanup();
}

done();
