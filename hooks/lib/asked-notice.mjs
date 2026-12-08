// asked-notice — the text a hook shows the answering session about recorded questions (KIT-T1821): what was recorded, the exact
// command that attaches the answer, and the one that says the sentence was not a question.
//
//   answerCommand(record)     -> `asked answer <id> "<the answer in plain words>"`
//   dismissCommand(record)    -> `asked dismiss <id> "<why this is not a question>"`
//   recordedNotice(records)   -> context for the session right after the questions were recorded
//   pendingNotice(records)    -> the Stop block text for questions still unanswered

const SHOWN = 3;
const WORDS_SHOWN = 200;

export const answerCommand = (r) => `asked answer ${r.id} "<the answer in plain words, a few sentences>"`;
export const dismissCommand = (r) => `asked dismiss ${r.id} "<why this is not a question>"`;

const entry = (r) => `  "${r.words.slice(0, WORDS_SHOWN)}"\n    answer:  ${answerCommand(r)}\n    or, if it is not a question:  ${dismissCommand(r)}`;
const more = (records) => (records.length > SHOWN ? `\n  (+${records.length - SHOWN} more: asked list)` : '');

export const recordedNotice = (records) => [
  `[asked] Chris's ${records.length === 1 ? 'question was' : 'questions were'} recorded word for word on his question page. Answer ${records.length === 1 ? 'it' : 'each'} in your reply, then attach the answer so it outlives the scrollback:`,
  ...records.slice(0, SHOWN).map(entry),
].join('\n') + more(records);

export const pendingNotice = (records) => [
  `Unanswered question${records.length === 1 ? '' : 's'} from Chris, recorded on his question page with no answer attached (KIT-T1821). He reads answers there, not in the scrollback. Attach each answer, short and in plain words, then finish:`,
  ...records.slice(0, SHOWN).map(entry),
].join('\n') + more(records);
