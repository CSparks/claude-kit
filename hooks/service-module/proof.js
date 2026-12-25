// How the module knows the service (rust/crates/hook-service/src/proof.rs): the text of an answer is `<proof>\n<json>`, the
// proof being the HMAC-SHA256 of `<nonce>\n<json>` under the lease's token. Another program on the port cannot make it.

const BLOCK_BYTES = 64
const INNER = 0x36
const OUTER = 0x5c
const HEX = 16

const bytesOf = text => new TextEncoder().encode(text)
const sha256 = async bytes => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))

function joined(first, second) {
  const both = new Uint8Array(first.length + second.length)
  both.set(first)
  both.set(second, first.length)
  return both
}

async function hmac(key, message) {
  const short = key.length > BLOCK_BYTES ? await sha256(key) : key
  const block = new Uint8Array(BLOCK_BYTES)
  block.set(short)
  const inner = await sha256(joined(block.map(byte => byte ^ INNER), message))
  return sha256(joined(block.map(byte => byte ^ OUTER), inner))
}

const hex = bytes => Array.from(bytes, byte => byte.toString(HEX).padStart(2, '0')).join('')

export async function proofOf(token, nonce, json) {
  return hex(await hmac(bytesOf(token), bytesOf(`${nonce}\n${json}`)))
}

/** The answer `text` holds; throws when the holder of `token` did not write it for this `nonce`. */
export async function opened(token, nonce, text) {
  const end = text.indexOf('\n')
  const json = text.slice(end + 1)
  if (end < 0 || text.slice(0, end) !== (await proofOf(token, nonce, json))) {
    throw new Error('what answers on the port is not the hook service')
  }
  return JSON.parse(json)
}
