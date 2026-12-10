// One Home panel: a project's waiting items. The head shows the project's hue dot, its name (a link to the project tab) and the
// item count; the newest GROUP_PREVIEW items show, "Show all N" lists the rest. A review item opens its ticket. A panel that
// starts closed shows only its head until clicked.

import { useState } from 'react';
import { Link } from 'react-router-dom';
import { keyFromId } from '../../lib/ids';
import { hueStyle } from '../../shell/tabs/hueStyle';
import type { WaitingGroup, WaitingItem } from '../../types';

const GROUP_PREVIEW = 3;

function Row({ item }: { item: WaitingItem }) {
  const meta = (
    <span className="mt">
      <span className={`kind ${item.kind}`}>{item.kind}</span>
      {item.kind === 'review' && item.id && <span className="tid">{item.id}</span>}
    </span>
  );
  if (item.kind === 'review' && item.id) {
    return (
      <Link className="row" to={`/p/${keyFromId(item.id)}/t/${item.id}`}>
        {meta}
        <span className="tt">{item.title ?? item.text}</span>
      </Link>
    );
  }
  return (
    <div className="row">
      {meta}
      <span className="tt">{item.text}</span>
    </div>
  );
}

export function HomePanel({ group, projectKey, startOpen }: { group: WaitingGroup; projectKey: string; startOpen: boolean }) {
  const [open, setOpen] = useState(startOpen);
  const [all, setAll] = useState(false);
  const shown = all ? group.items : group.items.slice(0, GROUP_PREVIEW);
  return (
    <section id={`waiting-${group.project}`} className={open ? 'panel' : 'panel shut'} style={hueStyle(projectKey)}>
      <div className="ph">
        <button type="button" className="fold" aria-expanded={open} aria-label={`${open ? 'Close' : 'Open'} ${group.label}`} onClick={() => setOpen(!open)}>
          {open ? '▾' : '▸'}
        </button>
        <h2>
          <i className="dot" />
          <Link to={`/p/${projectKey}`}>{group.label}</Link>
        </h2>
        <span className="n">{group.items.length}</span>
      </div>
      {open && (
        <>
          <div className="list">
            {shown.map((item, i) => <Row key={i} item={item} />)}
          </div>
          {group.items.length > GROUP_PREVIEW && (
            <button type="button" className="showall" onClick={() => setAll(!all)}>
              {all ? `Show the newest ${GROUP_PREVIEW}` : `Show all ${group.items.length}`}
            </button>
          )}
        </>
      )}
    </section>
  );
}
