import { useEffect, useState } from 'react';
import type { SavedResearchAnswer } from '@contracts/index';
import { authorizeResearchExport, buildResearchAnswer, isDesktopRuntime } from '@/lib/ipc';
import { ChartView } from '@/features/charts/chart-view';
import { errorMessage } from '@/features/shared/utils';

interface ResearchAnswerCardProps { threadId: string; blockId: string }
export function ResearchAnswerCard({ threadId, blockId }: ResearchAnswerCardProps) {
  const [open, setOpen] = useState(false);
  const [record, setRecord] = useState<SavedResearchAnswer | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!open || !isDesktopRuntime()) return;
    let active = true;
    setRecord(null); setError(null);
    void buildResearchAnswer(threadId, blockId).then((answer) => { if (active) setRecord(answer); }, (error) => { if (active) setError(errorMessage(error)); });
    return () => { active = false; };
  }, [open, threadId, blockId]);
  if (!isDesktopRuntime()) return null;
  const answer = record?.answer;
  return <details className="research-answer" onToggle={(event) => setOpen(event.currentTarget.open)}>
    <summary>Cited research answer</summary>
    {error && <p role="alert">{error}</p>}
    {open && !answer && !error && <p role="status">Assembling the saved evidence…</p>}
    {answer && record && <>
      <p className="chart-methodology">{answer.methodology}</p>
      <p>{answer.integrity.coverage.confirmed} confirmed · {answer.integrity.coverage.contradicted} contradicted · {answer.integrity.coverage.not_checked} not checked · {answer.integrity.disagreements} disagreements · {answer.integrity.staleSources} stale sources</p>
      {record.exportBlockReason && <p role="alert">{record.exportBlockReason}</p>}
      {answer.integrity.blindSpots.map((gap, index) => <p className="source-warning" key={`${gap.detector}:${index}`}>{gap.detector}: {gap.reason}</p>)}
      {answer.chart && answer.chart.draft.kind.type !== 'table' && <ChartView spec={answer.chart} exportMetadata={answer} authorizeExport={record.exportBlockReason ? undefined : () => authorizeResearchExport(record.id, threadId, blockId)} />}
      <details><summary>{answer.cells.length} exact values and their citations</summary><div className="terminal-result-scroll"><table className="terminal-result-table"><thead><tr><th>Cell</th><th>Value</th><th>Unit</th><th>Scale</th><th>Provenance</th><th>Verdict</th><th>Evidence</th></tr></thead><tbody>{answer.cells.map((cell, index) => <tr key={index}><td>{cell.label}</td><td>{cell.value}</td><td>{cell.unit ?? '—'}</td><td>{cell.scale ?? '—'}</td><td>{cell.provenance}</td><td>{cell.verdict.replaceAll('_', ' ')}</td><td>{cell.citations.map((citation, index) => <details key={index}><summary>{citation.documentId} · p{citation.page}</summary><p>{citation.backendRecordId} · {citation.recordAsOf}</p></details>)}</td></tr>)}</tbody></table></div></details>
      {answer.interpretation && <p>{answer.interpretation}</p>}
      <small className="research-fingerprint">{answer.fingerprint.index_snapshot}</small>
    </>}
  </details>;
}
