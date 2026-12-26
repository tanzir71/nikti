import { Check, CircleDashed } from 'lucide-react';

export interface StepperItem {
  id: string;
  label: string;
  status: 'idle' | 'queued' | 'running' | 'completed' | 'failed' | 'skipped';
  detail?: string;
  disabled?: boolean;
}

export function Stepper({ items, onStep }: { items: StepperItem[]; onStep?: (id: string) => void }) {
  return <ol className="workflow-stepper" aria-label="Surveillance workflow">{items.map((item, index) => <li key={item.id} data-status={item.status}><button type="button" disabled={item.disabled || item.status === 'running'} onClick={() => onStep?.(item.id)}><span>{item.status === 'completed' ? <Check /> : item.status === 'running' ? <CircleDashed /> : index + 1}</span><strong>{item.label}</strong>{item.detail && <small>{item.detail}</small>}</button></li>)}</ol>;
}
