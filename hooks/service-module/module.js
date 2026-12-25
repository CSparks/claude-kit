// The in-process hooks module: answers its events without starting a process for each. It sends every event it is registered
// for; which hooks run on it is the service's business.
//
// A gate that gets no answer, from the service or from its program, refuses. An event that only adds context goes on without it
// and the transcript says so. What the service has to say about itself reaches the transcript and the agent, once a session.

import { readAnswer } from './answer.js'
import { ask, serviceDir, startService } from './client.js'

const unanswered = error =>
  `BLOCKED: neither the hook service nor its program answered, so no check judged this call (check-id hook-service): ${String(error?.message ?? error).slice(0, 200)}.\n` +
  'Try once more; if it repeats, report it to the coordinator.'

/** The payload a PreToolUse command hook reads, made from a `tool.call` event: that one tells neither the permission mode nor an agent's type. */
async function toolPayload($, e) {
  const { tool, tool_use_id, agentId, ...tool_input } = e
  const [session_id, info, cwd] = await Promise.all([$.session.id(), $.session.info(), $.session.cwd()])
  const payload = { session_id, transcript_path: info.transcriptPath, cwd, hook_event_name: 'PreToolUse', tool_name: tool, tool_input, tool_use_id }
  if (agentId) return { ...payload, agent_id: agentId }
  return info.agentType ? { ...payload, agent_type: info.agentType } : payload
}

async function note($, texts) {
  await Promise.all(texts.map(text => $.ui.log(text))).catch(() => undefined)
}

/** The answer to an event, what the service says of itself among its context. */
async function judged($, payload) {
  const { answer, notices } = await ask($, payload)
  const read = readAnswer(answer)
  await note($, [...notices, ...read.notes])
  return { ...read, context: [...notices, ...read.context] }
}

async function judgeTool($, e, next) {
  const answer = await judged($, await toolPayload($, e))
  if (answer.refusal) return { deny: [answer.refusal, ...answer.context].join('\n') }
  const ran = await next(answer.input ? { ...e, ...answer.input } : e)
  return answer.context.length ? { ...ran, context: [...(ran.context ?? []), ...answer.context] } : ran
}

/** The `next` of a rescue runs nothing again: it gives what the handler's own call of it came to. */
async function refuseTool($, e, next) {
  return next.called ? next(e) : { deny: unanswered(next.error) }
}

async function addContext($, e, next) {
  const answer = await judged($, e)
  if (answer.refusal) await note($, [answer.refusal])
  const below = await next(e)
  return answer.context.length ? { ...below, additionalContext: [...(below?.additionalContext ?? []), ...answer.context] } : below
}

async function goOn($, e, next) {
  if (!next.called) await note($, [`hook service: no hook of ${e.hook_event_name} ran: ${String(next.error?.message ?? next.error).slice(0, 200)}`])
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
    return next(e)
  })

  on('tool.call', { tool: 'Workflow' }, judgeTool).catch(refuseTool)
  on('classic.SubagentStart', addContext).catch(goOn)
}
