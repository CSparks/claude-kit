// The colour theme. The stored choice is light, dark or system; system follows the OS preference live.
// An inline script in index.html sets the first data-theme before paint; applyStoredTheme re-applies it
// when the app starts, and useTheme drives the choice from the UI and keeps data-theme on <html> current.

import { useCallback, useEffect, useState } from 'react';
import { THEME_KEY, parseThemeChoice, resolveTheme, type ThemeChoice } from './theme';

const DARK_QUERY = '(prefers-color-scheme: dark)';

function readChoice(): ThemeChoice {
  try {
    return parseThemeChoice(localStorage.getItem(THEME_KEY));
  } catch {
    return 'system';
  }
}

function applyChoice(choice: ThemeChoice): void {
  document.documentElement.dataset.theme = resolveTheme(choice, matchMedia(DARK_QUERY).matches);
}

export function applyStoredTheme(): void {
  applyChoice(readChoice());
}

export function useTheme(): { choice: ThemeChoice; setChoice: (c: ThemeChoice) => void } {
  const [choice, setChoiceState] = useState<ThemeChoice>(readChoice);

  useEffect(() => {
    applyChoice(choice);
    if (choice !== 'system') return;
    const query = matchMedia(DARK_QUERY);
    const onChange = () => applyChoice(choice);
    query.addEventListener('change', onChange);
    return () => query.removeEventListener('change', onChange);
  }, [choice]);

  const setChoice = useCallback((next: ThemeChoice) => {
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch { /* storage may be blocked; the choice still applies to this page */ }
    setChoiceState(next);
  }, []);

  return { choice, setChoice };
}
