// Theme choice: the stored value is light, dark or system; system follows the OS preference.

export const THEME_KEY = 'kit:theme';

const CHOICES = ['light', 'dark', 'system'];

export function parseThemeChoice(raw) {
  return CHOICES.includes(raw) ? raw : 'system';
}

export function resolveTheme(choice, prefersDark) {
  if (choice === 'system') return prefersDark ? 'dark' : 'light';
  return choice;
}
