import type { TerminalNextAction, TerminalOutput } from '@contracts/index';

interface TerminalEmptyStateProps {
  output: TerminalOutput;
  onAction?: (action: TerminalNextAction) => void;
}
const labels: Record<TerminalNextAction, string> = {
  import_portfolio: 'Import portfolio', sync_sources: 'Sync sources',
  index_documents: 'Index documents', run_detection: 'Run detection', adjust_query: 'Adjust query',
};
export function TerminalEmptyState({ output, onAction }: TerminalEmptyStateProps) {
  return <div className="terminal-empty-result" role="status">
    <p>{output.reason ?? 'This saved block predates readiness diagnostics. Rerun its command to see the cause of the empty result.'}</p>
    {output.nextAction && onAction && <button type="button" className="quiet-button" onClick={() => onAction(output.nextAction!)}>{labels[output.nextAction]}</button>}
  </div>;
}
