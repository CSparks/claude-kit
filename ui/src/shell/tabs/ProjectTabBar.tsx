// The project tab bar: pinned and opened projects as folder tabs, and the sticky + Project button.
// Each tab shows its project's colour, name and review count, a pin (keeps the tab after a refresh) and a close.
// On a phone CSS hides the bar and the PhoneSwitcher takes over.

import { useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { IconClose, IconPin, IconPlus } from '../icons';
import { hueStyle } from './hueStyle';
import { ProjectPicker } from './ProjectPicker';
import { useTabs, type ProjectTab } from './TabsProvider';
import { useKeepTabInView } from './useKeepTabInView';
import './ProjectTabBar.css';

const tabClass = (t: ProjectTab) => `ptab${t.active ? ' active' : ''}${t.pinned ? ' pinned' : ' loose'}`;
const pinTitle = (t: ProjectTab) => (t.pinned ? 'Pinned: comes back after a refresh. Click to unpin' : 'Pin: bring this tab back after a refresh');

export function ProjectTabBar() {
  const { tabs, close, togglePin } = useTabs();
  const [picking, setPicking] = useState(false);
  const bar = useRef<HTMLElement>(null);
  const add = useRef<HTMLButtonElement>(null);
  useKeepTabInView(bar, `${tabs.map((t) => `${t.key}:${t.label}:${t.reviewCount}:${t.active}`).join('|')}`);

  return (
    <>
      <nav className="pbar" ref={bar} aria-label="Open projects">
        {tabs.map((t) => (
          <div key={t.key} className={tabClass(t)} style={hueStyle(t.key)}>
            <Link className="lnk" to={`/p/${t.key}`} aria-current={t.active ? 'page' : undefined}>
              <span className="dot" />
              <span className="nm">{t.label}</span>
              {t.reviewCount > 0 && <b className="badge">{t.reviewCount}</b>}
            </Link>
            <button type="button" className="px" aria-pressed={t.pinned} aria-label={`${t.pinned ? 'Unpin' : 'Pin'} ${t.label}`} title={pinTitle(t)} onClick={() => togglePin(t.key)}>
              <IconPin on={t.pinned} />
            </button>
            <button type="button" className="cx" aria-label={`Close ${t.label}`} title={`Close tab${t.pinned ? ' (a pinned tab returns after a refresh)' : ''}`} onClick={() => close(t.key)}>
              <IconClose />
            </button>
          </div>
        ))}
        <button type="button" className={picking ? 'padd on' : 'padd'} ref={add} aria-haspopup="dialog" aria-expanded={picking} onClick={() => setPicking((v) => !v)}>
          <IconPlus />
          <span>Project</span>
        </button>
      </nav>
      <div className="pickwrap">{picking && <ProjectPicker anchor={add} onClose={() => setPicking(false)} />}</div>
    </>
  );
}
