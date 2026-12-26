import { DataTable, VerdictChip } from '@/ui';
import type { Result, Listing } from './model';

export type Series = {
  model: string;
  unit: string | null;
  scale: number | null;
  currency: string;
  basis: string;
};
export type Covenant = {
  series: Series | null;
  operator: string;
  threshold: string;
};
export type Calculation = {
  company: string;
  value: string;
  period: string;
  within: boolean;
  headroom: string;
  source: string;
  page: number;
  record: string;
};

const keyOf = (s: Series) =>
  JSON.stringify([s.model, s.unit, s.scale, s.currency, s.basis]);
function units(s: Series) {
  return [
    s.currency && s.currency !== 'UNSPECIFIED' && s.currency !== s.unit
      ? s.currency
      : null,
    s.unit,
    s.scale ? '× 10^' + s.scale : null,
    s.basis,
  ]
    .filter(Boolean)
    .join(' · ');
}

export function CovenantFields({
  rule,
  choices,
  change,
}: {
  rule: Covenant;
  choices: Listing['covenantSeries'];
  change: (next: Covenant) => void;
}) {
  const selected = rule.series ? keyOf(rule.series) : '';
  const missing =
    !!selected && !choices.some(item => keyOf(item.series) === selected);
  return (
    <section className="workflow-covenant">
      <h3>Test a limit</h3>
      <label>
        Reported figure
        <select
          value={selected}
          onChange={e =>
            change({
              ...rule,
              series:
                choices.find(item => keyOf(item.series) === e.target.value)
                  ?.series ?? null,
              threshold: '',
            })
          }
        >
          <option value="">Choose a figure</option>
          {missing && (
            <option value={selected}>{rule.series?.model} · unavailable</option>
          )}
          {choices.map(({ label, series }) => (
            <option key={keyOf(series)} value={keyOf(series)}>
              {label} · {units(series)}
            </option>
          ))}
        </select>
      </label>
      {rule.series ? (
        <small>{units(rule.series)}</small>
      ) : (
        !choices.length && (
          <small>Add a filing with resolved figures to set a limit.</small>
        )
      )}
      <div>
        <label>
          Condition
          <select
            value={rule.operator}
            onChange={e => change({ ...rule, operator: e.target.value })}
          >
            <option value="">Choose</option>
            {['<=', '<', '=', '>', '>='].map(op => (
              <option key={op}>{op}</option>
            ))}
          </select>
        </label>
        <label>
          Limit
          <input
            inputMode="decimal"
            maxLength={42}
            value={rule.threshold}
            disabled={!rule.series}
            onChange={e => change({ ...rule, threshold: e.target.value })}
          />
        </label>
      </div>
      <small>
        Enter the limit in the reported units. Scheduled runs use the latest
        period.
      </small>
    </section>
  );
}

export function CovenantReview({ result }: { result: Result }) {
  const rule = result.covenant;
  if (!rule?.series) return null;
  return (
    <>
      <h3>Headroom against your limit</h3>
      <p>
        {rule.series.model} {rule.operator} {rule.threshold} ·{' '}
        {units(rule.series)}
      </p>
      {!!result.checks?.length && (
        <DataTable
          columns={['Company', 'Reported', 'Headroom', 'Result', 'Source']}
          rows={result.checks.map(row => ({
            Company: (
              <>
                {row.company}
                <br />
                <small>{row.period}</small>
              </>
            ),
            Reported: <code>{row.value}</code>,
            Headroom: <code>{row.headroom}</code>,
            Result: (
              <VerdictChip tone={row.within ? 'supported' : 'disputed'}>
                {row.within ? 'Within limit' : 'Outside limit'}
              </VerdictChip>
            ),
            Source: (
              <span title={row.record}>
                {row.source}
                {row.page > 0 ? ' · p. ' + row.page : ' · ' + row.record}
              </span>
            ),
          }))}
        />
      )}
    </>
  );
}
