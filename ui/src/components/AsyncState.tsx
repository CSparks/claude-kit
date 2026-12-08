// The shared loading / error views every page shows while useAsync resolves. Keeps the pages
// from each re-implementing a spinner + retry block. A load that takes more than SLOW_MS says what is going on.

import { useEffect, useState } from 'react';

const SLOW_MS = 3000;

export function Loading({ label = 'Loading…' }: { label?: string }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), SLOW_MS);
    return () => clearTimeout(timer);
  }, []);
  return (
    <div className="async-loading" role="status">
      {slow ? 'Still waiting for the server. It is busy reading the project stores. Trying again by itself.' : label}
    </div>
  );
}

export function ErrorState({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div className="async-error" role="alert">
      <p>{message}</p>
      {onRetry && <p>Trying again by itself every few seconds.</p>}
      {onRetry && <button className="btn" onClick={onRetry}>Try now</button>}
    </div>
  );
}
