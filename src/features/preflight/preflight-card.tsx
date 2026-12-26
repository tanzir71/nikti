import { ArrowRight, Boxes, Check, CircleAlert, CircleDashed, Database, Download, FileSearch, GitBranch, RotateCcw, ShieldCheck } from 'lucide-react';
import type { PersistedRun, PreflightSummary, ThreadSummary } from '@contracts/index';

export function PreflightCard({
  thread,
  preflight,
  run,
  onRunPreflight,
  onSync,
  onRunDetection,
  onReplayPinned,
  preflightRunning,
  syncRunning,
  syncNotice,
  detectionRunning,
  replayRunning,
}: {
  thread: ThreadSummary;
  preflight: PreflightSummary | null;
  run: PersistedRun | null;
  onRunPreflight: () => void;
  onSync: () => void;
  onRunDetection: () => void;
  onReplayPinned: () => void;
  preflightRunning: boolean;
  syncRunning: boolean;
  syncNotice: string | null;
  detectionRunning: boolean;
  replayRunning: boolean;
}) {
  const measured = preflight !== null;
  const detectStatus = run?.steps.find((step) => step.kind === 'detect')?.status;
  const reviewed = run?.steps.some(
    (step) => step.kind === 'review' && step.status === 'completed',
  );
  return (
    <section className="panel preflight-panel" aria-labelledby="preflight-title">
      <div className="panel-header">
        <div>
          <span className="eyebrow">Preflight</span>
          <h2 id="preflight-title">Establish what can be checked</h2>
        </div>
        <span className={`phase-pill${measured ? ' complete' : ''}`}>
          {measured ? <Check /> : <CircleDashed />}
          {measured ? 'Measured' : 'Awaiting run'}
        </span>
      </div>
      <div className="preflight-scope">
        <Boxes />
        <div>
          <strong>{thread.scope}</strong>
          <span>{thread.period ?? 'Current available period'}</span>
        </div>
      </div>
      <div className="preflight-grid">
        <PreflightMetric
          icon={<Database />}
          label="Indexed entities"
          value={measured ? `${preflight.indexedEntities} / ${preflight.portfolioEntities}` : 'Not measured'}
        />
        <PreflightMetric
          icon={<FileSearch />}
          label="Missing filings"
          value={measured ? String(preflight.missingFilings.length) : 'Not measured'}
        />
        <PreflightMetric
          icon={<GitBranch />}
          label="Graph edges"
          value={measured ? String(preflight.graphEdges) : 'Not measured'}
        />
        <PreflightMetric
          icon={<ShieldCheck />}
          label="Financial facts"
          value={measured ? String(preflight.factRecords) : 'Not measured'}
        />
      </div>
      {measured && preflight.warnings.length > 0 && (
        <div className="preflight-warnings" role="status">
          {preflight.warnings.map((warning) => (
            <span key={warning}><CircleAlert /> {warning}</span>
          ))}
        </div>
      )}
      {syncNotice && (
        <div className="sync-notice" role="status">
          <Download /> <span>Source sync · {syncNotice}</span>
        </div>
      )}
      <div className="panel-footer">
        <p>
          {measured
            ? `Measured locally against backend data as of ${preflight.backendAsOf}.`
            : 'Preflight reads metadata only. It does not invoke a model or generate findings.'}
        </p>
        <div className="button-row">
          <button
            className="secondary-button"
            type="button"
            onClick={onSync}
            disabled={syncRunning || preflightRunning || detectionRunning}
          >
            <Download /> {syncRunning ? 'Syncing…' : 'Sync sources'}
          </button>
          {measured && (
            <button
              className="secondary-button"
              type="button"
              onClick={onRunPreflight}
              disabled={syncRunning || preflightRunning || detectionRunning}
            >
              Measure again
            </button>
          )}
          {reviewed && (
            <button
              className="secondary-button"
              type="button"
              onClick={onReplayPinned}
              disabled={syncRunning || preflightRunning || detectionRunning || replayRunning}
            >
              <RotateCcw /> {replayRunning ? 'Replaying…' : 'Replay pinned snapshot'}
            </button>
          )}
          <button
            className="primary-button"
            type="button"
            onClick={measured ? onRunDetection : onRunPreflight}
            disabled={
              preflightRunning ||
              syncRunning ||
              detectionRunning ||
              reviewed ||
              (measured && detectStatus !== 'queued')
            }
          >
            {syncRunning
              ? 'Syncing sources…'
              : preflightRunning
              ? 'Measuring…'
              : detectionRunning
                ? 'Running detection…'
                : reviewed
                  ? 'Ready for review'
                  : measured
                    ? 'Run detection'
                    : 'Run preflight'}
            {!syncRunning && !preflightRunning && !detectionRunning && !reviewed && <ArrowRight />}
          </button>
        </div>
      </div>
    </section>
  );
}

export function PreflightMetric({
  icon,
  label,
  value,
}: {
  icon: React.ReactNode;
  label: string;
  value: string;
}) {
  return (
    <div className="preflight-metric">
      <span className="metric-icon">{icon}</span>
      <div>
        <span>{label}</span>
        <strong>{value}</strong>
      </div>
    </div>
  );
}
