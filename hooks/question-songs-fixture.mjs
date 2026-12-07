// question-songs-fixture — the questionnaire that asked the maintainer for fixed defaults two recorded decisions had already
// ruled (KIT-T1793), with those decisions and the nearest competitors as the store recorded them. Copied from a real project:
// the questionnaire as sent, each decision's Decision paragraph or the clause that matched it, the replacing decision's real
// `supersedes:` line. The store holds no decision recorded after the questionnaire.
//
//   SONGS_QUESTIONNAIRE   the three questions as sent (time signature, key, who plays)
//   SONGS_DECISIONS       [{ id, title, supersedes?, decision }] one file each; `decision` is the text after `**Decision:**`
//   SONGS_RULED_IDS       the two decisions that answered the questionnaire
//   writeSongsStore(dir)  writes SONGS_DECISIONS as <dir>/.ai/decisions/<id>-x.md

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const SONGS_RULED_IDS = ['GG-D073', 'GG-D079'];

export const SONGS_QUESTIONNAIRE = [
  {
    question: 'Should a newly generated song stay in one time signature unless Chris turns the Odd meter setting up?',
    header: 'Meter',
    multiSelect: false,
    options: [
      { label: '(Recommended) One time signature', description: 'Odd meter starts at zero instead of half. For example, a song that starts in 4/4 is in 4/4 to the end, and turning Odd meter up brings the changes back.' },
      { label: 'Changes, but choruses match', description: 'Odd meter stays at half, and sections with the same name share a time signature. For example, the bridge may go to 7/8, but every chorus is in 4/4.' },
      { label: 'Leave it as it is', description: 'Any section may change on its own. For example, 129 of 200 test songs changed time signature and 59 had choruses in different ones.' },
    ],
  },
  {
    question: 'Should a newly generated song stay in one key unless Chris turns the Modulation setting up?',
    header: 'Key',
    multiSelect: false,
    options: [
      { label: '(Recommended) One key', description: 'Modulation starts at zero, and zero means no key changes. For example, a song in C minor stays in C minor, and turning Modulation up brings key changes back.' },
      { label: 'Changes, but comes home', description: 'Verses and bridges may move, while every chorus and the ending use the home key. For example, a bridge in G and then the last chorus back in C.' },
      { label: 'Leave it as it is', description: 'Any section may move and the song need not return. For example, 163 of 200 test songs changed key or scale and 158 ended in a different one.' },
    ],
  },
  {
    question: 'Should the chords play in every verse of a generated song, the way drums and bass now do?',
    header: 'Chords',
    multiSelect: false,
    options: [
      { label: '(Recommended) Chords in every verse', description: 'Chords play in all verses, choruses and bridges, and may rest in an intro, outro or break. For example, a Synth Band verse has drums, bass, pad and melody, so it thins out less before the chorus.' },
      { label: 'Chords from the second verse', description: 'The first verse may leave the chords out and later ones have them. For example, verse one is drums, bass and melody, and the pad enters at the first chorus and stays.' },
      { label: 'Leave it as it is', description: 'Energy decides who joins, and the chords often lose their place. For example, the pad was silent in 75% of verses in the 200 test songs.' },
    ],
  },
];

const D073 = '(1) Pinning: pinnable scenes and motifs; song regeneration runs around pins; pins are anchors kept in order; the form fits the pins; unpinned neighbours lead into and out of a pin\'s key; a pin keeps its own tempo, meter and values; a pinned scene is the source for other sections of its type; build regenerate-in-place first. Superseded in part by GG-D071 (dice rebuilds unless pinned) and GG-D068; pin of the seed chain is moot if the seed is a stored scene value. '
  + '(2) Motifs: the song generates motifs when the user gives none; entry is sliders only, 0.0 to 1.0 through the chord/scale quantizer with an octave range, no piano roll or chromatic import; a motif carries its own rhythm as steps and spans, generators write into it and interplay with hand entry; literalness is a property of the motif (more literal for a lead); note-length grain sets generator freedom; open or closed at start and end, placement follows (open at start lands at the end of its unit, open at end sits at the start, open at both is a looping cell); improvised parts aim at a target; motif choice for a part is pinnable and motifs can be pinned; one good motif must yield many songs. '
  + '(3) Editing, deleting or pasting over a motif that scenes use warns once before the change: scene count, pinned count, Apply, Cancel, Duplicate and edit; an unused motif never warns. '
  + '(4) Repetition is a fractal used at every size (bar, phrase, scene, song), visible and editable in Scene Settings; repeats are mutated not copied (later repeats change more, weak parts first, thinning before a restatement, parts take turns, never the same device twice running). '
  + '(5) Odd groupings are wanted: Meter carries a beat grouping (7/8 as 2+2+3), MetricGrid weights from it, riffs follow it, a song-level variable sets how likely a non-standard meter is, meter changes between scenes are allowed, a home meter is a tendency never a rule; a part may cycle in 3/4 or 6/8 over 4/4 until they realign (OPEN: how a beat grouping is entered and shown; whether clock-divided tracks cover a part looping at its own length). '
  + '(6) Generators: one registry shared by the Triggers tab, the Motif modal and the Song kernel; own Atlas tables (twelve voices: Kick, Subkick, Snare, Clap, Rim, Closed-Hihat, Open-Hihat, Ride/Shaker, Low Tom, High Tom, Perc, Crash; two-bar patterns, weight plus accent per step, more meters, named feels on a 5x5 map, stored as data, one reader), clearing the Grids GPL item (GG-T130); build all missing generators (Contour, LFO shape scene-level only, Walk, Arpeggio shapes, Sequence, Lock, Interlock, Accent sampler, Fill/ramp, Answer, shape edits, velocity accents). '
  + '(7) Roles derive from tracks: every track has a role assignment; the Roles modal is the project\'s track list with a role per track; every Drum Group gets a standard pad assignment from the typical Maschine 4x4 grid (to be looked up, not written from memory), changeable, voices a subset per group; other groups are role-transparent. '
  + '(8) Whole Song scenes copy into Scene mode as editable content carrying inert metadata that brings them back; the Song strip\'s Stamp is disabled today so there is no way out of Song mode.';

const D079 = '(1) Song mode gets genre presets. A preset is a named set of values for Song Settings parameters that the user can edit; applying one only moves those controls, and the user can change any of them afterward. A preset writes nothing else: no hidden tables, weights, branches or per-genre code paths. '
  + '(2) There are no hidden parameters: every value that changes what the generator writes is a control the user can edit in Song Settings (song level) or Scene Settings (scene level, per GG-D068). A generator input with no control is a defect, to be exposed as a control or removed as a constant. '
  + '(3) The gauntlet (the critic loop of the gauntlet decision) audits both: a preset diff touches only editable controls, and a parameter inventory shows every generator input has a control.';

export const SONGS_DECISIONS = [
  { id: 'GG-D073', title: 'Song mode design rulings from the 2026-11-09 planning session promoted: pinning, motif behaviour, repetition fractals, odd meters, generators, Atlas, pads', decision: D073 },
  { id: 'GG-D079', title: 'Song mode genre presets set only user-editable Song Settings parameters; there are no hidden parameters', decision: D079 },
  {
    id: 'GG-D095',
    title: 'The default Drum Group pad layout follows the Maschine convention',
    supersedes: 'the voice order of the default pad layout in src/generator/roles/PercussionConvention.h (pads 1 to 5), recorded under GG-D073 (7)',
    decision: '(1) The default pad layout of a Drum Group follows the Maschine convention: pad 1 Kick, pad 2 Snare, pad 3 Closed Hat, pad 4 Open Hat, pad 5 Subkick. (2) Pads 5 to 12 are left to a lookup.',
  },
  { id: 'GG-D042', title: 'Song Generator mode vs Scene mode: separate truths, Bake to scenes', decision: 'Time signature is fully at the mercy of the song generator and the scenes it generates.' },
  { id: 'GG-D081', title: 'Engine bar length honors the time-signature denominator: bar = numerator x 192 / denominator ticks', decision: 'Goldens that move for non-quarter denominators are regenerated knowingly, each named with its reason; 4/4 and every quarter-denominator meter stays byte-identical.' },
  { id: 'GG-D088', title: 'Never state that work waits on the maintainer, or anything like it, without a questionnaire', decision: 'This covers status reports, hand-back summaries, ticket and decision text written for him, and end-of-turn lines.' },
  { id: 'GG-D124', title: 'Song gauntlet round 4 rulings: live pitch, narrow re-render with kept deletions, fresh lanes for a new chair, follow keeps playing safely', decision: '(1) A generated note the user deleted stays deleted (a deletion tombstone). (2) A follow during Song playback keeps playing: chord spans are left untouched when equal, and the audio thread reads a compiled chord snapshot, never the live tree.' },
  { id: 'GG-D077', title: 'Song mode: build the whole planned scope, every remaining slice', decision: 'Every unbuilt Song generator slice of the replan v2 is signed: odd meters and meter beat grouping, repetition fractal, chance lanes, pass conditions, lines, generator registry, motif collection and Motif modal, refinement lane, strum density.' },
  { id: 'GG-D072', title: 'Scene split duplicates ALL settings of the parent scene; no code file stays untracked', decision: 'Splitting a scene duplicates all settings of the parent scene (swing, tempo, key, scale, time signature, repeats, generator metadata such as usage, why, humanize, seed and lanes) onto the new scene; nothing is lost.' },
  { id: 'GG-D033', title: 'Demo replay video pipeline: script-driven, in-repo, camera-profiled per platform', decision: '(1) Build an in-repo demo replay renderer, an offline target that turns a finished project into finished marketing videos with zero screen recording and zero timeline editing. (2) Deconstructor: generates the script from a finished project, with music-domain ordering heuristics (drums, then bass, then melodic; sparse to dense) and pacing rules.' },
  { id: 'GG-D032', title: 'Release model: gated free beta, additive founder perks, demo and key check at 1.0', decision: 'The free track freezes, never claws back. Beta signups keep perpetual re-download access to the last beta build only (one frozen installer, entitled forever).' },
  { id: 'GG-D078', title: 'Song mode gauntlet: a separate critic agent attacks input and output data after the build', decision: 'A separate read-only critic agent attacks input data (hostile, migrated and edge-setting projects, every song, scene and motif setting at its limits) and output data (generated notes, lanes, exports, stamped scenes) using raw-data checks, never screenshots.' },
  { id: 'GG-D105', title: 'Role pitch space is set once when a role is first assigned to an untouched track', decision: 'The bass.lock strong-note weights stay root 6, fifth 2, octave 2. The first bass note of each chord is its root or bass degree, and every chord tone of the chord is checked.' },
  { id: 'GG-D112', title: 'Song mode has a song-wide bar ruler with the track activity band above the scene cells', decision: 'Layout A: the chord display and transport keep their exact place in both modes; the ruler sits above the scene cells and the band of each track plays below it.' },
];

export function writeSongsStore(dir) {
  const decisions = join(dir, '.ai', 'decisions');
  mkdirSync(decisions, { recursive: true });
  for (const d of SONGS_DECISIONS) {
    writeFileSync(join(decisions, `${d.id}-x.md`), `---\nid: ${d.id}\ntitle: ${d.title}\nsummary: \ndate: 2026-11-20\nsupersedes: ${d.supersedes || ''}\nsource: \n---\n\n**Maintainer:** "ruled"\n\n**Decision:** ${d.decision}\n\n**Why:** because\n`);
  }
  return decisions;
}
