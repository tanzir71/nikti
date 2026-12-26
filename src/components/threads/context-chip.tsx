import { Pin, X } from 'lucide-react';
import { useState } from 'react';
import type { Slot, SubjectState, ThreadContextView } from '@contracts/index';

interface ContextChipProps {
  context: ThreadContextView;
  onPinsChange: (pins: SubjectState) => void;
}

export function ContextChip({ context, onPinsChange }: ContextChipProps) {
  const [open, setOpen] = useState(false);
  const { state, latestResolution } = context;
  const carried = latestResolution?.carried ?? [];
  const hasPins = subjectCount(state.pins) > 0;
  if (carried.length === 0 && !hasPins) return null;
  const primary = state.pins.entities[0]?.value.name
    ?? carried.find((slot) => slot.kind === 'entity')?.value
    ?? state.subject.entities[0]?.value.name
    ?? 'thread context';

  return (
    <div className="thread-context">
      <div className="thread-context-chip">
        <span>About</span>
        <button type="button" onClick={() => setOpen((value) => !value)} aria-expanded={open}>{primary}</button>
        <button type="button" aria-label="Clear pinned context" disabled={!hasPins} onClick={() => onPinsChange(emptyPins())}><X /></button>
      </div>
      {open && <ContextEditor context={context} onPinsChange={onPinsChange} />}
    </div>
  );
}

function ContextEditor({ context, onPinsChange }: ContextChipProps) {
  const { subject, pins } = context.state;
  const toggle = <T,>(kind: keyof SubjectState, slot: Slot<T>, same: (left: T, right: T) => boolean = (left, right) => left === right) => {
    const current = pins[kind] as Array<Slot<T>>;
    const pinned = current.some((item) => same(item.value, slot.value));
    const next = { ...pins, [kind]: pinned ? current.filter((item) => !same(item.value, slot.value)) : [...current, { ...slot, source: 'pinned', salience: 3 }] } as SubjectState;
    onPinsChange(next);
  };
  return <section className="thread-context-editor" aria-label="Edit thread context">
    <header><Pin /><div><strong>Thread context</strong><small>Pinned values outrank inferred context.</small></div></header>
    <EditorRow label="Company" values={subject.entities.map((slot) => ({ label: slot.value.name, active: pins.entities.some((pin) => pin.value.name === slot.value.name), onClick: () => toggle('entities', slot, (left, right) => left.name === right.name) }))} />
    <EditorRow label="Metric" values={subject.metrics.map((slot) => ({ label: slot.value, active: pins.metrics.some((pin) => pin.value === slot.value), onClick: () => toggle('metrics', slot) }))} />
    <EditorRow label="Period" values={subject.periods.map((slot) => ({ label: slot.value, active: pins.periods.some((pin) => pin.value === slot.value), onClick: () => toggle('periods', slot) }))} />
  </section>;
}

function EditorRow({ label, values }: { label: string; values: Array<{ label: string; active: boolean; onClick: () => void }> }) {
  if (values.length === 0) return null;
  return <div className="thread-context-row"><span>{label}</span><div>{values.map((value) => <button type="button" className={value.active ? 'active' : undefined} key={value.label} onClick={value.onClick}>{value.label}</button>)}</div></div>;
}

function subjectCount(subject: SubjectState) {
  return subject.entities.length + subject.metrics.length + subject.periods.length + subject.countries.length + subject.concepts.length;
}

function emptyPins(): SubjectState {
  return { entities: [], metrics: [], periods: [], countries: [], concepts: [] };
}
