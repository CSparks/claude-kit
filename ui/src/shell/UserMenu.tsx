// The user menu in the top bar: the signed-in alias (from /api/me) as the chip, and in the menu who is signed in
// and the theme choice (Light, Dark or System).

import { useIdentity } from '../lib/identity';
import { useTheme } from '../lib/useTheme';
import type { ThemeChoice } from '../lib/theme';
import { Dropdown } from '../components/nav/Dropdown';

const CHOICES: { value: ThemeChoice; label: string }[] = [
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
  { value: 'system', label: 'System' },
];

export function UserMenu() {
  const { alias, loading } = useIdentity();
  const { choice, setChoice } = useTheme();
  const chip = (
    <span className="me">
      <b>{alias.charAt(0).toUpperCase()}</b>
      <span className="who">{alias}</span>
    </span>
  );
  return (
    <Dropdown label={chip} ariaLabel="User menu" align="right">
      {() => (
        <div className="settings-menu user-menu">
          <div className="settings-row">
            <span className="settings-label">Signed in as</span>
            <span className="settings-value">{loading ? '…' : alias}</span>
          </div>
          <div className="theme-group" role="radiogroup" aria-label="Theme">
            <span className="settings-label">Theme</span>
            {CHOICES.map(({ value, label }) => (
              <label key={value} className="theme-option">
                <input type="radio" name="theme" value={value} checked={choice === value} onChange={() => setChoice(value)} />
                {label}
              </label>
            ))}
          </div>
        </div>
      )}
    </Dropdown>
  );
}
