// The one-line summary above the panels: how many tickets are open, a thin bar of the lanes (only Waiting on you is
// colored) and the in-progress and to-do counts.

interface Props {
  open: number;
  review: number;
  doing: number;
  todo: number;
}

export function SummaryLine({ open, review, doing, todo }: Props) {
  return (
    <div className="band">
      <span className="open"><b>{open}</b> open</span>
      <div className="pipe" aria-hidden="true">
        <i className="s-doing" style={{ flex: doing }} />
        <i className="s-review" style={{ flex: review }} />
        <i className="s-todo" style={{ flex: todo }} />
      </div>
      <span className="legend">{doing} in progress · {todo} to do</span>
    </div>
  );
}
