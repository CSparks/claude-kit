// KIT-T1862: a file an open bug's text names reaches a landing only as evidence. Replay of GrooveGrid 961e4aa0 (GG-T287, the key
// planner): it changed Parameters.cpp, SongParamInfo.cpp and test_GeneratorInterpreter.cpp, and the hook blamed GG-T285 (bass left
// out of scenes) and GG-T286 (melody leaps), whose texts name those files and whose own commits did not change the landing's concern.
// Run: node hooks/land-alert-shared-files.test.mjs

import { reporter } from './test-harness.mjs';
import { openBugsReaching } from './lib/open-bugs-reaching.mjs';
import { HUB_TICKETS } from './lib/shared-file-evidence.mjs';
import { repo, ticket } from './land-alert-fixture.mjs';

const { ok, done } = reporter('land-alert-shared-files');

const PARAMS = 'src/generator/params/Parameters.cpp';
const SONG_INFO = 'src/ui/song/settings/SongParamInfo.cpp';
const INTERP_TEST = 'tests/test_GeneratorInterpreter.cpp';
const BASS_FILE = 'src/generator/scenes/BassSeating.cpp';
const LEAP_FILE = 'src/generator/melody/Leaps.cpp';

const bugs = () => ({
  'GG-T285.md': ticket({ id: 'GG-T285', title: 'Generated songs leave the bass out of most scenes', body: `The seating is in ${BASS_FILE}; the hidden checks live in ${INTERP_TEST}.` }),
  'GG-T286.md': ticket({ id: 'GG-T286', title: 'Generated melodies jump around one move in eight', body: `Leap is read in ${PARAMS} and shown in ${SONG_INFO}; the planner is ${LEAP_FILE}.` }),
});
const ids = (r, shas) => openBugsReaching(r.dir, shas).map((b) => b.id).join();

try {
  const history = repo(bugs());
  for (let i = 0; i < HUB_TICKETS; i += 1) history.commit([PARAMS, SONG_INFO], `GG-T${100 + i}: a settings change (implements GG-T${100 + i})`);
  history.commit([BASS_FILE], 'GG-T285: seat the bass in more scenes (implements GG-T285)');
  history.commit([LEAP_FILE, PARAMS, SONG_INFO], 'GG-T286: melodies step more (implements GG-T286)');
  const landing = history.commit([PARAMS, SONG_INFO, INTERP_TEST], 'GG-T287: a song plans its key changes once (implements GG-T287)');
  ok('replay: GG-T285 (its own commits never changed the interpreter test) and GG-T286 (Parameters.cpp and SongParamInfo.cpp are touched by many tickets) are not blamed for the key-planner landing', ids(history, [landing]) === '', ids(history, [landing]));

  const seats = repo(bugs());
  seats.commit([BASS_FILE], 'GG-T285: seat the bass in more scenes (implements GG-T285)');
  const next = seats.commit([BASS_FILE], 'GG-T290: bass seating reads the chord (implements GG-T290)');
  ok('a landing that changes a file the bug\'s own commits changed and its text names is still blamed', ids(seats, [next]) === 'GG-T285');

  const unrelated = repo(bugs());
  unrelated.commit([BASS_FILE], 'GG-T285: seat the bass in more scenes (implements GG-T285)');
  const testOnly = unrelated.commit([INTERP_TEST], 'GG-T287: key planner tests (implements GG-T287)');
  ok('a file the text names but the bug\'s own commits never changed does not reach once the bug has landed work', ids(unrelated, [testOnly]) === '');

  const fresh = repo(bugs());
  const freshSha = fresh.commit([INTERP_TEST], 'GG-T287: key planner tests (implements GG-T287)');
  ok('control: a bug with no landed work of its own is still blamed for a file its text names', ids(fresh, [freshSha]) === 'GG-T285');

  const cited = repo(bugs());
  const citedSha = cited.commit([BASS_FILE], 'GG-T285: seat the bass in more scenes (implements GG-T285)');
  ok('control: a landing that cites the bug\'s own id is work on it and lists nothing', ids(cited, [citedSha]) === '');

  const listed = repo({ 'GG-T286.md': ticket({ id: 'GG-T286', title: 'Generated melodies jump around one move in eight', files: `[${PARAMS}]`, body: 'Leap is read in the settings.' }) });
  for (let i = 0; i < HUB_TICKETS; i += 1) listed.commit([PARAMS], `GG-T${100 + i}: a settings change (implements GG-T${100 + i})`);
  const listedSha = listed.commit([PARAMS], 'GG-T287: key planner (implements GG-T287)');
  ok('control: a file in the ticket\'s files: list reaches the bug even when many tickets touched it', ids(listed, [listedSha]) === 'GG-T286');

  const below = repo(bugs());
  for (let i = 0; i < HUB_TICKETS - 2; i += 1) below.commit([PARAMS], `GG-T${100 + i}: a settings change (implements GG-T${100 + i})`);
  const belowSha = below.commit([PARAMS], 'GG-T287: key planner (implements GG-T287)');
  ok('control: a file touched by fewer than the hub count of tickets, named in a bug with no landed work, still reaches it', ids(below, [belowSha]) === 'GG-T286');
} finally {
  done();
}
