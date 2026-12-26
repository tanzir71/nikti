import { useMemo, useRef, useState } from 'react';
import { Area, Bar, CartesianGrid, Cell, ComposedChart, Line, Pie, PieChart, ReferenceLine, ResponsiveContainer, Scatter, Tooltip, XAxis, YAxis } from 'recharts';
import type { ChartSpecV1 } from '@contracts/index';

const COLORS = Array.from({ length: 6 }, (_, n) => 'var(--chart-' + (n + 1) + ')');
interface PlotDatum { rowIndex: number; label: string; values: Record<string, number | null> }
interface TooltipProps { spec: ChartSpecV1; active?: boolean; payload?: readonly { payload?: unknown }[] }

function ExactTooltip({ spec, active, payload }: TooltipProps) {
  const item = payload?.[0]?.payload;
  if (!active || typeof item !== 'object' || item === null || !('rowIndex' in item) || typeof item.rowIndex !== 'number') return null;
  const index = item.rowIndex;
  const row = spec.draft.data[index];
  if (!row) return null;
  return <div className="exact-chart-tooltip">{spec.draft.series.map((series) => <div key={series.key}><span>{series.label}</span><strong>{row[series.key] ?? '—'}</strong><small>{series.provenance}</small></div>)}<small>{spec.draft.rowCitations[index]?.length ?? 0} citations</small></div>;
}

function ChartTable({ spec }: { spec: ChartSpecV1 }) {
  return <div className="terminal-result-scroll"><table className="terminal-result-table"><thead><tr>{spec.draft.columns.map((key) => <th key={key}>{key}</th>)}</tr></thead><tbody>{spec.draft.data.map((row, index) => <tr key={index}>{spec.draft.columns.map((key) => <td key={key}>{row[key] ?? '—'}</td>)}</tr>)}</tbody></table></div>;
}

function ChartDrawing({ spec }: { spec: ChartSpecV1 }) {
  const { draft, plot } = spec;
  const kind = draft.kind;
  const xKey = 'xKey' in kind ? kind.xKey : 'categoryKey' in kind ? kind.categoryKey : null;
  const data = useMemo<PlotDatum[]>(() => plot.rows.map((values, rowIndex) => ({ rowIndex, values, label: xKey ? draft.data[rowIndex][xKey] ?? '' : '' })), [plot.rows, draft.data, xKey]);
  if (kind.type === 'table') return <ChartTable spec={spec} />;
  if (kind.type === 'kpi') return <div className="exact-chart-kpi"><span>{draft.series[0]?.label}</span><strong>{draft.data[0][kind.valueKey] ?? '—'}</strong><small>{draft.series[0]?.provenance} · {draft.rowCitations[0]?.length ?? 0} citations</small></div>;
  if (kind.type === 'pie' || kind.type === 'donut') return <ResponsiveContainer width="100%" height={280}><PieChart><Pie data={data} dataKey={(row: PlotDatum) => row.values[kind.valueKey]} nameKey="label" innerRadius={kind.type === 'donut' ? 65 : 0} outerRadius={105} isAnimationActive={false}>{data.map((_, index) => <Cell key={index} fill={COLORS[index % COLORS.length]} />)}</Pie><Tooltip content={<ExactTooltip spec={spec} />} /></PieChart></ResponsiveContainer>;
  const series = kind.type === 'scatter' ? draft.series.filter((series) => series.key !== kind.xKey) : draft.series;
  return <ResponsiveContainer width="100%" height={280}><ComposedChart data={data} margin={{ top: 10, right: 12, bottom: 15, left: 28 }} accessibilityLayer>
    <CartesianGrid stroke="var(--border-subtle)" strokeDasharray="3 3" />
    {kind.type === 'scatter' ? <XAxis type="number" dataKey={(row: PlotDatum) => row.values[kind.xKey]} domain={plot.domain} ticks={plot.ticks.map((tick) => tick.position)} tickFormatter={(value: number) => plot.ticks.find((tick) => tick.position === value)?.label ?? ''} /> : <XAxis dataKey="label" tick={{ fill: 'var(--text-tertiary)', fontSize: 10 }} interval="preserveStartEnd" />}
    <YAxis domain={plot.domain} ticks={plot.ticks.map((tick) => tick.position)} tickFormatter={(value: number) => plot.ticks.find((tick) => tick.position === value)?.label ?? ''} tick={{ fill: 'var(--text-tertiary)', fontSize: 10 }} width={110} />
    <ReferenceLine y={0} stroke="var(--border-default)" />
    <Tooltip content={<ExactTooltip spec={spec} />} />
    {series.map((series, index) => {
      const props = { dataKey: (row: PlotDatum) => row.values[series.key], name: series.label, stroke: COLORS[index % COLORS.length], fill: COLORS[index % COLORS.length], isAnimationActive: false };
      if (kind.type === 'bar' || kind.type === 'stacked_bar') return <Bar key={series.key} {...props} stackId={kind.type === 'stacked_bar' ? series.stackId ?? undefined : undefined} />;
      if (kind.type === 'area') return <Area key={series.key} {...props} type="linear" fillOpacity={0.12} connectNulls={false} />;
      if (kind.type === 'scatter') return <Scatter key={series.key} {...props} />;
      return <Line key={series.key} {...props} type="linear" strokeWidth={1.5} dot={{ r: 2 }} connectNulls={false} />;
    })}
  </ComposedChart></ResponsiveContainer>;
}

function escapeHtml(value: string) { return value.replace(/[&<>"']/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character] ?? character); }
function download(content: string, type: string, name: string) {
  const url = URL.createObjectURL(new Blob([content], { type }));
  const link = document.createElement('a'); link.href = url; link.download = name; link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export function ChartView({ spec, authorizeExport, exportMetadata }: { spec: ChartSpecV1; authorizeExport?: () => Promise<void>; exportMetadata?: unknown }) {
  const body = useRef<HTMLDivElement>(null);
  const [exportError, setExportError] = useState<string | null>(null);
  async function exportChart(format: 'svg' | 'html') {
    if (!body.current || !authorizeExport) return;
    try { await authorizeExport(); setExportError(null); } catch (error) { setExportError(String(error)); return; }
    if (!body.current) return;
    const metadata = JSON.stringify({ chart: spec.draft, research: exportMetadata });
    if (format === 'svg') {
      const source = body.current.querySelector('svg'); if (!source) return;
      const svg = source.cloneNode(true) as SVGSVGElement;
      const description = document.createElementNS('http://www.w3.org/2000/svg', 'desc');
      description.textContent = metadata; svg.prepend(description); svg.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
      download(new XMLSerializer().serializeToString(svg), 'image/svg+xml', 'integrity-chart.svg');
    } else {
      download(`<!doctype html><html lang="en"><meta charset="utf-8"><title>${escapeHtml(spec.draft.title)}</title><style>body{background:#111722;color:#dce4f0;font:13px monospace;padding:24px}td,th{padding:6px;text-align:left}pre{white-space:pre-wrap;overflow-wrap:anywhere}</style><h1>${escapeHtml(spec.draft.title)}</h1>${body.current.innerHTML}<h2>Exact values and citations</h2><pre>${escapeHtml(metadata)}</pre></html>`, 'text/html', 'integrity-chart.html');
    }
  }
  return <section className="integrity-chart" aria-label={spec.draft.title}>
    <div className="integrity-actions"><strong>{spec.draft.title}</strong>{authorizeExport && <><button className="quiet-button" type="button" onClick={() => void exportChart('html')}>Export HTML</button>{!['table', 'kpi'].includes(spec.draft.kind.type) && <button className="quiet-button" type="button" onClick={() => void exportChart('svg')}>Export SVG</button>}</>}</div>
    {exportError && <p role="alert">{exportError}</p>}
    <div ref={body}><ChartDrawing spec={spec} /><div className="chart-series-key">{spec.draft.series.map((series, index) => <span key={series.key} style={{ color: COLORS[index % COLORS.length] }}>{series.label} · {series.provenance}</span>)}</div></div>
  </section>;
}
