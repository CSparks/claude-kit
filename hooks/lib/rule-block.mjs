// rule-block — the rules message of the main session for the frozen hooks of hooks/legacy. It holds no rule: the rules have
// their one home in docs/rules/register.tsv, and `t rule --sync` makes the text read here (KIT-D255).
//
//   RULE_BLOCK_TITLE -> the heading line
//   RULES            -> the rule lines, without bullets
//   ruleBlockLines(), ruleBlockText() -> the message, as lines and as one text
//   rulesInFull()    -> every line of the register and the full text of every topic, for the tests

import { readdirSync, readFileSync } from 'node:fs';

const MESSAGE = new URL('../../docs/rules/main-session.txt', import.meta.url);
const TOPICS = new URL('../../docs/rules/topics/', import.meta.url);
const REGISTER = new URL('../../docs/rules/register.tsv', import.meta.url);
const MAINTAINER_PARAGRAPH = /^\*\*Maintainer:\*\*/m;

export const ruleBlockLines = () => readFileSync(MESSAGE, 'utf8').trimEnd().split('\n');
export const ruleBlockText = () => ruleBlockLines().join('\n');
export const rulesInFull = () => [REGISTER, ...readdirSync(TOPICS).sort().map((name) => new URL(name, TOPICS))].map((file) => readFileSync(file, 'utf8')).join('\n');
export const [RULE_BLOCK_TITLE, ...BULLETS] = ruleBlockLines();
export const RULES = BULLETS.map((line) => line.replace(/^- /, ''));

export const ruleRecordStep = (draftText) => (MAINTAINER_PARAGRAPH.test(draftText)
  ? 'RULES: if this is a tooling or process rule he stated, it goes into the rule register the same turn: `t rule "<what to do, one line>" --id <name> --topic <topic> --source <this id>` in the claude-kit checkout, looked up by default, or shown when its work begins with --act <act> (q rules kit); from another project `cap feature "rule: <rule>" --project claude-kit` and dispatch the kit agent.'
  : '');

// A registration line that also runs rules-start.mjs passes this flag to the orientation and the compaction digest; the
// launcher turns it into the environment value below, and those hooks then leave the rules to the rules message.
export const RULES_APART_FLAG = '--rules-apart';
export const RULES_APART_ENV = 'CLAUDE_KIT_RULES_APART';
export const rulesApart = () => process.env[RULES_APART_ENV] === '1';
