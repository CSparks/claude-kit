// Which agent a tool call is of, and of which type. The PreToolUse event says neither, though a hook judges an agent's call by
// other rules than the main thread's: the `tool.call` around it names the agent, and the agent's own events its type.

const MOST_AGENTS = 1_000

/** The agent of each call under way, undefined for the main thread, by the call's id. */
const underWay = new Map()
const types = new Map()

/** On `tool.call`, around everything the call does. */
export async function keepCaller($, e, next) {
  underWay.set(e.tool_use_id, e.agentId)
  try {
    return await next(e)
  } finally {
    underWay.delete(e.tool_use_id)
  }
}

/** The agent of a call, undefined for the main thread. Throws for a call nothing is known of: it may be either's. */
export function callerOf({ tool_use_id }) {
  if (!underWay.has(tool_use_id)) throw new Error('nothing says which agent makes this call')
  return underWay.get(tool_use_id)
}

/** Keeps the type that an event of an agent names. */
export function hear({ agent_id, agent_type }) {
  if (!agent_id || !agent_type) return
  if (types.size >= MOST_AGENTS) types.clear()
  types.set(agent_id, agent_type)
}

/**
 * The type of an agent. One that no event named, as it was resumed or started before the module loaded, is looked up in the
 * record Claude Code keeps beside its transcript. Undefined when that says nothing: the hooks are told no type then, no guess.
 */
export async function typeOf($, agent_id, sessionTranscript) {
  if (!types.has(agent_id)) {
    const record = `${sessionTranscript.replace(/\.jsonl$/, '')}/subagents/agent-${agent_id}.meta.json`
    const kept = await $.fs.read(record).then(JSON.parse).catch(() => undefined)
    const agentType = kept?.agentType
    if (typeof agentType === 'string') hear({ agent_id, agent_type: agentType })
  }
  return types.get(agent_id)
}
