import type { HTMLAttributes, InputHTMLAttributes, ReactNode } from 'react';
import { Check, Search } from 'lucide-react';

export type VerdictTone = 'supported' | 'disputed' | 'contradicted' | 'unverified' | 'live' | 'accent';

export function VerdictChip({ tone, children }: { tone: VerdictTone; children?: ReactNode }) {
  return <span className="ui-chip verdict-chip" data-tone={tone}>
    <span className="verdict-dot" aria-hidden="true" />
    {children ?? tone.charAt(0).toUpperCase() + tone.slice(1)}
  </span>;
}

export function Tag({ outline, className = '', ...props }: HTMLAttributes<HTMLSpanElement> & { outline?: boolean }) {
  return <span className={`ui-tag ${outline ? 'outline-tag' : ''} ${className}`} {...props} />;
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd>{children}</kbd>;
}

type CheckProps = Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'onChange' | 'size'> & {
  label: string;
  onChange: (checked: boolean) => void;
  hideLabel?: boolean;
};

function CheckControl({ kind, label, onChange, hideLabel, ...props }: CheckProps & { kind: 'toggle' | 'checkbox' }) {
  return <label className={`ui-check ui-${kind}`}>
    <input {...props} type="checkbox" role={kind === 'toggle' ? 'switch' : undefined}
      aria-label={label} onChange={event => onChange(event.currentTarget.checked)} />
    <span aria-hidden="true">{kind === 'checkbox' && <Check />}</span>
    {!hideLabel && label}
  </label>;
}

export function Toggle(props: CheckProps) { return <CheckControl kind="toggle" {...props} />; }
export function Checkbox(props: CheckProps) { return <CheckControl kind="checkbox" {...props} />; }

export function SearchInput({ placeholder = 'Search', ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return <label className="ui-search"><Search aria-hidden="true" />
    <input type="search" aria-label={placeholder} placeholder={placeholder} {...props} />
  </label>;
}
