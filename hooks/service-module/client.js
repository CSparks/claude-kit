// Asks the hook service, or the JavaScript hooks when it does not answer.
//
//   ask($, payload) -> { status, stdout, stderr }    what the event's hook lines would have ended with
//
// It throws only when neither answered; a gate refuses then.

import { opened } from './proof.js'
import { sessionEnv } from './session-env.js'

const DIR_NAME = 'claude-kit-hook-service'
const HTTP_OK = 200
/** Above the longest limit of a hook: the service ends its own checks before this. */
const SERVICE_WAIT_MS = 300_000
const HEALTH_WAIT_MS = 2_000
const FALLBACK_WAIT_MS = 300_000
const START_AGAIN_MS = 60_000

let startedAt = 0

/** The service's folder, as rust/crates/hook-service/src/lease.rs finds it. */
export async function serviceDir($) {
  const named = await $.env.get('CLAUDE_KIT_HOOK_SERVICE_DIR')
  if (named) return named
  const home = (await $.env.get('CLAUDE_HOME')) || `${(await $.env.get('USERPROFILE')) || (await $.env.get('HOME'))}/.claude`
  return `${home}/${DIR_NAME}`
}

/** One proved answer of the service the lease names. */
async function request($, lease, path, { headers = {}, ...options }) {
  const nonce = crypto.randomUUID()
  const { status, text } = await $.http.fetch(`http://127.0.0.1:${lease.port}${path}`, { ...options, headers: { ...headers, 'x-kit-nonce': nonce } })
  if (status !== HTTP_OK) throw new Error(`the hook service answered ${status}`)
  return opened(lease.token, nonce, text)
}

async function askService($, dir, payload) {
  const lease = JSON.parse(await $.fs.read(`${dir}/service.json`))
  // The port may be another program's by now: the token and the event go out once it has proved itself.
  await request($, lease, '/health', { method: 'GET', timeoutMs: HEALTH_WAIT_MS })
  const answer = await request($, lease, `/event/${payload.hook_event_name}`, {
    method: 'POST',
    headers: { 'x-kit-token': lease.token, 'content-type': 'application/json' },
    body: JSON.stringify({ payload, env: await sessionEnv($), cwd: payload.cwd }),
    timeoutMs: SERVICE_WAIT_MS,
  })
  if (!Number.isInteger(answer.status)) throw new Error('the hook service gave no status')
  return answer
}

const script = (root, name) => ['node', `${root}/hooks/service-module/${name}`]

/** Starts the service, unless one answers. */
export async function startService($) {
  startedAt = Date.now()
  await $.process.run(script($.plugin.root, 'start.mjs'), { env: await $.process.hookEnv() }).catch(() => undefined)
}

/** Starts it again when it stopped answering, at most once in a while; a later event reaches it. */
async function startAgain($) {
  if (Date.now() - startedAt >= START_AGAIN_MS) await startService($)
}

async function askFallback($, payload) {
  const ran = await $.process.run(script($.plugin.root, 'fallback.mjs'), {
    stdin: JSON.stringify(payload),
    env: await $.process.hookEnv(),
    timeoutMs: FALLBACK_WAIT_MS,
  })
  return JSON.parse(ran.stdout)
}

export async function ask($, payload) {
  const dir = await serviceDir($)
  if (await $.fs.exists(`${dir}/off`)) return askFallback($, payload)
  try {
    return await askService($, dir, payload)
  } catch {
    // Not awaited: the call is not held up by a start.
    void startAgain($).catch(() => undefined)
    return askFallback($, payload)
  }
}
