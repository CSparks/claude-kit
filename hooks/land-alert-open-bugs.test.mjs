// KIT-T1759: a landing whose commits change a source file named in an open crash or high bug ticket is blocked until each such
// bug is fixed or waived with the maintainer's quoted words. The replay case is GrooveGrid GG-T277 (a silent crash ending in
// SampleMachineBase::initialize) against the ensemble commits 87a0a5d8, daf1a7ed and 78cd498a: their changed paths and the
// ticket's text are copied below, so the replay shows what today's text can and cannot match.
// KIT-T1790: a Name::member mention reaches a changed file only when a landed commit changes that member there.
// Run: node hooks/land-alert-open-bugs.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { reporter } from './test-harness.mjs';
import { openBugsReaching, waivedIn } from './lib/open-bugs-reaching.mjs';

const HOOK = fileURLToPath(new URL('./land-alert.mjs', import.meta.url));
const { ok, done } = reporter('land-alert-open-bugs');

const ticket = ({ id, title, priority = 'high', status = 'todo', files = '[]', body = '' }) => `---\nid: ${id}\ntitle: ${title}\ntype: bug\nstatus: ${status}\npriority: ${priority}\nlabels: []\nfiles: ${files}\n---\n\n## Description\n${body}\n`;

const GG_T277_BODY = 'Dragging a .ggkit onto the tracks in Song mode crashed the Debug app. groovegrid.log ends mid-load of pad 2 (CompuRythm 78 Snaredrum.wav, SampleMachineBase::initialize after loading pad 1). Headless kit drop into a Song-scene project passes (tests/test_KitDropInSongMode.cpp).\n\n## History\n- [2026-12-03 21:50] (comment) @claude: test_KitDropInSongMode.cpp:13-28 builds state only and constructs no machine; the crash log ends in SampleMachineBase::initialize (changed by 1f3ce55d, a5cdca9b, 5a227840).';
const GG_T277_TITLE = 'Dragging a kit onto the tracks in Song mode crashed the app; no crash record written';
const ENSEMBLE_PATHS = [
  ['src/ui/tracks/DrumKitDialogs.cpp', 'src/ui/tracks/EnsembleDialogs.cpp', 'src/ui/tracks/TracksList.cpp', 'src/ui/browser/Browser.cpp', 'CMakeLists.txt'],
  ['src/state/ensemble/EnsembleDrop.cpp', 'src/state/kit/DrumKitCapture.cpp', 'src/state/kit/KitsPlace.cpp', 'tests/test_EnsembleDrop.cpp', 'CMakeLists.txt'],
  ['tests/test_EnsembleDrop.cpp'],
];

function repo(tickets) {
  const dir = mkdtempSync(join(tmpdir(), 'oba-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8' });
  git('init', '-q');
  git('config', 'user.email', 'test@example.com');
  git('config', 'user.name', 'Test');
  git('config', 'core.autocrlf', 'false');
  mkdirSync(join(dir, '.ai', 'tickets'), { recursive: true });
  for (const [name, text] of Object.entries(tickets)) writeFileSync(join(dir, '.ai', 'tickets', name), text);
  return { dir, commit(paths, message) {
    for (const p of paths) { mkdirSync(dirname(join(dir, p)), { recursive: true }); writeFileSync(join(dir, p), `${p} ${Math.random()}\n`); }
    git('add', '-A');
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD').trim();
  }, commitText(files, message) {
    for (const [p, text] of Object.entries(files)) { mkdirSync(dirname(join(dir, p)), { recursive: true }); writeFileSync(join(dir, p), text); }
    git('add', '-A');
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD').trim();
  } };
}

function stop(dir, reply) {
  const transcript = join(dir, 'transcript.jsonl');
  const ts = new Date(Date.now() - 20000).toISOString();
  writeFileSync(transcript, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'go' }, timestamp: ts }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'working' }] } }),
  ].join('\n'));
  const r = spawnSync(process.execPath, [HOOK], { cwd: dir, encoding: 'utf8', input: JSON.stringify({ transcript_path: transcript, last_assistant_message: reply }), env: { ...process.env, CLAUDE_KIT_TURN_STATE: mkdtempSync(join(tmpdir(), 'oba-ts-')) } });
  return { code: r.status, err: r.stderr || '' };
}

const HANDOFF = 'Ensembles landed and pushed. UAT: open the app and drag an ensemble onto the tracks.';

try {
  const replay = repo({ 'GG-T277.md': ticket({ id: 'GG-T277', title: GG_T277_TITLE, body: GG_T277_BODY }) });
  const shas = ENSEMBLE_PATHS.map((paths, i) => replay.commit(paths, `GG-T278: ensemble commit ${i}`));
  ok('replay: GG-T277 (priority high, "crashed" in the title) is not matched by the ensemble commits: its text names only tests/test_KitDropInSongMode.cpp and the symbol SampleMachineBase::initialize, and none of the three commits changed those files', openBugsReaching(replay.dir, shas).length === 0);
  const filesFilled = repo({ 'GG-T277.md': ticket({ id: 'GG-T277', title: GG_T277_TITLE, files: '[src/ui/tracks/DrumKitDialogs.cpp]', body: GG_T277_BODY }) });
  const filledShas = ENSEMBLE_PATHS.map((paths, i) => filesFilled.commit(paths, `GG-T278: ensemble commit ${i}`));
  ok('replay: the same ticket with the kit-drop file listed in files: is matched', openBugsReaching(filesFilled.dir, filledShas).map((b) => b.id).join() === 'GG-T277');

  const naming = { 'GG-T277.md': ticket({ id: 'GG-T277', title: GG_T277_TITLE, body: `${GG_T277_BODY}\nThe crash is in src/machines/core/SampleMachineBase.cpp.` }) };
  const blocked = repo(naming);
  blocked.commit(['src/machines/core/SampleMachineBase.cpp', 'src/ui/tracks/EnsembleMenu.cpp'], 'GG-T278: ensembles');
  const first = stop(blocked.dir, HANDOFF);
  ok('a hand-off whose commits change a file the open crash ticket names is blocked and names the ticket and the file', first.code === 2 && first.err.includes('OPEN BUG on this landing: GG-T277') && first.err.includes('src/machines/core/SampleMachineBase.cpp'), first.err);

  const noAlert = repo(naming);
  noAlert.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('[no-alert] and [no-test] do not waive it', stop(noAlert.dir, `${HANDOFF} [no-alert: done] [no-test: none]`).code === 2);

  const waived = repo(naming);
  waived.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('a waiver tag quoting the maintainer\'s words passes', stop(waived.dir, `${HANDOFF} [open-bug-waived: GG-T277 "ship it, I will take the crash risk"]`).code === 0);
  ok('a waiver with no quoted words, or for another id, does not', !waivedIn('[open-bug-waived: GG-T277]', 'GG-T277') && !waivedIn('[open-bug-waived: GG-T276 "fine by me"]', 'GG-T277') && waivedIn('[open-bug-waived: GG-T277 "fine by me"]', 'GG-T277'));

  const symbol = repo({ 'GG-T277.md': ticket({ id: 'GG-T277', title: GG_T277_TITLE, body: GG_T277_BODY }) });
  symbol.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('a Name::member symbol in the ticket text matches the changed file of that name', stop(symbol.dir, HANDOFF).code === 2);

  const fixed = repo({ 'GG-T277.md': ticket({ id: 'GG-T277', title: GG_T277_TITLE, status: 'review', body: `${GG_T277_BODY}\nsrc/machines/core/SampleMachineBase.cpp` }) });
  fixed.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('a fixed ticket (review) no longer blocks', stop(fixed.dir, HANDOFF).code === 0);

  const minor = repo({ 'GG-T9.md': ticket({ id: 'GG-T9', title: 'Tooltip is clipped', priority: 'low', body: 'src/machines/core/SampleMachineBase.cpp' }) });
  minor.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('a low-priority bug without "crash" in the title never blocks', stop(minor.dir, HANDOFF).code === 0);

  const crashLow = repo({ 'GG-T10.md': ticket({ id: 'GG-T10', title: 'Crash on exit', priority: 'low', body: 'src/machines/core/SampleMachineBase.cpp' }) });
  crashLow.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles');
  ok('"crash" in the title counts whatever the priority', stop(crashLow.dir, HANDOFF).code === 2);

  for (const [form, message] of [['an "implements" cite', 'fix the drop crash (implements GG-T277)'], ['an id prefix', 'GG-T277: guard the machine rebuild'], ['a bare cite', 'guard the machine rebuild, see GG-T277']]) {
    const working = repo(naming);
    working.commit(['src/machines/core/SampleMachineBase.cpp'], message);
    ok(`KIT-T1762: a commit citing the bug itself is work on it, not a hand-off past it (${form})`, stop(working.dir, HANDOFF).code === 0);
  }
  const otherCite = repo(naming);
  otherCite.commit(['src/machines/core/SampleMachineBase.cpp'], 'GG-T278: ensembles (implements GG-T2770)');
  ok('KIT-T1762: control: a commit citing another ticket, even one whose id starts with the bug\'s id, still blocks', stop(otherCite.dir, HANDOFF).code === 2);

  const unrelated = repo(naming);
  unrelated.commit(['src/ui/tracks/EnsembleMenu.cpp'], 'GG-T278: ensembles');
  ok('control: commits that change none of the named files pass', stop(unrelated.dir, HANDOFF).code === 0);

  const FLOORPLAN_PATHS = ['crates/rdg-editor/src/floorplans/mod.rs', 'crates/rdg-editor/src/floorplans/dials.rs', 'crates/rdg-editor/src/floorplans/draw.rs', 'crates/rdg-editor/src/lib.rs', 'crates/rdg-editor/src/buildings/mod.rs'];
  const OLD_TICKET_BODY = 'Roads stop short of settlements. See mod.rs, lib.rs, dials.rs and draw.rs, and src/lib.rs.';
  const basenames = repo({ 'RDG-T024.md': ticket({ id: 'RDG-T024', title: 'Roads stop short of settlements', body: OLD_TICKET_BODY }) });
  basenames.commit(['crates/rdg-world/src/lib.rs', 'crates/rdg-world/src/built_cache.rs', 'crates/rdg-editor/src/buildings/mod.rs'], 'RDG-T100: earlier work');
  const floorplanSha = basenames.commit(FLOORPLAN_PATHS, 'RDG-T193: floor plans');
  ok('KIT-T1770: a ticket naming only bare basenames or a non-unique directory suffix matches no file of the floor-plan commit', openBugsReaching(basenames.dir, [floorplanSha]).length === 0);

  const fullPath = repo({ 'RDG-T031.md': ticket({ id: 'RDG-T031', title: 'Terrain relief breaks', body: 'The cache is in crates/rdg-world/src/built_cache.rs.' }) });
  const cacheSha = fullPath.commit(['crates/rdg-world/src/built_cache.rs'], 'RDG-T100: cache');
  ok('KIT-T1770: a ticket naming a full repo path still matches a commit changing it', openBugsReaching(fullPath.dir, [cacheSha]).map((b) => b.matched.join()).join() === 'crates/rdg-world/src/built_cache.rs');

  const suffix = repo({ 'RDG-T061.md': ticket({ id: 'RDG-T061', title: 'Trees pop', body: 'See src/built_cache.rs and src/lib.rs.' }) });
  suffix.commit(['crates/rdg-world/src/lib.rs', 'crates/rdg-editor/src/lib.rs'], 'RDG-T100: libs');
  const suffixSha = suffix.commit(['crates/rdg-world/src/built_cache.rs', 'crates/rdg-world/src/lib.rs'], 'RDG-T101: cache');
  ok('KIT-T1770: a directory suffix matches only when no other file of the repo shares it (built_cache matches, lib.rs does not)', openBugsReaching(suffix.dir, [suffixSha]).map((b) => b.matched.join()).join() === 'crates/rdg-world/src/built_cache.rs');

  const CACHE = 'crates/rdg-world/src/built_cache.rs';
  const cacheSource = (generation, extra = 'fn lookup() {}') => `/// The build's code generation.\npub const CODE_GENERATION: u32 = ${generation};\npub const MAX_ENTRIES: u32 = 8;\n${extra}\n`;
  const cacheBug = () => repo({ 'RDG-T134.md': ticket({ id: 'RDG-T134', title: 'The land record is not the authority', body: `Handoff: ${CACHE} now CODE_GENERATION 14.` }) });
  const bumped = cacheBug();
  bumped.commitText({ [CACHE]: cacheSource(32) }, 'RDG-T100: cache');
  const bumpSha = bumped.commitText({ [CACHE]: cacheSource(33) }, 'rdg-world: CODE_GENERATION 32 -> 33');
  ok('KIT-T1770: a commit whose only change to the file a bug names is the value of a version constant reaches no bug', openBugsReaching(bumped.dir, [bumpSha]).length === 0);

  const bumpedAndEdited = cacheBug();
  bumpedAndEdited.commitText({ [CACHE]: cacheSource(32) }, 'RDG-T100: cache');
  const editedSha = bumpedAndEdited.commitText({ [CACHE]: cacheSource(33, 'fn lookup() { miss(); }') }, 'rdg-world: bump and change');
  ok('KIT-T1770: a version bump together with a real edit of the file still reaches the bug', openBugsReaching(bumpedAndEdited.dir, [editedSha]).map((b) => b.id).join() === 'RDG-T134');

  const otherConstant = cacheBug();
  otherConstant.commitText({ [CACHE]: cacheSource(32) }, 'RDG-T100: cache');
  const limitSha = otherConstant.commitText({ [CACHE]: cacheSource(32).replace('MAX_ENTRIES: u32 = 8', 'MAX_ENTRIES: u32 = 9') }, 'rdg-world: more entries');
  ok('KIT-T1770: a changed constant that is not a version, generation, revision or schema number still reaches the bug', openBugsReaching(otherConstant.dir, [limitSha]).map((b) => b.id).join() === 'RDG-T134');

  const tuning = cacheBug();
  const tuningSource = (radius) => `pub const GENERATION_RADIUS: u32 = ${radius};\npub const VERSIONS_KEPT: u32 = ${radius};\n`;
  tuning.commitText({ [CACHE]: tuningSource(4) }, 'RDG-T100: cache');
  const radiusSha = tuning.commitText({ [CACHE]: tuningSource(5) }, 'rdg-world: wider generation');
  ok('KIT-T1770: a changed constant that only holds a version word inside its name (GENERATION_RADIUS, VERSIONS_KEPT) still reaches the bug', openBugsReaching(tuning.dir, [radiusSha]).map((b) => b.id).join() === 'RDG-T134');

  const series = cacheBug();
  series.commitText({ [CACHE]: cacheSource(32) }, 'RDG-T100: cache');
  const seriesBump = series.commitText({ [CACHE]: cacheSource(33) }, 'rdg-world: bump');
  const seriesEdit = series.commitText({ [CACHE]: cacheSource(33, 'fn lookup() { miss(); }') }, 'rdg-world: edit');
  ok('KIT-T1770: a bump in one landed commit and an edit in another still reaches the bug', openBugsReaching(series.dir, [seriesBump, seriesEdit]).map((b) => b.id).join() === 'RDG-T134');

  const created = cacheBug();
  const createdSha = created.commitText({ [CACHE]: cacheSource(1) }, 'rdg-world: the cache');
  ok('KIT-T1770: a new file holding a version constant is a real change', openBugsReaching(created.dir, [createdSha]).map((b) => b.id).join() === 'RDG-T134');

  const APP_CPP = 'src/state/AppState.cpp';
  const APP_H = 'src/state/AppState.h';
  const appCpp = (resetBody, saveBody) => `#include "AppState.h"\n\nvoid AppState::reset()\n{\n    ${resetBody}\n}\n\nbool AppState::saveToFile(const File& f)\n{\n    ${saveBody}\n}\n`;
  const appH = (resetDecl, saveDecl) => `class AppState {\npublic:\n    ${resetDecl}\n    ${saveDecl}\n};\n`;
  const memberBug = (body) => repo({ 'GG-T279.md': ticket({ id: 'GG-T279', title: 'Note timing is off after a save', body }) });
  const MEMBER_BODY = 'AppState::saveToFile writes the old timing. Seen near AppState.h:422.';
  const memberIds = (r, sha) => openBugsReaching(r.dir, [sha]).map((b) => b.id).join();
  const seeded = (body) => {
    const r = memberBug(body);
    r.commitText({ [APP_CPP]: appCpp('clear();', 'write(f);'), [APP_H]: appH('void reset();', 'bool saveToFile(const File& f);') }, 'GG-T1: first');
    return r;
  };

  const otherMember = seeded(MEMBER_BODY);
  const resetSha = otherMember.commitText({ [APP_CPP]: appCpp('clear(); ensureScene();', 'write(f);') }, 'GG-T2: reset keeps a scene');
  ok('KIT-T1790: a commit that changes another member of the class a ticket names (AppState::reset against AppState::saveToFile) matches nothing', memberIds(otherMember, resetSha) === '');

  const otherDecl = seeded(MEMBER_BODY);
  const declSha = otherDecl.commitText({ [APP_H]: appH('void reset(bool keep);', 'bool saveToFile(const File& f);') }, 'GG-T2: reset declaration');
  ok('KIT-T1790: a changed declaration line of another member in the header matches nothing', memberIds(otherDecl, declSha) === '');

  const namedLine = seeded(MEMBER_BODY);
  const lineSha = namedLine.commitText({ [APP_H]: appH('void reset();', 'bool saveToFile(const File& f, bool atomic);') }, 'GG-T2: atomic save');
  ok('KIT-T1790: a commit that changes the line naming the member matches the ticket', memberIds(namedLine, lineSha) === 'GG-T279');

  const insideBody = seeded(MEMBER_BODY);
  const bodySha = insideBody.commitText({ [APP_CPP]: appCpp('clear();', 'write(f); flush(f);') }, 'GG-T2: flush after a save');
  ok('KIT-T1790: a commit that changes a line inside the named member\'s body matches the ticket, though the line does not hold its name', memberIds(insideBody, bodySha) === 'GG-T279');

  const byPath = seeded(`The timing bug is in ${APP_CPP}.`);
  const pathSha = byPath.commitText({ [APP_CPP]: appCpp('clear(); ensureScene();', 'write(f);') }, 'GG-T2: reset keeps a scene');
  ok('KIT-T1790: a ticket naming the file by path still matches a commit changing any part of it', memberIds(byPath, pathSha) === 'GG-T279');

  const bareBasename = seeded('The timing is wrong, see AppState.h:422 and AppState.cpp.');
  const bareSha = bareBasename.commitText({ [APP_CPP]: appCpp('clear(); ensureScene();', 'write(f);') }, 'GG-T2: reset keeps a scene');
  ok('KIT-T1790: a bare basename (AppState.h:422) never matches', memberIds(bareBasename, bareSha) === '');

  const series2 = seeded(MEMBER_BODY);
  const seriesA = series2.commitText({ [APP_CPP]: appCpp('clear(); ensureScene();', 'write(f);') }, 'GG-T2: reset keeps a scene');
  const seriesB = series2.commitText({ [APP_CPP]: appCpp('clear(); ensureScene();', 'write(f); flush(f);') }, 'GG-T3: flush');
  ok('KIT-T1790: of several landed commits, one that changes the named member is enough', openBugsReaching(series2.dir, [seriesA, seriesB]).map((b) => b.id).join() === 'GG-T279');

  const created2 = memberBug(MEMBER_BODY);
  const newFileSha = created2.commitText({ [APP_CPP]: appCpp('clear();', 'write(f);') }, 'GG-T1: first');
  ok('KIT-T1790: a file the landing creates counts every member as changed', memberIds(created2, newFileSha) === 'GG-T279');

  ok('KIT-T1790: the block text of an open bug does not offer [no-alert] (it clears no open-bug block)', first.err.includes('OPEN BUG on this landing') && !first.err.includes('no-alert'), first.err);
  const noBug = repo({});
  noBug.commit(['src/a.cpp'], 'GG-T2: change');
  const plain = stop(noBug.dir, 'done.');
  ok('KIT-T1790: the block text with no open bug still offers [no-alert: reason]', plain.code === 2 && plain.err.includes('[no-alert: <reason>]'), plain.err);

  const MAIN = 'crates/road-generator/src/main.rs';
  const WALK = 'crates/road-generator/src/walk.rs';
  const PASSING_BODY = `Settlements are unreachable by road. Census run from ${MAIN}; probe note: ${MAIN} prints the count; fix brief edits ${WALK}.`;
  const entryBug = (files) => repo({ 'RDG-T172.md': ticket({ id: 'RDG-T172', title: 'Settlements unreachable by road', files, body: PASSING_BODY }) });
  const entryIds = (r, sha) => openBugsReaching(r.dir, [sha]).map((b) => `${b.id}:${b.matched.join('+')}`).join();

  const entryOnly = entryBug('[]');
  const walkArmSha = entryOnly.commit([MAIN], 'RDG-T193: add the walk command arm');
  ok('KIT-T1792: a landing that only changes a binary entry file (main.rs) the bug names in passing matches nothing', entryIds(entryOnly, walkArmSha) === '');

  const entryAndFault = entryBug('[]');
  const bothSha = entryAndFault.commit([MAIN, WALK], 'RDG-T193: walk');
  ok('KIT-T1792: the entry file is left out of the match while the named non-entry file still reaches the bug', entryIds(entryAndFault, bothSha) === `RDG-T172:${WALK}`);

  const entryListed = entryBug(`[${MAIN}]`);
  const listedSha = entryListed.commit([MAIN], 'RDG-T193: add the walk command arm');
  ok('KIT-T1792: an entry file listed in the ticket\'s files: frontmatter does reach the bug', entryIds(entryListed, listedSha) === `RDG-T172:${MAIN}`);

  const entryBlock = entryBug('[]');
  entryBlock.commit([MAIN], 'RDG-T193: add the walk command arm');
  ok('KIT-T1792: the Stop gate lets a hand-off through when only an entry file the bug names in passing changed', stop(entryBlock.dir, HANDOFF).code === 0);

  const libOnly = repo({ 'RDG-T173.md': ticket({ id: 'RDG-T173', title: 'Cache miss', body: 'See crates/rdg-world/src/lib.rs and crates/rdg-world/src/entry.rs.' }) });
  const libSha = libOnly.commit(['crates/rdg-world/src/lib.rs', 'crates/rdg-world/src/entry.rs'], 'RDG-T200: wiring');
  ok('KIT-T1792: lib.rs and entry.rs named by full path in passing match nothing either', entryIds(libOnly, libSha) === '');

  const nonEntry = repo({ 'RDG-T174.md': ticket({ id: 'RDG-T174', title: 'Mesh gaps', body: 'The gap is in crates/rdg-world/src/mesh/main_road.rs.' }) });
  const meshSha = nonEntry.commit(['crates/rdg-world/src/mesh/main_road.rs'], 'RDG-T200: mesh');
  ok('KIT-T1792: control: a file whose name only starts with main (main_road.rs) is no entry file and still matches', entryIds(nonEntry, meshSha) === 'RDG-T174:crates/rdg-world/src/mesh/main_road.rs');

  const MESH = 'crates/rdg-editor/src/buildings/mesh.rs';
  const STAGE = 'crates/rdg-editor/src/parts/stage.rs';
  const REAL_HANDOFF = "Handoff (writer 0a/0b, 2026-11-27 20:29). DONE: demo ae8ef94 references.rs repair (add_connections). Framework 3a1caf6b (not pushed) landing 0a: StreetPiece/Pieces ledger in rg-townplan streets.rs (street_mesh_pieced; street_mesh delegates), TownSurfaces.pieces + wire, laps_pieced naming each lap's two pieces; tests/laps_pieces.rs a_short_piece_between_two_tees_names_its_side_in_the_lap green, no_side_lies_over_the_carriageway_on_the_short_piece_specimen red by design (59 triangles, 59.97 m2; ignored, on the red-by-design list); corners fingerprints all nine identical before/after; mesh_wire read-back 1 passed; cargo check -p rg-townplan-bevy --tests --examples clean. UNCOMMITTED demo (0a demo half + 0b): crates/rdg-world/src/built_cache.rs (CODE_GENERATION 14->15, TOWN_GRADING 2->3, TOWNS 2->3), crates/rdg-editor/src/{buildings/mesh.rs,parts/stage.rs,roads/street.rs} (TownSurfaces pieces field), crates/rdg-world/tests/street_census.rs (new), tests/references/causes.rs (new), references/{report.rs,sides.rs,world.rs} (into_rows, side_triangles_read guard, laps_pieced, per-binary cache dir cache-<binary>), references.rs doc line, street_corners.rs git rm (staged). IN FLIGHT: builds run run-20261127202528-131l 'cargo test -p rdg-world --test street_census --test references --no-run', output target/census-build.txt (read errors with q code '^error' --dir target/census-build.txt; result via builds --result run-20261127202528-131l). NEXT: fix any compile errors; cargo check -p rdg-editor; run each census test by name with BEVY_ASSET_ROOT=D:/dev/road-generator/crates/road-generator: cargo test -p rdg-world --test street_census census_town_seed -- --exact --nocapture > target/census-town.txt (then city, hamlet); read CENSUS/CAUSE lines; t red-by-design add each census test; commit demo paths citing RDG-T134 (implements RDG-D196, RDG-D195); do not move the rapid-game pointer.";
  const withNotes = (notes, extra = {}) => repo({ 'RDG-T134.md': `${ticket({ id: 'RDG-T134', title: 'The land record is not the authority', body: 'Roads and frontage keep their own keep-outs.', ...extra })}\n## Notes\n${notes}\n\n## History\n- created\n` });
  const reached = (r, sha) => openBugsReaching(r.dir, [sha]).map((b) => `${b.id}:${b.matched.join('+')}`).join();
  const landMesh = (r) => r.commit([MESH, STAGE], 'RDG-T193: walkable street');

  const realNote = withNotes(`Switch agent 6: done.\n${REAL_HANDOFF}\nHandoff 2 (writer 0a/0b, 20:42). cargo check -p rdg-editor clean.`);
  ok('KIT-T1815: the real RDG-T134 Handoff note, which lists changed files with a brace group, matches nothing', reached(realNote, landMesh(realNote)) === '');
  const realBlock = withNotes(REAL_HANDOFF);
  landMesh(realBlock);
  ok('KIT-T1815: the Stop gate lets a hand-off through when the file is named only in that Handoff note', stop(realBlock.dir, HANDOFF).code === 0);

  const inDescription = withNotes('Nothing yet.', { body: `The gap is in ${MESH}.` });
  ok('KIT-T1815: a description that names the file still matches', reached(inDescription, landMesh(inDescription)).startsWith(`RDG-T134:${MESH}`));
  const inFiles = withNotes(REAL_HANDOFF, { files: `[${MESH}]` });
  ok('KIT-T1815: a files: entry still matches though a Handoff also lists it', reached(inFiles, landMesh(inFiles)) === `RDG-T134:${MESH}`);
  const inNotes = withNotes(`Cause: the gap is in ${MESH}, found while reading the census.`);
  ok('KIT-T1815: a cause written in an ordinary Note still matches', reached(inNotes, landMesh(inNotes)) === `RDG-T134:${MESH}`);
  const inCriteria = repo({ 'RDG-T134.md': `${ticket({ id: 'RDG-T134', title: 'The land record is not the authority', body: 'x' }).replace('## Description', `## Acceptance Criteria\n- [ ] ${MESH} meets the street\n\n## Description`)}\n## Notes\n${REAL_HANDOFF}\n` });
  ok('KIT-T1815: an acceptance criterion that names the file still matches', reached(inCriteria, landMesh(inCriteria)) === `RDG-T134:${MESH}`);

  for (const [form, note] of [
    ['a "Cause:" sentence', `Handoff (writer, 2026-11-27). DONE: census. Cause: ${MESH} drops the gap. UNCOMMITTED: ${STAGE} (pieces field).`],
    ['"the fault is in"', `Handoff (writer, 2026-11-27). DONE: census. The fault is in ${MESH}; UNCOMMITTED: ${STAGE} (pieces field).`],
    ['"caused by"', `Handoff (writer, 2026-11-27). DONE: census. The gap is caused by ${MESH}. UNCOMMITTED: ${STAGE} (pieces field).`],
  ]) {
    const cause = withNotes(note);
    ok(`KIT-T1815: a cause stated inside a Handoff (${form}) matches the file it names and only that file`, reached(cause, landMesh(cause)) === `RDG-T134:${MESH}`);
  }

  const labelled = withNotes(`## Handoff (agent a1b2c3d4)\n- Jobs: none\n- State: census written\n- Next: stop\n- Files: ${MESH}, ${STAGE}`);
  ok('KIT-T1815: a labelled Handoff block with a Files: list matches nothing', reached(labelled, landMesh(labelled)) === '');
  const afterHandoff = withNotes(`Handoff (writer, 2026-11-27). DONE: census. UNCOMMITTED: ${MESH}.\nRoot cause: the gap is in ${MESH}.`);
  ok('KIT-T1815: an ordinary Note on the line right after a Handoff is not part of it and still matches', reached(afterHandoff, landMesh(afterHandoff)) === `RDG-T134:${MESH}`);
  const inDescriptionHandoff = repo({ 'RDG-T134.md': ticket({ id: 'RDG-T134', title: 'The land record is not the authority', body: `Handoff: ${MESH} now has the gap.` }) });
  ok('KIT-T1815: a Handoff line in the description, not the Notes, is not exempt', reached(inDescriptionHandoff, landMesh(inDescriptionHandoff)) === `RDG-T134:${MESH}`);
} finally {
  done();
}
