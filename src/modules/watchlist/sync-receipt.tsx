import type { BlindSpot, SourceSyncResult } from '@contracts/index';
import { Button, Dialog, Panel, Tag } from '@/ui';

type SourceRead = Pick<
  SourceSyncResult,
  'sourceId' | 'claimCount' | 'cacheHit'
> & {
  check: Pick<SourceSyncResult['check'], 'notCheckedReason' | 'verdict'>;
  affectedEntities?: string[];
  unlinkedEntities?: string[];
  publicIdentifier?: string;
  rateWindow?: { currencies: string; start: string; end: string };
};

export type SyncSummary = {
  publicRequests: number;
  localImports: number;
  sources?: SourceRead[];
  blindSpots?: BlindSpot[];
};

const sources: Record<string, string> = {
  sec_edgar: 'SEC company facts',
  gleif: 'GLEIF register',
  ofac: 'OFAC sanctions',
  un_sanctions: 'UN sanctions',
  ecb_fx: 'ECB exchange rates',
  'ecb-history': 'ECB historical rates',
  folders: 'Watched folders',
  filings: 'Company filings',
  'reference-links': 'Linked records',
};
function label(id: string) {
  const key = id.replace(/^sync\//, '');
  return sources[key] ?? key.replaceAll('_', ' ');
}

export function SyncReceipt({
  receipt,
  names,
  close,
  review,
}: {
  receipt: SyncSummary;
  names: Map<string, string>;
  close: () => void;
  review?: (id: string, source: 'gleif' | 'sec_edgar', code?: string) => void;
}) {
  const {
    localImports,
    publicRequests,
    sources = [],
    blindSpots = [],
  } = receipt;
  const companyNames = (ids: string[]) =>
    ids.map(id => names.get(id) ?? id).join(', ');
  return (
    <Dialog title="Last sweep · Sync" onClose={close}>
      <Panel.Body>
        <div className="sweep-receipt">
          <header>
            <strong>
              {publicRequests.toLocaleString()} public{' '}
              {publicRequests === 1 ? 'request' : 'requests'} ·{' '}
              {localImports.toLocaleString()} local{' '}
              {localImports === 1 ? 'import' : 'imports'}
            </strong>
            <p>
              Saved results from this sweep. A source can use several requests
              or a local copy.
            </p>
          </header>
          {blindSpots.length > 0 && (
            <details open>
              <summary>Blind spots · {blindSpots.length}</summary>
              {blindSpots.map((gap, index) => (
                <section key={index}>
                  <strong>{label(gap.detector)}</strong>
                  <p>{gap.reason}</p>
                  {gap.affected_entities.length > 0 && (
                    <small>{companyNames(gap.affected_entities)}</small>
                  )}
                </section>
              ))}
            </details>
          )}
          <h3 className="type-mono-meta">Source results · {sources.length}</h3>
          {!sources.length && (
            <p>No individual source results were saved for this sweep.</p>
          )}
          {sources.map((result, index) => {
            const reason = result.check?.notCheckedReason;
            const failed = !!reason || result.check?.verdict === 'not_checked';
            const affected = result.affectedEntities ?? [];
            const unlinked = result.unlinkedEntities ?? [];
            const source = result.sourceId;
            const window = result.rateWindow;
            return (
              <section key={index}>
                <header>
                  <strong>{label(source)}</strong>
                  <Tag>
                    {failed
                      ? 'Not checked'
                      : result.cacheHit
                        ? 'Cached'
                        : 'Refreshed'}
                  </Tag>
                </header>
                {affected.length > 0 && <p>{companyNames(affected)}</p>}
                {result.publicIdentifier && (
                  <code>
                    {source === 'gleif' ? 'LEI' : 'CIK'}{' '}
                    {result.publicIdentifier}
                  </code>
                )}
                {window && (
                  <p>
                    {window.currencies} · {window.start} to {window.end}
                  </p>
                )}
                {failed ? (
                  <p>{reason ?? 'No usable result.'}</p>
                ) : (
                  <small>
                    {result.claimCount.toLocaleString()}{' '}
                    {result.claimCount === 1 ? 'record' : 'records'} returned
                  </small>
                )}
                {!failed && unlinked.length > 0 && (
                  <p>
                    Identity still needs review for {companyNames(unlinked)}.
                  </p>
                )}
                {review &&
                  (source === 'gleif' || source === 'sec_edgar') &&
                  unlinked
                    .filter(id => names.has(id))
                    .map(id => (
                      <Button
                        key={id}
                        onClick={() =>
                          review(id, source, result.publicIdentifier)
                        }
                      >
                        Review {names.get(id)}
                      </Button>
                    ))}
              </section>
            );
          })}
        </div>
      </Panel.Body>
    </Dialog>
  );
}
