// One Overview panel: a title with its count, the rows (the ones past `cap` are marked for narrow screens), "Nothing here"
// when empty, and a "See all N …" link below 900px once the list is longer than `cap`.

import type { ReactNode } from 'react';
import { Link } from 'react-router-dom';

interface Props<T> {
  area: string;
  title: string;
  items: T[];
  cap: number;
  seeAll: { to: string; noun: string };
  row: (item: T, over: boolean) => ReactNode;
}

export function OverviewPanel<T>({ area, title, items, cap, seeAll, row }: Props<T>) {
  return (
    <section className={`panel ${area}`}>
      <div className="ph">
        <h2>{title}</h2>
        <span className="n">{items.length}</span>
      </div>
      <div className="list">
        {items.length ? items.map((item, i) => row(item, i >= cap)) : <div className="empty">Nothing here</div>}
      </div>
      {items.length > cap && <Link className="rest" to={seeAll.to}>See all {items.length} {seeAll.noun}</Link>}
    </section>
  );
}
