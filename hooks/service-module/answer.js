// What a hook run printed, `{ status, stdout, stderr }`, as the answer of a hooks module. The service and its program print the
// form a command hook does, and each part reaches whom it reaches there. An answer of another form, and one that says the event
// could not be read, throws: nothing judged the event then.

import { NO_CONTEXT, PLAIN_IS_CONTEXT } from './wiring.js'

const REFUSED = 2
/** How the service itself begins; a check may quote the same words further down. */
const UNREAD = /^\s*BLOCKED: the hook service could not read this \w+ event/
/** The event whose text has no way to the agent and is meant to be seen before it is too late. */
const SHOWN = 'PreCompact'
/** What the service says of its own running, as opposed to a warning of a check. */
const OF_THE_SERVICE = /^hook service: .*/gm

const isDocument = text => text.startsWith('{')

/**
 * `{ refusal?, stop?, context, notes, unseen, input? }`: why the event is refused; why the session is to stop; texts for the
 * agent, for the person, for the debug log; changed input.
 */
export function readAnswer(answer, event) {
  if (!Number.isInteger(answer?.status)) throw new Error('the hook run gave no status')
  const { status, stderr = '' } = answer
  const stdout = String(answer.stdout ?? '').trim()
  if (status === REFUSED) {
    if (UNREAD.test(stderr)) throw new Error(stderr.trim())
    return { refusal: stderr || 'BLOCKED: a check refused this and gave no reason.', context: [], notes: [], unseen: [stdout].filter(Boolean) }
  }

  const said = isDocument(stdout) ? JSON.parse(stdout) : {}
  const output = said.hookSpecificOutput ?? {}
  const plain = isDocument(stdout) ? '' : stdout
  const context = [PLAIN_IS_CONTEXT.includes(event) && plain, output.additionalContext].filter(Boolean)
  const isHeard = !NO_CONTEXT.includes(event)
  const rest = [!PLAIN_IS_CONTEXT.includes(event) && plain, ...(isHeard ? [] : context)]
  const isShown = event === SHOWN
  // A crash is told to the person whole. A warning of a run that passed reaches nobody, as with a command hook.
  const told = status ? [stderr.trim()] : (stderr.match(OF_THE_SERVICE) ?? [])
  const refuses = output.permissionDecision === 'deny' || output.permissionDecision === 'ask' || said.decision === 'block'
  return {
    refusal: refuses ? output.permissionDecisionReason || said.reason || 'BLOCKED: a check refused this.' : undefined,
    stop: said.continue === false ? said.stopReason || 'a check stopped the session' : undefined,
    context: isHeard ? context : [],
    notes: [said.systemMessage, ...told, ...(isShown ? rest : [])].filter(Boolean),
    unseen: [!status && stderr.trim(), ...(isShown ? [] : rest)].filter(Boolean),
    input: output.updatedInput,
  }
}
