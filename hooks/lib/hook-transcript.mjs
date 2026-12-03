// hook-transcript — the session transcript path of the hook payload this process read (lib/stdin.mjs payload()
// records it). Lets a shared message helper ask what the session has already been shown without a payload argument.
//
//   noteTranscript(payload)  records payload.transcript_path ('' when absent)
//   hookTranscript()         -> the recorded path, or ''

let current = '';

export function noteTranscript(p) {
  current = typeof p?.transcript_path === 'string' ? p.transcript_path : '';
}

export const hookTranscript = () => current;
