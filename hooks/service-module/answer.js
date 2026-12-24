// What a hook run printed, `{ status, stdout, stderr }`, as the answer of a hooks module. The service and the fallback print
// the same form a command hook does. Anything of another form throws, so the caller's failure path answers.

const REFUSED = 2

function documentOf(stdout) {
  const text = String(stdout ?? '').trim()
  if (!text.startsWith('{')) return {}
  return JSON.parse(text)
}

/** `{ refusal?, context, notes, input? }`: why the call is refused, texts for the agent, texts for the transcript, changed input. */
export function readAnswer(answer) {
  if (!Number.isInteger(answer?.status)) throw new Error('the hook run gave no status')
  const { status, stdout, stderr = '' } = answer
  if (status === REFUSED) return { refusal: stderr || 'BLOCKED: a check refused this and gave no reason.', context: [], notes: [] }
  const said = documentOf(stdout)
  const output = said.hookSpecificOutput ?? {}
  const notes = [said.systemMessage, stderr].filter(Boolean)
  const context = output.additionalContext ? [output.additionalContext] : []
  const stops = output.permissionDecision === 'deny' || output.permissionDecision === 'ask' || said.decision === 'block' || said.continue === false
  const refusal = stops ? output.permissionDecisionReason || said.reason || said.stopReason || 'BLOCKED: a check refused this.' : undefined
  return { refusal, context, notes, input: output.updatedInput }
}
