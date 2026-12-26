import { appEvent } from '@/brand';
import type { FetchReport, NextAction } from '@contracts/index';
import { ArrowRight, CircleAlert } from 'lucide-react';
import { setPublicSourceEnabled } from '@/lib/ipc';
import { SourceBadge } from './source-badge';

export function GapCard({ report, evidenceCount = 0 }: { report: FetchReport; evidenceCount?: number }) {
  // Source planning counts standardized claims. The response can also contain
  // raw cached observations that have not been mapped to those models yet.
  if (evidenceCount > 0 && !report.receipts.some(receipt => receipt.status === 'failed' || receipt.status === 'skipped')) return null;
  const hasRows = evidenceCount > 0 || report.receipts.some((receipt) => receipt.rows > 0);
  if (hasRows && report.nextActions.length === 0) return null;
  const receiptBySource = new Map(report.receipts.map((receipt) => [receipt.source, receipt]));
  const sources = Array.from(new Set([...report.frame.sources, ...report.receipts.map((receipt) => receipt.source)]));
  return (
    <section className="gap-card" aria-label="Evidence gap">
      <header><CircleAlert /><div><strong>{evidenceCount > 0 ? 'Additional sources were unavailable' : hasRows ? 'Some evidence is still missing' : 'No supporting rows were returned'}</strong><p>{report.offline ? 'External access was disabled for this request.' : report.receipts.find((receipt) => receipt.message && (evidenceCount === 0 || receipt.status === 'failed' || receipt.status === 'skipped'))?.message ?? 'No matching cached evidence was found. Choose a next step below.'}</p></div></header>
      <div className="gap-sources">{sources.map((source) => <SourceBadge key={source} source={source} status={receiptBySource.get(source)?.status} />)}</div>
      {report.nextActions.length > 0 && <div className="gap-actions">{report.nextActions.slice(0, 5).map((action, index) => <button type="button" key={`${action.action}:${index}`} onClick={() => void runAction(action)}>{actionLabel(action)}<ArrowRight /></button>)}</div>}
    </section>
  );
}

function actionLabel(action: NextAction) {
  if (action.action === 'attach_filing') return 'Attach a filing';
  if (action.action === 'import_workbook') return 'Import a workbook';
  if (action.action === 'enable_source') return `Enable ${action.connectorId}`;
  if (action.action === 'confirm_entity') return 'Confirm the entity';
  if (action.action === 'run_skill') return `Run /${action.skillId}`;
  if (action.action === 'ask_as_general') return 'Ask as a general question';
  return `Try: ${action.suggestion}`;
}

async function runAction(action: NextAction) {
  if (action.action === 'attach_filing' || action.action === 'import_workbook') {
    window.dispatchEvent(new Event(appEvent('open-attachment')));
  } else if (action.action === 'enable_source') {
    await setPublicSourceEnabled(action.connectorId, true);
  } else if (action.action === 'run_skill') {
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: `/${action.skillId} ` }));
  } else if (action.action === 'rephrase') {
    window.dispatchEvent(new CustomEvent(appEvent('open-clarify'), { detail: { suggestion: action.suggestion } }));
  } else if (action.action === 'confirm_entity' && action.candidates[0]) {
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: `Show available evidence for ${action.candidates[0].name}.` }));
  } else {
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: 'Explain the current thread subject in general terms.' }));
  }
}
