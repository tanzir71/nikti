import { Activity, X } from 'lucide-react';

import type { QuickCheckIssue } from './quick-checks';

interface QuickCheckReminderProps {
  issue: QuickCheckIssue;
  busy?: boolean;
  onAction: () => void;
  onDismiss: () => void;
}

export function QuickCheckReminder({ issue, busy = false, onAction, onDismiss }: QuickCheckReminderProps) {
  return (
    <aside className="quick-check-reminder" role="status" aria-label="Quick check reminder">
      <Activity aria-hidden="true" />
      <div>
        <strong>{issue.title}</strong>
        {issue.category === 'storage' ? <details><summary>Saved data is preserved · details</summary><span>{issue.detail}</span></details> : <span>{issue.detail}</span>}
      </div>
      <button className="quiet-button" type="button" onClick={onAction} disabled={busy}>
        {busy ? 'Checking…' : issue.actionLabel}
      </button>
      <button className="quick-check-dismiss" type="button" onClick={onDismiss} aria-label="Dismiss reminder">
        <X />
      </button>
    </aside>
  );
}
