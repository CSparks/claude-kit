// asked-notice — the text a hook shows the answering session about recorded questions (KIT-T1821): what was recorded, the exact
// command that attaches the answer, and the one that says the sentence was not a question.
//
//   answerCommand(record)     -> `asked answer <id> "<the answer in plain words>"`
//   dismissCommand(record)    -> `asked dismiss <id> "<why this is not a question>"`
//   recordedNotice(records)   -> context for the session right after the questions were recorded
//   addressNotice(url)        -> context asking the session to tell Chris, once, where the Questions section lives
//   pendingNotice(records)    -> the Stop block text for questions still unanswered
//   answersNotice(records, page) -> context asking the session to open its reply with one line of answers Chris has not seen
//   isAnswersLine(line)       -> whether a reply line is that line

const SHOWN = 3;
const WORDS_SHOWN = 200;
const QUESTION_SHOWN = 60;
const ANSWER_SHOWN = 160;

const clip = (text, max) => {
  const flat = String(text).replace(/\s+/g, ' ').trim();
  return flat.length > max ? `${flat.slice(0, max - 1).trimEnd()}…` : flat;
};

export const answerCommand = (r) => `asked answer ${r.id} "<the answer in plain words, a few sentences>"`;
export const dismissCommand = (r) => `asked dismiss ${r.id} "<why this is not a question>"`;

const entry = (r) => `  "${r.words.slice(0, WORDS_SHOWN)}"\n    answer:  ${answerCommand(r)}\n    or, if it is not a question:  ${dismissCommand(r)}`;
const more = (records) => (records.length > SHOWN ? `\n  (+${records.length - SHOWN} more: asked list)` : '');

export const recordedNotice = (records) => [
  `[asked] Chris's ${records.length === 1 ? 'question was' : 'questions were'} recorded word for word on his question page. Answer ${records.length === 1 ? 'it' : 'each'} in your reply, then attach the answer so it outlives the scrollback:`,
  ...records.slice(0, SHOWN).map(entry),
].join('\n') + more(records);

const answerEntry = (r) => `"${clip(r.words, QUESTION_SHOWN)}" (${r.project}): ${clip(r.answers.at(-1).text, ANSWER_SHOWN)}`;

const ANSWERS_OPENING = 'Answers since your last message: ';
const ANSWERS_CLOSING = /\. All answers: \S+$/;

export const answersLine = (records, page) => `${ANSWERS_OPENING}${records.slice(0, SHOWN).map(answerEntry).join(' | ')}${records.length > SHOWN ? ` | +${records.length - SHOWN} more` : ''}. All answers: ${page}`;

/** Whether `line` is one answersLine built: the reply check judges the line under it. */
export const isAnswersLine = (line) => line.trim().startsWith(ANSWERS_OPENING) && ANSWERS_CLOSING.test(line.trim());

export const answersNotice = (records, page) => [
  `[asked] ${records.length === 1 ? 'An answer' : 'Answers'} to Chris's earlier questions came in that he has not seen. Begin your reply with this line, unchanged, on a line of its own, then carry on with his message:`,
  answersLine(records, page),
].join('\n');

export const addressNotice = (url) => [
  '[asked] Chris has not yet been told where his questions and their answers are kept. Say this once, in plain words, on a line of its own at the start of your reply:',
  `Your questions and their answers are listed live at ${url} (the kit web UI, on this machine only).`,
].join('\n');

export const pendingNotice = (records) => [
  `Unanswered question${records.length === 1 ? '' : 's'} from Chris, recorded on his question page with no answer attached (KIT-T1821). He reads answers there, not in the scrollback. Attach each answer, short and in plain words, then finish:`,
  ...records.slice(0, SHOWN).map(entry),
].join('\n') + more(records);
