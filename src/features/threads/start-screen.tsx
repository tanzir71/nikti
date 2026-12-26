import { PRODUCT_NAME } from '@/brand';
import { Plus, Search, Sparkles } from 'lucide-react';
import { ReadinessChecklist, type ReadinessAction } from '@/features/readiness/readiness-checklist';

export function StartScreen({
  loading,
  onCreate,
  onFind,
  onReadinessAction,
}: {
  loading: boolean;
  onCreate: () => void;
  onFind: () => void;
  onReadinessAction: (action: ReadinessAction) => void;
}) {
  return (
    <div className="start-screen">
      <div className="start-mark"><Sparkles /></div>
      <span className="eyebrow">{PRODUCT_NAME}</span>
      <h1>{loading ? 'Opening your workbench…' : 'Evidence first. Every time.'}</h1>
      <p>
        Investigate portfolio risk, verify financial claims, and assemble cited reports in one persistent thread.
      </p>
      <div className="start-actions">
        <button className="primary-button" type="button" onClick={onCreate} disabled={loading}>
          <Plus /> New thread
        </button>
        <button className="secondary-button" type="button" onClick={onFind} disabled={loading}>
          <Search /> Find a thread
        </button>
      </div>
      <ReadinessChecklist onAction={onReadinessAction} />
    </div>
  );
}
