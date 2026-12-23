// dispatch-writer-env.mjs — a brief that names a build-writer variable other than the one build-wrap reads is told the
// right form (KIT-T2180): the agent's first build is refused otherwise. A warning, never a block.
//
//   writerEnvWarning(prompt) -> '' | one NOTE line
//   WRITER_ENV_CHECK         -> the check id, for the ignore file

import { WRITER_ENV } from './lib/build-wrap.mjs';

export const WRITER_ENV_CHECK = 'dispatch-writer-env';
const WRITER_NAMES = /\b[A-Z0-9_]*BUILD_?WRITER[A-Z0-9_]*\b/g;

export function writerEnvWarning(prompt) {
  const wrong = [...new Set(String(prompt || '').match(WRITER_NAMES) ?? [])].filter((name) => name !== WRITER_ENV);
  if (!wrong.length) return '';
  return `NOTE: this brief names ${wrong.join(', ')}; the build wrapper reads ${WRITER_ENV} only, so the agent's build is refused. Write it as export ${WRITER_ENV}='<session|agent>' (PowerShell: $env:${WRITER_ENV} = '<session|agent>').`;
}
