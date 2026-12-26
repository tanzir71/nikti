import { appEvent } from '@/brand';
import type { ActionOutcome, FollowUp, NextAction, Surface } from '@contracts/index';
import {
  BellRing,
  ChartColumn,
  Compass,
  FileText,
  LockOpen,
  Scale,
  ShieldCheck,
  TrendingUp,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';

import { isDesktopRuntime, recordFollowUpEvent, runFollowUp } from '@/lib/ipc';

interface FollowUpBarProps {
  threadId: string;
  anchorId: string;
  followUps: FollowUp[];
  latest: boolean;
  onRun?: (followUp: FollowUp) => Promise<void> | void;
}

const categoryIcon = {
  produce: FileText,
  deepen: TrendingUp,
  compare: Scale,
  verify: ShieldCheck,
  visualize: ChartColumn,
  monitor: BellRing,
  unblock: LockOpen,
  explore: Compass,
} as const;

export function FollowUpBar({ threadId, anchorId, followUps, latest, onRun }: FollowUpBarProps) {
  const [busyId, setBusyId] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const primary = followUps.slice(0, 4);
  const more = followUps.slice(4);

  useEffect(() => {
    if (!latest || !isDesktopRuntime()) return;
    for (const followUp of followUps) {
      void recordFollowUpEvent(followUp.id, 'shown', threadId).catch(() => undefined);
    }
  }, [followUps, latest, threadId]);

  const run = useCallback(async (followUp: FollowUp) => {
    if (busyId || followUp.readiness.state === 'needs_model') return;
    setBusyId(followUp.id);
    setNotice(null);
    try {
      if (onRun) {
        await onRun(followUp);
      } else {
        const outcome = await runFollowUp(threadId, followUp.id);
        dispatchOutcome(outcome, threadId, followUp);
        if (outcome.kind === 'unavailable') setNotice(outcome.message);
      }
    } catch (error) {
      setNotice(error instanceof Error ? error.message : String(error));
    } finally {
      setBusyId(null);
    }
  }, [busyId, onRun, threadId]);

  useEffect(() => {
    if (!latest) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
      const index = Number(event.key) - 1;
      const followUp = primary[index];
      if (!followUp) return;
      event.preventDefault();
      void run(followUp);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [latest, primary, run]);

  const renderedPrimary = useMemo(
    () => primary.map((followUp, index) => (
      <FollowUpChip
        key={followUp.id}
        followUp={followUp}
        shortcut={index + 1}
        primary={index === 0}
        busy={busyId === followUp.id}
        onRun={() => void run(followUp)}
      />
    )),
    [busyId, primary, run],
  );

  if (followUps.length === 0) return null;
  if (!latest) {
    return (
      <details className="follow-up-bar collapsed">
        <summary>Next steps ({followUps.length})</summary>
        <div role="group" aria-label="Next steps">{renderedPrimary}</div>
      </details>
    );
  }
  return (
    <section className="follow-up-bar" data-anchor-id={anchorId}>
      <span className="follow-up-label">Next steps</span>
      <div className="follow-up-row" role="group" aria-label="Next steps">
        {renderedPrimary}
        {more.length > 0 && (
          <details className="follow-up-more">
            <summary>{more.length} more</summary>
            <div>{more.map((followUp) => (
              <FollowUpChip
                key={followUp.id}
                followUp={followUp}
                busy={busyId === followUp.id}
                onRun={() => void run(followUp)}
              />
            ))}</div>
          </details>
        )}
      </div>
      {notice && <small className="follow-up-notice" role="status">{notice}</small>}
    </section>
  );
}

function FollowUpChip({ followUp, shortcut, primary = false, busy, onRun }: {
  followUp: FollowUp;
  shortcut?: number;
  primary?: boolean;
  busy: boolean;
  onRun: () => void;
}) {
  const Icon = categoryIcon[followUp.category];
  const needs = followUp.readiness.state === 'unlockable' ? followUp.readiness.needs : null;
  const modelOnly = followUp.readiness.state === 'needs_model';
  const accessible = `${followUp.label}${needs ? `, needs: ${needs}` : modelOnly ? ', needs the model' : ''}`;
  const cost = costLabel(followUp.cost);
  return (
    <button
      type="button"
      className={`follow-up-chip${primary ? ' primary' : ''}${needs ? ' unlockable' : ''}${modelOnly ? ' needs-model' : ''}`}
      aria-label={accessible}
      title={`${followUp.detail} · ${cost}${modelOnly ? ' · Needs a model. Configure one in Model settings.' : ''}`}
      disabled={busy || modelOnly}
      onClick={onRun}
    >
      <Icon aria-hidden="true" />
      <span>{busy ? 'Opening…' : followUp.label}</span>
      {needs && <small><i />{needs}</small>}
      {shortcut && <kbd>Alt+{shortcut}</kbd>}
    </button>
  );
}

function costLabel(cost: FollowUp['cost']) {
  if (cost === 'instant') return 'Instant';
  if (cost === 'local') return 'Local';
  if (cost === 'network') return 'Fetches public data';
  return 'Uses the model';
}

export function dispatchOutcome(outcome: ActionOutcome, threadId: string, followUp: FollowUp) {
  if (
    outcome.kind === 'navigate'
    && outcome.surface.kind === 'peer_picker'
    && followUp.readiness.state === 'unlockable'
  ) {
    window.dispatchEvent(new CustomEvent(appEvent('open-peer-picker'), {
      detail: {
        threadId,
        entityId: outcome.surface.entityId,
        action: followUp.action,
        label: followUp.label,
      },
    }));
  } else if (outcome.kind === 'navigate') dispatchSurface(outcome.surface);
  else if (outcome.kind === 'next') dispatchNext(outcome.action, followUp);
  else if (outcome.kind === 'plan_to_confirm') {
    window.dispatchEvent(new CustomEvent(appEvent('follow-up-plan'), { detail: outcome.plan }));
  } else if (outcome.kind !== 'unavailable') {
    window.dispatchEvent(new CustomEvent(appEvent('follow-up-complete'), { detail: { threadId, outcome } }));
  }
}

function dispatchSurface(surface: Surface) {
  if (surface.kind === 'evidence') {
    window.dispatchEvent(new CustomEvent(appEvent('open-evidence'), { detail: surface.cardId }));
  } else if (surface.kind === 'coverage') {
    window.dispatchEvent(new Event(appEvent('open-coverage')));
  } else if (surface.kind === 'sources') {
    window.dispatchEvent(new Event(appEvent('open-sources')));
  } else if (surface.kind === 'catalogue') {
    window.dispatchEvent(new Event(appEvent('open-catalogue')));
  } else if (surface.kind === 'paste_table') {
    window.dispatchEvent(new Event(appEvent('open-paste-table')));
  } else {
    window.dispatchEvent(new CustomEvent(appEvent('guided-surface'), { detail: surface }));
  }
}

function dispatchNext(action: NextAction, followUp: FollowUp) {
  if (action.action === 'attach_filing' || action.action === 'import_workbook') {
    window.dispatchEvent(new Event(appEvent('open-attachment')));
  } else if (action.action === 'enable_source') {
    window.dispatchEvent(new Event(appEvent('open-sources')));
  } else if (action.action === 'run_skill') {
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: `/${action.skillId} ` }));
  } else if (action.action === 'rephrase') {
    window.dispatchEvent(new CustomEvent(appEvent('open-clarify'), { detail: { suggestion: action.suggestion } }));
  } else if (action.action === 'confirm_entity' && action.candidates[0]) {
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: `Show available evidence for ${action.candidates[0].name}.` }));
  } else {
    const concept = followUp.label.replace(/^Ask (?:as |about )?/iu, '').replace(/ general(?:ly)?$/iu, '').trim();
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: concept && concept !== 'a general question' ? `Explain ${concept} in general terms.` : 'Explain the current thread subject in general terms.' }));
  }
}
