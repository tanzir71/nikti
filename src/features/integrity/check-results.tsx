import type { CheckResult, DataLayer } from '@contracts/index';
import { CitationEvidence } from '@/features/evidence/citation-evidence';

interface CheckResultsProps { results: CheckResult[]; layer: DataLayer }
export function CheckResults({ results, layer }: CheckResultsProps) {
  if (!results.length) return <p>No check results loaded. Run a suite to examine the current snapshot.</p>;
  return <div className="integrity-table-scroll"><table className="terminal-result-table">
    <thead><tr><th>Family / check</th><th>Subject</th><th>Verdict</th><th>Observed</th><th>Expected</th><th>Delta</th><th>Evidence / gap</th></tr></thead>
    <tbody>{results.map((result, index) => <tr key={`${result.checkId}:${index}`}>
      <td>{result.family.replaceAll('_', ' ')}<small>{result.checkId}</small></td>
      <td>{result.subject.label}</td><td data-verdict={result.verdict}>{result.verdict.replaceAll('_', ' ')}</td>
      <td>{result.observed ?? '—'}</td><td>{result.expected ?? '—'}</td><td>{result.delta ?? '—'}</td>
      <td className="integrity-evidence-cell">{result.notCheckedReason}{!result.citations.length && !result.notCheckedReason && 'No source citation for this structural check'}{result.citations.map((citation, i) => <CitationEvidence key={`${citation.documentId}:${i}`} citation={citation} layer={layer} />)}</td>
    </tr>)}</tbody>
  </table></div>;
}
