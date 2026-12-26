import { ArrowRight, ChevronDown } from 'lucide-react';
import { useState } from 'react';
import type { PreflightSummary } from '@contracts/index';
import { VerdictMark } from '@/components/verdict-mark';

export function CoverageCard({ preflight }: { preflight: PreflightSummary | null }) {
  const [notCheckedOpen, setNotCheckedOpen] = useState(false);
  const measured = preflight !== null;
  const checked = preflight?.indexedEntities ?? 0;
  const total = preflight?.portfolioEntities ?? 0;
  return (
    <section className="coverage-card" aria-labelledby="coverage-title">
      <div className="coverage-heading">
        <div>
          <span className="eyebrow">Coverage</span>
          <h2 id="coverage-title">
            {measured ? `${checked} of ${total} entities indexed` : 'Not measured yet'}
          </h2>
        </div>
        <button className="text-button" type="button">
          What gets checked? <ArrowRight />
        </button>
      </div>
      <p>
        {measured
          ? `${preflight.missingFilings.length} entities lack an indexed filing and ${preflight.unresolvedAliases} aliases remain unresolved. Detection gaps remain visible in every report.`
          : 'Run preflight before detection to identify missing filings, unresolved names, and unavailable backend records. Silence is not treated as clean.'}
      </p>
      {measured && total > 0 ? (
        <progress
          className="coverage-progress"
          max={total}
          value={checked}
          aria-label={`${checked} of ${total} entities indexed`}
        />
      ) : (
        <div className="coverage-track" aria-label="Coverage has not been measured">
          <span className="coverage-unmeasured" />
        </div>
      )}
      <div className="verdict-legend" aria-label="Verdict categories">
        <VerdictMark verdict="confirmed" />
        <VerdictMark verdict="contradicted" />
        <VerdictMark verdict="unsupported" />
        <button
          type="button"
          aria-expanded={notCheckedOpen}
          onClick={() => setNotCheckedOpen((open) => !open)}
        >
          <VerdictMark verdict="not_checked" />
          <ChevronDown className={notCheckedOpen ? 'expanded' : ''} />
        </button>
      </div>
      {notCheckedOpen && (
        <div className="not-checked-details" role="status">
          {!measured ? (
            <span>Coverage has not been measured.</span>
          ) : preflight.missingFilings.length === 0 && preflight.unresolvedAliases === 0 ? (
            <span>No preflight gaps were recorded for this snapshot.</span>
          ) : (
            <>
              <strong>Excluded from checking</strong>
              {preflight.missingFilings.map((entity) => (
                <span key={entity}>Missing indexed filing · {entity}</span>
              ))}
              {preflight.unresolvedAliasNames.map((alias) => (
                <span key={alias}>Unresolved source name · {alias}</span>
              ))}
            </>
          )}
        </div>
      )}
    </section>
  );
}
