import { Check, CircleDashed, Search, X, type LucideIcon } from 'lucide-react';

import type { Verdict } from '@contracts/index';

const VERDICTS: Record<Verdict, { label: string; icon: LucideIcon }> = {
  confirmed: { label: 'Confirmed', icon: Check },
  contradicted: { label: 'Contradicted', icon: X },
  unsupported: { label: 'Unsupported', icon: CircleDashed },
  not_checked: { label: 'Not checked', icon: Search },
};

export function VerdictMark({ verdict }: { verdict: Verdict }) {
  const definition = VERDICTS[verdict];
  const Icon = definition.icon;
  return (
    <span
      className={`verdict-mark ${verdict.replace('_', '-')}`}
      data-verdict={verdict}
      aria-label={`Verdict: ${definition.label}`}
    >
      <Icon aria-hidden="true" data-verdict-icon={verdict} />
      {definition.label}
    </span>
  );
}
