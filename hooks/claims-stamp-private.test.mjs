// The claims-release stamp lives only in the verified private state folder (KIT-T1948): a link or a folder of another user
// issues no stamp and honours none. Run: node hooks/claims-stamp-private.test.mjs

import { mkdirSync, readdirSync, statSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('claims-stamp-private');
const ID = 'a55dead0';

try {
  const { issueStamp, consumeStamp } = await import('./lib/claims-stamp.mjs');

  const home = join(tmpDir('stamp-ok-'), 'state');
  process.env.CLAUDE_KIT_TURN_STATE = home;
  const nonce = issueStamp(ID);
  ok('a stamp is issued in the private state folder and consumed once', consumeStamp(nonce, ID) && !consumeStamp(nonce, ID));
  ok('CONTROL: a stamp for another id is refused', !consumeStamp(issueStamp(ID), 'other'));

  const real = tmpDir('stamp-real-');
  const link = join(tmpDir('stamp-link-'), 'state');
  symlinkSync(real, link, 'junction');
  process.env.CLAUDE_KIT_TURN_STATE = link;
  let issued = true;
  try { issueStamp(ID); } catch { issued = false; }
  ok('a state folder that is a link issues no stamp', !issued && readdirSync(real).length === 0);

  const planted = join(tmpDir('stamp-planted-'), 'state');
  mkdirSync(join(planted, 'claims-stamps'), { recursive: true });
  const forged = 'f'.repeat(32);
  writeFileSync(join(planted, 'claims-stamps', `${forged}.json`), JSON.stringify({ id: ID, at: Date.now() }));
  process.env.CLAUDE_KIT_TURN_STATE = planted;
  ok('CONTROL: a forged stamp in an ordinary folder of the user is read as before', consumeStamp(forged, ID));
  const linkedStamps = join(tmpDir('stamp-inner-'), 'state');
  mkdirSync(linkedStamps, { recursive: true });
  const target = tmpDir('stamp-target-');
  writeFileSync(join(target, `${forged}.json`), JSON.stringify({ id: ID, at: Date.now() }));
  symlinkSync(target, join(linkedStamps, 'claims-stamps'), 'junction');
  process.env.CLAUDE_KIT_TURN_STATE = linkedStamps;
  ok('a stamps folder that is a link honours no stamp', !consumeStamp(forged, ID));

  if (process.platform !== 'win32') {
    process.env.CLAUDE_KIT_TURN_STATE = join(tmpDir('stamp-mode-'), 'state');
    const fileNonce = issueStamp(ID);
    const stamps = join(process.env.CLAUDE_KIT_TURN_STATE, 'claims-stamps');
    ok('the stamps folder is 0700 and a stamp 0600', (statSync(stamps).mode & 0o777) === 0o700 && (statSync(join(stamps, `${fileNonce}.json`)).mode & 0o777) === 0o600);
  } else {
    console.log('  skip  stamp modes (Windows)');
  }
} finally {
  cleanup();
}
done();
