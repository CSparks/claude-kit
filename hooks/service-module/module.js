// The in-process hooks module: answers the events of served.json without starting a process for each.
//
// A gate that gets no answer, from the service or from the JavaScript hooks behind it, refuses. An event that only adds
// context goes on without it and the transcript says so.

import { readAnswer } from './answer.js'
import { ask, serviceDir, startService } from './client.js'

const unanswered = error =>
  `BLOCKED: neither the hook service nor the JavaScript hooks answered, so no check judged this call (check-id hook-service): ${String(error?.message ?? error).slice(0, 200)}.\n` +
  'Try once more; if it repeats, report it to the coordinator.'

/** The payload a PreToolUse command hook reads, made from a `tool.call` event. */
async function toolPayload($, e) {
  const { tool, tool_use_id, agentId, ...tool_input } = e
  const [session_id, info, cwd] = await Promise.all([$.session.id(), $.session.info(), $.session.cwd()])
  const payload = { session_id, transcript_path: info.transcriptPath, cwd, hook_event_name: 'PreToolUse', tool_name: tool, tool_input, tool_use_id }
  return agentId ? { ...payload, agent_id: agentId } : payload
}

async function note($, texts) {
  await Promise.all(texts.map(text => $.ui.log(text))).catch(() => undefined)
}

async function judgeTool($, e, next) {
  const answer = readAnswer(await ask($, await toolPayload($, e)))
  await note($, answer.notes)
  if (answer.refusal) return { deny: answer.refusal }
  const ran = await next(answer.input ? { ...e, ...answer.input } : e)
  return answer.context.length ? { ...ran, context: [...(ran.context ?? []), ...answer.context] } : ran
}

async function refuseTool($, e, next) {
  return next.called ? next(e) : { deny: unanswered(next.error) }
}

async function addContext($, e, next) {
  const answer = readAnswer(await ask($, e))
  await note($, answer.refusal ? [answer.refusal, ...answer.notes] : answer.notes)
  const below = await next(e)
  return answer.context.length ? { ...below, additionalContext: [...(below?.additionalContext ?? []), ...answer.context] } : below
}

async function goOn($, e, next) {
  if (!next.called) await note($, [`hook service: no hook of ${e.hook_event_name} ran: ${String(next.error?.message ?? next.error).slice(0, 200)}`])
  return next(e)
}

export const register = on => {
  on('session.start', async ($, e, next) => {
    // loaded.mjs, a SessionStart command, looks for this file.
    const dir = await serviceDir($)
    await $.fs.write(`${dir}/loaded/${await $.session.id()}`, '').catch(() => undefined)
    if (!(await $.fs.exists(`${dir}/off`))) await startService($)
    return next(e)
  })

  on('tool.call', { tool: 'Workflow' }, judgeTool).catch(refuseTool)
  on('classic.SubagentStart', addContext).catch(goOn)
}
