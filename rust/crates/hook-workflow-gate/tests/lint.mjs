// The JavaScript side of the lint comparison: the scripts arrive as one JSON list and are linted, never run.
import { readFileSync } from 'node:fs';
import { lintWorkflowScript, WORKFLOW_ESCAPE } from '../../../../hooks/legacy/lib/workflow-lint.mjs';

const scripts = JSON.parse(readFileSync(0, 'utf8'));
process.stdout.write(JSON.stringify(scripts.map((s) => ({ escape: WORKFLOW_ESCAPE.test(s), problems: lintWorkflowScript(s) }))));
