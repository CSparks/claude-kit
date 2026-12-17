// harness-frames.mjs — the user-role text the harness or a peer wrote, never the maintainer (KIT-T1767, KIT-T2062): the one list
// every transcript reader shares, so a new frame is added once.
//
//   WRAPPERS                the tags the harness wraps around text it injects (a hook reminder, a task notice, a peer's message)
//   harnessFrame(text)      true when the text is such a frame: it opens with a wrapper tag, `[SYSTEM NOTIFICATION` or
//                           `Stop hook feedback:`, it carries the `[Subagent hand-back]` frame, or it holds a peer wrapper
//                           (`<cross-session-message`, `<agent-message`, `<teammate-message`, `<channel`) opening a line: only a harness
//                           writes those, however they arrive (a user turn, a system-reminder, a notification, after leading text);
//                           a tag typed inside a sentence is the maintainer's own words
//   ownWords(text)          the text with every wrapped block cut: what the maintainer wrote beside the frames
//   fromElsewhere(entry)    true for a transcript entry whose `origin.kind` is not `human`

export const WRAPPERS = ['cross-session-message', 'agent-message', 'teammate-message', 'channel', 'task-notification', 'system-reminder', 'local-command-stdout', 'local-command-caveat', 'user-prompt-submit-hook'];
const PEER_WRAPPERS = ['cross-session-message', 'agent-message', 'teammate-message', 'channel'];

const OPENING = new RegExp(`^\\s*(?:<(?:${WRAPPERS.join('|')})\\b|\\[SYSTEM NOTIFICATION\\b|Stop hook feedback:)`, 'i');
const PEER = new RegExp(`(?:^|\\n)[ \\t]*<(?:${PEER_WRAPPERS.join('|')})\\b[^>]*>`, 'i');
const HAND_BACK = /\[Subagent hand-back\]/i;
const WRAPPED = new RegExp(`(^|\\n)[ \\t]*<(${WRAPPERS.join('|')})\\b[^>\\n]*>[\\s\\S]*?(?:</\\2>|$)`, 'gi');

export const harnessFrame = (text) => OPENING.test(text) || PEER.test(text) || HAND_BACK.test(text);

export const ownWords = (text) => String(text).replace(WRAPPED, '$1').trim();

const HUMAN = 'human';

/** True for a transcript entry whose origin names a writer other than the maintainer (a peer session, a task, a hook). */
export const fromElsewhere = (entry) => Boolean(entry?.origin?.kind) && entry.origin.kind !== HUMAN;
