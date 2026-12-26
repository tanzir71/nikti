import type { ChartSpec } from '@contracts/index';
import type { CSSProperties } from 'react';
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  Cell,
  CartesianGrid,
  ComposedChart,
  Legend,
  Line,
  LineChart,
  Pie,
  PieChart,
  ReferenceDot,
  ReferenceLine,
  ResponsiveContainer,
  Scatter,
  ScatterChart,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';

interface ChartProps {
  spec: ChartSpec;
  categoryLabel?: (value: string) => string;
}

interface TooltipEntry {
  dataKey?: string | number;
  name?: string | number;
  color?: string;
  payload?: Record<string, unknown>;
}

interface ExactTooltipProps {
  active?: boolean;
  label?: string | number;
  payload?: readonly TooltipEntry[];
}

const SERIES_COLORS = Array.from({ length: 6 }, (_, n) => 'var(--chart-' + (n + 1) + ')');

export function Chart({ spec, categoryLabel }: ChartProps) {
  const data = chartRows(spec);
  const includeZero = ['bar', 'stacked_bar', 'waterfall', 'bullet'].includes(spec.kind);
  const axes = (
    <>
      <CartesianGrid stroke="var(--border-subtle)" vertical={false} />
      <XAxis
        dataKey="x"
        axisLine={{ stroke: 'var(--border-default)' }}
        tickLine={false}
        tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }}
        interval="preserveStartEnd"
        tickFormatter={categoryLabel ? value => categoryLabel(String(value)) : undefined}
      />
      <YAxis
        axisLine={false}
        tickLine={false}
        tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }}
        tickFormatter={formatAxisValue}
        tickCount={3}
        width={72}
        domain={includeZero ? zeroDomain : ['auto', 'auto']}
      />
      <Tooltip content={<ExactTooltip />} cursor={{ fill: 'rgba(255,255,255,.025)' }} />
      {spec.series.length > 1 && (
        <Legend wrapperStyle={{ color: 'var(--text-tertiary)', fontSize: 11 }} />
      )}
      <CartesianAnnotations spec={spec} />
    </>
  );

  return (
    <div className="chart-canvas">
      <ResponsiveContainer width="100%" height="100%">
        {spec.kind === 'line' ? (
          <LineChart data={data} margin={{ top: 8, right: 14, bottom: 2, left: 2 }}>
            {axes}
            {spec.series.map((series, index) => (
              <Line
                key={series.id}
                type="linear"
                dataKey={series.id}
                name={series.label}
                stroke={SERIES_COLORS[index % SERIES_COLORS.length]}
                strokeWidth={1.8}
                dot={{ r: 2.5, strokeWidth: 0 }}
                activeDot={{ r: 4, strokeWidth: 1, stroke: 'var(--bg-surface)' }}
                connectNulls={false}
                isAnimationActive={false}
              />
            ))}
          </LineChart>
        ) : spec.kind === 'area' ? (
          <AreaChart data={data} margin={{ top: 8, right: 14, bottom: 2, left: 2 }}>
            {axes}
            {spec.series.map((series, index) => (
              <Area
                key={series.id}
                type="linear"
                dataKey={series.id}
                name={series.label}
                stroke={SERIES_COLORS[index % SERIES_COLORS.length]}
                fill={SERIES_COLORS[index % SERIES_COLORS.length]}
                fillOpacity={0.16}
                connectNulls={false}
                isAnimationActive={false}
              />
            ))}
          </AreaChart>
        ) : spec.kind === 'combo' ? (
          <ComposedChart data={data} margin={{ top: 8, right: 20, bottom: 2, left: 20 }}>
            <CartesianGrid stroke="var(--border-subtle)" vertical={false} />
            <XAxis dataKey="x" axisLine={{ stroke: 'var(--border-default)' }} tickLine={false} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} interval="preserveStartEnd" />
            {spec.y.map((axis, index) => <YAxis key={axis.id} yAxisId={index} orientation={index === 1 ? 'right' : 'left'} axisLine={false} tickLine={false} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} tickFormatter={formatAxisValue} tickCount={3} width={72} domain={spec.series.some((series) => series.axis === index && series.kindOverride === 'bar') ? zeroDomain : ['auto', 'auto']} />)}
            <Tooltip content={<ExactTooltip />} cursor={{ fill: 'rgba(255,255,255,.025)' }} />
            <Legend wrapperStyle={{ color: 'var(--text-tertiary)', fontSize: 11 }} />
            <CartesianAnnotations spec={spec} />
            {spec.series.map((series, index) => series.kindOverride === 'bar' ? (
              <Bar key={series.id} dataKey={series.id} name={series.label} yAxisId={series.axis} fill={SERIES_COLORS[index % SERIES_COLORS.length]} radius={[2, 2, 0, 0]} isAnimationActive={false} />
            ) : (
              <Line key={series.id} type="linear" dataKey={series.id} name={series.label} yAxisId={series.axis} stroke={SERIES_COLORS[index % SERIES_COLORS.length]} strokeWidth={1.8} dot={{ r: 2.5, strokeWidth: 0 }} connectNulls={false} isAnimationActive={false} />
            ))}
          </ComposedChart>
        ) : spec.kind === 'scatter' ? (
          <ScatterChart margin={{ top: 8, right: 14, bottom: 2, left: 2 }}>
            <CartesianGrid stroke="var(--border-subtle)" />
            <XAxis type="number" dataKey="xOrdinal" tickLine={false} axisLine={{ stroke: 'var(--border-default)' }} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} />
            <YAxis type="number" dataKey={spec.series[0]?.id} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} tickFormatter={formatAxisValue} tickCount={3} axisLine={false} tickLine={false} width={72} />
            <Tooltip content={<ExactTooltip />} />
            <CartesianAnnotations spec={spec} />
            {spec.series.map((series, index) => <Scatter key={series.id} name={series.label} data={data} dataKey={series.id} fill={SERIES_COLORS[index % SERIES_COLORS.length]} isAnimationActive={false} />)}
          </ScatterChart>
        ) : spec.kind === 'donut' ? (
          <PieChart>
            <Tooltip content={<ExactTooltip />} />
            <Legend wrapperStyle={{ color: 'var(--text-tertiary)', fontSize: 11 }} />
            <Pie data={donutRows(spec)} dataKey="value" nameKey="x" innerRadius="52%" outerRadius="78%" paddingAngle={1} isAnimationActive={false}>
              {donutRows(spec).map((point, index) => <Cell key={point.x} fill={SERIES_COLORS[index % SERIES_COLORS.length]} />)}
            </Pie>
          </PieChart>
        ) : spec.kind === 'heatmap' ? (
          <HeatmapPlot spec={spec} />
        ) : spec.kind === 'waterfall' ? (
          <BarChart data={waterfallRows(spec)} margin={{ top: 8, right: 14, bottom: 2, left: 2 }}>
            <CartesianGrid stroke="var(--border-subtle)" vertical={false} />
            <XAxis dataKey="x" axisLine={{ stroke: 'var(--border-default)' }} tickLine={false} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} />
            <YAxis tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} tickFormatter={formatAxisValue} tickCount={3} axisLine={false} tickLine={false} width={72} domain={zeroDomain} />
            <Tooltip content={<ExactTooltip />} />
            <CartesianAnnotations spec={spec} />
            <Bar dataKey="base" stackId="waterfall" fill="transparent" isAnimationActive={false} />
            <Bar dataKey="delta" stackId="waterfall" name={spec.series[0]?.label ?? 'Change'} radius={[2, 2, 0, 0]} isAnimationActive={false}>
              {waterfallRows(spec).map((point, index) => <Cell key={point.x} fill={point.negative ? 'var(--text-tertiary)' : SERIES_COLORS[index % SERIES_COLORS.length]} />)}
            </Bar>
          </BarChart>
        ) : (
          <BarChart data={data} layout={spec.kind === 'bullet' ? 'vertical' : 'horizontal'} margin={{ top: 8, right: 14, bottom: 2, left: 2 }}>
            {spec.kind === 'bullet' ? (
              <>
                <CartesianGrid stroke="var(--border-subtle)" horizontal={false} />
                <XAxis type="number" tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} tickFormatter={formatAxisValue} tickCount={3} axisLine={false} tickLine={false} domain={zeroDomain} />
                <YAxis type="category" dataKey="x" width={80} axisLine={false} tickLine={false} tick={{ fill: 'var(--text-tertiary)', fontSize: 11 }} />
                <Tooltip content={<ExactTooltip />} />
                <CartesianAnnotations spec={spec} />
              </>
            ) : axes}
            {spec.series.map((series, index) => (
              <Bar
                key={series.id}
                dataKey={series.id}
                name={series.label}
                fill={SERIES_COLORS[index % SERIES_COLORS.length]}
                radius={[2, 2, 0, 0]}
                isAnimationActive={false}
                stackId={spec.kind === 'stacked_bar' ? 'stack' : undefined}
              />
            ))}
          </BarChart>
        )}
      </ResponsiveContainer>
      <ChartAnnotationList spec={spec} />
      <ChartDataTable spec={spec} />
    </div>
  );
}

function CartesianAnnotations({ spec }: ChartProps) {
  return spec.annotations.map((annotation, index) => {
    const y = annotation.y === null ? null : numericCoordinate(annotation.y);
    const label = { value: annotation.label, fill: 'var(--text-tertiary)', fontSize: 11 };
    if (annotation.x !== null && y !== null) {
      return (
        <ReferenceDot
          key={`${annotation.label}:${index}`}
          x={annotation.x}
          y={y}
          r={3}
          fill="var(--text-tertiary)"
          stroke="var(--bg-surface)"
          label={label}
        />
      );
    }
    if (annotation.x !== null) {
      return <ReferenceLine key={`${annotation.label}:${index}`} x={annotation.x} stroke="var(--text-tertiary)" strokeDasharray="3 3" label={label} />;
    }
    if (y !== null) {
      return <ReferenceLine key={`${annotation.label}:${index}`} y={y} stroke="var(--text-tertiary)" strokeDasharray="3 3" label={label} />;
    }
    return null;
  });
}

export function ChartAnnotationList({ spec }: ChartProps) {
  if (spec.annotations.length === 0) return null;
  return (
    <ul className="chart-annotation-list" aria-label="Chart annotations">
      {spec.annotations.map((annotation, index) => (
        <li key={`${annotation.label}:${index}`}>
          <span>{annotation.label}</span>
          {(annotation.x !== null || annotation.y !== null) && (
            <small>{[annotation.x, annotation.y].filter((value) => value !== null).join(' · ')}</small>
          )}
        </li>
      ))}
    </ul>
  );
}

function donutRows(spec: ChartSpec) {
  return (spec.series[0]?.points ?? []).map((point) => ({
    x: point.x,
    value: point.y === null ? 0 : numericCoordinate(point.y),
    valueExact: point.y ?? 'Missing',
  }));
}

function waterfallRows(spec: ChartSpec) {
  let running = 0;
  return (spec.series[0]?.points ?? []).map((point) => {
    const delta = point.y === null ? 0 : numericCoordinate(point.y) ?? 0;
    const base = delta >= 0 ? running : running + delta;
    running += delta;
    return { x: point.x, base, delta: Math.abs(delta), negative: delta < 0, deltaExact: point.y ?? 'Missing' };
  });
}

function HeatmapPlot({ spec }: ChartProps) {
  const values = spec.series.flatMap((series) => series.points.map((point) => Math.abs(point.y === null ? 0 : numericCoordinate(point.y) ?? 0)));
  const maximum = Math.max(...values, 1);
  return (
    <div className="chart-heatmap" role="img" aria-label={spec.title}>
      {spec.series.map((series) => (
        <div key={series.id}>
          <strong>{series.label}</strong>
          {series.points.map((point) => {
            const value = Math.abs(point.y === null ? 0 : numericCoordinate(point.y) ?? 0);
            return <span key={point.x} title={`${point.x}: ${point.y ?? 'Missing'}`} style={{ '--heat': value / maximum } as CSSProperties}>{point.x}</span>;
          })}
        </div>
      ))}
    </div>
  );
}

export function ChartDataTable({ spec }: ChartProps) {
  const xValues = Array.from(
    new Set(spec.series.flatMap((series) => series.points.map((point) => point.x))),
  );
  return (
    <table className="chart-accessibility-table">
      <caption>{spec.title} data</caption>
      <thead>
        <tr>
          <th>{spec.x.label}</th>
          {spec.series.map((series) => (
            <th key={series.id}>{series.label}</th>
          ))}
        </tr>
      </thead>
      <tbody>
        {xValues.map((x) => (
          <tr key={x}>
            <th>{x}</th>
            {spec.series.map((series) => (
              <td key={series.id}>
                {series.points.find((point) => point.x === x)?.y ?? 'Missing'}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function ExactTooltip({ active, label, payload }: ExactTooltipProps) {
  if (!active || !payload?.length) return null;
  return (
    <div className="chart-tooltip">
      <strong>{label}</strong>
      {payload.map((entry) => {
        const key = String(entry.dataKey ?? '');
        const exact = entry.payload?.[`${key}Exact`];
        return (
          <span key={key}>
            <i style={{ background: entry.color }} />
            {entry.name}: <b>{typeof exact === 'string' ? exact : 'Missing'}</b>
          </span>
        );
      })}
    </div>
  );
}

function chartRows(spec: ChartSpec) {
  const rows = new Map<string, Record<string, string | number | null>>();
  for (const series of spec.series) {
    for (const point of series.points) {
      const row = rows.get(point.x) ?? { x: point.x, xOrdinal: point.xOrdinal };
      row[series.id] = point.y === null ? null : numericCoordinate(point.y);
      row[`${series.id}Exact`] = point.y ?? 'Missing';
      rows.set(point.x, row);
    }
  }
  return [...rows.values()].sort(
    (left, right) => Number(left.xOrdinal ?? 0) - Number(right.xOrdinal ?? 0),
  );
}

// Recharts requires numeric coordinates. Exact source strings remain alongside
// them and are the only values shown in tooltips and accessibility output.
function numericCoordinate(value: string) {
  const negative = /^\s*\(/.test(value);
  const match = value.replaceAll(',', '').match(/[-+]?\d+(?:\.\d+)?/);
  if (!match) return null;
  const parsed = Number(match[0]);
  if (!Number.isFinite(parsed)) return null;
  return negative ? -Math.abs(parsed) : parsed;
}

function zeroDomain([minimum, maximum]: readonly [number, number]): [number, number] {
  return [Math.min(0, minimum), Math.max(0, maximum)];
}

function formatAxisValue(value: number) {
  return new Intl.NumberFormat(undefined, { maximumFractionDigits: 20, useGrouping: true }).format(value);
}
