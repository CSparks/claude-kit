// Types for the plain-JS theme choice helpers (theme.mjs).

export type ThemeChoice = 'light' | 'dark' | 'system';
export declare const THEME_KEY: 'kit:theme';
export declare function parseThemeChoice(raw: unknown): ThemeChoice;
export declare function resolveTheme(choice: ThemeChoice, prefersDark: boolean): 'light' | 'dark';
