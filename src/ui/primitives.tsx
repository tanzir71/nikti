import { useEffect, useRef } from 'react';
import type { ButtonHTMLAttributes, HTMLAttributes, ReactNode } from 'react';
import { X } from 'lucide-react';

export function Button({
  className = '',
  variant = 'secondary',
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger' | 'accent';
}) {
  return (
    <button
      type="button"
      data-variant={variant}
      className={`ui-button ${className}`}
      {...props}
    />
  );
}
export function IconButton({
  label,
  className = '',
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      type="button"
      className={`ui-icon-button ${className}`}
      aria-label={label}
      title={label}
      {...props}
    />
  );
}
export function Chip({
  children,
  className = '',
  ...props
}: HTMLAttributes<HTMLSpanElement>) {
  return (
    <span className={`ui-chip ${className}`} {...props}>
      {children}
    </span>
  );
}
export function CitationChip({
  id,
  onClick,
}: {
  id: string;
  onClick?: () => void;
}) {
  return (
    <button className="ui-citation-chip" type="button" onClick={onClick}>
      {id}
    </button>
  );
}
export const Panel = Object.assign(
  function PanelRoot({
    children,
    className = '',
    ...props
  }: HTMLAttributes<HTMLElement>) {
    return (
      <section className={`ui-panel ${className}`} {...props}>
        {children}
      </section>
    );
  },
  {
    Header: ({ children }: { children: ReactNode }) => (
      <header className="ui-panel-header">{children}</header>
    ),
    Body: ({ children }: { children: ReactNode }) => (
      <div className="ui-panel-body">{children}</div>
    ),
    Footer: ({ children }: { children: ReactNode }) => (
      <footer className="ui-panel-footer">{children}</footer>
    ),
  },
);
export function Segment({
  selected,
  children,
  ...props
}: Omit<
  ButtonHTMLAttributes<HTMLButtonElement>,
  'aria-pressed' | 'className'
> & { selected: boolean }) {
  return (
    <button
      type="button"
      className={selected ? 'ui-segment active' : 'ui-segment'}
      aria-pressed={selected}
      {...props}
    >
      {children}
    </button>
  );
}

export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: readonly { value: T; label: string }[];
  onChange: (value: T) => void;
  label: string;
}) {
  return (
    <div className="ui-segmented" role="group" aria-label={label}>
      {options.map(option => (
        <Segment
          key={option.value}
          selected={value === option.value}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </Segment>
      ))}
    </div>
  );
}
export function Dialog({
  title,
  children,
  onClose,
  busy = false,
}: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  busy?: boolean;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    if (dialog?.showModal) dialog.showModal();
    else dialog?.setAttribute('open', '');
    return () => dialog?.close?.();
  }, []);
  return (
    <dialog
      ref={ref}
      className="ui-dialog"
      aria-label={title}
      aria-modal="true"
      onCancel={event => {
        event.preventDefault();
        if (!busy) onClose();
      }}
    >
      <header>
        <h2>{title}</h2>
        <IconButton label="Close" disabled={busy} onClick={onClose}>
          <X />
        </IconButton>
      </header>
      {children}
    </dialog>
  );
}
export function EmptyState({
  title,
  detail,
  action,
}: {
  title: string;
  detail: string;
  action?: ReactNode;
}) {
  return (
    <div className="ui-empty">
      <strong>{title}</strong>
      <p>{detail}</p>
      {action}
    </div>
  );
}
export function ChartFrame({
  title,
  detail,
  children,
}: {
  title: string;
  detail?: string;
  children: ReactNode;
}) {
  return (
    <figure className="ui-chart-frame">
      <figcaption>
        <strong>{title}</strong>
        {detail && <span>{detail}</span>}
      </figcaption>
      {children}
    </figure>
  );
}
export function DataTable({
  columns,
  rows,
}: {
  columns: string[];
  rows: Array<Record<string, ReactNode>>;
}) {
  return (
    <div className="ui-data-table">
      <table>
        <thead>
          <tr>
            {columns.map(column => (
              <th key={column}>{column}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) => (
            <tr key={index}>
              {columns.map(column => (
                <td key={column} dir="auto">
                  {row[column]}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
