import { type ReactNode } from 'react';
import { AudioLines, Bell, ChevronDown } from 'lucide-react';
import { Button, IconButton } from '@/ui';

export function TopBar({
  title,
  meta,
  children,
  titleMenu,
  menuLabel = 'Thread actions',
  status,
  onActivity,
  notices,
}: {
  title: string;
  meta: string;
  children?: ReactNode;
  titleMenu?: ReactNode;
  menuLabel?: string;
  status?: ReactNode;
  onActivity: () => void;
  notices: number;
}) {
  return (
    <header className="top-bar">
      {titleMenu ? (
        <details
          className="title-menu"
          onKeyDown={e => {
            if (e.key === 'Escape') {
              e.currentTarget.open = false;
              e.currentTarget.querySelector('summary')?.focus();
            }
          }}
          onBlur={e => {
            if (!e.currentTarget.contains(e.relatedTarget))
              e.currentTarget.open = false;
          }}
        >
          <summary title={title} aria-label={title + ' · ' + menuLabel}>
            <h1 dir="auto">{title}</h1>
            <ChevronDown />
          </summary>
          <div
            onClick={e => {
              const menu = e.currentTarget.closest('details');
              if (menu) menu.open = false;
            }}
          >
            {titleMenu}
          </div>
        </details>
      ) : (
        <h1 title={title} dir="auto">
          {title}
        </h1>
      )}
      {status && <div className="top-status">{status}</div>}
      <span className="type-mono-meta">{meta}</span>
      <div className="top-actions">
        {children}
        <div className="pilot-button">
          <Button
            title="Open Pilot with Ctrl J. Hold to dictate when voice is enabled."
            onClick={() => window.dispatchEvent(new Event('pilot-toggle'))}
          >
            <AudioLines />
            Pilot<kbd>Ctrl J</kbd>
          </Button>
        </div>
        <IconButton
          className="notification-button"
          label="Notifications"
          onClick={onActivity}
        >
          <Bell />
          {notices > 0 && <span />}
        </IconButton>
      </div>
    </header>
  );
}
