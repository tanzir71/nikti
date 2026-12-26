import { PRODUCT_NAME } from '@/brand';
import { X } from 'lucide-react';
import { useMemo, useState } from 'react';
import type { SubjectState, ThreadContextView } from '@contracts/index';

interface ClarifySurfaceProps {
  context: ThreadContextView;
  suggestion?: string | null;
  onUse: (question: string) => void;
  onClose: () => void;
}

export function ClarifySurface({ context, suggestion, onUse, onClose }: ClarifySurfaceProps) {
  const subject = context.state.subject;
  const pins = context.state.pins;
  const resolved = context.latestResolution?.frame;
  const entityValues = [...subject.entities.map((slot) => slot.value.name), ...(resolved?.entities ?? [])];
  const metricValues = [...subject.metrics.map((slot) => slot.value), ...(resolved?.metrics ?? [])];
  const periodValues = [...subject.periods.map((slot) => slot.value), ...(resolved?.periods ?? [])];
  const [entity, setEntity] = useState(pins.entities[0]?.value.name ?? entityValues[0] ?? '');
  const [metric, setMetric] = useState(pins.metrics[0]?.value ?? metricValues[0] ?? '');
  const [period, setPeriod] = useState(pins.periods[0]?.value ?? periodValues[0] ?? '');
  const question = useMemo(() => standaloneQuestion(entity, metric, period), [entity, metric, period]);

  return (
    <section className="clarify-surface" aria-label="Clarify this request">
      <header><div><strong>Clarify this request</strong><small>Choose context; {PRODUCT_NAME} will build a complete question.</small></div><button type="button" aria-label="Close clarification" onClick={onClose}><X /></button></header>
      {suggestion && <p>{suggestion}</p>}
      <ClarifyRow label="Company" values={entityValues} selected={entity} onSelect={setEntity} />
      <ClarifyRow label="Metric" values={metricValues} selected={metric} onSelect={setMetric} />
      <ClarifyRow label="Period" values={periodValues} selected={period} onSelect={setPeriod} />
      <div className="clarify-question"><span>Question</span><strong>{question || 'Choose at least one context value.'}</strong></div>
      <button className="clarify-use" type="button" disabled={!question} onClick={() => onUse(question)}>Use complete question</button>
    </section>
  );
}

function ClarifyRow({ label, values, selected, onSelect }: { label: string; values: string[]; selected: string; onSelect: (value: string) => void }) {
  const unique = [...new Set(values.filter(Boolean))];
  if (unique.length === 0) return null;
  return <div className="clarify-row"><span>{label}</span><div>{unique.map((value) => <button type="button" className={selected === value ? 'active' : undefined} key={value} onClick={() => onSelect(selected === value ? '' : value)}>{value}</button>)}</div></div>;
}

function standaloneQuestion(entity: string, metric: string, period: string) {
  if (!entity && !metric && !period) return '';
  const topic = metric || 'available evidence';
  const company = entity ? ` for ${entity}` : '';
  const when = period ? ` for ${period}` : '';
  return `Show ${topic}${company}${when}.`;
}

export function emptySubject(): SubjectState {
  return { entities: [], metrics: [], periods: [], countries: [], concepts: [] };
}
