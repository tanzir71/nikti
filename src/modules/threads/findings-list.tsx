import { Check, ChevronRight, CircleAlert, CircleDashed } from 'lucide-react';
import type { BlindSpot, Finding } from '@contracts/index';
import { VerdictMark } from '@/components/verdict-mark';

export function FindingsList({
  findings,
  blindSpots,
  selectedFingerprint,
  onSelect,
}: {
  findings: Finding[];
  blindSpots: BlindSpot[];
  selectedFingerprint: string | null;
  onSelect: (fingerprint: string) => void;
}) {
  const active = findings.filter(
    (finding) => !['dismissed', 'resolved'].includes(finding.lifecycle),
  );
  return (
    <section className="panel findings-panel" aria-labelledby="findings-title">
      <div className="panel-header compact">
        <div>
          <span className="eyebrow">Deterministic findings</span>
          <h2 id="findings-title">
            {active.length === 0
              ? 'No findings in the measured scope'
              : `${active.length} findings ready for review`}
          </h2>
        </div>
        <span className="phase-pill complete"><Check /> Computed locally</span>
      </div>
      {findings.length > 0 ? (
        <div className="finding-list">
          {findings.map((finding) => (
            <button
              className={
                selectedFingerprint === finding.fingerprint
                  ? 'finding-row selected'
                  : 'finding-row'
              }
              type="button"
              key={finding.fingerprint}
              onClick={() => onSelect(finding.fingerprint)}
            >
              <span className={`severity-icon ${finding.severity}`} aria-hidden="true">
                <CircleAlert />
              </span>
              <span className="finding-copy">
                <strong>{finding.headline}</strong>
                <small>{finding.detector.replaceAll('_', ' ')} · {finding.entities.join(', ')}</small>
              </span>
              <span className={`finding-lifecycle ${finding.lifecycle}`}>
                {lifecycleLabel(finding.lifecycle)}
              </span>
              <VerdictMark verdict={finding.verdict} />
              <span className={`finding-severity ${finding.severity}`}>
                {finding.severity} severity
              </span>
              <ChevronRight />
            </button>
          ))}
        </div>
      ) : (
        <div className="no-findings-state">
          <CircleDashed />
          <div>
            <strong>No detector crossed its configured threshold.</strong>
            <p>
              This is not a clean bill of health. Review coverage and the named blind spots below
              before relying on the result.
            </p>
          </div>
        </div>
      )}
      <div className="blind-spot-section">
        <span className="eyebrow">Coverage and blind spots</span>
        {blindSpots.length > 0 ? (
          blindSpots.map((spot) => (
            <div className="blind-spot-row" key={`${spot.detector}:${spot.reason}`}>
              <CircleAlert />
              <div>
                <strong>{spot.detector.replaceAll('_', ' ')}</strong>
                <span>{spot.reason}</span>
                {spot.affected_entities.length > 0 && (
                  <small>{spot.affected_entities.join(', ')}</small>
                )}
              </div>
            </div>
          ))
        ) : (
          <p>No detector-level blind spots were recorded for the indexed inputs.</p>
        )}
      </div>
    </section>
  );
}

export function lifecycleLabel(lifecycle: Finding['lifecycle']) {
  return lifecycle.replaceAll('_', ' ');
}
