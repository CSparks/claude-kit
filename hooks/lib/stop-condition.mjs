// stop-condition — a brief that orders measuring or tuning says when to stop (KIT-T2170): without one an agent keeps
// tuning past a clear result. A warning on the dispatch and its dry run, never a refusal.
//
//   stopConditionWarning(prompt) -> the warning line, or ''

const ORDERS_TRIAL = /\b(?:measur(?:e|es|ing)|tun(?:e|es|ing)|(?<!push )sweep(?:s|ing)?|experiment(?:s|ing)?|benchmark(?:s|ing)?|calibrat(?:e|es|ing|ion))\b/i;
const NAMES_STOP = /\[stop:|\bstop (?:when|once|after|if|at|as soon)\b|\bstop(?:ping)? (?:condition|rule|line)|\btime[- ]?(?:box|limit|cap)|\b(?:at most|no more than|no longer than|within) \d+\s*(?:s|sec|seconds|min|mins|minutes|h|hours|runs|trials|variants|rounds)\b|\b\d+[- ](?:minute|hour|run|trial) (?:limit|cap|budget)\b/i;

export function stopConditionWarning(prompt) {
  const text = String(prompt || '');
  if (!ORDERS_TRIAL.test(text) || NAMES_STOP.test(text)) return '';
  return 'WARNING (no stop condition, KIT-T2170): this brief orders measuring or tuning and says no point to stop. Name one, for example [stop: once a variant beats the baseline by 2%, or after 20 minutes].';
}
