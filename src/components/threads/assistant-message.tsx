import type {
  ArtifactSummary,
  FetchReport,
  ThreadMessage,
} from '@contracts/index';

import { MarkdownMessage } from '@/components/markdown/markdown-message';
import { GroundedClaims } from '@/components/threads/grounded-claims';
import { ThreadChartBlock } from '@/components/threads/thread-chart-block';
import { SkillResult } from '@/components/threads/skill-result';
import { CompanyCatalog } from '@/components/threads/company-catalog';
import { EvidenceRecords } from '@/components/threads/evidence-records';
import { FollowUpBar } from '@/components/follow-ups/follow-up-bar';
import { GapCard } from '@/ui';
import { ConceptAnswerCard } from '@/components/answers/concept-answer-card';
import { OpenQuestion } from '@/modules/threads/open-question';
import { BridgeTable, ReviewHeadline } from '@/modules/threads/review-answer';
import { TurnSummary } from '@/modules/threads/turn-summary';

interface AssistantMessageProps {
  message: ThreadMessage;
  modelReady?: boolean;
  previous?: ThreadMessage;
  fetchReport?: FetchReport;
  artifacts?: ArtifactSummary[];
  onEvidence?: (cardId: string) => void;
  onArtifact?: (artifactId: string) => void;
  liveChartIds?: ReadonlySet<string>;
  onArtifactsChanged?: () => void;
  latest?: boolean;
}

export function AssistantMessage({
  modelReady,
  previous,
  message,
  fetchReport,
  artifacts = [],
  onEvidence,
  onArtifact,
  liveChartIds,
  onArtifactsChanged,
  latest = false,
}: AssistantMessageProps) {
  const grounding = message.grounding;
  const conceptCards =
    grounding?.cards.filter(
      card => card.kind === 'public_observation' && card.id.startsWith('pack:'),
    ) ?? [];
  const mode = message.responseContext?.mode;
  const showDiagnostics = fetchReport && (!mode || mode === 'research');
  const userQuestion = previous?.role === 'user' ? previous.content : undefined;
  const missing =
    grounding && !grounding.cards.length && grounding.unsupported.length === 1
      ? grounding.unsupported[0]
      : undefined;
  const diagnostics = (
    <>
      {showDiagnostics && (missing || !grounding?.unsupported.length) ? (
        <GapCard
          report={fetchReport}
          evidenceCount={grounding?.cards.length ?? 0}
          question={userQuestion}
          missing={missing}
        />
      ) : (
        grounding?.unsupported.map((detail, index) => (
          <OpenQuestion
            key={index}
            detail={detail}
            question={missing ? userQuestion : detail}
          />
        ))
      )}
    </>
  );
  if (!grounding)
    return (
      <div className="assistant-message-content">
        <TurnSummary
          message={message}
          previous={previous}
          report={showDiagnostics ? fetchReport : undefined}
        />
        {mode === 'general' && (
          <small className="response-kind">General knowledge · uncited</small>
        )}
        <MarkdownMessage content={message.content} />
        {message.responseContext?.discovery === 'companies' && (
          <CompanyCatalog />
        )}
        {diagnostics}
        <FollowUpBar
          threadId={message.threadId}
          anchorId={message.id}
          followUps={message.followUps ?? []}
          latest={latest}
        />
      </div>
    );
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
      <TurnSummary
        message={message}
        previous={previous}
        report={showDiagnostics ? fetchReport : undefined}
      >
        {grounding.claims.length > 0 && grounding.cards.length > 0 && (
          <details className="response-details">
            <summary>Supporting records · {grounding.cards.length}</summary>
            <EvidenceRecords cards={grounding.cards} onEvidence={onEvidence} />
          </details>
        )}
        {grounding.coverage.rejectionReasons.length > 0 && (
          <details className="response-details">
            <summary>Answer verification details</summary>
            <ul>
              {grounding.coverage.rejectionReasons.map(reason => (
                <li key={reason}>{reason}</li>
              ))}
            </ul>
          </details>
        )}
      </TurnSummary>
      {latest && modelReady === false && grounding.cards.length > 0 && (
        <small className="deterministic-note">
          No model connected. Figures and sources only.
        </small>
      )}
      <ReviewHeadline answer={grounding} />
      {grounding.claims.length > 0 ? (
        <GroundedClaims answer={grounding} onEvidence={onEvidence} />
      ) : conceptCards.length > 0 ? (
        <ConceptAnswerCard cards={conceptCards} onEvidence={onEvidence} />
      ) : grounding.cards.length > 0 ? (
        <>
          <p className="source-records-note">
            I found source records for this request. The reported data is shown
            below.
          </p>
          <EvidenceRecords cards={grounding.cards} onEvidence={onEvidence} />
        </>
      ) : grounding.unsupported.length > 0 ? null : (
        <MarkdownMessage content={message.content} />
      )}
      {grounding.charts.map(chart => (
        <BridgeTable
          key={chart.id}
          chart={chart}
          answer={grounding}
          onEvidence={onEvidence}
        />
      ))}
      {(grounding.claims.length === 0 ||
        grounding.charts.some(chart => chart.kind === 'waterfall')) &&
      grounding.cards.length > 0 &&
      charts.length > 0 ? (
        <details className="response-details evidence-charts">
          <summary>Charts · {charts.length}</summary>
          {charts}
        </details>
      ) : (
        charts
      )}
      {artifacts.length > 0 && onArtifact && (
        <SkillResult
          threadId={message.threadId}
          artifacts={artifacts}
          onArtifact={onArtifact}
          onEvidence={onEvidence}
          onArtifactsChanged={onArtifactsChanged}
        />
      )}
      {diagnostics}
      <FollowUpBar
        threadId={message.threadId}
        anchorId={message.id}
        followUps={message.followUps ?? []}
        latest={latest}
      />
    </div>
  );
}
