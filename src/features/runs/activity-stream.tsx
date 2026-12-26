import { Activity, BookOpenCheck, Boxes, ChevronRight, Database, FileCheck2, Keyboard, ListFilter, ShieldCheck, Sparkles } from 'lucide-react';
import type { PersistedRun } from '@contracts/index';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';

export function ActivityStream({ run }: { run: PersistedRun | null }) {
  const definitions = {
    scope: {
      icon: <Boxes />,
      label: 'Scope',
      detail: 'portfolio and analysis period',
    },
    preflight: {
      icon: <Database />,
      label: 'Preflight',
      detail: 'coverage and source availability',
    },
    sync: { icon: <Database />, label: 'Sync', detail: 'source snapshots and fetch gaps' },
    reconcile: { icon: <ShieldCheck />, label: 'Reconcile', detail: 'claims, disagreements, and analyst decisions' },
    detect: {
      icon: <Activity />,
      label: 'Detect',
      detail: 'deterministic portfolio signals',
    },
    check: { icon: <BookOpenCheck />, label: 'Check', detail: 'deterministic checks on saved evidence' },
    rank: {
      icon: <ListFilter />,
      label: 'Rank',
      detail: 'evidence-backed materiality',
    },
    narrate: {
      icon: <Sparkles />,
      label: 'Narrate',
      detail: 'bounded structured explanation',
    },
    self_check: {
      icon: <BookOpenCheck />,
      label: 'Self-check',
      detail: 'claims and citations',
    },
    review: {
      icon: <ShieldCheck />,
      label: 'Review',
      detail: 'analyst disposition',
    },
    export: {
      icon: <FileCheck2 />,
      label: 'Export',
      detail: 'verified report artifacts',
    },
  } satisfies Record<
    PersistedRun['steps'][number]['kind'],
    { icon: React.ReactNode; label: string; detail: string }
  >;
  const steps =
    run?.steps ??
    (Object.keys(definitions) as Array<keyof typeof definitions>).map(
      (kind, ordinal) => ({ kind, ordinal, status: 'queued' as const }),
    );
  return (
    <section className="panel activity-panel" aria-labelledby="activity-title">
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Run activity</span>
          <h2 id="activity-title">Known pipeline</h2>
        </div>
        <button className="text-button" type="button"><Keyboard /> Shortcuts</button>
      </div>
      <div className="activity-steps">
        {steps.map((step, index) => {
          const definition = definitions[step.kind];
          return (
            <div className="activity-step-group" key={'id' in step ? step.id : step.kind}>
            <div className={`activity-step ${step.status}`} key={step.kind}>
              <span className="activity-index">
                {String(step.ordinal + 1).padStart(2, '0')}
              </span>
              <span className="activity-icon">{definition.icon}</span>
              <div>
                <strong>{definition.label}</strong>
                <span>{definition.detail}</span>
              </div>
              <span className="activity-state">
                {stepStatusLabel(step.status)}
              </span>
              <ChevronRight />
            </div>
            {'followUps' in step && run?.threadId && (
              <FollowUpBar
                threadId={run.threadId}
                anchorId={step.id}
                followUps={step.followUps ?? []}
                latest={index === steps.length - 1}
              />
            )}
            </div>
          );
        })}
      </div>
    </section>
  );
}

export function stepStatusLabel(status: PersistedRun['steps'][number]['status']) {
  switch (status) {
    case 'queued':
      return 'Waiting';
    case 'running':
      return 'Running';
    case 'completed':
      return 'Complete';
    case 'failed':
      return 'Failed';
    case 'cancelled':
      return 'Cancelled';
  }
}
