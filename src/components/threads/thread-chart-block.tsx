import { appEvent } from '@/brand';
import type { ChartSpec, SkillDataset } from '@contracts/index';
import { Copy, Maximize2, Save, Table2, WandSparkles, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { Chart } from '@/components/charts/chart';
import { DatasetTable } from '@/components/threads/dataset-table';
import { evidenceLabel } from '@/components/threads/evidence-data';
import { saveChartArtifact } from '@/lib/ipc';

interface ThreadChartBlockProps {
  spec: ChartSpec;
  messageId: string;
  liveEligible?: boolean;
  onEvidence?: (cardId: string) => void;
  onArtifactsChanged?: () => void;
}

const CHART_HEIGHT = 304;
const metricCategoryLabel = (value: string) => evidenceLabel(value).name;

export function ThreadChartBlock({
  spec,
  messageId,
  liveEligible = true,
  onEvidence,
  onArtifactsChanged,
}: ThreadChartBlockProps) {
  const root = useRef<HTMLElement>(null);
  const [activated, setActivated] = useState(liveEligible);
  const [mounted, setMounted] = useState(
    () => liveEligible && typeof IntersectionObserver === 'undefined',
  );
  const [showData, setShowData] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [action, setAction] = useState<'copying' | 'saving' | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const units = Array.from(new Set(spec.y.map(axis => axis.unit).filter(Boolean)));
  const subtitle = [spec.subtitle, units.length > 0 ? `Unit: ${units.join(' / ')}` : null].filter(Boolean).join(' · ');

  useEffect(() => {
    if (!activated || !root.current || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      ([entry]) => setMounted(entry.isIntersecting),
      { rootMargin: '200% 0px' },
    );
    observer.observe(root.current);
    return () => observer.disconnect();
  }, [activated]);

  async function copyImage() {
    if (!root.current) return;
    setAction('copying');
    setActionError(null);
    try {
      await copyChartPng(root.current, spec.title);
    } catch (error) {
      setActionError(error instanceof Error ? error.message : String(error));
    } finally {
      setAction(null);
    }
  }

  async function saveChart() {
    setAction('saving');
    setActionError(null);
    try {
      await saveChartArtifact(messageId, spec.id);
      onArtifactsChanged?.();
    } catch (error) {
      setActionError(error instanceof Error ? error.message : String(error));
    } finally {
      setAction(null);
    }
  }

  function refine() {
    const series = spec.series.map((item) => item.label).join(', ');
    window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), {
      detail: `Using the same series${series ? ` (${series})` : ''}, `,
    }));
  }

  return (
    <section
      ref={root}
      className="thread-chart-block"
      style={{ minHeight: CHART_HEIGHT }}
      data-chart-id={spec.id}
    >
      <header>
        <div>
          <strong>{spec.title}</strong>
          {subtitle && <span>{subtitle}</span>}
          {spec.supersedes && (
            <button type="button" className="chart-refines-link" onClick={() => jumpToChart(spec.supersedes!)}>
              refines earlier chart
            </button>
          )}
        </div>
        <div className="thread-chart-actions">
          <button type="button" title="Show exact chart data" onClick={() => setShowData(!showData)}>
            <Table2 /> Data
          </button>
          <button type="button" title="Copy chart as a 2× PNG" disabled={action !== null} onClick={() => void copyImage()}>
            <Copy /> {action === 'copying' ? 'Copying…' : 'Copy'}
          </button>
          <button type="button" title="Save chart as PNG and SVG" disabled={action !== null} onClick={() => void saveChart()}>
            <Save /> {action === 'saving' ? 'Saving…' : 'Save'}
          </button>
          <button type="button" title="Refine this chart" onClick={refine}>
            <WandSparkles /> Refine
          </button>
          <button type="button" title="Expand chart" onClick={() => setExpanded(true)}>
            <Maximize2 /> Expand
          </button>
        </div>
      </header>
      <div className="thread-chart-viewport">
        {mounted ? <Chart spec={spec} categoryLabel={spec.x.id === 'metric' ? metricCategoryLabel : undefined} /> : (
          <button
            type="button"
            className="static-chart-activation"
            aria-label={activated ? `${spec.title} static preview` : `Activate ${spec.title}`}
            onClick={() => {
              setActivated(true);
              setMounted(true);
            }}
          >
            <StaticChartPreview spec={spec} />
            {!activated && <span>Activate interactive chart</span>}
          </button>
        )}
      </div>
      <footer>
        <span>{spec.sourceNote}</span>
        <div>
          {spec.cardIds.map((cardId) => (
            <button type="button" key={cardId} onClick={() => onEvidence?.(cardId)}>
              {cardId}
            </button>
          ))}
        </div>
      </footer>
      {actionError && <p className="thread-chart-error" role="alert">{actionError}</p>}
      {showData && <InlineChartData spec={spec} onEvidence={onEvidence} />}
      {expanded && (
        <div className="chart-modal" role="dialog" aria-modal="true" aria-label={`${spec.title} expanded`}>
          <div className="chart-modal-card">
            <header><strong>{spec.title}</strong><button type="button" aria-label="Close expanded chart" onClick={() => setExpanded(false)}><X /></button></header>
            <div className="chart-modal-canvas"><Chart spec={spec} categoryLabel={spec.x.id === 'metric' ? metricCategoryLabel : undefined} /></div>
          </div>
        </div>
      )}
    </section>
  );
}

function StaticChartPreview({ spec }: { spec: ChartSpec }) {
  const points = spec.series[0]?.points ?? [];
  const coordinates = points
    .map((point, index) => {
      const value = point.y?.replaceAll(',', '').match(/[-+]?\d+(?:\.\d+)?/)?.[0];
      return value ? [index, Number(value)] as const : null;
    })
    .filter((point): point is readonly [number, number] => point !== null);
  const maximum = Math.max(...coordinates.map(([, value]) => Math.abs(value)), 1);
  const denominator = Math.max(coordinates.length - 1, 1);
  const path = coordinates
    .map(([index, value]) => `${(index / denominator) * 100},${52 - (value / maximum) * 38}`)
    .join(' ');
  return (
    <svg className="static-chart-preview" viewBox="0 0 100 60" preserveAspectRatio="none" aria-hidden="true">
      <line x1="0" x2="100" y1="52" y2="52" />
      <polyline points={path} />
    </svg>
  );
}

function InlineChartData({ spec, onEvidence }: { spec: ChartSpec; onEvidence?: (cardId: string) => void }) {
  return <DatasetTable dataset={chartDataset(spec)} onEvidence={onEvidence} />;
}

function chartDataset(spec: ChartSpec): SkillDataset {
  const xValues = Array.from(new Set(spec.series.flatMap((series) => series.points.map((point) => point.x))));
  return (
    {
      columns: [
        { id: spec.x.id, label: spec.x.label, unit: spec.x.unit },
        ...spec.series.map((series) => ({
          id: series.id,
          label: series.label,
          unit: spec.y[series.axis]?.unit ?? null,
        })),
      ],
      rows: xValues.map((x) => [
        { kind: 'text' as const, value: x },
        ...spec.series.map((series) => {
          const point = series.points.find((candidate) => candidate.x === x);
          return point?.y !== null && point?.y !== undefined
            ? { kind: 'exact' as const, value: point.y, cardId: point.cardId }
            : { kind: 'missing' as const, reason: `No value is available for ${series.label} at ${x}` };
        }),
      ]),
      provenance: [],
      gaps: [],
      charts: [spec],
      computedAt: '1970-01-01T00:00:00Z',
      methodology: spec.sourceNote,
    }
  );
}

function jumpToChart(chartId: string) {
  const target = document.querySelector(`[data-chart-id="${CSS.escape(chartId)}"]`);
  target?.scrollIntoView({ block: 'center' });
  target?.classList.add('thread-jump-highlight');
  window.setTimeout(() => target?.classList.remove('thread-jump-highlight'), 1_200);
}

async function copyChartPng(root: HTMLElement, title: string) {
  const svg = root.querySelector<SVGSVGElement>('.recharts-surface, .static-chart-preview');
  if (!svg) throw new Error('The chart image is not ready yet.');
  if (typeof ClipboardItem === 'undefined' || !navigator.clipboard?.write) {
    throw new Error('Image clipboard access is unavailable in this environment.');
  }
  const width = Math.max(svg.clientWidth, 960);
  const height = Math.max(svg.clientHeight, 540);
  const styles = getComputedStyle(root);
  const source = new XMLSerializer().serializeToString(svg)
    .replace(/var\((--[\w-]+)\)/g, (_, name) => styles.getPropertyValue(name).trim());
  const url = URL.createObjectURL(new Blob([source], { type: 'image/svg+xml;charset=utf-8' }));
  try {
    const image = await loadImage(url);
    const canvas = document.createElement('canvas');
    canvas.width = width * 2;
    canvas.height = height * 2;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('Canvas rendering is unavailable.');
    context.fillStyle = styles.getPropertyValue('--bg-surface').trim();
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise<Blob>((resolve, reject) => {
      canvas.toBlob((value) => value ? resolve(value) : reject(new Error('PNG encoding failed.')), 'image/png');
    });
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
  } finally {
    URL.revokeObjectURL(url);
  }
  void title;
}

function loadImage(source: string) {
  return new Promise<HTMLImageElement>((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error('Chart image conversion failed.'));
    image.src = source;
  });
}
