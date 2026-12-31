// The in-process hooks module: every hook event of the kit goes to the hook service, with no process started for it. Which hooks
// run on an event is the service's business; hooks.json names none.
//
// A tool call that gets no answer, from the service or from its program, is refused. Any other event goes on without its hooks
// and the transcript says so: a Stop that got none lets the turn end. When the person stops the turn, no hook is waited for.
// What the service has to say about itself reaches the transcript and the agent, once a session.

import { readAnswer } from './answer.js'
import { callerOf, hear, keepCaller, typeOf } from './callers.js'
import { ask, serviceDir, startService } from './client.js'
import { NO_CONTEXT, WIRED_TOOLS } from './wiring.js'

const reasonOf = error => String(error?.message ?? error).trim().slice(0, 200)

const unanswered = error =>
  `BLOCKED: no check judged this call (check-id hook-service): ${reasonOf(error)}.\n` +
  'Try once more; if it repeats, report it to the coordinator.'

/** What a PreToolUse command hook reads, but for the permission mode: nothing tells it here, and the service puts in the last it heard. */
async function toolPayload($, e) {
  const { tool, tool_use_id, ...tool_input } = e
  const agent_id = callerOf(e)
  const [session_id, info, cwd] = await Promise.all([$.session.id(), $.session.info(), $.session.cwd()])
  const payload = { session_id, transcript_path: info.transcriptPath, cwd, hook_event_name: 'PreToolUse', tool_name: tool, tool_input, tool_use_id }
  const agent_type = agent_id ? await typeOf($, agent_id, info.transcriptPath) : info.agentType
  return { ...payload, ...(agent_id && { agent_id }), ...(agent_type && { agent_type }) }
}

async function note($, texts, options) {
  await Promise.all(texts.map(text => $.ui.log(text, options))).catch(() => undefined)
}

/** Notices the agent gets with the next event that can carry a text. */
const owed = []

async function judged($, payload, signal) {
  const { answer, notices } = await ask($, payload, signal)
  await note($, notices)
  owed.push(...notices)
  const read = readAnswer(answer, payload.hook_event_name)
  await note($, read.notes)
  await note($, read.unseen, { to: 'debug' })
  return NO_CONTEXT.includes(payload.hook_event_name) ? read : { ...read, context: [...owed.splice(0), ...read.context] }
}

const joined = (...texts) => texts.filter(Boolean).join('\n') || undefined

/** `below`, the answer of the hooks beneath, with what `ours` says in it. */
function withFields(below, { additionalContext = [], ...ours }) {
  const context = [...(below?.additionalContext ?? []), ...additionalContext]
  const said = Object.entries(ours).filter(([, value]) => value !== undefined)
  return { ...below, ...Object.fromEntries(said), ...(context.length && { additionalContext: context }) }
}

async function judgeCall($, e, next) {
  const { refusal, stop, context, input } = await judged($, await toolPayload($, e), next.signal)
  if (refusal || stop) return { deny: joined(refusal, stop, ...context) }
  const below = await next(input ? { ...e, ...input } : e)
  return withFields(below, { updatedInput: below?.updatedInput ?? input, additionalContext: context })
}

/** The `next` of a rescue runs nothing again: it gives what the handler's own call of it came to. */
async function refuseCall($, e, next) {
  return next.called ? next(e) : { deny: unanswered(next.error) }
}

async function answerEvent($, e, next) {
  hear(e)
  const { refusal, stop, context } = await judged($, e, next.signal)
  const below = await next(e)
  return withFields(below, {
    block: refusal && joined(refusal, below?.block),
    preventContinuation: stop && true,
    stopReason: stop,
    additionalContext: context,
  })
}

async function goOn($, e, next) {
  if (!next.called && !next.signal?.aborted) await note($, [`hook service: no hook of this ${e.hook_event_name} event ran, and it went on: ${reasonOf(next.error)}`])
  return next(e)
}

/** loaded.mjs, a SessionStart command, looks for this file and removes it. */
async function sayLoaded($, session) {
  await $.fs.write(`${await serviceDir($)}/loaded/${session}`, '').catch(() => undefined)
}

export const register = on => {
  on('session.start', async ($, e, next) => {
    await sayLoaded($, await $.session.id())
    // Not awaited: no session waits for a start.
    void startService($).catch(() => undefined)
    return next(e)
  })

  // A session resumed or cleared inside a running program fires this one alone.
  on('classic.SessionStart', async ($, e, next) => {
    await sayLoaded($, e.session_id)
    return answerEvent($, e, next)
  }).catch(goOn)

  on('tool.call', { tool: WIRED_TOOLS.PreToolUse }, keepCaller).catch(($, e, next) => next(e))
  on('classic.PreToolUse', { tool: WIRED_TOOLS.PreToolUse }, judgeCall).catch(refuseCall)
  on('classic.PostToolUse', answerEvent).catch(goOn)
  on('classic.PostToolUseFailure', { tool_name: WIRED_TOOLS.PostToolUseFailure }, answerEvent).catch(goOn)
  on('classic.UserPromptSubmit', answerEvent).catch(goOn)
  on('classic.PreCompact', answerEvent).catch(goOn)
  on('classic.SubagentStart', answerEvent).catch(goOn)
  on('classic.SubagentStop', answerEvent).catch(goOn)
  on('classic.Stop', answerEvent).catch(goOn)
}
