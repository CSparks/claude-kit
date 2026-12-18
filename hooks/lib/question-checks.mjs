// question-checks — the check ids and thresholds of the questionnaire gates, defined once. The gates
// (question-gate, reask-gate, ids-described-gate, question-standalone-gate, question-brief-gate, question-brief-audit) import them and `q gates question` prints them
// (hooks/lib/gate-protocol.mjs), so the printout cannot drift from what a gate enforces (KIT-T898).

export const BRIEF_CHECK = 'question-brief';
export const SUMMARY_KEPT_CHECK = 'question-summary-kept';
export const SUMMARY_ONLY_CHECK = 'question-summary-only';
export const BRIEF_NARRATION_RECURRENCE = `process-failure:${BRIEF_CHECK}:narration-only`;
export const READY_CHECK = 'question-ready';
export const REASK_CHECK = 'reask-gate';
export const IDS_CHECK = 'ids-described';
export const GROUNDED_CHECK = 'question-grounded';
export const BUNDLE_CHECK = 'question-bundle';
export const WAIT_CHECK = 'question-wait';
export const SPEAKER_CHECK = 'speaker-names';
export const STANDALONE_CHECK = 'question-standalone';
export const STANDALONE_QUESTION_MIN_WORDS = 6;
export const STANDALONE_OPTION_MIN_WORDS = 6;
export const WAIT_MAX_SECONDS = 60;
export const RECOMMENDED_MARKER = '(Recommended)';
export const IDS_MIN_HITS = 2;
export const REASK_WINDOW_DAYS = 7;
export const GROUNDED_MIN_WORD = 4;
export const GROUNDED_MIN_SHARED = 2;
export const GROUNDED_MIN_TITLE = 1;
export const GROUNDED_PER_OPTION = 3;
export const GROUNDED_DISTINCT_SHARE = 0.15;
export const GROUNDED_DISTINCT_MIN_DF = 2;
export const GROUNDED_MIN_DISTINCT = 2;
export const GROUNDED_TITLE_COVER_MIN = 3;
export const GROUNDED_CLAUSE_SHARED = 3;
export const GROUNDED_CLAUSE_SCORE = 2.2;
export const GROUNDED_CLAUSE_MIN_RARE = 3;
export const GROUNDED_CLAUSE_RARE_SHARE = 0.15;
export const GROUNDED_CLAUSE_RARE_MIN_DF = 1;
export const GROUNDED_CLAUSE_PER_QUESTION = 5;
export const GROUNDED_CLAUSE_PHRASE = 3;
export const GROUNDED_CLAUSE_LONG_STEMS = 20;
export const GROUNDED_CLAUSE_SHOWN = 160;
export const NEAREST_PER_QUESTION = 5;
export const NEAREST_TITLES_PER_QUESTION = 5;
export const BRIEF_DECISIONS_TOP = 3;
export const BRIEF_CENTRAL_STEMS = 10;
export const BRIEF_TITLE_CENTRAL_MIN = 4;
