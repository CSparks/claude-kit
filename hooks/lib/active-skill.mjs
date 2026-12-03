// active-skill — the skill a session is working under, read from its transcript: the skill named by the newest call to the
// Skill tool anywhere in the file (a later Skill call replaces it; a skill listing in a system reminder is not a call).
//
//   activeSkill(file) -> the newest Skill call's `input.skill` ('superpowers:brainstorming'), '' when none or unreadable
//   brainstormingActive(file) -> true while that skill is superpowers:brainstorming
//
// The prose-ask gate uses it to tell a brainstorming discussion question from a wait on a decision (KIT-T1733).

import { readFileSync } from 'node:fs';

const SKILL_TOOL = 'Skill';
const CALL_MARK = '"name":"Skill"';
const BRAINSTORMING = /^(?:superpowers:)?brainstorming$/;

const skillCalls = (entry) => (entry?.type === 'assistant' && Array.isArray(entry.message?.content)
  ? entry.message.content.filter((b) => b?.type === 'tool_use' && b.name === SKILL_TOOL && typeof b.input?.skill === 'string')
  : []);

export function activeSkill(file) {
  let lines;
  try { lines = readFileSync(file, 'utf8').split('\n'); } catch { return ''; }
  for (let i = lines.length - 1; i >= 0; i--) {
    if (!lines[i].includes(CALL_MARK)) continue;
    let entry;
    try { entry = JSON.parse(lines[i]); } catch { continue; }
    const calls = skillCalls(entry);
    if (calls.length) return calls.at(-1).input.skill;
  }
  return '';
}

export const brainstormingActive = (file) => BRAINSTORMING.test(activeSkill(file));
