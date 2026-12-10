// Runs `reload` whenever one of the named window events fires (for example 'focus', or an app-wide
// *_CHANGED_EVENT), so a count or list shown in the chrome stays current without a manual reload.

import { useEffect } from 'react';

export function useReloadOn(reload: () => void, events: readonly string[]): void {
  useEffect(() => {
    for (const name of events) window.addEventListener(name, reload);
    return () => {
      for (const name of events) window.removeEventListener(name, reload);
    };
  }, [reload, events]);
}
