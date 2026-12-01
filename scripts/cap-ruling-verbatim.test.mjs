#!/usr/bin/env node
// cap-ruling-verbatim.test.mjs — KIT-T1681: the word "verbatim" alone never makes a capture a ruling. It counts only beside an
// actual quote of the maintainer (a quoted span right after it) or an attribution (his name with a date or a said-verb, or the
// word maintainer); a bug capture saying code was "moved verbatim" quotes no one.
// Run: node scripts/cap-ruling-verbatim.test.mjs

import { isRuling } from '../hooks/lib/inbox-rulings.mjs';
import { reporter } from '../hooks/test-harness.mjs';

const { ok, done } = reporter('cap-ruling-verbatim');
const USER = 'chris';
const INCIDENT = 'LoopStreamPath.cpp (moved verbatim from LoopMachine.cpp in d68ccf46): when the crossfade buffer is too small the code disables the crossfade but still clears that buffer and reads into it...';

ok('the incident bug capture is not a ruling', !isRuling(`(bug) ${INCIDENT}`, USER));
ok('the same text untyped is not a ruling', !isRuling(INCIDENT, USER));
ok('a feature capture whose code is copied verbatim is not a ruling', !isRuling('(feature) copy the scene ruler verbatim into the song view', USER));
ok('an apostrophe after verbatim is no quote', !isRuling("(bug) moved verbatim, but the loop doesn't clear the buffer it skips", USER));

ok('a note quoting him verbatim is a ruling', isRuling("note on song mode (Chris 2026-11-09, verbatim): 'A scene owns its values and keeps its metadata.'", USER));
ok('a bug capture quoting him verbatim is a ruling', isRuling('(bug) Chris, verbatim: "the crossfade must never clear a buffer it does not read"', USER));
ok('a bug capture with a Maintainer paragraph is a ruling', isRuling('(bug) loop stalls\n\n**Maintainer:** "never stall the audio thread"', USER));
ok('a verbatim quote with no name but a quoted span right after is a ruling', isRuling('verbatim: "every role takes part in designations"', USER));
done();
