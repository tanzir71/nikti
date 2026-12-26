import { useState } from 'react';
import type { ThreadSummary } from '@contracts/index';
import { ArrowRight, PencilLine } from 'lucide-react';
import { reviewClaim, useLedger, type Claim } from '@/modules/claims/claims';
import { Button, Dialog, SearchInput, VerdictChip } from '@/ui';
import { errorMessage } from '@/lib/error-message';

export function VerifyClaim({
  onClose,
  onCompose,
  onThread,
}: {
  onClose: () => void;
  onCompose: () => void;
  onThread: (thread: ThreadSummary) => void;
}) {
  const { ledger, error, refresh } = useLedger();
  const [query, setQuery] = useState('');
  const [limit, setLimit] = useState(40);
  const [selected, setSelected] = useState<string>();
  const [failure, setFailure] = useState('');
  const needle = query.trim().toLowerCase();
  const matches = ledger?.items.filter(
    row =>
      !needle ||
      [row.ticker, row.company, row.title, row.period, row.measure].some(
        field => field?.toLowerCase().includes(needle),
      ),
  );

  async function open(claim: Claim) {
    if (selected) return;
    setSelected(claim.id);
    setFailure('');
    try {
      const thread = await reviewClaim(claim);
      onClose();
      onThread(thread);
    } catch (reason) {
      setFailure(errorMessage(reason));
      setSelected(undefined);
      refresh();
    }
  }

  return (
    <Dialog title="Verify a claim" onClose={onClose} busy={!!selected}>
      <div className="desk-verify">
        <p>
          Choose a saved claim to review it alongside the evidence on this
          device.
        </p>
        <SearchInput
          placeholder="Find a company, claim or period"
          value={query}
          onChange={event => {
            setQuery(event.target.value);
            setLimit(40);
          }}
          disabled={!!selected}
        />
        {failure && <p role="alert">{failure}</p>}
        {error ? (
          <div role="alert">
            <p>{error}</p>
            <Button variant="ghost" onClick={refresh}>
              Try again
            </Button>
          </div>
        ) : !matches ? (
          <p role="status">Opening saved claims…</p>
        ) : !matches.length ? (
          <p role="status">
            {ledger?.items.length
              ? 'No claims match your search.'
              : 'No saved claims yet. Type a claim and attach the relevant filing.'}
          </p>
        ) : (
          <ul aria-label="Saved claims">
            {matches.slice(0, limit).map(claim => (
              <li key={claim.id}>
                <button
                  type="button"
                  disabled={!!selected}
                  onClick={() => void open(claim)}
                >
                  <span>
                    <strong dir="auto">
                      {claim.company} · {claim.period}
                    </strong>
                    <span dir="auto">{claim.title}</span>
                  </span>
                  <VerdictChip tone={claim.verdict}>
                    {claim.tracked ? 'Tracked' : undefined}
                  </VerdictChip>
                  <ArrowRight aria-hidden="true" />
                </button>
              </li>
            ))}
            {limit < matches.length && (
              <li>
                <button
                  type="button"
                  disabled={!!selected}
                  onClick={() => setLimit(value => value + 40)}
                >
                  Show more claims
                </button>
              </li>
            )}
          </ul>
        )}
        {selected && <p role="status">Opening review…</p>}
        <footer>
          <Button disabled={!!selected} onClick={onCompose}>
            <PencilLine />
            Type a new claim
          </Button>
        </footer>
      </div>
    </Dialog>
  );
}
