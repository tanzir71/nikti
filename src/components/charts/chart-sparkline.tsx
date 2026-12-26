import type { ChartSpec } from '@contracts/index';

export function ChartSparkline({ spec }: { spec: ChartSpec }) {
  const values = (spec.series[0]?.points ?? [])
    .map((point) => point.y?.replaceAll(',', '').match(/[-+]?\d+(?:\.\d+)?/)?.[0])
    .map((value) => value === undefined ? null : Number(value))
    .filter((value): value is number => value !== null && Number.isFinite(value));
  const min = Math.min(...values, 0);
  const max = Math.max(...values, 1);
  const range = Math.max(max - min, 1);
  const denominator = Math.max(values.length - 1, 1);
  const points = values
    .map((value, index) => `${(index / denominator) * 44},${19 - ((value - min) / range) * 16}`)
    .join(' ');
  return (
    <svg className="chart-sparkline" viewBox="0 0 44 22" aria-hidden="true">
      <polyline points={points} />
    </svg>
  );
}
