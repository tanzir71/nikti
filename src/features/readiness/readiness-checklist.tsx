import { Check, CircleDashed } from 'lucide-react';
import type { TerminalNextAction } from '@contracts/index';
import { useReadiness } from './readiness-provider';

export type ReadinessAction = TerminalNextAction;
interface ReadinessChecklistProps {
  compact?: boolean;
  onAction: (action: ReadinessAction) => void;
}

export function ReadinessChecklist({ compact = false, onAction }: ReadinessChecklistProps) {
  const { snapshot, error } = useReadiness();
  if (error) return <section className="readiness-checklist" aria-label="Workbench readiness"><p role="status">{error}</p></section>;
  if (!snapshot) return <p className="readiness-loading" role="status">Checking local readiness…</p>;
  const items: { label: string; ready: boolean; detail: string; action: ReadinessAction; button: string }[] = [
    { label: 'Portfolio', ready: (snapshot.entityCount ?? 0) > 0, detail: snapshot.entityCount === null ? 'Portfolio database unavailable' : `${snapshot.entityCount} entities · ${snapshot.factCount ?? 0} facts`, action: 'import_portfolio', button: 'Import portfolio' },
    { label: 'Evidence index', ready: (snapshot.indexedDocumentCount ?? 0) > 0, detail: snapshot.indexedDocumentCount === null ? 'Portfolio database unavailable' : `${snapshot.indexedDocumentCount} indexed documents`, action: 'index_documents', button: 'Index documents' },
    { label: 'Detection review', ready: snapshot.lastCompletedDetectionRun !== null, detail: snapshot.lastCompletedDetectionRun ? 'A detection review has completed' : 'No completed detection review', action: 'run_detection', button: 'Run detection' },
  ];
  return (
    <section className={compact ? 'readiness-checklist compact' : 'readiness-checklist'} aria-label="Workbench readiness">
      <h2>Workbench readiness</h2>
      <ul>{items.map((item) => (
        <li key={item.label}>
          {item.ready ? <Check aria-label="Ready" /> : <CircleDashed aria-label="Needs action" />}
          <div><strong>{item.label}</strong><span>{item.detail}</span></div>
          {!item.ready && <button className="quiet-button" type="button" onClick={() => onAction(item.action)}>{item.button}</button>}
        </li>
      ))}</ul>
      {!snapshot.portfolioDatabase.healthy && <p>Portfolio database unavailable: {snapshot.portfolioDatabase.reason}</p>}
      {(snapshot.unmappedFactCount ?? 0) > 0 && <p>{snapshot.unmappedFactCount} facts are retained in quarantine because their metric, entity, or canonical identity could not be mapped.</p>}
      {!snapshot.referenceDatabase.healthy && <p>Public sources unavailable: {snapshot.referenceDatabase.reason}</p>}
      {snapshot.referenceHttpError && <p>Live public fetches unavailable: {snapshot.referenceHttpError}. Cached reference data remains accessible.</p>}
      {snapshot.referenceDatabase.healthy && !compact && <p>Create a terminal thread and try <code>FX:EUR/USD FA</code>, <code>SEC:AAPL FA</code>, or a <code>LEI:… CP</code> query.</p>}
      {!compact && <>
        <p>Last successful sync: {snapshot.lastSuccessfulSyncAsOf ?? 'Never synced'}.</p>
        <p>Inference: {snapshot.inference.message}</p>
      </>}
    </section>
  );
}
