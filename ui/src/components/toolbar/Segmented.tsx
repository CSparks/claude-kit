// A group of buttons of which one is marked (`on`, `aria-pressed`). A `value` outside the options marks none.

import './Toolbar.css';

export interface SegmentOption {
  value: string;
  label: string;
}

interface Props {
  label: string;
  options: readonly SegmentOption[];
  value: string;
  onChange(value: string): void;
}

export function Segmented({ label, options, value, onChange }: Props) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((option) => (
        <button key={option.value} type="button" className={option.value === value ? 'on' : undefined} aria-pressed={option.value === value} onClick={() => onChange(option.value)}>
          {option.label}
        </button>
      ))}
    </div>
  );
}
