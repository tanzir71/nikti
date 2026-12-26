import type { SkillPlan } from '@contracts/index';
import { Check, FileCheck2, ShieldCheck, X } from 'lucide-react';
import { useState } from 'react';

interface SkillPlanConfirmationProps {
  plan: SkillPlan;
  busy: boolean;
  onClose: () => void;
  onConfirm: (plan: SkillPlan) => void;
}

export function SkillPlanConfirmation({ plan, busy, onClose, onConfirm }: SkillPlanConfirmationProps) {
  const [request, setRequest] = useState(plan.request);
  const [outputs, setOutputs] = useState(plan.outputs);
  const [parameters, setParameters] = useState<Record<string, unknown>>(
    plan.parameters && typeof plan.parameters === 'object' && !Array.isArray(plan.parameters)
      ? plan.parameters as Record<string, unknown>
      : {},
  );
  const canRun = request.trim().length > 0 && outputs.length > 0 && !busy;

  function toggleOutput(output: SkillPlan['outputs'][number]) {
    setOutputs((current) => current.includes(output)
      ? current.filter((item) => item !== output)
      : [...current, output]);
  }

  return (
    <div className="dialog-backdrop" role="presentation" onMouseDown={(event) => {
      if (event.target === event.currentTarget && !busy) onClose();
    }}>
      <section className="dialog skill-plan-dialog" role="dialog" aria-modal="true" aria-labelledby="skill-plan-title">
        <button className="dialog-close" type="button" disabled={busy} onClick={onClose} aria-label="Close skill plan"><X /></button>
        <span className="dialog-mark"><FileCheck2 /></span>
        <span className="eyebrow">Review before execution</span>
        <h2 id="skill-plan-title">Confirm skill plan</h2>
        <p>{plan.summary}</p>
        <label><span>Request</span><textarea value={request} onChange={(event) => setRequest(event.target.value)} rows={4} disabled={busy} /></label>
        {Object.entries(parameters).filter(([key]) => key !== 'request').map(([key, value]) => (
          <label key={key}><span>{key.replaceAll('_', ' ')}</span><input value={Array.isArray(value) ? value.join(', ') : String(value ?? '')} onChange={(event) => setParameters((current) => ({ ...current, [key]: Array.isArray(value) ? event.target.value.split(',').map((part) => part.trim()).filter(Boolean) : event.target.value }))} disabled={busy} /></label>
        ))}
        <fieldset>
          <legend>Outputs</legend>
          <div className="skill-plan-outputs">
            {plan.outputs.map((output) => (
              <button className={outputs.includes(output) ? 'active' : undefined} type="button" key={output} disabled={busy} aria-pressed={outputs.includes(output)} onClick={() => toggleOutput(output)}>
                {outputs.includes(output) && <Check />} {output}
              </button>
            ))}
          </div>
        </fieldset>
        <div className="skill-plan-assurance"><ShieldCheck /><span>Rust resolves every value from local data. Missing inputs stay visible as gaps.</span></div>
        <div className="dialog-actions">
          <button className="dialog-secondary" type="button" disabled={busy} onClick={onClose}>Cancel</button>
          <button className="dialog-primary" type="button" disabled={!canRun} onClick={() => onConfirm({ ...plan, request: request.trim(), parameters: { ...parameters, request: request.trim() }, outputs })}>
            {busy ? 'Resolving and rendering…' : 'Confirm and run'}
          </button>
        </div>
      </section>
    </div>
  );
}
