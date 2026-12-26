import { useState } from 'react';
import { Button, DataTable, EmptyState, VerdictChip } from '@/ui';
import type { Result } from './model';
import { CovenantReview } from './covenant';

export function Review({
  result,
  busy,
  onPlan,
  resume,
  openCall,
  onMatch,
  openDocument,
}: {
  result: Result;
  busy: boolean;
  onPlan: (q: string) => void;
  openCall: (id: string) => void;
  onMatch: (id: string) => void;
  openDocument: (id: string, page?: number, record?: string) => void;
  resume: (ordinal: number, skip: boolean, note: string) => void;
}) {
  const [note, write] = useState('');
  const ordinal = result.steps.findIndex(s => s.status === 'needs_you');
  const pending = result.steps[ordinal]?.verb;
  return (
    <section className="workflow-review">
      <div className="type-mono-meta">
        {result.id ? 'Version ' + result.version : 'Rehearsal'} ·{' '}
        {result.period ?? 'Available records'}
      </div>
      <h2>{result.title}</h2>
      {result.memo && <p>{result.memo}</p>}
      <ol>
        {result.steps.map((step, i) => (
          <li key={i}>
            <b>{step.verb}</b>
            <span>{step.result}</span>
            <small>{step.status.replaceAll('_', ' ')}</small>
          </li>
        ))}
      </ol>
      {result.id && pending && (
        <section className="workflow-decision">
          <h3>Needs your review</h3>
          {pending === 'call' && result.call && (
            <Button onClick={() => openCall(result.call!)}>
              Open call plan
            </Button>
          )}
          {pending === 'fetch' && (
            <Button
              onClick={() => window.dispatchEvent(new Event('pilot-toggle'))}
            >
              Open Pilot
            </Button>
          )}
          {pending === 'test' && (
            <p>
              Review the evidence below. Continuing keeps every gap visible.
            </p>
          )}
          <textarea
            aria-label="Review note"
            value={note}
            placeholder={
              pending === 'ask' ? 'Your answer' : 'Optional review note'
            }
            onChange={e => write(e.target.value)}
            maxLength={1000}
          />
          <footer>
            <Button
              variant="primary"
              disabled={busy || (pending === 'ask' && !note.trim())}
              onClick={() => resume(ordinal, false, note)}
            >
              {pending === 'ask'
                ? 'Save answer and continue'
                : 'Continue review'}
            </Button>
            {pending !== 'test' && (
              <Button
                disabled={busy}
                onClick={() => resume(ordinal, true, note)}
              >
                Skip step
              </Button>
            )}
          </footer>
        </section>
      )}
      {!!result.companies?.length && (
        <>
          <h3>By company</h3>
          <DataTable
            columns={['Company', 'Claims', 'Needs review']}
            rows={result.companies.map(company => ({
              Company: company.name,
              Claims: company.claims,
              'Needs review': company.claims
                ? company.uncertain
                : 'No claims indexed',
            }))}
          />
        </>
      )}
      {result.sweep ? (
        <>
          <h3>Watchlist findings</h3>
          <p>
            {result.sweep.checks} check results · {result.sweep.requests} public
            requests · {result.sweep.imports} new files
          </p>
          {!result.sweep.findings.length && (
            <p>No findings from the available evidence.</p>
          )}
          {result.sweep.findings.map((row, i) => (
            <article key={row.fingerprint + i}>
              <VerdictChip
                tone={
                  row.severity === 'high'
                    ? 'contradicted'
                    : row.severity === 'medium'
                      ? 'disputed'
                      : 'unverified'
                }
              >
                {row.severity}
              </VerdictChip>{' '}
              <strong>{row.company}</strong>
              <p>{row.headline}</p>
              <small>
                {row.detector.replaceAll('_', ' ')} · {row.rule}
              </small>
              <div className="workflow-citations">
                {row.citations.map((cite, n) => (
                  <button
                    type="button"
                    key={n}
                    onClick={() =>
                      openDocument(
                        cite.document,
                        cite.page > 0 ? cite.page : undefined,
                        cite.record,
                      )
                    }
                    title={cite.document}
                  >
                    {cite.record || cite.document}
                    {cite.page > 0 && ' · p. ' + cite.page}
                  </button>
                ))}
              </div>
            </article>
          ))}
        </>
      ) : result.covenant ? (
        <CovenantReview result={result} />
      ) : result.screening ? (
        <>
          <h3>Names and sources</h3>
          <p>
            Decisions reflect the time of this run. Open Graph to review the
            current record.
          </p>
          {['ofac', 'un_sanctions'].map(list => {
            const time = result.screening?.lists[list];
            const check = result.listChecks?.[list];
            const stale = result.screening?.stale?.includes(list);
            return (
              <article key={list}>
                <strong>{list === 'ofac' ? 'OFAC' : 'UN'}</strong>
                <small>
                  {time
                    ? ' · Saved ' + new Date(time * 1000).toLocaleString()
                    : ' · No saved list'}
                </small>
                {stale && (
                  <VerdictChip tone="disputed">Out of date</VerdictChip>
                )}
                {check && (
                  <p>
                    {
                      {
                        disabled: 'Source disabled',
                        cached: 'Current saved copy',
                        offline: 'Offline',
                        failed: 'Refresh failed',
                        refreshed: 'List refreshed',
                      }[check.status]
                    }
                    {check.shared ? ' · Shared with an earlier run' : ''} ·{' '}
                    {check.requests}{' '}
                    {check.requests === 1 ? 'request' : 'requests'}
                  </p>
                )}
              </article>
            );
          })}
          {result.screening.hits.length ? (
            <DataTable
              columns={['Company', 'List entry', 'Record', 'Decision']}
              rows={result.screening.hits.map(hit => ({
                Company: (
                  <Button
                    title="Review in Graph"
                    onClick={() => onMatch(hit.entityId)}
                  >
                    {hit.company.name}
                  </Button>
                ),
                'List entry': hit.entry.name,
                Record:
                  (hit.source === 'ofac' ? 'OFAC' : 'UN') +
                  ' · ' +
                  hit.recordId,
                Decision:
                  hit.decision === null
                    ? 'Needs review'
                    : hit.decision
                      ? 'Same entity'
                      : 'Different entity',
              }))}
            />
          ) : (
            !!Object.keys(result.screening.lists).length && (
              <p>
                {result.gaps.length
                  ? 'No exact name or alias matches in the available records. Review the source gaps below.'
                  : 'No exact name or alias matches in the available lists.'}
              </p>
            )
          )}
        </>
      ) : (
        <h3>Answers and sources</h3>
      )}
      {result.publicRows?.map((row, i) => (
        <article key={i}>
          <strong>
            {row.label}
            {row.period && ' · ' + row.period}
          </strong>
          <p title={row.exact} dir="auto">
            {row.value} {row.unit}
          </p>
          <small>
            {row.source}
            {row.stale ? ' · Out of date' : ''}
          </small>
        </article>
      ))}
      {result.answers.map((row, i) => (
        <article key={i}>
          <strong>
            {row.company} · {row.period}
          </strong>
          <p>{row.question}</p>
          <small>
            {row.verdict} · {row.source.source} · page {row.source.page}
            {row.filing
              ? ' · ' + row.filing.source + ' · page ' + row.filing.page
              : ''}
          </small>
        </article>
      ))}
      {result.differences.map((row, i) => (
        <article key={i}>
          <strong>
            {row.company} · {row.metric}
          </strong>
          <p>
            {row.prior} to {row.period} · {row.delta ?? 'No comparable value'}{' '}
            {row.unit}
          </p>
          <small>
            Pages {row.previousPage} and {row.page}
          </small>
        </article>
      ))}
      {!result.sweep &&
        result.status !== 'failed' &&
        !result.covenant &&
        !result.screening &&
        !result.publicRows &&
        !result.answers.length &&
        !result.differences.length && (
          <EmptyState
            title="No supported answers yet"
            detail="Add filings covering the selected period."
          />
        )}
      {!!result.gaps.length && (
        <h3>
          {result.sweep
            ? 'Blind spots'
            : result.covenant || result.screening || result.publicRows
              ? 'Source gaps'
              : 'No page found'}
        </h3>
      )}
      {result.gaps.map((gap, i) => (
        <article key={i}>
          <p>
            {gap.company} · {gap.question}
          </p>
          <small>
            {gap.nearest.length
              ? 'Closest pages · ' +
                gap.nearest.map(n => n.period + ' p. ' + n.page).join(', ')
              : result.sweep
                ? gap.detector?.replaceAll('_', ' ')
                : result.covenant
                  ? 'Reported figures'
                  : result.screening
                    ? 'Screening coverage'
                    : result.publicRows
                      ? 'Cached public records'
                      : 'No other periods indexed'}
          </small>
        </article>
      ))}
      {!!result.questions.length && <h3>Open questions</h3>}
      {result.questions.map((q, i) => (
        <article key={i}>
          <p>{q}</p>
          {result.id && (
            <Button onClick={() => onPlan(q)}>Add to call plan</Button>
          )}
        </article>
      ))}
    </section>
  );
}
