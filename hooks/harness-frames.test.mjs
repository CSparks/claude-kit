#!/usr/bin/env node
// harness-frames.test.mjs — the one list of harness-written user-role text (KIT-T1767, KIT-T2062).
// Run: node hooks/harness-frames.test.mjs

import { fromElsewhere, harnessFrame, ownWords } from './lib/harness-frames.mjs';
import { harnessText } from './lib/turn-text.mjs';
import { reporter } from './test-harness.mjs';

const { ok, done } = reporter('harness-frames');

for (const [name, text] of Object.entries({
  'a cross-session-message': '<cross-session-message from="a">\nhi\n</cross-session-message>',
  'a cross-session-message after leading text': 'Another Claude session sent a message:\n<cross-session-message from="a">\nhi\n</cross-session-message>',
  'a cross-session-message with attributes over several lines': '<cross-session-message\n  from="a"\n>\nhi',
  'an agent-message': '<agent-message from="a">\nhi\n</agent-message>',
  'a teammate-message': '<teammate-message teammate_id="x">\nhi\n</teammate-message>',
  'a channel message': '<channel source="c">\nhi\n</channel>',
  'a hand-back frame': 'Relay.\n[Subagent hand-back] The text below is the final report of a subagent.',
  'a task-notification': '<task-notification>\nhi\n</task-notification>',
  'a system-reminder holding a peer message': '<system-reminder>\n<cross-session-message from="a">\nhi\n</cross-session-message>\n</system-reminder>',
  'a system notification': '[SYSTEM NOTIFICATION] hi',
  'stop-hook feedback': 'Stop hook feedback: hi',
})) {
  ok(`${name} is a frame`, harnessFrame(text));
  ok(`${name} is harness text for every transcript reader`, harnessText(text));
}

ok('plain words are no frame', !harnessFrame('There needs to be a wider street'));
ok('a tag typed inside a sentence is no frame', !harnessFrame('Why does <agent-message> show in the log?'));
ok('words that name the frame are no frame', !harnessFrame('the cross-session message did that'));
ok('his words beside a wrapped block survive ownWords', ownWords('Fix the street\n<cross-session-message from="a">\nstatus\n</cross-session-message>') === 'Fix the street');
ok('a wrapped block alone leaves nothing', ownWords('<agent-message from="a">\nhi\n</agent-message>') === '');
ok('an entry from a peer is from elsewhere', fromElsewhere({ origin: { kind: 'peer' } }));
ok('an entry from the maintainer is not', !fromElsewhere({ origin: { kind: 'human' } }) && !fromElsewhere({}) && !fromElsewhere(null));
done();
