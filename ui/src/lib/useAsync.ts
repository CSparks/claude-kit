// One place for the load → { data | error | loading } lifecycle every page repeats. `deps` drive a
// re-fetch (e.g. the route :key/:id); `reload` bumps a nonce to re-run on demand (after a
// comment/status write). The alive guard drops a stale run's result when deps change mid-flight,
// so a fast navigation never lands the wrong ticket's data. A failed load is shown as an error and
// tried again by itself every RETRY_MS, keeping what was already on screen; it never sits on "loading".

import { useCallback, useEffect, useRef, useState } from 'react';

const RETRY_MS = 3000;

interface AsyncState<T> {
  data: T | null;
  loading: boolean;
  error: string | null;
  reload: () => void;
}

export function useAsync<T>(fn: () => Promise<T>, deps: unknown[]): AsyncState<T> {
  const [data, setData] = useState<T | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const retrying = useRef(false);

  // fn is a fresh closure each render; bind it to the caller-declared deps so the effect re-runs
  // only when they (or a reload) change.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const run = useCallback(fn, deps);

  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    if (!retrying.current) {
      setLoading(true);
      setError(null);
    }
    retrying.current = false;
    run()
      .then((d) => { if (alive) { setData(d); setError(null); } })
      .catch((e) => {
        if (!alive) return;
        setError(e instanceof Error ? e.message : 'request failed');
        timer = setTimeout(() => { retrying.current = true; setNonce((n) => n + 1); }, RETRY_MS);
      })
      .finally(() => { if (alive) setLoading(false); });
    return () => { alive = false; if (timer) clearTimeout(timer); };
  }, [run, nonce]);

  const reload = useCallback(() => setNonce((n) => n + 1), []);
  return { data, loading, error, reload };
}
