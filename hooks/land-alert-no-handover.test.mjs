// KIT-T1817: the open-bug check of the landing alert guards a HAND-OVER (KIT-T1759). A closing reply that offers nothing to try,
// closed by a valid [no-test: <reason>] tag, hands nothing over: it needs no waiver, but it must still tell the maintainer the bug
// is open in plain words. A reply that offers something to try, with or without a no-test tag, is blocked without a fix or a waiver.
// Run: node hooks/land-alert-no-handover.test.mjs

import { reporter } from './test-harness.mjs';
import { handsNothingOver, namesBug, noTestReason, offerSentences, offersOnlyElsewhere, offersToTry, stillBlocking } from './lib/open-bug-handover.mjs';
import { repo, stop, ticket } from './land-alert-fixture.mjs';

const { ok, done } = reporter('land-alert-no-handover');

const BASS = 'src/generator/BassPart.cpp';
const BUG = { id: 'GG-T285', title: 'The missing bass: generated songs lose their bass part' };
const landing = () => {
  const r = repo({ 'GG-T285.md': ticket({ id: BUG.id, title: BUG.title, body: `The bass part drops out in ${BASS}.` }) });
  const sha = r.commit([BASS, 'src/generator/MelodyMotion.cpp'], 'GG-T290: melody leaps');
  return { dir: r.dir, sha: sha.slice(0, 8) };
};
const closing = (sha, rest) => `Landed ${sha}: the melody leaps change. ${rest}`;
const BLOCK_TEXT = 'OPEN BUG on this landing: GG-T285';

try {
  const quiet = landing();
  const SEEN = closing(quiet.sha, 'The missing bass in generated songs is still open and an agent is building its fix. [no-test: the missing bass is still open, nothing to try yet]');
  const pass = stop(quiet.dir, SEEN);
  ok('a reply that names the landing, says the bug is open in plain words and ends in a no-test tag passes', pass.code === 0, pass.err);

  const offer = landing();
  const withStep = stop(offer.dir, `${closing(offer.sha, 'The missing bass in generated songs is still open and an agent is building its fix.')}\n\nTo try: open a song and play it.\n[no-test: none]`);
  ok('the same reply with a "To try:" step is blocked, and the block offers the fix or the waiver', withStep.code === 2 && withStep.err.includes(BLOCK_TEXT) && withStep.err.includes('open-bug-waived'), withStep.err);

  const offerNoTag = landing();
  const noTag = stop(offerNoTag.dir, `${closing(offerNoTag.sha, 'The missing bass in generated songs is still open.')}\n\nTo try: open a song and play it.`);
  ok('a reply that offers something to try without a no-test tag is blocked', noTag.code === 2 && noTag.err.includes(BLOCK_TEXT), noTag.err);

  const silent = landing();
  const unmentioned = stop(silent.dir, closing(silent.sha, '[no-test: leap lengths are covered by the unit tests]'));
  ok('a no-test reply that never mentions the bug is blocked', unmentioned.code === 2 && unmentioned.err.includes(BLOCK_TEXT), unmentioned.err);
  ok('that block asks for a plain line telling him the bug is open, quotes the title, and asks for no waiver', /tell him in plain words/.test(unmentioned.err) && unmentioned.err.includes(BUG.title) && !unmentioned.err.includes('open-bug-waived') && !unmentioned.err.includes('quoting'), unmentioned.err);

  const waivedReply = landing();
  ok('the waiver path is unchanged: a hand-over with a waiver quoting his words passes', stop(waivedReply.dir, `${closing(waivedReply.sha, 'UAT: open a song and play it.')} [open-bug-waived: GG-T285 "ship it, I know about the bass"]`).code === 0);
  const waivedQuiet = landing();
  ok('a waiver also clears a no-test reply that never mentions the bug', stop(waivedQuiet.dir, `${closing(waivedQuiet.sha, '[no-test: tests only]')} [open-bug-waived: GG-T285 "ship it, I know about the bass"]`).code === 0);

  const uatMid = landing();
  const uatSentence = stop(uatMid.dir, closing(uatMid.sha, 'The missing bass in generated songs is still open. UAT: open the app and play a song. [no-test: none]'));
  ok('a "UAT:" step inside a sentence is an offer: blocked, with the waiver text', uatSentence.code === 2 && uatSentence.err.includes('open-bug-waived'), uatSentence.err);

  const cited = landing();
  ok('citing the bug by id counts as telling him', stop(cited.dir, closing(cited.sha, '[no-test: GG-T285 is still open]')).code === 0);

  const oneWord = landing();
  const partial = stop(oneWord.dir, closing(oneWord.sha, 'The bass sounds fine. [no-test: leap lengths are covered by the unit tests]'));
  ok('one shared word of the title is not enough: blocked', partial.code === 2 && /tell him in plain words/.test(partial.err), partial.err);

  const emptyTag = landing();
  ok('a no-test tag with no reason is no hand-over exemption', stop(emptyTag.dir, closing(emptyTag.sha, 'The missing bass in generated songs is still open. [no-test:]')).code === 2);

  const noTagQuiet = landing();
  const verified = stop(noTagQuiet.dir, closing(noTagQuiet.sha, 'Tests: 12 passed. The missing bass in generated songs is still open.'));
  ok('a reply with no no-test tag stays a hand-over for this check: blocked with the waiver text', verified.code === 2 && verified.err.includes('open-bug-waived'), verified.err);

  const negated = landing();
  ok('"nothing to try" inside the reason is no offer', stop(negated.dir, closing(negated.sha, '[no-test: the missing bass in generated songs is still open; nothing to try]')).code === 0);

  const alert = stop(landing().dir, closing('abc1234', 'no tag')); // alert shape for a landing with no named sha stays blocked
  ok('control: a reply that names no landing sha is still blocked by the other parts of the alert', alert.code === 2);

  ok('unit: offersToTry reads a lead line, a UAT step, "to try" and "you can open", not "nothing to try"', offersToTry('To try: open it') && offersToTry('UAT: open it') && offersToTry('something to try next') && offersToTry('you can open the app') && !offersToTry('nothing to try') && !offersToTry('all done'));
  ok('unit: noTestReason reads the reason and is empty without one', noTestReason('x [no-test: covered by tests] y') === 'covered by tests' && noTestReason('[no-test:]') === '' && noTestReason('nothing') === '');
  ok('unit: handsNothingOver needs a reason and no offer', handsNothingOver('[no-test: tests only]') && !handsNothingOver('To try: it [no-test: x]') && !handsNothingOver('plain reply'));
  ok('unit: namesBug takes the id or two title words by stem (songs matches song)', namesBug('see GG-T285', BUG) && namesBug('the missing bass is open', BUG) && namesBug('a generated song lost its bass', BUG) && !namesBug('the bass is fine', BUG) && !namesBug('all good', BUG));
  ok('unit: stillBlocking separates a hand-over from an unmentioned bug', stillBlocking('To try: x', BUG) === 'handover' && stillBlocking('[no-test: tests]', BUG) === 'unmentioned' && stillBlocking('[no-test: the missing bass is open]', BUG) === '');

  const UI_OFFER = 'To try: the web UI, above all Questions and your pinned tab.';
  const elsewhere = landing();
  const elsewhereReply = stop(elsewhere.dir, `${closing(elsewhere.sha, 'The melody work is not ready to hear yet. Open http://127.0.0.1:4319 and reload.')}\n\n**${UI_OFFER.replace(': ', ':** ')} The songs are not ready yet.`);
  ok('KIT-T1817: a reply whose only offer is the kit\'s own web UI, unrelated to the landing, passes with a bug open on the landed file', elsewhereReply.code === 0, elsewhereReply.err);

  const sameThing = landing();
  const onFeature = stop(sameThing.dir, `${closing(sameThing.sha, 'The bass part is still open.')}\n\nTo try: the web UI and the bass part of a generated song.`);
  ok('an offer that names the web UI and the landed feature is still a hand-over: blocked', onFeature.code === 2 && onFeature.err.includes('open-bug-waived'), onFeature.err);

  const mixed = landing();
  const twoOffers = stop(mixed.dir, `${closing(mixed.sha, 'The web UI answers fast.')}\n\n${UI_OFFER}\nTo try: play a generated song.`);
  ok('a second offer that is not the web UI keeps the block', twoOffers.code === 2 && twoOffers.err.includes('open-bug-waived'), twoOffers.err);

  const prose = landing();
  const youCan = stop(prose.dir, closing(prose.sha, 'You can open the web UI at http://127.0.0.1:4319 and you can try the melody leaps in a song.'));
  ok('prose offers: one sentence offering both the web UI and the landed melody leaps is blocked', youCan.code === 2, youCan.err);

  ok('unit: offerSentences cuts each offer at the end of its sentence', JSON.stringify(offerSentences(`Done. ${UI_OFFER} The songs are not ready.`)).includes('pinned tab.') && !offerSentences(`${UI_OFFER} The songs are not ready.`).some((s) => s.includes('songs')));
  ok('unit: offersOnlyElsewhere needs every offer on the web UI and no word shared with the landing', offersOnlyElsewhere(UI_OFFER, 'Town record, demo side') && !offersOnlyElsewhere(UI_OFFER, 'Questions page') && !offersOnlyElsewhere('To try: the town record', 'Town record') && !offersOnlyElsewhere('all done', 'Town record'));
  ok('unit: stillBlocking passes the web-UI-only offer and blocks the same offer when the landing is about it', stillBlocking(UI_OFFER, BUG, 'Town record') === '' && stillBlocking(UI_OFFER, BUG, 'The web UI pinned tab') === 'handover');
} finally {
  done();
}
