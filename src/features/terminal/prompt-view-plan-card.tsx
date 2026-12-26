import { CircleAlert, Sparkles } from 'lucide-react';
import type { PromptViewPlan } from '@contracts/index';

export function PromptViewPlanCard({ plan }: { plan: PromptViewPlan }) {
  const ready = plan.artifact !== null;
  return (
    <section className={ready ? 'prompt-view-plan ready' : 'prompt-view-plan unsupported'}>
      <div>
        {ready ? <Sparkles /> : <CircleAlert />}
        <div>
          <strong>{ready ? 'Exploratory view built' : 'This view cannot be built safely'}</strong>
          <p>{plan.explanation}</p>
          {plan.suggestedAlternative && <small>{plan.suggestedAlternative}</small>}
        </div>
      </div>
      {plan.artifact && (
        <span>
          {plan.artifact.manifest.blocks.length} verified block · no receipt until promotion
        </span>
      )}
    </section>
  );
}
