// outer-values.mjs — the variables a substitution body inherits from the segment that runs it (KIT-T1965).
//   withOuter(own, outer, body, shell) -> Map<segment, Map<name, value>>
// `own` maps each segment of the body to the values the body's own assignments give it (assignedValues, leaderValues); `outer` is
// the enclosing segment's map. The outer values sit beneath the body's own, minus every name the body writes itself.

import { writesTo } from './shell-variables.mjs';

const seeded = (own, outer, body, shell) => (outer?.size
  ? new Map([...outer].filter(([name]) => !writesTo(body, name, shell)).concat([...(own || [])]))
  : own);

export const withOuter = (own, outer, body, shell) => new Map([...own].map(([segment, values]) => [segment, seeded(values, outer, body, shell)]));
