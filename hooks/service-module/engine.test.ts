// The hooks module inside Claude Code's own engine: that the engine raises the events as the module takes them, and reads what the
// module answers. `claude plugin test <plugin folder>` runs it; service-module.test.mjs does so on a copy. The service, the files
// and the session beneath are hooks of the test.

import { expect, mock, test } from 'claude-code/testing'

import { proofOf } from './proof.js'

const LEASE = { pid: 1, port: 4000, token: 'the-token', root: 'here' }
const REFUSED = { status: 2, stdout: '', stderr: 'BLOCKED: by a check' }
const PASSED = { status: 0, stdout: '', stderr: '' }

const said = (hookSpecificOutput: object) => ({ status: 0, stdout: JSON.stringify({ hookSpecificOutput }), stderr: '' })

async function proved(nonce: string, value: unknown) {
  const json = JSON.stringify(value)
  return `${await proofOf(LEASE.token, nonce, json)}\n${json}`
}

/** What stands beneath the module; `got`: the payloads the service was sent, `ran`: the calls that reached the tool. */
function world(on: any, answer: (payload: any) => unknown, lease: unknown = LEASE) {
  const got: any[] = []
  const ran: any[] = []
  const log: string[] = []
  mock.env(on, { CLAUDE_KIT_HOOK_SERVICE_DIR: '/service', CLAUDE_KIT_RUNTIME: '/none' })
  mock.clock(on, { now: 1_000 })
  on('fs.exists', () => ({ value: false }))
  on('fs.stat', () => ({ deny: 'no such file' }))
  on('fs.write', () => ({ value: { isSet: true, version: 1 } }))
  on('fs.remove', () => ({ value: undefined }))
  on('fs.read', (_: any, e: any) => {
    if (e.path.endsWith('service.json') && lease) return { value: JSON.stringify(lease) }
    if (/[\\/]t[\\/]s1[\\/]subagents[\\/]agent-resumed\.meta\.json$/.test(e.path)) return { value: '{"agentType":"worker"}' }
    return { deny: 'no such file' }
  })
  on('process.hookEnv', () => ({ value: {} }))
  on('session.id', () => ({ value: 's1' }))
  on('session.cwd', () => ({ value: '/repo' }))
  on('session.info', () => ({ value: { transcriptPath: '/t/s1.jsonl' } }))
  on('ui.log', (_: any, e: any) => { log.push(e.text); return { value: undefined } })
  on('http.fetch', async (_: any, e: any) => {
    const isEvent = e.url.includes('/event/')
    const payload = isEvent && JSON.parse(e.init.body).payload
    if (isEvent) got.push(payload)
    const text = await proved(e.init.headers['x-kit-nonce'], isEvent ? answer(payload) : { pid: 1 })
    return { value: { status: 200, ok: true, headers: {}, text } }
  })
  on('tool.call', (_: any, e: any) => { ran.push(e); return { result: 'done', text: 'done' } })
  on('classic.PreToolUse', () => ({}))
  return { got, ran, log }
}

const bash = { tool: 'Bash', command: 'ls' } as const

test('a call is judged with the agent it is of', async ($, on) => {
  const { got, ran } = world(on, () => PASSED)
  await $.tool.call({ ...bash })
  await $.tool.call({ ...bash, agentId: 'resumed' })
  await $.tool.call({ ...bash, agentId: 'nobody' })

  expect(got.map(({ agent_id, agent_type }) => [agent_id, agent_type])).toEqual([[undefined, undefined], ['resumed', 'worker'], ['nobody', undefined]])
  expect(got[0]).toEqual({
    session_id: 's1', transcript_path: '/t/s1.jsonl', cwd: '/repo', hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: { command: 'ls' }, tool_use_id: expect.any(String),
  })
  expect(ran.length).toBe(3)
})

test('a refusal denies the call', async ($, on) => {
  const { ran } = world(on, () => REFUSED)
  const answer = await $.tool.call({ ...bash })
  expect(JSON.stringify(answer)).toMatch(/BLOCKED: by a check/)
  expect(ran.length).toBe(0)
})

test('a call without an answer is refused', async ($, on) => {
  const { ran } = world(on, () => PASSED, null)
  const answer = await $.tool.call({ ...bash })
  expect(JSON.stringify(answer)).toMatch(/check-id hook-service/)
  expect(ran.length).toBe(0)
})

test('changed input reaches the tool', async ($, on) => {
  const { ran } = world(on, () => said({ updatedInput: { command: 'wrapped' }, additionalContext: 'c' }))
  await $.tool.call({ ...bash })
  expect(ran.map(e => e.command)).toEqual(['wrapped'])
})

test('a tool no hook is wired to is not sent', async ($, on) => {
  const { got, ran } = world(on, () => REFUSED)
  await $.tool.call({ tool: 'WebFetch', url: 'https://example.com', prompt: 'x' })
  expect([got.length, ran.length]).toEqual([0, 1])
})

test('the other events carry their answers', async ($, on) => {
  const { got } = world(on, payload => (payload.hook_event_name === 'Stop' ? REFUSED : said({ additionalContext: 'c' })))
  for (const event of ['SubagentStart', 'PostToolUse', 'PostToolUseFailure', 'Stop']) on(`classic.${event}`, () => ({}))
  const call = { tool_name: 'Bash', tool_input: {}, tool_use_id: 't1' }
  const raise = $.classic as any
  expect(await raise.SubagentStart({ agent_id: 'told', agent_type: 'Explore' })).toEqual({ additionalContext: ['c'] })
  expect(await raise.PostToolUse({ ...call, tool_response: {} })).toEqual({ additionalContext: ['c'] })
  expect(await raise.PostToolUseFailure({ ...call, error: 'x' })).toEqual({ additionalContext: ['c'] })
  expect(await raise.PostToolUseFailure({ ...call, tool_name: 'Read', error: 'x' })).toEqual({})
  expect(await raise.Stop({ stop_hook_active: false })).toEqual({ block: 'BLOCKED: by a check' })
  expect(got.map(payload => payload.hook_event_name)).toEqual(['SubagentStart', 'PostToolUse', 'PostToolUseFailure', 'Stop'])

  await $.tool.call({ ...bash, agentId: 'told' })
  expect(got.at(-1).agent_type).toBe('Explore')
})

test('a Stop without an answer ends the turn and is told', async ($, on) => {
  const { log } = world(on, () => PASSED, null)
  on('classic.Stop', () => ({}))
  expect(await $.classic.Stop({ stop_hook_active: false } as any)).toEqual({})
  expect(log.join()).toMatch(/no hook of this Stop event ran/)
})
