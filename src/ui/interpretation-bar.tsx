import { PRODUCT_NAME, appEvent } from '@/brand';
import type { IntentFrame } from '@contracts/index';

const metricLabel = (value: string) => value.replaceAll('_', ' ');

export function InterpretationBar({ frame }: { frame: IntentFrame }) {
  const chips = [
    { label: 'Intent', value: frame.intent },
    ...frame.entities.map((value) => ({ label: 'Entity', value })),
    ...frame.metrics.map((value) => ({ label: 'Metric', value: metricLabel(value) })),
    ...frame.periods.map((value) => ({ label: 'Period', value })),
    ...frame.countries.map((value) => ({ label: 'Country', value })),
  ];
  return (
    <div className="interpretation-bar" aria-label={`How ${PRODUCT_NAME} interpreted the request`}>
      <span>Interpreted as</span>
      {chips.map((chip, index) => <button type="button" key={`${chip.label}:${chip.value}:${index}`} title="Click to edit in the composer" onClick={() => window.dispatchEvent(new CustomEvent(appEvent('prefill-composer'), { detail: chip.value }))}><small>{chip.label}</small>{chip.value}</button>)}
      <em>{Math.round(frame.confidence * 100)}% confidence</em>
    </div>
  );
}
