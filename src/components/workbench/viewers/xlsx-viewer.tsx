import type { CellValue, SkillDataset } from '@contracts/index';
import { useMemo, useState, type UIEvent } from 'react';

const ROW_HEIGHT = 31;
const VIEWPORT_HEIGHT = 310;
const OVERSCAN = 5;

interface XlsxArtifactViewerProps {
  dataset: SkillDataset;
  onEvidence: (cardId: string) => void;
}

/**
 * XLSX artifacts are rendered from their persisted resolved dataset, never by
 * reparsing workbook bytes. This keeps the preview exact, citation-aware and
 * useful even when Excel is unavailable. The fixed-height row window prevents
 * large extraction matrices from mounting thousands of cells in the WebView.
 */
export function XlsxArtifactViewer({ dataset, onEvidence }: XlsxArtifactViewerProps) {
  const [scrollTop, setScrollTop] = useState(0);
  const rowWindow = useMemo(() => {
    const visible = Math.ceil(VIEWPORT_HEIGHT / ROW_HEIGHT);
    const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
    const end = Math.min(dataset.rows.length, start + visible + OVERSCAN * 2);
    return { start, end };
  }, [dataset.rows.length, scrollTop]);

  function onScroll(event: UIEvent<HTMLDivElement>) {
    setScrollTop(event.currentTarget.scrollTop);
  }

  return (
    <section className="xlsx-artifact-preview" aria-label="Workbook preview">
      <nav className="xlsx-sheet-tabs" aria-label="Workbook sheets">
        <button type="button" className="active">Resolved data</button>
      </nav>
      <div
        className="xlsx-virtual-viewport"
        style={{ height: VIEWPORT_HEIGHT }}
        onScroll={onScroll}
        data-testid="xlsx-virtual-viewport"
      >
        <table className="workbench-data-table" style={{ height: (dataset.rows.length + 1) * ROW_HEIGHT }}>
          <thead><tr>{dataset.columns.map((column) => <th key={column.id}>{column.label}</th>)}</tr></thead>
          <tbody>
            {rowWindow.start > 0 && <tr aria-hidden="true" style={{ height: rowWindow.start * ROW_HEIGHT }}><td colSpan={dataset.columns.length} /></tr>}
            {dataset.rows.slice(rowWindow.start, rowWindow.end).map((row, offset) => (
              <tr key={rowWindow.start + offset} style={{ height: ROW_HEIGHT }}>
                {row.map((cell, columnIndex) => (
                  <td key={columnIndex} className={cell.kind}>
                    <PreviewCell value={cell} onEvidence={onEvidence} />
                  </td>
                ))}
              </tr>
            ))}
            {rowWindow.end < dataset.rows.length && <tr aria-hidden="true" style={{ height: (dataset.rows.length - rowWindow.end) * ROW_HEIGHT }}><td colSpan={dataset.columns.length} /></tr>}
          </tbody>
        </table>
      </div>
      <small>{dataset.rows.length} resolved row{dataset.rows.length === 1 ? '' : 's'}</small>
    </section>
  );
}

function PreviewCell({ value, onEvidence }: { value: CellValue; onEvidence: (cardId: string) => void }) {
  if (value.kind === 'exact') {
    return value.cardId
      ? <button type="button" onClick={() => onEvidence(value.cardId!)}>{value.value}</button>
      : <>{value.value}</>;
  }
  if (value.kind === 'derived') return <span title={value.expression}>{value.value}</span>;
  if (value.kind === 'missing') return <span title={value.reason}>Missing · {value.reason}</span>;
  return <>{value.value}</>;
}
