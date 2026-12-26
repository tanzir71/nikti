import type { ArtifactSummary, FetchReport, ThreadMessage } from '@contracts/index';

import { MarkdownMessage } from '@/components/markdown/markdown-message';
import { GroundedClaims } from '@/components/threads/grounded-claims';
import { ThreadChartBlock } from '@/components/threads/thread-chart-block';
import { SkillResult } from '@/components/threads/skill-result';
import { CompanyCatalog } from '@/components/threads/company-catalog';
import { EvidenceRecords } from '@/components/threads/evidence-records';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { GapCard } from '@/ui';
import { ConceptAnswerCard } from '@/components/answers/concept-answer-card';
import { RequestContextDetails } from './message-context';

interface AssistantMessageProps {
  message: ThreadMessage;
  fetchReport?: FetchReport;
  artifacts?: ArtifactSummary[];
  onEvidence?: (cardId: string) => void;
  onArtifact?: (artifactId: string) => void;
  liveChartIds?: ReadonlySet<string>;
  onArtifactsChanged?: () => void;
  latest?: boolean;
}

export function AssistantMessage({ message, fetchReport, artifacts = [], onEvidence, onArtifact, liveChartIds, onArtifactsChanged, latest = false }: AssistantMessageProps) {
  const grounding = message.grounding;
  const conceptCards = grounding?.cards.filter(card => card.kind === 'public_observation' && card.id.startsWith('pack:')) ?? [];
  const mode = message.responseContext?.mode;
  const showDiagnostics = fetchReport && (!mode || mode === 'research');
  const diagnostics = <>
    {showDiagnostics && <GapCard report={fetchReport} evidenceCount={grounding?.cards.length ?? 0} />}
    <RequestContextDetails messageId={message.id} report={showDiagnostics ? fetchReport : undefined} />
  </>;
  if (!grounding) return <div className="assistant-message-content">
    {mode === 'general' && <small className="response-kind">General knowledge · uncited</small>}
    <MarkdownMessage content={message.content} />
    {message.responseContext?.discovery === 'companies' && <CompanyCatalog />}
    {diagnostics}
    <FollowUpBar threadId={message.threadId} anchorId={message.id} followUps={message.followUps ?? []} latest={latest} />
  </div>;
  const charts = grounding.charts.map(chart => (
    <ThreadChartBlock
      key={chart.id}
      spec={chart}
      messageId={message.id}
      liveEligible={liveChartIds?.has(chart.id) ?? true}
      onEvidence={onEvidence}
      onArtifactsChanged={onArtifactsChanged}
    />
  ));

  return (
    <div className="assistant-message-content">
      {grounding.claims.length > 0 ? (
        <GroundedClaims answer={grounding} onEvidence={onEvidence} />
      ) : conceptCards.length > 0 ? (
        <ConceptAnswerCard cards={conceptCards} onEvidence={onEvidence} />
      ) : grounding.cards.length > 0 ? (
        <>
          <p className="source-records-note">I found source records for this request. The reported data is shown below.</p>
          <EvidenceRecords cards={grounding.cards} onEvidence={onEvidence} />
          {grounding.unsupported.length > 0 && <details className="response-details"><summary>Questions still unanswered</summary><ul>{grounding.unsupported.map(item => <li key={item}>{item}</li>)}</ul></details>}
        </>
      ) : grounding.unsupported.length > 0 ? (
        <GroundedClaims answer={grounding} onEvidence={onEvidence} />
      ) : (
        <MarkdownMessage content={message.content} />
      )}
      {grounding.claims.length > 0 && grounding.cards.length > 0 && <details className="response-details"><summary>Supporting records · {grounding.cards.length}</summary><EvidenceRecords cards={grounding.cards} onEvidence={onEvidence} /></details>}
      {grounding.claims.length === 0 && grounding.cards.length > 0 && charts.length > 0 ? (
        <details className="response-details evidence-charts"><summary>Charts · {charts.length}</summary>{charts}</details>
      ) : charts}
      {artifacts.length > 0 && onArtifact && (
        <SkillResult threadId={message.threadId} artifacts={artifacts} onArtifact={onArtifact} onEvidence={onEvidence} onArtifactsChanged={onArtifactsChanged} />
      )}
      {grounding.coverage.rejectionReasons.length > 0 && <details className="response-details"><summary>Answer verification details</summary><ul>{grounding.coverage.rejectionReasons.map(reason => <li key={reason}>{reason}</li>)}</ul></details>}
      {diagnostics}
      <FollowUpBar threadId={message.threadId} anchorId={message.id} followUps={message.followUps ?? []} latest={latest} />
    </div>
  );
}
