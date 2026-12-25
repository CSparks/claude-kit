// The JavaScript answers for every reply text the hook tests hold: one JSON list on stdout, read by tests/texts.rs.
import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { proseAskMatches, ownVoice } from '../../../../../hooks/lib/prose-ask.mjs';
import { questionsIn } from '../../../../../hooks/legacy/lib/asked-detect.mjs';
import { redTestReports, explainsFix } from '../../../../../hooks/lib/red-test-report.mjs';
import { unlistedReports } from '../../../../../hooks/lib/red-by-design-match.mjs';
import * as bug from '../../../../../hooks/lib/open-bug-handover.mjs';
import * as closing from '../../../../../hooks/lib/closing-reply.mjs';
import { isAnswersLine } from '../../../../../hooks/lib/asked-notice.mjs';
import { toldToStop } from '../../../../../hooks/legacy/lib/open-work.mjs';
import { isSystemNotice } from '../../../../../hooks/lib/turn-transcript.mjs';
import { shasIn } from '../../../../../hooks/lib/announced-landings.mjs';
import { CLOSING_DEFAULTS } from '../../../../../hooks/lib/stop-rules-config.mjs';
import { LEGACY_HOOKS, hookFile } from '../../../../../hooks/legacy/lib/hook-file.mjs';

const HOOKS = fileURLToPath(new URL('../../../../../hooks/', import.meta.url));
const NAMES = /^(?:prose-ask|red-|open-fault|land|receipt|closing-reply|reply-shape|asked|quiet|idle-stop|bare-id|flush|blocks-hit|question-brief|riders|capture)/;
const MIN_CHARS = 8;
const MAX_CHARS = 6000;
const REGEX_AHEAD = /[(,=:[!&|?{};+\n]\s*$|\breturn\s*$|^\s*$/;

const ESCAPES = { n: '\n', r: '\r', t: '\t', b: '\b', f: '\f', v: '\v', 0: '\0' };
// A literal's body with its escapes read; a template's ${...} stays as written.
const unescaped = (body) => body.replace(/\\(?:u\{([0-9a-fA-F]+)\}|u([0-9a-fA-F]{4})|x([0-9a-fA-F]{2})|(\r?\n)|([\s\S]))/g,
  (_, point, unit, byte, joined, other) => {
    if (joined) return '';
    if (other !== undefined) return ESCAPES[other] ?? other;
    return String.fromCodePoint(parseInt(point || unit || byte, 16));
  });

// The string literals of a source, with those a `+` or an array joins also given joined.
function literals(source) {
  const found = [];
  let run = [];
  let runKind = '';
  let end = 0;
  const flush = () => {
    if (run.length > 1) found.push(run.join(runKind));
    run = [];
  };
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    const next = source[i + 1];
    if (c === '/' && next === '/') { const at = source.indexOf('\n', i); i = at < 0 ? source.length : at; continue; }
    if (c === '/' && next === '*') { const at = source.indexOf('*/', i + 2); i = at < 0 ? source.length : at + 1; continue; }
    if (c === '/' && REGEX_AHEAD.test(source.slice(Math.max(0, i - 8), i))) {
      let inClass = false;
      for (i += 1; i < source.length && source[i] !== '\n'; i++) {
        if (source[i] === '\\') { i++; continue; }
        if (source[i] === '[') inClass = true;
        else if (source[i] === ']') inClass = false;
        else if (source[i] === '/' && !inClass) break;
      }
      continue;
    }
    if (c !== '\'' && c !== '"' && c !== '`') continue;
    let j = i + 1;
    while (j < source.length && source[j] !== c) j += source[j] === '\\' ? 2 : 1;
    const value = unescaped(source.slice(i + 1, j));
    const between = source.slice(end, i);
    const kind = /^\s*\+\s*$/.test(between) ? '' : /^[\s,]*$/.test(between) ? '\n' : null;
    if (kind === null || (run.length > 1 && kind !== runKind)) { flush(); run = [value]; } else { runKind = kind; run.push(value); }
    found.push(value);
    end = j + 1;
    i = j;
  }
  flush();
  return found;
}

const EXTRA = [
  'Done.\r\n> quoted: waiting on you\r\nYour call: merge or not?\r\n',
  'Waiting on you is large and first. The **Waiting on you** panel, then \'Waiting on you\' as a label.',
  'To do, In progress, Waiting on you, Done are the columns. Waiting on you to decide.',
  'I can push it now if you want. If it still says 18%, tell me and I\'ll check.',
  'Run `cargo run`, walk to the gate and tell me what looks wrong.',
  'Nothing else needs your input. It does not need your approval. A | waiting on you | B.',
  '## Waiting on you\n\n- the merge of the two editors\n- the colour of the door\n',
  'Which one should it be?\n\nA) the bone rig\nB) the mesh rig\n',
  'Should the player sleep, heal or repair if staying put is dangerous?\n1. one\n2. two',
  'I don’t know why the café\u00a0door fails… 3 tests failed in road_geometry.test.mjs, still not fixed.',
  'UAT: open the game.\n[no-test: docs only]\nYou can try the web UI at http://127.0.0.1:4100 now.',
  'The kit asked me to wait for your sign-off. I had the same writer continue.',
  'Nothing to try, nothing else to fly, NO to look at here. Not to try. Much to try.',
];
const sources = [HOOKS, LEGACY_HOOKS].flatMap((dir) => readdirSync(dir)).filter((f) => f.endsWith('.test.mjs') && NAMES.test(f)).sort();
const all = sources.flatMap((f) => literals(readFileSync(hookFile(f), 'utf8'))).filter((t) => t.length >= MIN_CHARS && t.length <= MAX_CHARS);
const unique = [...new Set([...EXTRA, ...all])];
const joined = unique.slice(1).flatMap((t, i) => (i % 7 === 0 && unique[i].length + t.length <= MAX_CHARS ? [`${unique[i]}\n\n${t}`] : []));

const QUESTIONS = ['why is the road census still failing?', 'push the change', '/standup', 'explain fully what landed'];
const BUG = { id: 'KIT-T1759', title: 'the frontage census reports wrong road widths', matched: ['src/road.rs'] };
const ENTRIES = [{ test: 'tests/road_geometry.test.mjs' }, { test: 'frontage-census' }, { test: 'junction' }];
const LANDED = 'land the road widths';

const answers = (text, i) => {
  const question = QUESTIONS[i % QUESTIONS.length];
  const reports = redTestReports(text);
  return {
    text,
    question,
    prose: proseAskMatches(text),
    own: ownVoice(text),
    asked: questionsIn(text),
    red: reports,
    redRaw: redTestReports(text, { raw: true }),
    unlisted: unlistedReports(reports, text, ENTRIES),
    explains: explainsFix(text),
    offers: bug.offersToTry(text),
    uat: bug.UAT_LINE.test(text),
    noTest: bug.noTestReason(text),
    offerSentences: bug.offerSentences(text),
    elsewhere: bug.offersOnlyElsewhere(text, LANDED),
    names: bug.namesBug(text, BUG),
    blocking: bug.stillBlocking(text, BUG, LANDED),
    expand: closing.expandAsked(text),
    problems: closing.closingProblems(text, question),
    overages: closing.lengthOverages(text, CLOSING_DEFAULTS),
    shortening: closing.shortening(text),
    answersLine: isAnswersLine(text),
    stop: toldToStop(text),
    notice: isSystemNotice(text),
    shas: shasIn(text),
  };
};

process.stdout.write(JSON.stringify([...unique, ...joined].map(answers)));
