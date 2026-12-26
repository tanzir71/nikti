import type { CellValue, SkillDataset } from '@contracts/index';

interface DatasetTableProps {
  dataset: SkillDataset;
  onEvidence?: (cardId: string) => void;
}

export function DatasetTable({ dataset, onEvidence }: DatasetTableProps) {
  return (
    <div className="thread-dataset-wrap">
      <table className="thread-dataset-table">
        <thead><tr>{dataset.columns.map((column) => <th key={column.id}>{column.label}</th>)}</tr></thead>
        <tbody>
          {dataset.rows.map((row, rowIndex) => (
            <tr key={rowIndex}>
              {dataset.columns.map((column, columnIndex) => (
                <td key={`${rowIndex}:${column.id}`}><DatasetCell cell={row[columnIndex]} onEvidence={onEvidence} /></td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {dataset.gaps.length > 0 && (
        <div className="thread-dataset-gaps">
          <strong>Open data gaps</strong>
          {dataset.gaps.map((gap) => <span key={`${gap.key}:${gap.reason}`}>{gap.key} · {gap.reason}</span>)}
        </div>
      )}
    </div>
  );
}

function DatasetCell({ cell, onEvidence }: { cell: CellValue | undefined; onEvidence?: (cardId: string) => void }) {
  if (!cell) return <span className="missing">Missing · row is shorter than its schema</span>;
  if (cell.kind === 'exact') {
    return cell.cardId && onEvidence
      ? <button type="button" className="citation-button" onClick={() => onEvidence(cell.cardId!)}>{cell.value}</button>
      : <>{cell.value}</>;
  }
  if (cell.kind === 'derived') return <span title={cell.expression}>{cell.value}</span>;
  if (cell.kind === 'missing') return <span className="missing" title={cell.reason}>Missing · {cell.reason}</span>;
  return <>{cell.value}</>;
}
