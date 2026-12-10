// The phone project switcher: one button naming the current project, and a sheet of the open projects (pin and close
// at 44px) over a find box for the projects not open. CSS shows it up to 640px, where the tab bar is hidden.
// Pin and close keep the sheet open; choosing a project closes it.

import { useRef, useState } from 'react';
import { Link } from 'react-router-dom';
import { IconChevron, IconClose, IconPin } from '../icons';
import { hueStyle, NO_HUE } from './hueStyle';
import { ProjectChoices } from './ProjectChoices';
import { useDismiss } from './useDismiss';
import { useTabs, type ProjectTab } from './TabsProvider';
import './PhoneSwitcher.css';

const NONE_CHOSEN = 'Choose a project';

function SheetRow({ tab, onChoose }: { tab: ProjectTab; onChoose: () => void }) {
  const { close, togglePin } = useTabs();
  return (
    <div className={tab.active ? 'srow active' : 'srow'} style={hueStyle(tab.key)}>
      <Link className="slink" to={`/p/${tab.key}`} onClick={onChoose}>
        <span className="dot" />
        <span className={tab.pinned ? 'nm' : 'nm loose'}>{tab.label}</span>
        {tab.reviewCount > 0 && <b className="badge">{tab.reviewCount}</b>}
      </Link>
      <button type="button" className="px" aria-pressed={tab.pinned} aria-label={`${tab.pinned ? 'Unpin' : 'Pin'} ${tab.label}`} onClick={() => togglePin(tab.key)}>
        <IconPin on={tab.pinned} />
      </button>
      <button type="button" className="cx" aria-label={`Close ${tab.label}`} onClick={() => close(tab.key)}>
        <IconClose />
      </button>
    </div>
  );
}

export function PhoneSwitcher() {
  const { tabs, projects, pinnedKeys, activeKey, open } = useTabs();
  const [showing, setShowing] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  useDismiss(() => setShowing(false), [button, sheet]);

  const current = tabs.find((t) => t.active);
  const openKeys = new Set(tabs.map((t) => t.key));
  const choose = (key: string) => { open(key); setShowing(false); };
  return (
    <>
      <div className="pswitch">
        <button type="button" ref={button} className={showing ? 'cur on' : 'cur'} style={activeKey ? hueStyle(activeKey) : NO_HUE} aria-haspopup="dialog" aria-expanded={showing} onClick={() => setShowing((v) => !v)}>
          <span className="dot" />
          <span className="cname">{current ? current.label : NONE_CHOSEN}</span>
          <span className="cnt">{tabs.length} open</span>
          <IconChevron />
        </button>
      </div>
      <div className="pickwrap">
        {showing && (
          <div className="sheet" ref={sheet} role="dialog" aria-label="Projects">
            <div className="sh">Open projects</div>
            {tabs.map((t) => <SheetRow key={t.key} tab={t} onChoose={() => setShowing(false)} />)}
            {tabs.length === 0 && <div className="hint">None open</div>}
            <div className="sh">Add a project</div>
            <ProjectChoices projects={projects.filter((p) => !openKeys.has(p.key))} pinnedKeys={pinnedKeys} onChoose={choose} />
          </div>
        )}
      </div>
    </>
  );
}
